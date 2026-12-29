use allow_core::{AllowConfig, CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_policy::{render_policy, validate_policy};
use std::path::{Path, PathBuf};

use crate::{
    HumanJsonFormat, MutationLock, current_dir, emit_stderr_text,
    evidence_inventory::{
        current_evidence_source_tree_files, validate_evidence_references_for_source_tree,
    },
    portable_relative_under_root, require_json_summary_output, resolve_source_tree_root,
    write_file_no_overwrite,
};
use effortless_repo_edit::{
    SingleTargetApplyMode, SingleTargetApplyRequest, apply_single_target_preserving_backups,
    assert_target_matches_held,
};
#[path = "migrate_args.rs"]
mod migrate_args;
#[path = "migrate_load.rs"]
mod migrate_load;
#[path = "migrate_render.rs"]
mod migrate_render;
#[path = "migrate_types.rs"]
mod migrate_types;
pub(crate) use migrate_args::MigrateArgs;
use migrate_load::{load_repo_policy_migration_config, load_single_file_migration_config};
use migrate_render::{render_migrate_summary_json, render_migrate_summary_styled};
use migrate_types::MigrateContext;

pub(crate) fn parity_migrate_args(root: PathBuf, from: PathBuf, out: PathBuf) -> MigrateArgs {
    MigrateArgs {
        root: crate::RootArgs { root: Some(root) },
        from: Some(from),
        repo_policy: None,
        out: Some(out),
        force: false,
        update: false,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    }
}

#[cfg(test)]
use crate::RootArgs;
#[cfg(test)]
use allow_core::FindingKind;

/// Use one root for default writes, evidence, inventory and both receipts.
/// With no override an imported policy identifies the tree being migrated.
pub(crate) fn migration_root(
    explicit: Option<&Path>,
    from: Option<&Path>,
    repo_policy: Option<&Path>,
) -> CargoAllowResult<PathBuf> {
    if let Some(root) = explicit {
        return resolve_source_tree_root(Some(root), root);
    }
    if let Some(dir) = repo_policy {
        let root = migrate_load::repo_policy_source_tree_root(None, dir)?;
        return resolve_source_tree_root(Some(&root), &root);
    }
    if let Some(file) = from.filter(|file| file.is_file()) {
        let root = resolve_source_tree_root(None, file)?;
        // In a plain tree the fallback for "policy/input.toml" is the
        // policy directory itself. Use its parent as for --repo-policy.
        if !allow_inventory::git_worktree_metadata_present(&root)
            && root.ends_with("policy")
            && let Some(parent) = root.parent()
        {
            return Ok(parent.to_owned());
        }
        return Ok(root);
    }
    resolve_source_tree_root(None, current_dir()?)
}

/// Use the loader's root and lane registry, including when --root selects a
/// checkout other than the invoking directory.
pub(crate) fn policy_directory_inputs(
    explicit_root: Option<&Path>,
    dir: &Path,
) -> CargoAllowResult<Vec<PathBuf>> {
    let dir = migrate_load::repo_policy_directory(explicit_root, dir)?;
    Ok(allow_policy_legacy::list_legacy_policy_sources_in_dir(&dir)
        .into_iter()
        .map(|source| dir.join(source.file_name))
        .collect())
}

fn append_migration(
    path: &Path,
    expected: &str,
    incoming: &AllowConfig,
) -> CargoAllowResult<String> {
    let original = allow_core::read_text_file_capped(path).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!("cannot update existing policy: {error}"),
        )
    })?;
    if allow_core::sha256_v1_bytes(original.as_bytes()) != expected {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "migration output changed during review",
        ));
    }
    let mut header = allow_policy::parse_policy_at(path, &original)?;
    header.allow.clear();
    let mut proposed = incoming.clone();
    proposed.allow.clear();
    if header != proposed {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidPolicy,
            "migration policy settings differ from the current ledger. Review a separate --out candidate before changing ownership, enforcement or scope",
        ));
    }
    allow_policy::append_policy_entries(&original, &incoming.allow)
}

