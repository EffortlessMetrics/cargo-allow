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

use crate::core_command_summary::{CommandScope, try_render_argv_for_display};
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
    crate::policy_config::require_ledger_filename(&args.config, "--config")?;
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
    crate::policy_config::assert_path_within_root(&root, &path)?;
    let scope = CommandScope {
        root: &root,
        config: Some(&args.config),
        include_untracked: false,
    };
    // Git cannot stage a path through a directory link. Stage the actual
    // repository-relative file that the policy receipts. Keep the original
    // --config spelling for cargo-allow invocations.
    let git_path = allow_inventory::git_worktree_metadata_present(&root)
        .then(|| crate::policy_config::portable_relative_under_root(&root, &path))
        .transpose()?;
    if args.dry_run {
        let display = created_path_display(&root, &path);
        let path_existed = check_policy_preview(&root, &path, args.strict, args.force)?;
        let action = if path_existed && !args.force {
            "keep"
        } else if path_existed {
            "overwrite"
        } else {
            "create"
        };
        let summary = init_summary(scope, &display, args, path_existed)?;
        crate::core_command_router::write_summary_artifact(&root, &summary)?;
        let text = format!(
            "{}{}",
            crate::core_command_summary::render_core_command_summary_human(&summary),
            dry_run_announcement_styled(
                action,
                &display,
                args.strict,
                crate::reporting::output_style(),
                &next_steps_block(scope, args.strict, git_path.as_deref()),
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
    let resolved = crate::policy_config::policy_mutation_target(&path, &root)?;
    let _mutation_lock = MutationLock::acquire_for_target(&resolved)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    let expected =
        crate::report_outputs::tracked_ledger_digest(&root, resolved.normalized_absolute())?;
    let path_existed = crate::policy_config::ledger_file_exists(&path, "--config")?;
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
    let policy_contents = checked_starter_policy(&root, &path, args.strict)?;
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
    let summary = init_summary(scope, &display, args, path_existed)?;
    crate::core_command_router::write_summary_artifact(&root, &summary)?;
    let text = format!(
        "{}{}",
        crate::core_command_summary::render_core_command_summary_human(&summary),
        post_write_announcement_styled(
            action,
            &display,
            crate::reporting::output_style(),
            &next_steps_block(scope, args.strict, git_path.as_deref()),
        )
    );
    crate::command_support::write_bytes_to_stream(&mut std::io::stdout().lock(), text.as_bytes())?;
    Ok(())
}

fn init_summary(
    scope: CommandScope<'_>,
    config_path: &str,
    args: &InitArgs,
    path_existed: bool,
) -> CargoAllowResult<crate::core_command_summary::CoreCommandSummaryV1> {
    crate::core_command_summary::core_command_summary_from_init(
        crate::core_command_summary::InitSummaryFactsV1 {
            repository_identity: "local-repository:current".to_string(),
            portable_identity: format!("worktree:init:{config_path}"),
            scope,
            config_path: config_path.to_string(),
            strict: args.strict,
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

/// Check known writer refusals without taking locks or touching the policy.
/// The write path still rechecks under its own locks.
fn check_policy_preview(
    root: &Path,
    path: &Path,
    strict: bool,
    force: bool,
) -> CargoAllowResult<bool> {
    // A keep-only preview can leave a link in place. Never offer a
    // replacement through it, even with an explicit --force.
    let exists =
        (!force && path.is_file()) || crate::policy_config::ledger_file_exists(path, "--config")?;
    if !exists || force {
        let target = crate::policy_config::policy_mutation_target(path, root)?;
        crate::report_outputs::tracked_ledger_digest(root, target.normalized_absolute())?;
        if exists {
            let (backup, _) = crate::policy_config::policy_backup_target(root, &target)?;
            crate::policy_config::ledger_file_exists(&backup, "policy backup")?;
        }
        checked_starter_policy(root, path, strict)?;
    }
    Ok(exists)
}

/// Discovery found no usable policy. Recommend the default preview only
/// when it can create one. Keep local paths and Git diagnostics out of plans.
pub(crate) fn default_preview_issue(root: &Path, strict: bool) -> Option<&'static str> {
    let path = root.join(DEFAULT_SOURCE_EXCEPTION_CONFIG);
    match crate::policy_config::assert_path_within_root(root, &path)
        .and_then(|()| check_policy_preview(root, &path, strict, false))
    {
        Ok(false) => None,
        Ok(true) => Some(
            "policy/allow.toml is already occupied. Select an existing cargo-allow policy with --config.",
        ),
        Err(_) => Some(
            "check policy/allow.toml and its parent directory. Restore any missing tracked file or select an existing policy with --config.",
        ),
    }
}

/// The starter receipts its own repo-relative path (#3032). A legal filename
/// can be invalid in an exact path or a selector glob. Check the actual TOML
/// with the policy reader before either offering or applying the write.
fn checked_starter_policy(root: &Path, path: &Path, strict: bool) -> CargoAllowResult<String> {
    let path = crate::policy_config::ledger_receipt_path(root, path, "--config")?;
    // An outer index cannot track an individual file in a nested checkout.
    if allow_inventory::git_worktree_metadata_present(root)
        && Path::new(&path)
            .ancestors()
            .skip(1)
            .any(|dir| !dir.as_os_str().is_empty() && root.join(dir).join(".git").exists())
    {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "the --config path belongs to a nested repository. Select it with --root or choose a file in the current repository",
        ));
    }
    let contents = starter_policy(strict, &path);
    let mut starter = allow_policy::parse_policy(&contents).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!(
                "the starter policy cannot record this --config path. Choose a simple filename such as policy/allow.toml. Policy validation failed: {error}"
            ),
        )
    })?;
    // Valid TOML can still describe a permanently stale receipt. Keep the
    // exact selector and bind only this new entry to its real file family.
    let finding = crate::policy_config::tracked_ledger_finding(&starter.workspace, Path::new(&path))
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "the starter cannot track this --config path as a non-Rust file. Choose a path outside ignored and generated directories, such as policy/allow.toml",
            )
        })?;
    let receipt = starter
        .allow
        .iter_mut()
        .find(|entry| allow_policy::receipts_ledger_at(entry, &path))
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "the starter policy is missing its own receipt",
            )
        })?;
    receipt.family.clone_from(&finding.family);
    if allow_match::classify_match(receipt, &finding).is_none() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "the starter policy cannot match its own --config path. Choose a path such as policy/allow.toml",
        ));
    }
    allow_policy::validate_policy(&starter)?;
    Ok(allow_policy::render_policy(&starter))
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
    next_steps: &str,
) -> String {
    let display = allow_report::sanitize_terminal_text(display);
    let mut out = String::new();
    out.push_str(&format!(
        "would {} {display}\n",
        style_init_action(style, action)
    ));
    if action == "keep" {
        out.push_str(
            "The existing policy stays in place. This preview does not validate its contents.\n",
        );
        return out;
    }
    out.push('\n');
    out.push_str("starter policy shape:\n");
    out.push_str(&starter_policy_preview(strict));
    out.push('\n');
    out.push_str(next_steps);
    out
}

