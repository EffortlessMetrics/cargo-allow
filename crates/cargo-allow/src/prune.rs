use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_match::{CheckMode, evaluate};
use allow_policy::{render_policy, validate_policy};
use allow_report::MutationReceipt;

use crate::{
    HumanJsonFormat, MutationLock, SourceTreeReportContext, current_dir, emit_text,
    evidence_inventory::{
        current_evidence_source_tree_files, validate_evidence_references_for_source_tree,
    },
    explain::missing_allow_entry_error,
    load_selected_mutation_policy, load_world_from_resolved_policy_with_options,
    portable_relative_under_root, resolve_source_tree_root, select_mutation_policy,
};
use effortless_repo_edit::{
    SingleTargetApplyMode, SingleTargetApplyRequest,
    apply_single_target_with_target_and_expected_digest,
};

#[path = "prune_args.rs"]
mod prune_args;
#[path = "prune_policy.rs"]
mod prune_policy;
#[path = "prune_render.rs"]
mod prune_render;
#[path = "prune_stale.rs"]
mod prune_stale;
#[path = "prune_types.rs"]
mod prune_types;
pub(crate) use prune_args::PruneArgs;

pub(crate) fn parity_prune_args(root: std::path::PathBuf, config: std::path::PathBuf) -> PruneArgs {
    PruneArgs {
        root: crate::RootArgs { root: Some(root) },
        config: Some(config),
        stale: true,
        allow_id: None,
        dry_run: false,
        write: true,
        include_untracked: true,
        format: HumanJsonFormat::Human,
        output: None,
    }
}
#[cfg(test)]
use prune_render::render_prune_stale_result;
use prune_render::{
    PruneRenderOptions, render_prune_stale_json, render_prune_stale_result_with_options,
};
use prune_stale::{
    config_without_prune_candidates, prune_stale_candidates,
    removed_toml_blocks as stale_removed_toml_blocks,
};
use prune_types::{PruneCandidate, PruneContext, PruneRenderMode};

#[cfg(test)]
use crate::RootArgs;
#[cfg(test)]
use allow_core::{AllowConfig, FindingKind, MatchOutcome, MatchStatus};
#[cfg(test)]
use std::path::PathBuf;