fn require_replay_path(path: &Path, selector: &str) -> CargoAllowResult<()> {
    if path.to_str().is_none() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!(
                "migrate needs a UTF-8 {selector} path to replay the exact repository and policy"
            ),
        ));
    }
    Ok(())
}

pub(crate) fn cmd_migrate(args: &MigrateArgs) -> CargoAllowResult<()> {
    require_json_summary_output(args.summary_format, args.summary_output.as_deref())?;
    if args.update && args.force {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "pass either --update or --force, not both",
        ));
    }
    // Resolve the canonical output identity before locking (#2487/#2491):
    // alias spellings of the same destination must converge on one lock key.
    let cwd = current_dir()?;
    let repository_root = migration_root(
        args.root.root.as_deref(),
        args.from.as_deref(),
        args.repo_policy.as_deref(),
    )?;
    let output_absolute = match &args.out {
        // The default ledger location belongs to the migrated tree, not to
        // the caller's working directory (#4508): `migrate --root <other>`
        // run from inside a different checkout must not write through the
        // default into the caller's own live ledger.
        None => repository_root.join("policy/allow.toml"),
        Some(out) if out.is_absolute() => out.clone(),
        Some(out) => cwd.join(out),
    };
    // A lossy selector could successfully check a *different* policy.
    // Check both the requested and held spellings before taking a lock or
    // creating a backup. A linked parent may change the resolved name.
    require_replay_path(&repository_root, "--root")?;
    require_replay_path(&output_absolute, "--output")?;
    let mut protected = vec![
        repository_root.join("Cargo.toml"),
        repository_root.join(allow_policy::federation::FEDERATION_CONFIG_REL_PATH),
        repository_root.join(crate::intent_provider::DEFAULT_INTENT_DELEGATION_CONFIG),
    ];
    let caller = resolve_source_tree_root(None, &cwd)?;
    if !crate::report_outputs::same_target(&caller, &repository_root) {
        protected.extend(crate::policy_config::reserved_policy_paths(&caller));
    }
    if let Some(from) = &args.from {
        protected.push(cwd.join(from));
    }
    if let Some(dir) = &args.repo_policy {
        protected.extend(policy_directory_inputs(args.root.root.as_deref(), dir)?);
    }
    let backup_path = output_absolute.with_extension("toml.bak");
    let mut reserved = vec![output_absolute.as_path(), backup_path.as_path()];
    reserved.extend(protected.iter().map(PathBuf::as_path));
    crate::command_support::reject_legacy_summary_output_collision(
        &repository_root,
        args.summary_output.as_deref(),
        &reserved,
    )?;
    crate::core_command_router::reject_configured_summary_output_collision(
        &repository_root,
        &reserved,
        "--command-summary-output must differ from migration inputs, output and backup",
    )?;
    if output_absolute.is_symlink() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "migrate output leaf is a symlink",
        ));
    }
    let destination = crate::report_outputs::Destination::hold(
        &repository_root,
        "--output",
        output_absolute.clone(),
        args.update,
        &protected,
    )?;
    let mutation_target = destination.target();
    require_replay_path(mutation_target.normalized_absolute(), "--output")?;
    let _mutation_lock = MutationLock::acquire_for_target(mutation_target)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    let before = destination.checked_digest()?;
    crate::report_outputs::verify_tracked_ledger(
        &repository_root,
        mutation_target,
        before.as_deref(),
    )?;
    let _backup_directory = if args.force && before.is_some() {
        Some(crate::policy_config::lock_backup_directory(
            &repository_root,
            mutation_target,
        )?)
    } else {
        None
    };
    let backup = if args.force && before.is_some() {
        let backup = crate::report_outputs::Destination::hold(
            &repository_root,
            "migration backup",
            backup_path.clone(),
            false,
            &protected,
        )?;
        crate::report_outputs::protect_new_paths(
            &repository_root,
            &[backup.target().normalized_absolute()],
        )?;
        if backup.checked_digest()?.is_some() {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                "migration backup already exists. Preserve it and choose a new output path",
            ));
        }
        let lock = MutationLock::acquire_for_target(backup.target())
            .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        Some((backup, lock))
    } else {
        None
    };
    let migration = match (&args.from, &args.repo_policy) {
        (Some(from), None) => load_single_file_migration_config(Some(&repository_root), from)?,
        (None, Some(repo_policy)) => {
            let dir = migrate_load::repo_policy_directory(args.root.root.as_deref(), repo_policy)?;
            load_repo_policy_migration_config(Some(&repository_root), &dir)?
        }
        (Some(_), Some(_)) => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "pass either --from or --repo-policy, not both",
            ));
        }
        (None, None) => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "pass --from <file> or --repo-policy <dir>",
            ));
        }
    };
    let cfg = migration.cfg;
    // Validate the migrated policy. If validation fails, report the errors
    // but still write the valid entries. This implements quarantine behavior
    // (#1860): a single bad entry does NOT abort the entire migration.
    if let Err(err) = validate_policy(&cfg) {
        if args.update {
            return Err(err);
        }
        eprintln!("warning: migration produced {err}");
        eprintln!(
            "warning: the output file contains all migrated entries including any with validation issues"
        );
        eprintln!("warning: review the output and remove or fix invalid entries before using it");
    }
    // #1871: validate evidence references against the source tree when
    // writing to the live ledger (--update), matching what `add` and
    // `refresh` already enforce. Candidate-file output (--out) skips this
    // because legacy migrations may reference evidence files that don't
    // exist yet; the operator reviews the candidate before adopting it.
    if args.update
        && let Some(root) = &migration.root
    {
        let evidence_source_tree_files = current_evidence_source_tree_files(root, true);
        validate_evidence_references_for_source_tree(
            root,
            &cfg,
            evidence_source_tree_files.as_ref(),
        )?;
    }
    let rendered = match (args.update, before.as_deref()) {
        (true, Some(digest)) => append_migration(&output_absolute, digest, &cfg)?,
        _ => render_policy(&cfg),
    };
    destination.checked_digest()?;
    if let Some((backup, _)) = &backup {
        backup.checked_digest()?;
    }
    let output_target = portable_relative_under_root(&repository_root, &output_absolute);
    let command_target = output_target.as_ref().ok().cloned();
    let portable_output = command_target.as_ref().map(|path| {
        path.to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/")
    });
    let output_path = portable_output
        .clone()
        .unwrap_or_else(|| "external-output".to_string());
    match output_target {
        Ok(target) => {
            crate::policy_config::assert_path_within_root(&repository_root, &output_absolute)?;
            let mode = if before.is_none() {
                SingleTargetApplyMode::CreateNewOnly
            } else if args.update {
                SingleTargetApplyMode::AtomicReplace
            } else if args.force {
                SingleTargetApplyMode::ReplaceWithBackup
            } else {
                return Err(existing_migration_output(&output_path));
            };
            let request = SingleTargetApplyRequest {
                repository_root: &repository_root,
                target: &target,
                contents: &rendered,
                caller_reference: Some(if args.update {
                    "cargo-allow:migrate"
                } else {
                    "cargo-allow:migrate:out"
                }),
                lock_identity: Some(
                    target
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                ),
                mode,
            };
            let applied =
                apply_single_target_preserving_backups(request, mutation_target, before.as_deref());
            applied
                .into_result()
                .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        }
        Err(error) => {
            if args.update {
                return Err(error);
            }
            write_external_migrate_output(
                mutation_target,
                &output_absolute,
                &repository_root,
                &rendered,
                backup.is_some(),
            )?;
        }
    }
    let core_summary = crate::core_command_summary::core_command_summary_from_migrate(
        crate::core_command_summary::MigrateSummaryFactsV1 {
            repository_identity: format!("local-repository:{}", migration.repository_identity),
            portable_identity: format!("worktree:migrate:{output_path}"),
            selection: crate::core_command_summary::CommandScope {
                root: &repository_root,
                config: command_target.as_deref(),
                include_untracked: false,
            },
            output_path,
            input_path: migration.context.input_path.clone(),
            entry_count: cfg.allow.len(),
            update: args.update,
            force: args.force,
            complete_inventory: matches!(
                migration.inventory_completeness.as_str(),
                "complete" | "scoped"
            ),
        },
    )
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to build migrate command summary: {error}"),
        )
    })?;
    crate::core_command_router::write_summary_artifact(&repository_root, &core_summary)?;
    if args.summary_format == HumanJsonFormat::Human {
        crate::command_support::write_bytes_to_stream(
            &mut std::io::stderr().lock(),
            crate::core_command_summary::render_core_command_summary_human(&core_summary)
                .as_bytes(),
        )?;
    }
    let summary = match args.summary_format {
        HumanJsonFormat::Human => {
            let style = if args.summary_output.is_none() {
                crate::reporting::output_style()
            } else {
                allow_report::Style::PLAIN
            };
            render_migrate_summary_styled(
                &cfg,
                &migration.context,
                &output_absolute,
                args.force || args.update,
                style,
            )
        }
        HumanJsonFormat::Json => render_migrate_summary_json(
            &cfg,
            &migration.context,
            &output_absolute,
            args.force || args.update,
        ),
    };
    emit_stderr_text(args.summary_output.as_deref(), &summary)?;
    Ok(())
}

