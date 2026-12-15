use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_inventory::resolve_source_tree_root;
use allow_policy::starter_policy;
#[cfg(test)]
use effortless_repo_edit::apply_single_target;
use effortless_repo_edit::{
    SingleTargetApplyMode, SingleTargetApplyRequest, apply_single_target_with_target,
};
use std::path::{Path, PathBuf};

#[path = "init_args.rs"]
mod init_args;
pub(crate) use init_args::InitArgs;

use crate::{MutationLock, ProfileArg, current_dir, root_relative_path, spec_system};

const DEFAULT_SOURCE_EXCEPTION_CONFIG: &str = "policy/allow.toml";

pub(crate) fn parity_init_args(root: PathBuf, config: PathBuf) -> InitArgs {
    InitArgs {
        root: crate::RootArgs { root: Some(root) },
        strict: false,
        profile: None,
        dry_run: false,
        force: false,
        config,
    }
}

pub(crate) fn cmd_init(args: &InitArgs) -> CargoAllowResult<()> {
    if matches!(args.profile, Some(ProfileArg::SpecSystem)) {
        if args.strict {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--strict is not supported with --profile spec-system; remove --strict or drop --profile spec-system",
            ));
        }
        let config = spec_system_config_arg(&args.config);
        let (_mutation_lock, held_target) = if args.dry_run {
            (None, None)
        } else {
            let cwd = current_dir()?;
            let root = resolve_source_tree_root(args.root.root.as_deref(), cwd)?;
            // Lock the selected primary config path, not a sidecar (#3224).
            // Alias-convergent key: resolve through the canonical target
            // authority so path spellings share one lock (#2487/#2491).
            let primary_config = config
                .as_deref()
                .unwrap_or(Path::new(".allow/profiles/spec-system.toml"));
            let lock_target = root_relative_path(&root, primary_config);
            let resolved = crate::policy_config::policy_mutation_target(&lock_target, &root)?;
            let lock = MutationLock::acquire_for_target(&resolved)
                .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
            // Keep the lock alive for the command and pass the exact target
            // identity to the writer; a parent retarget must fail closed.
            (Some(lock), Some(resolved))
        };
        return spec_system::cmd_spec_system_init(spec_system::SpecSystemInitCommandArgs {
            root: &args.root,
            config: config.as_deref(),
            force: args.force,
            dry_run: args.dry_run,
            held_target: held_target.as_ref(),
        });
    }

    let cwd = current_dir()?;
    let root = resolve_source_tree_root(args.root.root.as_deref(), cwd)?;
    let path = root_relative_path(&root, &args.config);
    if args.dry_run {
        let display = created_path_display(&root, &path);
        let action = if path.exists() && !args.force {
            "keep"
        } else if path.exists() {
            "overwrite"
        } else {
            "create"
        };
        let summary = init_summary(&root, &display, args, path.exists())?;
        crate::core_command_router::write_summary_artifact(&root, &summary)?;
        let text = format!(
            "{}{}",
            crate::core_command_summary::render_core_command_summary_human(&summary),
            dry_run_announcement_styled(
                action,
                &display,
                args.strict,
                crate::reporting::output_style(),
                git_add_step(&root, &display),
            )
        );
        crate::command_support::write_bytes_to_stream(
            &mut std::io::stdout().lock(),
            text.as_bytes(),
        )?;
        return Ok(());
    }
    // Lock the actual target file path, not a sidecar lock file (#3224).
    // This matches add/propose/refresh/prune, which resolve the mutation
    // target through the canonical authority and lock its identity so
    // concurrent mutations on the same file serialize across spellings
    // (#2487/#2491). Containment precedes the lock, matching add.rs.
    crate::policy_config::assert_path_within_root(&root, &path)?;
    let resolved = crate::policy_config::policy_mutation_target(&path, &root)?;
    let _mutation_lock = MutationLock::acquire_for_target(&resolved)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    let expected =
        crate::report_outputs::tracked_ledger_digest(&root, resolved.normalized_absolute())?;
    let path_existed = path.exists();
    if path_existed && !args.force {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!(
                "{} already exists; use --force to overwrite",
                created_path_display(&root, &path)
            ),
        ));
    }
    let backup_lock = if path_existed && args.force {
        Some(crate::policy_config::lock_policy_backup(&root, &resolved)?)
    } else {
        None
    };
    // #4714: Reject a known-invalid common summary destination before the
    // first policy or backup write. Retain the writer's final validation;
    // this is a preflight, not a promise of two-file atomicity.
    crate::core_command_router::reject_configured_summary_output_collision(
        &root,
        &[&path],
        "--command-summary-output must differ from the initialized policy",
    )?;
    // Derive the receipt path from the validated write target, not the raw
    // `--config` spelling: an absolute in-root path would otherwise be stored
    // verbatim, and the tracked-file inventory reports the repo-relative path,
    // so the self-receipt would never match its own ledger (#3032).
    let policy_contents = starter_policy(args.strict, &policy_rel_display(&root, &path)?);
    // `--force` over an existing ledger keeps its line-ending envelope; a new
    // file keeps the canonical LF default (#4279).
    let policy_contents = if path_existed {
        crate::add::transpose_for_existing_target(&policy_contents, &path)?
    } else {
        policy_contents
    };
    let request = SingleTargetApplyRequest {
        repository_root: &root,
        target: &args.config,
        contents: &policy_contents,
        caller_reference: Some("cargo-allow:init"),
        lock_identity: Some(created_path_display(&root, &path)),
        mode: init_policy_apply_mode(backup_lock.is_some()),
    };
    match expected.as_deref() {
        Some(digest) => effortless_repo_edit::apply_single_target_with_target_and_expected_digest(
            request, &resolved, digest,
        ),
        None => apply_single_target_with_target(request, &resolved),
    }
    .into_result()
    .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    // #2778: report the correct action word — "overwrote" for --force on
    // an existing file, "created" for a new file.
    let action = if path_existed { "overwrote" } else { "created" };
    let display = created_path_display(&root, &path);
    let summary = init_summary(&root, &display, args, path_existed)?;
    crate::core_command_router::write_summary_artifact(&root, &summary)?;
    let text = format!(
        "{}{}",
        crate::core_command_summary::render_core_command_summary_human(&summary),
        post_write_announcement_styled(
            action,
            &display,
            crate::reporting::output_style(),
            git_add_step(&root, &display),
        )
    );
    crate::command_support::write_bytes_to_stream(&mut std::io::stdout().lock(), text.as_bytes())?;
    Ok(())
}

