use crate::command_support::select_mutation_policy;
use crate::{
    EvidenceValidationMode, HumanJsonFormat, MutationLock, SourceTreeReportContext, current_dir,
    emit_stderr_text, load_world_from_resolved_policy_with_options,
    load_world_without_policy_after_selection, portable_relative_under_root,
    require_json_summary_output,
};
use allow_core::{CargoAllowError, CargoAllowResult, FindingKind, MatchStatus};
use allow_match::{CheckMode, evaluate};
use allow_policy::{
    generated_entry_rejection, ledger_self_receipt, receipts_ledger_at, render_policy,
    validate_policy,
};
use allow_report::MutationReceipt;
use effortless_repo_edit::{
    SingleTargetApplyMode, SingleTargetApplyRequest, apply_single_target_preserving_backups,
};

#[path = "propose_args.rs"]
mod propose_args;
#[path = "propose_baseline.rs"]
mod propose_baseline;
#[path = "propose_render.rs"]
mod propose_render;
#[path = "propose_types.rs"]
mod propose_types;
pub(crate) use propose_args::ProposeArgs;

pub(crate) fn parity_propose_args(
    root: std::path::PathBuf,
    write: std::path::PathBuf,
) -> ProposeArgs {
    ProposeArgs {
        root: crate::RootArgs { root: Some(root) },
        config: None,
        kind: None,
        include_untracked: true,
        expires: Some(
            allow_core::SimpleDate::today_utc_approx()
                .add_days(30)
                .to_string(),
        ),
        write: Some(write),
        force: false,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
        max: 50,
    }
}
use propose_baseline::{default_baseline_expiry, entry_from_finding};
#[cfg(test)]
use propose_render::render_propose_summary;
use propose_render::{render_propose_summary_json, render_propose_summary_styled};
pub(super) use propose_types::ProposeContext;

#[cfg(test)]
use allow_core::{Finding, SimpleDate};
#[cfg(test)]
use propose_baseline::BASELINE_DEBT_DEFAULT_DAYS;

/// First `allow-NNNN` id not already taken by `entries`.
///
/// Generated entry ids come from the position of a finding in the `new` set,
/// not from how many entries were actually kept, so any skipped finding leaves
/// a hole and `entries.len() + 1` can land on an id already in use. Allocating
/// above the highest existing number is correct whatever the loop skipped
/// (#3035).
fn next_allow_id(entries: &[allow_core::AllowEntry]) -> String {
    let highest = entries
        .iter()
        .filter_map(|entry| entry.id.strip_prefix("allow-"))
        .filter_map(|number| number.parse::<usize>().ok())
        .max()
        .unwrap_or(0);
    format!("allow-{:04}", highest + 1)
}

const MULTIPLE_UNRECEIPTABLE_REASONS: &str = "multiple policy requirements forbid generated entries; inspect each finding and the active requirements";

fn record_unreceiptable_reason(current: &mut Option<&'static str>, next: &'static str) {
    match *current {
        None => *current = Some(next),
        Some(existing) if existing != next => *current = Some(MULTIPLE_UNRECEIPTABLE_REASONS),
        Some(_) => {}
    }
}