/// Write an external migration candidate through the same held target identity
/// used for in-tree output. Slice C keeps this compatibility path private to
/// `migrate --out`; other candidate writers remain source-tree-contained.
fn write_external_migrate_output(
    held_target: &effortless_repo_edit::MutationTarget,
    requested: &std::path::Path,
    repository_root: &std::path::Path,
    contents: &str,
    force: bool,
) -> CargoAllowResult<()> {
    write_external_migrate_output_with_hook(
        held_target,
        requested,
        repository_root,
        contents,
        force,
        None,
    )
}

pub(crate) fn write_external_migrate_output_with_hook(
    held_target: &effortless_repo_edit::MutationTarget,
    requested: &std::path::Path,
    repository_root: &std::path::Path,
    contents: &str,
    force: bool,
    hook: Option<&mut dyn FnMut()>,
) -> CargoAllowResult<()> {
    assert_external_output_leaf_is_writable(requested, force)?;
    assert_target_matches_held(held_target, requested, repository_root)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    if let Some(hook) = hook {
        hook();
    }
    assert_target_matches_held(held_target, requested, repository_root)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    assert_external_output_leaf_is_writable(requested, force)?;
    if force {
        effortless_repo_edit::write_file_with_fresh_backup(
            held_target.normalized_absolute(),
            contents,
        )
    } else {
        write_file_no_overwrite(held_target.normalized_absolute(), contents, false)
    }
    .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)
}