fn init_summary(
    root: &Path,
    config_path: &str,
    args: &InitArgs,
    path_existed: bool,
) -> CargoAllowResult<crate::core_command_summary::CoreCommandSummaryV1> {
    crate::core_command_summary::core_command_summary_from_init(
        crate::core_command_summary::InitSummaryFactsV1 {
            repository_identity: "local-repository:current".to_string(),
            portable_identity: format!("worktree:init:{config_path}"),
            root_path: allow_report::source_tree_path_text(root),
            config_path: config_path.to_string(),
            dry_run: args.dry_run,
            force: args.force,
            path_existed,
        },
    )
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to build init command summary: {error}"),
        )
    })
}

/// The `git add <policy>` next step, present only inside a Git worktree
/// where git-tracked inventory cannot see the new policy file until it is
/// committed (#4479). An explicit `--root` may name a directory nested
/// inside the worktree, so `.git` (file or directory) is probed at the
/// root and every ancestor, mirroring Git's own discovery.
fn git_add_step<'a>(root: &Path, display: &'a str) -> Option<&'a str> {
    root.ancestors()
        .any(|ancestor| ancestor.join(".git").exists())
        .then_some(display)
}

fn spec_system_config_arg(config: &Path) -> Option<PathBuf> {
    if config == Path::new(DEFAULT_SOURCE_EXCEPTION_CONFIG) {
        None
    } else {
        Some(config.to_path_buf())
    }
}

/// Only an observed existing policy with a locked backup can be replaced.
/// A late arrival must fail exclusive creation even when --force was set.
fn init_policy_apply_mode(backup_reserved: bool) -> SingleTargetApplyMode {
    if backup_reserved {
        SingleTargetApplyMode::ReplaceWithBackup
    } else {
        SingleTargetApplyMode::CreateNewOnly
    }
}

fn created_path_display(root: &Path, path: &Path) -> String {
    let display_path = path
        .strip_prefix(root)
        .map(Path::to_path_buf)
        .unwrap_or_else(|_| path.to_path_buf());
    allow_report::source_tree_path_text(&display_path)
}