pub(crate) fn cmd_propose(args: &ProposeArgs) -> CargoAllowResult<()> {
    require_json_summary_output(args.summary_format, args.summary_output.as_deref())?;
    if let Some(path) = args.write.as_deref() {
        crate::policy_config::require_ledger_filename(path, "--write")?;
    }
    let cwd = current_dir()?;
    let write_target = args.write.as_deref().map(|path| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            cwd.join(path)
        }
    });
    let mutation_root = crate::resolve_source_tree_root(args.root.root.as_deref(), &cwd)?;
    let selection = match select_mutation_policy(&mutation_root, args.config.as_deref()) {
        Ok(selection) => Ok(selection),
        Err(error) if crate::policy_config::is_missing_policy_config_error(&error) => Err(error),
        Err(error) => return Err(error),
    };
    let selected_policy_path = selection.as_ref().ok().map(|(path, _)| path.clone());
    if let Some(target) = &write_target {
        // Keep the fail-closed containment rejection, but name its actual
        // fix: the generic InvalidConfig Next line (init/--config) does not
        // repair an out-of-root --write path (#4481).
        crate::policy_config::assert_path_within_root(&mutation_root, target).map_err(|err| {
            CargoAllowError::with_kind(err.kind(), err.message().to_string()).with_next_step(
                format!(
                    "pass a --write path inside {}, or run from that root (relative --write paths resolve against the current directory), then retry.",
                    mutation_root.display()
                ),
            )
        })?;
    }
    let mut collision_targets = Vec::new();
    if let Some(target) = write_target.as_deref() {
        collision_targets.push(target);
    }
    if let Some(path) = selected_policy_path.as_deref() {
        collision_targets.push(path);
    }
    crate::command_support::reject_legacy_summary_output_collision(
        &mutation_root,
        args.summary_output.as_deref(),
        &collision_targets,
    )?;
    let resolved_mutation_target = write_target
        .as_ref()
        .map(|path| crate::policy_config::policy_mutation_target(path, &mutation_root))
        .transpose()?;
    let _mutation_lock = if let Some(resolved) = &resolved_mutation_target {
        let lock = MutationLock::acquire_for_target(resolved)
            .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        Some(lock)
    } else {
        None
    };
    let (root, cfg, findings, inventory_facts, _federation) = match selection {
        Ok((policy_path, federation)) => {
            let (cfg, policy_digest) = crate::policy_config::load_policy_at_path_with_digest(
                &mutation_root,
                &policy_path,
                EvidenceValidationMode::ReportOnly,
            )?;
            load_world_from_resolved_policy_with_options(
                &mutation_root,
                cfg,
                Some(policy_digest),
                federation,
                args.include_untracked,
                args.kind.as_deref(),
                true,
            )?
        }
        Err(error) if crate::policy_config::is_missing_policy_config_error(&error) => {
            load_world_without_policy_after_selection(
                &mutation_root,
                args.kind.as_deref(),
                args.include_untracked,
                EvidenceValidationMode::ReportOnly,
            )?
        }
        Err(error) => return Err(error),
    };
    let outcomes = evaluate(
        &cfg,
        &findings,
        CheckMode::Audit,
        allow_core::SimpleDate::today_utc_approx(),
    );
    let mut truncated_new_findings = 0;
    let mut proposed = cfg.clone();
    // Compute the starting ID suffix from the highest existing numeric
    // allow-NNNN id, not the entry count. Using len()+1 collides when the
    // ledger has gaps (e.g. allow-0001,allow-0002,allow-0005 → len=3 → first
    // proposed id would be allow-0004 which is free, but allow-0001..0003,0005
    // → len=4 → first proposed id allow-0005 collides). (#3231)
    let start = proposed
        .allow
        .iter()
        .filter_map(|entry| entry.id.strip_prefix("allow-"))
        .filter_map(|number| number.parse::<usize>().ok())
        .max()
        .unwrap_or(0)
        + 1;
    let mut proposed_entries = 0;
    let mut unsafe_proposed_entries = 0;
    let mut unreceiptable_new_findings = 0;
    let mut unreceiptable_reason: Option<&'static str> = None;
    let expires = args.expires.clone().unwrap_or_else(default_baseline_expiry);
    // The ledger about to be written gets a durable receipt below, so it must
    // never also be proposed as expiring debt (#3032).
    let ledger_rel = write_target
        .as_deref()
        .map(|target| crate::policy_config::ledger_receipt_path(&root, target, "--write"))
        .transpose()?;
    for (n, outcome) in outcomes
        .iter()
        .filter(|o| o.status == MatchStatus::New)
        .enumerate()
    {
        if let Some(finding) = outcome.finding_index.and_then(|idx| findings.get(idx)) {
            // A tracked ledger gets a durable self-receipt (#3032). It is
            // neither expiring debt nor a reason to rerun with --max 0.
            if finding.kind == FindingKind::NonRustFile
                && ledger_rel
                    .as_deref()
                    .is_some_and(|ledger| finding.path == std::path::Path::new(ledger))
            {
                continue;
            }
            // Keep the same positions and cap as the preview. Skipping the
            // ledger on write must not pull in a new, unreviewed finding.
            if args.max > 0 && n >= args.max {
                truncated_new_findings += 1;
                continue;
            }
            let entry = entry_from_finding(finding, start + n, &expires);
            // Never propose an entry this policy's own requirements forbid.
            // Doing so made `validate_policy` below fail on a generated id the
            // operator cannot find in their file, so `init` followed by
            // `propose` could not produce a baseline for any tree containing a
            // bare `#[allow(...)]` (#3023). The finding is not suppressed: it
            // stays `new` in `check`, and the summary reports the skip.
            if let Some(reason) = generated_entry_rejection(&proposed.requirements, &entry) {
                unreceiptable_new_findings += 1;
                record_unreceiptable_reason(&mut unreceiptable_reason, reason);
                continue;
            }
            if finding.kind == FindingKind::Unsafe {
                unsafe_proposed_entries += 1;
            }
            proposed.allow.push(entry);
            proposed_entries += 1;
        }
    }
    // A ledger that is about to be written into the source tree must receipt
    // itself, or the first `check --mode no-new` after the adopter commits it
    // fails on `policy/allow.toml` rather than on their code (#3032). Only when
    // the operator is persisting a policy, and never over an existing receipt.
    if let Some(ledger_rel) = &ledger_rel {
        // Preserve any receipt supplied by the operator. The proposal loop
        // above deliberately skips the new policy's own tracked file.
        if !cfg
            .allow
            .iter()
            .any(|entry| receipts_ledger_at(entry, ledger_rel))
        {
            // `unowned` is only legal on `baseline_debt`, and the ledger's own
            // receipt is deliberately not debt, so fall back to the same
            // concrete owner the starter policy uses.
            let owner = proposed
                .owner
                .clone()
                .filter(|owner| owner.trim() != "unowned" && !owner.trim().is_empty())
                .unwrap_or_else(|| "core/policy".into());
            let mut receipt =
                ledger_self_receipt(&next_allow_id(&proposed.allow), ledger_rel, &owner);
            // Keep draft destinations outside the inventory available.
            // Only a new self-receipt for a scannable file needs its family.
            if let Some(finding) = crate::policy_config::tracked_ledger_finding(
                &proposed.workspace,
                std::path::Path::new(ledger_rel),
            ) {
                receipt.family = finding.family;
            }
            proposed.allow.push(receipt);
        }
    }
    // Validate the complete policy before writing, matching add/prune/refresh (#2832 audit).
    validate_policy(&proposed)?;
    let rendered = render_policy(&proposed);
    let original_allow_count = cfg.allow.len();
    let changed_allow_ids = proposed
        .allow
        .iter()
        .skip(original_allow_count)
        .map(|entry| entry.id.as_str())
        .collect::<Vec<_>>();
    let after_fingerprints = proposed
        .allow
        .iter()
        .skip(original_allow_count)
        .map(|entry| Some(allow_core::allow_entry_content_fingerprint(entry)))
        .collect::<Vec<_>>();
    let repo_root = root.display().to_string();
    let config_source = selected_policy_path
        .as_deref()
        .map(|path| crate::policy_config::git_relative_selected_config_path(&root, path))
        .transpose()?
        .map(|path| path.display().to_string());
    let write_path = ledger_rel;
    // A preview has no on-disk candidate to inspect. When saving, base
    // every suggested command on the output, even if --config selected a
    // different input policy and --write was relative to the caller.
    let display = |argv: &[&str]| {
        crate::core_command_summary::CommandScope {
            root: &root,
            config: Some(std::path::Path::new(write_path.as_deref()?)),
            include_untracked: args.include_untracked,
        }
        .display_command(argv.iter().map(|arg| (*arg).to_string()).collect())
    };
    let worklists = allow_report::ProposeWorklistCommands::from_args(display);
    let next_commands = worklists
        .baseline_debt
        .iter()
        .cloned()
        .chain(display(&["check", "--mode", "no-new"]))
        .collect();
    let mutation_receipt = MutationReceipt {
        operation: "propose",
        tool_version: env!("CARGO_PKG_VERSION"),
        repo_root: Some(repo_root.as_str()),
        config_source: config_source.as_deref(),
        ledger_ids: Vec::new(),
        before_fingerprints: vec![None; changed_allow_ids.len()],
        changed_allow_ids,
        after_fingerprints,
        result: if args.write.is_some() {
            "written"
        } else {
            "stdout"
        },
        next_commands,
    };
    if let Some(path) = &args.write {
        let absolute_target = write_target_after_containment(write_target.as_deref())?;
        // Preserve a preexisting backup diagnostic for either spelling.
        // Reserve the name before checking the leaf. Neither step writes it.
        let target = portable_relative_under_root(&root, absolute_target)?;
        let held = resolved_mutation_target.as_ref().ok_or_else(|| {
            CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Internal,
                "internal error: proposal target was not resolved",
            )
        })?;
        let expected = crate::report_outputs::tracked_ledger_digest(
            &mutation_root,
            held.normalized_absolute(),
        )?;
        let backup_lock = if args.force {
            crate::policy_config::reserve_fresh_backup(&mutation_root, absolute_target, held)?
        } else {
            None
        };
        // Name the actual fix for the common baseline flow (writing over the
        // existing policy): the generic Artifact Next line (writable/parent)
        // contradicts this failure (#4481). Check the original leaf before
        // passing a resolved path to the writer, even on a forced write.
        let plain_file_target =
            crate::policy_config::ledger_file_exists(absolute_target, "--write")?;
        if !args.force && plain_file_target {
            return Err(CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Artifact,
                format!(
                    "{} already exists; use --force to overwrite",
                    absolute_target.display()
                ),
            )
            .with_next_step(format!(
                "pass --force to overwrite {}, choose a different --write path, or preview without --write first.",
                absolute_target.display()
            )));
        }
        let mode = if backup_lock.is_some() {
            SingleTargetApplyMode::ReplaceWithBackup
        } else {
            SingleTargetApplyMode::CreateNewOnly
        };
        // Overwriting an existing proposal target keeps its line-ending
        // envelope; a new target keeps the canonical LF default (#4279).
        let contents = if args.force {
            crate::add::transpose_for_existing_target(&rendered, absolute_target)?
        } else {
            rendered
        };
        apply_single_target_preserving_backups(
            SingleTargetApplyRequest {
                repository_root: &root,
                target: &target,
                contents: &contents,
                caller_reference: Some("cargo-allow:propose"),
                lock_identity: Some(
                    target
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                ),
                mode,
            },
            held,
            expected.as_deref(),
        )
        .into_result()
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        let _ = path;
    } else {
        // When printing the full policy TOML to stdout, warn interactive
        // users that the summary is on stderr so they don't miss it (#3191).
        use std::io::IsTerminal;
        if std::io::stdout().is_terminal() && args.summary_output.is_none() {
            crate::emit_stderr_text(
                None,
                "note: proposed policy written to stdout; summary follows below on stderr",
            )?;
        }
        crate::emit_text(None, &rendered)?;
    }
    let source_context = SourceTreeReportContext::new(&root, inventory_facts);
    let context = ProposeContext {
        inventory: source_context.inventory(),
        kind_filter: args.kind.as_deref(),
        worklists,
        mutation_receipt,
    };
    let counts = propose_render::ProposeCounts {
        findings_scanned: findings.len(),
        proposed_entries,
        unsafe_proposed_entries,
        truncated_new_findings,
        unreceiptable_new_findings,
        unreceiptable_reason,
    };
    let core_summary = crate::core_command_summary::core_command_summary_from_propose(
        crate::core_command_summary::ProposeSummaryFactsV1 {
            repository_identity: "local-repository:current".to_string(),
            portable_identity: format!(
                "worktree:propose:{}",
                write_path.as_deref().unwrap_or("stdout")
            ),
            root: &root,
            include_untracked: args.include_untracked,
            write_path,
            force: args.force,
            completeness: crate::core_command_router::summary_completeness(&inventory_facts),
            proposed_entries,
            unsafe_proposed_entries,
            truncated_new_findings,
            unreceiptable_new_findings,
        },
    )
    .map_err(|error| {
        CargoAllowError::with_kind(
            allow_core::CargoAllowErrorKind::Internal,
            format!("failed to build propose command summary: {error}"),
        )
    })?;
    crate::core_command_router::write_summary_artifact(&root, &core_summary)?;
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
            render_propose_summary_styled(
                counts,
                expires.as_str(),
                args.write.as_deref(),
                context,
                style,
            )
        }
        HumanJsonFormat::Json => render_propose_summary_json(
            counts,
            expires.as_str(),
            args.write.as_deref(),
            args.force,
            context,
        ),
    };
    emit_stderr_text(args.summary_output.as_deref(), &summary)?;
    Ok(())
}