fn existing_migration_output(output: &str) -> CargoAllowError {
    CargoAllowError::with_kind(
        CargoAllowErrorKind::Artifact,
        format!("migration output {} already exists", output.escape_debug()),
    )
    .with_next_step(
        "preserve the existing output. Choose a fresh --out path and, if used, a fresh --summary-output path.",
    )
}

fn assert_external_output_leaf_is_writable(
    requested: &std::path::Path,
    force: bool,
) -> CargoAllowResult<()> {
    match std::fs::symlink_metadata(requested) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                "external migrate output leaf is a symlink; refusing replacement (#2491)",
            ));
        }
        Ok(metadata) if !metadata.is_file() => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                "external migrate output is not a regular file (#2491)",
            ));
        }
        Ok(_) if !force => {
            let path = allow_core::strip_win32_verbatim_prefix(&requested.display().to_string());
            return Err(existing_migration_output(&path));
        }
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(CargoAllowError::from(error)),
    }
    Ok(())
}

#[cfg(test)]
pub(crate) fn sample_migrate_json_for_contract_test() -> String {
    let mut cfg = AllowConfig::empty();
    cfg.allow.push(allow_core::AllowEntry {
        id: "allow-migrate".to_string(),
        kind: FindingKind::Unsafe,
        family: Some("unsafe_fn".to_string()),
        path: Some("src/lib.rs".into()),
        glob: None,
        owner: "team".to_string(),
        classification: "reviewed".to_string(),
        reason: "test".to_string(),
        evidence: vec![
            "doc:docs/safety/missing-migrate-sample.md".to_string(),
            "TODO: add unsafe-review or boundary-test evidence".to_string(),
        ],
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: allow_core::Lifecycle::empty(),
        selector: allow_core::Selector::default(),
        last_seen: None,
    });
    render_migrate_summary_json(
        &cfg,
        &MigrateContext {
            inventory_source: "unknown".to_string(),
            source_tree_root: None,
            inventory_files: None,
            inventory_completeness: None,
            repository_identity: None,
            input_kind: "from".to_string(),
            input_path: "policy/legacy.toml".to_string(),
            legacy_source_files: Vec::new(),
            legacy_compat_kinds: Vec::new(),
            baseline_debt_projection:
                allow_report::MigrateBaselineDebtProjection::default_projection(),
        },
        Path::new("policy/allow.toml"),
        false,
    )
}