/// One-line-per-field preview of the starter policy, for `init --dry-run`.
///
/// The full rendered TOML is what `init` (without `--dry-run`) writes; this
/// summary surfaces the fields an operator is most likely to want to sanity
/// check before committing to the write: the default gate mode, the source
/// inventory, ownership, and the requirement posture. Strict mode promotes
/// `default_mode` to `strict` and turns stale entries into failures.
fn starter_policy_preview(strict: bool) -> String {
    let (default_mode, stale_fail) = if strict {
        ("strict", "true")
    } else {
        ("no-new", "false")
    };
    format!(
        "  policy             = cargo-allow\n  \
         owner              = core/policy\n  \
         inventory          = git-tracked\n  \
         default_mode       = {default_mode}\n  \
         stale_entries_fail = {stale_fail}\n  \
         evidence_required  = false (unsafe: true)"
    )
}

/// Repo-relative, forward-slashed form of the resolved policy path, for the
/// ledger's own receipt.
///
/// `--config` may be relative, absolute-in-root, or carry `.` segments, while
/// the tracked-file inventory always reports the canonical repo-relative path.
/// Resolving against the root here keeps the receipt's scope matching the
/// finding it exists to cover (#3032).
fn policy_rel_display(root: &Path, resolved: &Path) -> CargoAllowResult<String> {
    Ok(crate::portable_relative_under_root(root, resolved)?
        .to_string_lossy()
        .replace('\\', "/"))
}

/// Render the full `init --dry-run` announcement: the would-{keep,overwrite,
/// create} line, the starter policy shape preview, and the next-steps
/// guidance. Returns the exact bytes to print so the dry-run path stays
/// testable without capturing stdout (#2596).
fn dry_run_announcement_styled(
    action: &str,
    display: &str,
    strict: bool,
    style: allow_report::Style,
    git_add_step: Option<&str>,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "would {} {display}\n",
        style_init_action(style, action)
    ));
    out.push('\n');
    out.push_str("starter policy shape:\n");
    out.push_str(&starter_policy_preview(strict));
    out.push('\n');
    out.push_str(&next_steps_block(git_add_step));
    out
}

/// Render the post-write announcement: the {created} line and the next-steps
/// guidance. Kept as a helper so the dry-run and write paths emit identical
/// next-steps text.
fn post_write_announcement_styled(
    action: &str,
    display: &str,
    style: allow_report::Style,
    git_add_step: Option<&str>,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("{} {display}\n", style_init_action(style, action)));
    out.push('\n');
    out.push_str(&next_steps_block(git_add_step));
    out
}

fn style_init_action(style: allow_report::Style, action: &str) -> String {
    match action {
        "created" | "overwrote" => style.ok(action),
        "create" | "keep" | "overwrite" => style.advisory(action),
        _ => style.advisory(action),
    }
}

pub(crate) fn next_steps_block(git_add_step: Option<&str>) -> String {
    // The starter policy inventories git-tracked files, so until the new
    // policy file itself is committed its seeded self-receipt reads stale
    // and the first check confuses a brand-new user (#4479). Naming the
    // commit step is guidance only; nothing is staged or committed here.
    let git_step = match git_add_step {
        Some(display) => format!(
            "  git add {display}               # commit the starter policy so git-tracked inventory sees it (its self-receipt reads stale until then)\n"
        ),
        None => String::new(),
    };
    format!(
        "next steps:\n{git_step}  \
         cargo-allow audit                  # inventory current exceptions\n  \
         cargo-allow propose                # preview baseline_debt for exceptions this tree already carries\n  \
         cargo-allow check --mode no-new    # enforce no-new-debt (after the tree is receipted or baselined)\n  \
         cargo-allow capabilities           # inspect sensor claims and exclusions\n  \
         cargo-allow vocabulary             # list finding kinds, evidence prefixes, statuses\n  \
         cargo-allow why --kind <kind> --path <path> --line <line>  # diagnose a finding\n  \
         cargo-allow add --update           # receipt a reviewed exception\n  \
         cargo-allow worklist               # see review-due and stale entries\n"
    )
}

#[cfg(test)]
#[path = "init_tests.rs"]
mod tests;