/// Render the post-write announcement: the {created} line and the next-steps
/// guidance. Kept as a helper so the dry-run and write paths emit identical
/// next-steps text.
fn post_write_announcement_styled(
    action: &str,
    display: &str,
    style: allow_report::Style,
    next_steps: &str,
) -> String {
    let display = allow_report::sanitize_terminal_text(display);
    let mut out = String::new();
    out.push_str(&format!("{} {display}\n", style_init_action(style, action)));
    out.push('\n');
    out.push_str(next_steps);
    out
}

fn style_init_action(style: allow_report::Style, action: &str) -> String {
    match action {
        "created" | "overwrote" => style.ok(action),
        "create" | "keep" | "overwrite" => style.advisory(action),
        _ => style.advisory(action),
    }
}

fn next_steps_block(scope: CommandScope<'_>, strict: bool, git_path: Option<&Path>) -> String {
    // The starter policy inventories git-tracked files, so until Git tracks
    // the policy file itself its seeded self-receipt reads stale
    // and the first check confuses a brand-new user (#4479). Naming the
    // commit step is guidance only; nothing is staged or committed here.
    let mut out = String::from(
        "next steps:\n  After writing and reviewing the policy, run from the selected repository root.\n",
    );
    if let Some(path) = git_path {
        let config = scope
            .root
            .to_str()
            .and(path.to_str())
            .map(|name| name.replace(std::path::MAIN_SEPARATOR, "/"));
        // A custom path can start with a dash or contain Git pathspec
        // metacharacters. Shell quoting alone does not make it literal to Git.
        let git = config.as_deref().and_then(|path| {
            let args = if path == DEFAULT_SOURCE_EXCEPTION_CONFIG {
                vec!["add".into(), path.into()]
            } else {
                vec![
                    "--literal-pathspecs".into(),
                    "add".into(),
                    "--".into(),
                    path.into(),
                ]
            };
            try_render_argv_for_display("git", &args).ok()
        });
        if let Some(command) = git {
            out.push_str(&format!("  {command}\n"));
        }
        out.push_str(
            "  Stage the policy so Git tracks it. Its self-receipt reads stale until then. Commit it after review.\n  If Git ignores the file, review the ignore rule or choose a different --config path.\n",
        );
    }
    let mode = if strict { "strict" } else { "no-new" };
    for (args, purpose) in [
        (vec!["audit".into()], "inventory current exceptions"),
        (vec!["propose".into()], "preview existing debt for review"),
        (
            vec!["check".into(), "--mode".into(), mode.into()],
            "check the selected policy",
        ),
    ] {
        let Some(command) = scope.display_command(args) else {
            out.push_str(
                "  Select the same root and policy manually. The path is unsafe to paste.\n",
            );
            break;
        };
        out.push_str(&format!("  {purpose}\n    {command}\n"));
    }
    out
}

#[cfg(test)]
#[path = "init_tests.rs"]
mod tests;