#[cfg(test)]
pub(crate) fn sample_migrate_bespoke_json_for_contract_test() -> String {
    // Live-render mirror of the bespoke-ledger migrate route (#4626): the
    // real importer consumes an xtask-ripr ledger (same content as
    // tests/fixtures/migration/bespoke-ledger-semantic-v1.toml; inlined so
    // the source-coupling guard keeps bin source free of cross-crate path
    // reads) and the summary carries `input.kind: "bespoke"` with the
    // bespoke-ledger legacy source, so the published input.kind enum cannot
    // silently drop the bespoke route again.
    const BESPOKE_SEMANTIC_LEDGER: &str = r#"
schema_version = 1
dialect = "xtask-ripr"

[[entries]]
id = "fixture-semantic-unwrap"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "parser"
reason = "Semantic selector pins unwrap on optional after validation."
classification = "reviewed_panic_exception"
evidence = ["test:bespoke_semantic_round_trip"]
created = "2026-06-18"
review_after = "2026-12-18"
selector = "method_call"
container = "load"
callee = "unwrap"
receiver = "optional_value"
"#;
    let cfg = allow_policy::import_bespoke_ledger_text(None, BESPOKE_SEMANTIC_LEDGER)
        .unwrap_or_else(|err| std::panic::panic_any(format!("bespoke fixture import: {err}")))
        .unwrap_or_else(|| {
            std::panic::panic_any("bespoke fixture should import as a bespoke ledger")
        });
    let (signal, label) = allow_policy_legacy::baseline_debt_projection(&["bespoke-ledger"]);
    render_migrate_summary_json(
        &cfg,
        &MigrateContext {
            inventory_source: "filesystem_fallback".to_string(),
            source_tree_root: Some("H:/Code/Rust/xtask-ripr-consumer".to_string()),
            inventory_files: Some(12),
            inventory_completeness: Some("fallback".to_string()),
            repository_identity: None,
            input_kind: "bespoke".to_string(),
            input_path: "ledgers/bespoke-ledger-semantic-v1.toml".to_string(),
            legacy_source_files: vec!["bespoke-ledger-semantic-v1.toml".to_string()],
            legacy_compat_kinds: vec!["bespoke-ledger"],
            baseline_debt_projection: allow_report::MigrateBaselineDebtProjection { signal, label },
        },
        Path::new("policy/allow.toml"),
        false,
    )
}

#[cfg(test)]
#[path = "migrate_artifact_tests.rs"]
mod artifact_tests;
#[cfg(test)]
#[path = "migrate_closeout_summary_tests.rs"]
mod migrate_closeout_summary_tests;
#[cfg(test)]
#[path = "migrate_tests.rs"]
mod tests;