pub(crate) fn cmd_prune(args: &PruneArgs) -> CargoAllowResult<()> {
    // Prune operates on stale entries by default (#3168). The --stale flag is
    // accepted for backwards compatibility but no longer required.
    if args.dry_run && args.write {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "pass either --dry-run or --write, not both",
        ));
    }
    let root = resolve_source_tree_root(args.root.root.as_deref(), current_dir()?)?;
    let (policy_path, federation) = select_mutation_policy(&root, args.config.as_deref())?;
    crate::command_support::reject_output_collision(
        &root,
        args.output.as_deref(),
        &[policy_path.as_path()],
        "--output must differ from the selected policy output",
    )?;
    crate::core_command_router::reject_configured_summary_output_collision(
        &root,
        &[policy_path.as_path()],
        "--command-summary-output must differ from the selected policy output",
    )?;
    let (resolved_mutation_target, mutation_lock) = if args.write {
        let target = crate::policy_config::policy_mutation_target(&policy_path, &root)?;
        let lock = MutationLock::acquire_for_target(&target)
            .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        (Some(target), Some(lock))
    } else {
        (None, None)
    };
    let _mutation_lock = mutation_lock;
    let (cfg, policy_digest) = load_selected_mutation_policy(&root, &policy_path)?;
    // Reject an unknown --allow-id immediately after the selected policy
    // loads (#4199): a later world-loading failure must not mask the typed
    // usage diagnostic, and an ID already known to be absent must not pay
    // for inventory or scanning. The write lock above intentionally stays
    // ahead of this check; moving the lock outside its read/write
    // protection boundary is out of scope.
    if let Some(selected) = args.allow_id.as_deref()
        && !cfg.allow.iter().any(|entry| entry.id == selected)
    {
        return Err(missing_allow_entry_error(selected));
    }
    let (root, cfg, findings, inventory_facts, _federation) =
        load_world_from_resolved_policy_with_options(
            &root,
            cfg,
            Some(policy_digest.clone()),
            federation,
            args.include_untracked,
            None,
            true,
        )?;
    let outcomes = evaluate(
        &cfg,
        &findings,
        CheckMode::NoNew,
        allow_core::SimpleDate::today_utc_approx(),
    );
    let candidates = prune_stale_candidates(&cfg, &outcomes);
    // --allow-id selects one entry before any preview, receipt,
    // summary, or write derives from the candidate set (#4176); the
    // unknown-id case already failed with a typed Usage diagnostic
    // before the world load (#4199). A known id that is not stale is
    // a no-op with no unrelated candidate.
    let candidates = match args.allow_id.as_deref() {
        Some(selected) => {
            let selected_candidates: Vec<_> = candidates
                .into_iter()
                .filter(|candidate| candidate.id == selected)
                .collect();
            selected_candidates
        }
        None => candidates,
    };
    let mut receipt_candidates = candidates.iter().collect::<Vec<_>>();
    receipt_candidates.sort_by(|left, right| left.id.cmp(&right.id));
    let before_fingerprints = receipt_candidates
        .iter()
        .map(|candidate| {
            cfg.allow
                .iter()
                .find(|entry| entry.id == candidate.id)
                .ok_or_else(|| {
                    CargoAllowError::with_kind(
                        CargoAllowErrorKind::Artifact,
                        format!(
                            "internal error: stale candidate {} is missing from policy",
                            candidate.id
                        ),
                    )
                })
                .map(|entry| Some(allow_core::allow_entry_content_fingerprint(entry)))
        })
        .collect::<CargoAllowResult<Vec<_>>>()?;
    let repo_root = allow_report::source_tree_path_text(&root);
    let relative = crate::policy_config::git_relative_selected_config_path(&root, &policy_path)?;
    let config_source = relative
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    let selection = crate::core_command_summary::CommandScope {
        root: &root,
        config: Some(&relative),
        include_untracked: args.include_untracked,
    };
    let recovery = selection
        .git_diff_args()
        .and_then(|args| allow_report::try_render_argv_for_display("git", &args).ok());
    let check = selection.display_command(vec!["check".into(), "--mode".into(), "no-new".into()]);
    let mutation_receipt = MutationReceipt {
        operation: "prune",
        tool_version: env!("CARGO_PKG_VERSION"),
        repo_root: Some(&repo_root),
        config_source: Some(&config_source),
        ledger_ids: Vec::new(),
        changed_allow_ids: receipt_candidates
            .iter()
            .map(|candidate| candidate.id.as_str())
            .collect(),
        before_fingerprints,
        after_fingerprints: vec![None; receipt_candidates.len()],
        result: if args.write && !candidates.is_empty() {
            "written"
        } else {
            "stdout"
        },
        next_commands: recovery.into_iter().chain(check).collect(),
    };
    let rendered_policy = (!candidates.is_empty()).then(|| render_policy(&cfg));
    let removed_toml_blocks = rendered_policy
        .as_deref()
        .map(|rendered| stale_removed_toml_blocks(rendered, &candidates))
        .unwrap_or_default();
    let written_path = if args.write && !candidates.is_empty() {
        let pruned = config_without_prune_candidates(&cfg, &candidates);
        validate_policy(&pruned)?;
        let evidence_source_tree_files =
            current_evidence_source_tree_files(&root, args.include_untracked);
        validate_evidence_references_for_source_tree(
            &root,
            &pruned,
            evidence_source_tree_files.as_ref(),
        )?;
        let policy_target =
            crate::policy_config::git_relative_selected_config_path(&root, &policy_path)?;
        let ids = candidates
            .iter()
            .map(|candidate| candidate.id.as_str())
            .collect::<Vec<_>>();
        let rendered = prune_policy::prune_bound_policy(&policy_path, &policy_digest, &ids)?;
        apply_single_target_with_target_and_expected_digest(
            SingleTargetApplyRequest {
                repository_root: &root,
                target: &policy_target,
                contents: &rendered,
                caller_reference: Some("cargo-allow:prune"),
                lock_identity: Some(
                    policy_target
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                ),
                mode: SingleTargetApplyMode::AtomicReplace,
            },
            resolved_mutation_target.as_ref().ok_or_else(|| {
                CargoAllowError::with_kind(
                    CargoAllowErrorKind::Internal,
                    "internal error: prune mutation target was not resolved",
                )
            })?,
            &policy_digest,
        )
        .into_result()
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        Some(policy_path.clone())
    } else {
        None
    };
    let source_context = SourceTreeReportContext::new(&root, inventory_facts);
    let context = PruneContext {
        inventory: source_context.inventory(),
        mutation_receipt,
    };
    let policy_path = portable_relative_under_root(&root, &policy_path)?
        .to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/");
    let core_summary = crate::core_command_summary::core_command_summary_from_prune(
        crate::core_command_summary::PruneSummaryFactsV1 {
            repository_identity: format!("local-repository:{}", inventory_facts.source.as_str()),
            portable_identity: format!("worktree:prune:{}:{}", policy_path, candidates.len()),
            selection,
            policy_path,
            candidate_count: candidates.len(),
            allow_id: args.allow_id.clone(),
            write_requested: args.write,
            dry_run: args.dry_run,
            completeness: crate::core_command_router::summary_completeness(&inventory_facts),
        },
    )
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to build prune command summary: {error}"),
        )
    })?;
    crate::core_command_router::write_summary_artifact(&root, &core_summary)?;
    if args.format == HumanJsonFormat::Human {
        crate::command_support::write_bytes_to_stream(
            &mut std::io::stderr().lock(),
            crate::core_command_summary::render_core_command_summary_human(&core_summary)
                .as_bytes(),
        )?;
    }
    let text = match args.format {
        HumanJsonFormat::Human => {
            let style = if args.output.is_none() {
                crate::reporting::output_style()
            } else {
                allow_report::Style::PLAIN
            };
            render_prune_stale_result_with_options(
                &candidates,
                &removed_toml_blocks,
                PruneRenderOptions {
                    explicit_dry_run: args.dry_run,
                    write_requested: args.write,
                    written_path: written_path.as_deref(),
                    total_entries: cfg.allow.len(),
                    style,
                },
                context,
            )
        }
        HumanJsonFormat::Json => render_prune_stale_json(
            &candidates,
            args.dry_run,
            args.write,
            written_path.as_deref(),
            cfg.allow.len(),
            &removed_toml_blocks,
            context,
        ),
    };
    emit_text(args.output.as_deref(), &text)?;
    Ok(())
}

#[cfg(test)]
pub(crate) fn sample_prune_json_for_contract_test() -> String {
    let candidates = Vec::new();
    render_prune_stale_json(
        &candidates,
        true,
        false,
        None,
        0,
        &[],
        PruneContext {
            inventory: allow_report::InventoryContext::source_syntax(
                "git_tracked",
                Some("H:/Code/Rust/cargo-allow"),
                Some(49),
            ),
            mutation_receipt: allow_report::MutationReceipt {
                operation: "prune",
                tool_version: env!("CARGO_PKG_VERSION"),
                repo_root: Some("H:/Code/Rust/cargo-allow"),
                config_source: Some("policy/allow.toml"),
                ledger_ids: Vec::new(),
                changed_allow_ids: Vec::new(),
                before_fingerprints: Vec::new(),
                after_fingerprints: Vec::new(),
                result: "stdout",
                next_commands: vec!["cargo-allow check --mode no-new".to_string()],
            },
        },
    )
}

#[cfg(test)]
#[path = "prune_render_tests.rs"]
mod render_tests;
#[cfg(test)]
#[path = "prune_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "prune_selection_tests.rs"]
mod selection_tests;