fn write_target_after_containment(
    write_target: Option<&std::path::Path>,
) -> CargoAllowResult<&std::path::Path> {
    write_target.ok_or_else(|| {
        CargoAllowError::with_kind(
            allow_core::CargoAllowErrorKind::Internal,
            "internal error: --write target missing after containment check",
        )
    })
}

#[cfg(test)]
pub(crate) fn sample_propose_json_for_contract_test() -> String {
    use std::path::Path;

    render_propose_summary_json(
        propose_render::ProposeCounts {
            findings_scanned: 12,
            proposed_entries: 3,
            unsafe_proposed_entries: 1,
            truncated_new_findings: 0,
            unreceiptable_new_findings: 0,
            unreceiptable_reason: None,
        },
        "2026-08-01",
        Some(Path::new("policy/allow.proposed.toml")),
        true,
        ProposeContext {
            worklists: allow_report::ProposeWorklistCommands::templates(),
            inventory: allow_report::InventoryContext::source_syntax(
                "git_tracked",
                Some("H:/Code/Rust/cargo-allow"),
                Some(51),
            ),
            kind_filter: Some("panic"),
            mutation_receipt: MutationReceipt {
                operation: "propose",
                tool_version: env!("CARGO_PKG_VERSION"),
                repo_root: Some("H:/Code/Rust/cargo-allow"),
                config_source: Some("policy/allow.toml"),
                ledger_ids: Vec::new(),
                changed_allow_ids: vec!["allow-0001", "allow-0002", "allow-0003"],
                before_fingerprints: vec![None, None, None],
                after_fingerprints: vec![
                    Some("sha256:v1:0000000000000000000000000000000000000000000000000000000000000001".to_string()),
                    Some("sha256:v1:0000000000000000000000000000000000000000000000000000000000000002".to_string()),
                    Some("sha256:v1:0000000000000000000000000000000000000000000000000000000000000003".to_string()),
                ],
                result: "written",
                next_commands: vec![
                    "cargo-allow worklist --baseline-debt --format json".to_string(),
                    "cargo-allow check --mode no-new".to_string(),
                ],
            },
        },
    )
}

#[cfg(test)]
#[path = "propose_tests.rs"]
mod tests;
