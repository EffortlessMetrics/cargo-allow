use allow_core::{
    AllowEntry, CargoAllowError, CargoAllowErrorKind, CargoAllowResult, Finding, FindingKind,
    MatchOutcome, SimpleDate,
};
use allow_match::{CheckMode, evaluate};
use allow_policy::{render_policy, validate_policy};

#[path = "add_args.rs"]
mod add_args;
#[path = "add_entry.rs"]
mod add_entry;
#[path = "add_from_plan.rs"]
mod add_from_plan;
#[path = "add_policy.rs"]
mod add_policy;
#[path = "add_render.rs"]
mod add_render;
#[path = "add_types.rs"]
mod add_types;
pub(crate) use add_args::AddArgs;
pub(crate) use add_entry::select_add_finding;
use add_entry::{
    AddBroadRequest, AddEntryRequest, allow_entry_broad, allow_entry_from_finding,
    case_alias_hint_for_inference, count_in_scope_findings, ensure_addable_outcome,
    ensure_broad_scope_addable, next_allow_id,
};
pub(crate) use add_policy::transpose_for_existing_target;
#[cfg(test)]
use add_render::render_add_summary;
use add_render::{render_add_summary_json, render_add_summary_styled};
pub(super) use add_types::AddContext;

use crate::command_support::select_mutation_policy;
use crate::{
    HumanJsonFormat, MutationLock, SourceTreeReportContext, current_dir, emit_stderr_text,
    evidence_inventory::{
        current_evidence_source_tree_files, validate_evidence_references_for_source_tree,
    },
    parse_kind_filter, portable_relative_under_root, require_json_summary_output,
    resolve_source_tree_root,
};
use effortless_repo_edit::{
    SingleTargetApplyMode, SingleTargetApplyRequest, apply_single_target_preserving_backups,
    apply_single_target_with_target_and_expected_digest,
};

const ADD_REVIEW_AFTER_DEFAULT_DAYS: i64 = 90;

// This selected RepoEdit parity fixture must be valid independently of UTC
// calendar rollover; it is not the public add command's default lifecycle.
pub(crate) const REPO_EDIT_PARITY_REVIEW_AFTER: &str = "2099-01-01";

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

pub(crate) fn parity_add_args(root: PathBuf, config: PathBuf) -> AddArgs {
    AddArgs {
        root: crate::RootArgs { root: Some(root) },
        config: Some(config),
        kind: Some("panic".to_string()),
        path: None,
        line: None,
        glob: Some("src/lib.rs".to_string()),
        family: Some("unwrap".to_string()),
        callee: Some("unwrap".to_string()),
        owner: "parity".to_string(),
        reason: "RepoEdit parity fixture exception".to_string(),
        classification: "reviewed_exception".to_string(),
        review_after: Some(REPO_EDIT_PARITY_REVIEW_AFTER.to_string()),
        expires: None,
        evidence: Vec::new(),
        id: None,
        include_untracked: false,
        write: None,
        force: false,
        update: true,
        dry_run: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    }
}

pub(crate) fn cmd_add(args: &AddArgs) -> CargoAllowResult<()> {
    require_json_summary_output(args.summary_format, args.summary_output.as_deref())?;
    if let Some(plan_path) = args.from_plan.as_deref() {
        return add_from_plan::cmd_add_from_plan(args, plan_path);
    }
    // --kind can be inferred from --path/--line if not explicitly given
    // (#3194); since #4606 clap lets that invocation through
    // (`required_unless_present_any` includes `--path`), so the inference
    // below is reachable from the CLI. --glob without --kind also reaches
    // this function and fails with the typed broad-scope error below;
    // --from-plan never reaches this point.
    let declared_kind = args.kind.clone();
    let cwd = current_dir()?;
    let mutation_root = resolve_source_tree_root(args.root.root.as_deref(), &cwd)?;
    // Clap enforces this mutual exclusion at parse time via
    // `conflicts_with = "write"` on `--update`. This guard is the direct-call
    // safety net for callers that construct `AddArgs` without going through the
    // parser (e.g. tests), so the update branch below can never run alongside a
    // `--write` target.
    if args.update && args.write.is_some() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "pass either --update or --write, not both",
        ));
    }
    // When --update is set, the operator expects an in-place ledger mutation.
    // Pre-check for a discovered policy config before load_world so the
    // no-policy error mentions --update explicitly (matching add_from_plan's
    // message at add_from_plan.rs:127), instead of the generic load_world
    // error that doesn't reference the update operation.
    let selection = select_mutation_policy(&mutation_root, args.config.as_deref());
    let (selected_policy_path, federation) = match selection {
        Ok(value) => value,
        Err(error)
            if args.update && crate::policy_config::is_missing_policy_config_error(&error) =>
        {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::InvalidConfig,
                "no policy config found to update",
            )
            .with_next_step("select the existing policy to update with --config and retry."));
        }
        Err(error) => return Err(error),
    };
    let write_target = args.write.as_deref().map(|path| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            cwd.join(path)
        }
    });
    let mutation_target = write_target
        .clone()
        .or_else(|| Some(selected_policy_path.clone()));
    // #2487: assert the mutation target is within the source-tree root
    // before acquiring the lock, preventing out-of-tree writes.
    if let Some(target) = &mutation_target {
        crate::policy_config::assert_path_within_root(&mutation_root, target)?;
    }
    let mut collision_targets = Vec::new();
    if let Some(target) = write_target.as_deref() {
        collision_targets.push(target);
    }
    collision_targets.push(&selected_policy_path);
    crate::command_support::reject_legacy_summary_output_collision(
        &mutation_root,
        args.summary_output.as_deref(),
        &collision_targets,
    )?;
    crate::core_command_router::reject_configured_summary_output_collision(
        &mutation_root,
        &collision_targets,
        "--command-summary-output must differ from the selected policy output",
    )?;
    // #2487: use canonical MutationTarget identity for lock key so path
    // aliases share one lock file.
    let resolved_mutation_target = mutation_target
        .as_ref()
        .map(|target| crate::policy_config::policy_mutation_target(target, &mutation_root))
        .transpose()?;
    let _mutation_lock = resolved_mutation_target
        .as_ref()
        .map(MutationLock::acquire_for_target)
        .transpose()
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    let (selected_cfg, selected_policy_digest) =
        crate::policy_config::load_policy_at_path_with_digest(
            &mutation_root,
            &selected_policy_path,
            crate::EvidenceValidationMode::Abort,
        )?;
    if args.update
        && selected_cfg.allow.is_empty()
        && let Some(held) = &resolved_mutation_target
    {
        crate::report_outputs::verify_tracked_ledger(
            &mutation_root,
            held,
            Some(&selected_policy_digest),
        )?;
    }
    let (root, mut cfg, findings, inventory_facts, _federation) =
        crate::load_world_from_resolved_policy_with_options(
            &mutation_root,
            selected_cfg,
            Some(selected_policy_digest.clone()),
            federation,
            args.include_untracked,
            declared_kind.as_deref(),
            true,
        )?;
    let id = args.id.clone().unwrap_or_else(|| next_allow_id(&cfg));
    ensure_unique_allow_id(cfg.allow.iter().map(|entry| entry.id.as_str()), &id)?;
    let source_context = SourceTreeReportContext::new(&root, inventory_facts);
    // A separate --write path is relative to the caller's working directory.
    // Follow the candidate itself, not the policy it was drafted from.
    let relative_target = mutation_target
        .as_deref()
        .map(|path| portable_relative_under_root(&root, path))
        .transpose()?;
    // A failed lookup inspects the input, even when --write would save
    // a different file on success.
    let input_scope = crate::core_command_summary::CommandScope {
        root: &root,
        config: args.config.as_deref(),
        include_untracked: args.include_untracked,
    };
    let selection = if args.write.is_some() {
        crate::core_command_summary::CommandScope {
            config: relative_target.as_deref(),
            ..input_scope
        }
    } else {
        input_scope
    };
    let context = AddContext {
        selection,
        inventory: source_context.inventory(),
        repo_root: Some(allow_report::source_tree_path_text(&root)),
        config_source: Some(allow_report::source_tree_path_text(&selected_policy_path)),
    };
    // For the mutation receipt's `result` field: --update writes the live
    // ledger, so report the discovered config path; --write reports its target;
    // otherwise stdout (None). --dry-run writes nothing, so it keeps the stdout
    // posture even when a write target was requested — a "written" receipt for
    // a file that does not exist would lie to dry-run pipelines (#4549).
    let policy_output: Option<String> = if args.dry_run {
        None
    } else if args.update {
        Some(allow_core::strip_win32_verbatim_prefix(
            &selected_policy_path.display().to_string(),
        ))
    } else {
        args.write
            .as_deref()
            .map(|path| allow_core::strip_win32_verbatim_prefix(&path.display().to_string()))
    };

    // Resolve the kind filter: declared via --kind, or required for --glob —
    // this typed guard is the real gate for a CLI `add --glob` without
    // --kind since the clap requirement was relaxed in #4606 (it also covers
    // direct AddArgs construction). For --path/--line, inference from the
    // scanned finding is handled below (#3194).
    let parsed_kind = match &declared_kind {
        Some(k) => parse_kind_filter(k)?,
        None if args.glob.is_some() => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--kind is required with --glob (cannot infer from a broad scope)",
            ));
        }
        None => {
            // Will be inferred from the finding at path/line below.
            // Use a placeholder; the actual resolution happens in the path/line branch.
            parse_kind_filter("panic")? // overwritten below if path/line
        }
    };
    let kind = match &declared_kind {
        Some(k) => k.clone(),
        None => String::new(), // not used for glob branch (early-returned above)
    };

    let (entry, summary) = if let Some(glob) = args.glob.clone() {
        // --glob: broad-scope baseline. Build a broad selector, count current
        // in-scope findings, and pin that count as occurrence_limit so the
        // entry is a ratchet floor (#2056).
        if args.path.is_some() || args.line.is_some() {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--glob is mutually exclusive with --path/--line",
            ));
        }
        require_add_evidence_for_kind(parsed_kind.kind, &args.evidence)?;
        let mut broad = allow_entry_broad(AddBroadRequest {
            id,
            kind: parsed_kind.kind,
            family: args.family.clone(),
            callee: args.callee.clone(),
            glob: glob.clone(),
            owner: args.owner.clone(),
            classification: args.classification.clone(),
            reason: args.reason.clone(),
            evidence: args.evidence.clone(),
            review_after: args
                .review_after
                .clone()
                .unwrap_or_else(default_add_review_after),
            expires: args.expires.clone(),
        });
        let count = count_in_scope_findings(&findings, &broad);
        if count == 0 {
            // #4569: for structural-identity kinds the gate lives in the
            // selector, not the glob. When the glob does hold {kind}
            // findings, the empty-scope message would blame a glob that
            // actually holds matching findings; only a genuinely empty
            // glob keeps it.
            // The blocked-findings count must apply the same --family
            // filter the broad selector will: a family-excluded glob is
            // genuinely empty for this request, and sending the operator
            // to --callee cannot make it match (#4576 review).
            let kind_findings_under_glob: Vec<_> = findings
                .iter()
                .filter(|finding| {
                    finding.kind == parsed_kind.kind
                        && allow_core::glob_matches(&glob, &finding.path)
                })
                .collect();
            let family_matched_count = kind_findings_under_glob
                .iter()
                .filter(|finding| {
                    args.family
                        .as_deref()
                        .is_none_or(|family| finding.family.as_deref() == Some(family))
                })
                .count();
            if family_matched_count > 0
                && parsed_kind.kind.requires_source_selector_identity()
                && args.callee.is_none()
            {
                // #4586/#4588: the remedy must come from the findings the
                // operator actually has — a hardcoded example dead-ends on
                // any other callee and on callee-less classes (unsafe,
                // indexing, lint), where no --callee can ever succeed.
                let callees: std::collections::BTreeSet<&str> = kind_findings_under_glob
                    .iter()
                    .filter(|finding| {
                        args.family
                            .as_deref()
                            .is_none_or(|family| finding.family.as_deref() == Some(family))
                    })
                    .filter_map(|finding| finding.identity.callee.as_deref())
                    .collect();
                let remedy = if callees.is_empty() {
                    format!(
                        "{kind} findings under this glob carry no callee, so a --glob baseline \
                         cannot express their structural identity; receipt each occurrence with \
                         --path/--line instead"
                    )
                } else {
                    format!(
                        "pass --callee <name> (callees present under this glob: {})",
                        callees.into_iter().collect::<Vec<_>>().join(", ")
                    )
                };
                return Err(CargoAllowError::with_kind(
                    CargoAllowErrorKind::Usage,
                    format!(
                        "{} findings require a structural selector identity for a --glob baseline; \
                         {remedy} — --family alone cannot satisfy the structural gate",
                        kind
                    ),
                ));
            }
            // #4587: when the glob does hold {kind} findings excluded only
            // by --family/--callee, the empty-scope text would blame a glob
            // that is not the blocker.
            if !kind_findings_under_glob.is_empty() {
                let filter_names = if args.family.is_some() && args.callee.is_some() {
                    "--family/--callee"
                } else if args.family.is_some() {
                    "--family"
                } else {
                    "--callee"
                };
                return Err(CargoAllowError::with_kind(
                    CargoAllowErrorKind::Usage,
                    format!(
                        "{} findings match glob `{}`, but your {filter_names} filter(s) excluded all of them; \
                         a --glob baseline receipts every finding the selector matches — \
                         widen or drop the filter(s)",
                        kind, glob
                    ),
                ));
            }
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                format!(
                    "no current {} findings match glob `{}`; cannot baseline an empty scope",
                    kind, glob
                ),
            ));
        }
        // #4603: before writing, refuse a re-run against a scope the ledger
        // already baselines with an identical broad selector — a second
        // equal-strength selector would tie with it and flip every in-scope
        // finding to `Ambiguous`, silently converting a satisfied ledger into
        // a blocking one. Coverage by differently-shaped (anchored) entries
        // and partially-matched scopes without an identical baseline keep the
        // current write behavior.
        ensure_broad_scope_addable(&cfg, &broad)?;
        broad.occurrence_limit = Some(count);
        let summary = match args.summary_format {
            HumanJsonFormat::Human => {
                let style = if args.summary_output.is_none() {
                    crate::reporting::output_style()
                } else {
                    allow_report::Style::PLAIN
                };
                render_add_summary_broad_human(
                    &broad,
                    policy_output.as_deref(),
                    args.dry_run,
                    style,
                )
            }
            HumanJsonFormat::Json => render_add_summary_json(
                &broad,
                // #4604: a broad scope baseline selects no individual
                // finding — the governed summary marks the route with a
                // null selected_finding instead of a second, drift-prone
                // hand-rolled shape.
                None,
                policy_output.as_deref(),
                args.force,
                args.dry_run,
                args.update,
                context,
            ),
        };
        (broad, summary)
    } else {
        // --path/--line: receipt one specific occurrence (structurally anchored).
        let path = args.path.as_ref().ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "either --glob or --path (with --line) is required",
            )
        })?;
        let line = args.line.ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--line is required with --path (or use --glob)",
            )
        })?;
        let outcomes = evaluate(
            &cfg,
            &findings,
            CheckMode::Audit,
            allow_core::SimpleDate::today_utc_approx(),
        );
        // Infer --kind from the scanned finding if not explicitly declared (#3194).
        let effective_kind = match &declared_kind {
            Some(_) => parsed_kind,
            None => {
                let matching: Vec<_> = findings
                    .iter()
                    .filter(|f| f.path == *path)
                    .filter(|f| f.span.as_ref().is_some_and(|s| s.line == line))
                    .collect();
                match matching.as_slice() {
                    [] => {
                        // #4678: a wrong-case --path fails kind inference with
                        // the generic "pass --kind" line before the selection
                        // level can diagnose it; name the tracked spelling here
                        // so the remediation is reachable without --kind.
                        let alias_hint =
                            case_alias_hint_for_inference(&findings, path).unwrap_or_default();
                        return Err(CargoAllowError::with_kind(
                            CargoAllowErrorKind::Usage,
                            format!(
                                "no finding at {}:{} to infer --kind from; pass --kind explicitly{}",
                                path.display(),
                                line,
                                alias_hint
                            ),
                        ));
                    }
                    [one] => parse_kind_filter(one.kind.as_str())?,
                    _ => {
                        return Err(CargoAllowError::with_kind(
                            CargoAllowErrorKind::Usage,
                            format!(
                                "multiple finding kinds at {}:{}; pass --kind explicitly",
                                path.display(),
                                line
                            ),
                        ));
                    }
                }
            }
        };
        let (finding_index, finding) =
            select_add_finding(&findings, effective_kind, path, line, input_scope)?;
        let selected_outcome = selected_add_outcome(&outcomes, finding_index)?;
        ensure_addable_outcome(selected_outcome.status)?;
        require_add_evidence(finding, &args.evidence)?;
        let entry = allow_entry_from_finding(AddEntryRequest {
            finding,
            id,
            owner: args.owner.clone(),
            classification: args.classification.clone(),
            reason: args.reason.clone(),
            evidence: args.evidence.clone(),
            review_after: args
                .review_after
                .clone()
                .unwrap_or_else(default_add_review_after),
            expires: args.expires.clone(),
        });
        let summary = match args.summary_format {
            HumanJsonFormat::Human => {
                let style = if args.summary_output.is_none() {
                    crate::reporting::output_style()
                } else {
                    allow_report::Style::PLAIN
                };
                render_add_summary_styled(
                    &entry,
                    finding,
                    policy_output.as_deref(),
                    args.dry_run,
                    args.update,
                    context,
                    style,
                )
            }
            HumanJsonFormat::Json => render_add_summary_json(
                &entry,
                Some(finding),
                policy_output.as_deref(),
                args.force,
                args.dry_run,
                args.update,
                context,
            ),
        };
        (entry, summary)
    };

    add_entry::validate_lint_receipt(&cfg.requirements, &entry, input_scope)?;
    // #4628: warn (never refuse) when the entry about to be written pins
    // selector fields that identity redaction clears before matching — such an
    // entry only matches unredacted scans, and the operator may be receipting
    // for an unredacted pipeline.
    if let Some(warning) = crate::redaction_disclosure::redaction_dead_entry_add_warning(&entry) {
        eprintln!("{warning}");
    }
    cfg.allow.push(entry.clone());
    validate_policy(&cfg)?;
    let evidence_source_tree_files =
        current_evidence_source_tree_files(&root, args.include_untracked);
    validate_evidence_references_for_source_tree(&root, &cfg, evidence_source_tree_files.as_ref())?;
    let rendered = if args.update {
        add_policy::append_to_bound_policy(&selected_policy_path, &selected_policy_digest, &entry)?
            .rendered
    } else {
        render_policy(&cfg)
    };
    let live_policy_target = args.update.then_some(selected_policy_path.clone());
    let common_write_path = relative_target.as_deref().map(|path| {
        path.to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/")
    });
    if args.dry_run {
        // --dry-run: compute and validate the entry, print it, but skip the
        // write/replace (#3189). The candidate goes to stdout; --summary-output
        // stays reserved for the add summary delivered below (#4532). The
        // placement (stdout candidate, stderr summary) is the one the
        // terminal-only note explains, so dry-run gets it too (#4533).
        print_candidate_entry_with_note(
            &rendered,
            args.summary_output.as_deref(),
            std::io::stdout().is_terminal(),
        )?;
        eprintln!("dry-run: no files written (--dry-run)");
    } else if args.update {
        let policy_target = live_policy_target.as_deref().ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "internal error: live add target was not resolved",
            )
        })?;
        apply_single_target_with_target_and_expected_digest(
            SingleTargetApplyRequest {
                repository_root: &root,
                target: policy_target,
                contents: &rendered,
                caller_reference: Some("cargo-allow:add"),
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
                    "internal error: add mutation target was not resolved",
                )
            })?,
            &selected_policy_digest,
        )
        .into_result()
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    } else if args.write.is_some() {
        let absolute_target = write_target_after_containment(mutation_target.as_deref())?;
        let target = portable_relative_under_root(&mutation_root, absolute_target)?;
        let held = resolved_mutation_target.as_ref().ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "internal error: add mutation target was not resolved",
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
        let mode = if backup_lock.is_some() {
            SingleTargetApplyMode::ReplaceWithBackup
        } else {
            SingleTargetApplyMode::CreateNewOnly
        };
        // Overwriting an existing candidate keeps its line-ending envelope; a
        // new candidate keeps the canonical LF default (#4279).
        let contents = if args.force {
            add_policy::transpose_for_existing_target(&rendered, absolute_target)?
        } else {
            rendered
        };
        apply_single_target_preserving_backups(
            SingleTargetApplyRequest {
                repository_root: &mutation_root,
                target: &target,
                contents: &contents,
                caller_reference: Some("cargo-allow:add"),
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
    } else {
        // When printing the full candidate entry to stdout, warn interactive
        // users that the summary is on stderr so they don't miss it — the
        // same terminal note `propose` prints (#3191, #4509).
        print_candidate_entry_with_note(
            &rendered,
            args.summary_output.as_deref(),
            std::io::stdout().is_terminal(),
        )?;
        eprintln!(
            "Nothing was persisted. Rerun with --update to write this entry into the live policy."
        );
    }
    let core_summary = crate::core_command_summary::core_command_summary_from_add(
        crate::core_command_summary::AddSummaryFactsV1 {
            repository_identity: "local-repository:current".to_string(),
            portable_identity: format!(
                "worktree:add:{}",
                common_write_path.as_deref().unwrap_or("stdout")
            ),
            selection,
            write_path: common_write_path,
            live_update: args.update,
            candidate_write: args.write.is_some(),
            dry_run: args.dry_run,
            completeness: crate::core_command_router::summary_completeness(&inventory_facts),
            entry_id: entry.id.clone(),
            kind: entry.kind.to_string(),
            scope: entry.path_or_glob(),
        },
    )
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to build add command summary: {error}"),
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
    // Dry-run reaches this too: --summary-output carries the add summary in
    // every mode (#4532) — the candidate itself goes only to stdout.
    emit_stderr_text(args.summary_output.as_deref(), &summary)?;
    Ok(())
}

/// The terminal-only note printed when the candidate entry goes to stdout and
/// the summary block follows on stderr, so interactive users do not miss it
/// (#4509). Captured (non-terminal) output and sidecar writes skip the note.
fn candidate_stderr_note(summary_output: Option<&Path>, is_terminal: bool) -> Option<&'static str> {
    if is_terminal && summary_output.is_none() {
        Some("note: candidate policy entry written to stdout; summary follows below on stderr")
    } else {
        None
    }
}

/// Print the candidate entry to stdout, preceded by the terminal-only note
/// when the summary block will follow on stderr (#4509). Split from the
/// command entry point so the note branch is executable - and
/// coverage-measured - without a real terminal.
///
/// Routes through the shared text emitters so a pipeline consumer that closes
/// mid-candidate is consumer-done rather than a 101 panic.
fn print_candidate_entry_with_note(
    rendered: &str,
    summary_output: Option<&Path>,
    is_terminal: bool,
) -> CargoAllowResult<()> {
    if let Some(note) = candidate_stderr_note(summary_output, is_terminal) {
        crate::emit_stderr_text(None, note)?;
    }
    crate::emit_text(None, rendered)
}

fn write_target_after_containment(
    mutation_target: Option<&std::path::Path>,
) -> CargoAllowResult<&std::path::Path> {
    mutation_target.ok_or_else(|| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "internal error: --write target missing after containment check",
        )
    })
}

fn ensure_unique_allow_id<'a>(
    existing_ids: impl IntoIterator<Item = &'a str>,
    id: &str,
) -> CargoAllowResult<()> {
    if existing_ids
        .into_iter()
        .any(|existing_id| existing_id == id)
    {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!(
                "allow entry id `{id}` already exists; pass a unique --id or omit --id to auto-assign"
            ),
        ));
    }
    Ok(())
}

fn require_add_evidence_for_kind(kind: FindingKind, evidence: &[String]) -> CargoAllowResult<()> {
    let label = match kind {
        FindingKind::Unsafe => Some("unsafe"),
        _ => None,
    };
    let Some(label) = label else {
        return Ok(());
    };
    if evidence.is_empty() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!("{label} allow entries require at least one --evidence reference"),
        ));
    }
    if evidence
        .iter()
        .any(|reference| evidence_reference_is_typed(reference))
    {
        return Ok(());
    }
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::Usage,
        format!(
            "{label} allow entries require at least one typed --evidence reference with a recognized non-empty prefix:value target"
        ),
    ))
}

fn render_add_summary_broad_human(
    entry: &AllowEntry,
    policy_output: Option<&str>,
    dry_run: bool,
    style: allow_report::Style,
) -> String {
    // --dry-run persists nothing; a "policy written to ..." tail would claim a
    // write that never happened, and the lead verb must stay in preview tense
    // so the summary does not open with a claim the run retracts (#4549).
    let (lead, tail) = if dry_run {
        (
            "would add",
            "dry-run: nothing written (candidate on stdout)".to_string(),
        )
    } else {
        (
            "added",
            format!("policy written to {}", policy_output.unwrap_or("stdout")),
        )
    };
    format!(
        "{} {} {} (kind={}, scope={}, occurrence_limit={}); {}\n",
        lead,
        style.status("baseline_debt", "broad baseline"),
        entry.id,
        entry.kind,
        entry.path_or_glob(),
        entry.occurrence_limit.unwrap_or(0),
        tail
    )
}

fn selected_add_outcome(
    outcomes: &[MatchOutcome],
    finding_index: usize,
) -> CargoAllowResult<&MatchOutcome> {
    outcomes
        .iter()
        .find(|outcome| outcome.finding_index == Some(finding_index))
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "selected finding did not produce a match outcome",
            )
        })
}

fn require_add_evidence(finding: &Finding, evidence: &[String]) -> CargoAllowResult<()> {
    let Some(label) = add_evidence_required_label(finding) else {
        return Ok(());
    };
    if evidence.is_empty() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!("{label} allow entries require at least one --evidence reference"),
        ));
    }
    if evidence
        .iter()
        .any(|reference| evidence_reference_is_typed(reference))
    {
        return Ok(());
    }
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::Usage,
        format!(
            "{label} allow entries require at least one typed --evidence reference with a recognized non-empty prefix:value target"
        ),
    ))
}

fn add_evidence_required_label(finding: &Finding) -> Option<String> {
    match (finding.kind, finding.family.as_deref()) {
        (FindingKind::Unsafe, _) => Some("unsafe".to_string()),
        (FindingKind::PolicyException, Some("process_spawn" | "network_destination")) => finding
            .family
            .as_ref()
            .map(|family| format!("policy_exception.{family}")),
        _ => None,
    }
}

fn evidence_reference_is_typed(reference: &str) -> bool {
    let Some((prefix, target)) = reference.split_once(':') else {
        return false;
    };
    let prefix = prefix.trim();
    let target = target.trim();
    !target.is_empty() && allow_policy::recognized_evidence_prefixes().any(|known| known == prefix)
}

fn default_add_review_after() -> String {
    SimpleDate::today_utc_approx()
        .add_days(ADD_REVIEW_AFTER_DEFAULT_DAYS)
        .to_string()
}

#[cfg(test)]
pub(crate) fn sample_add_json_for_contract_test() -> String {
    let add_finding = Finding {
        kind: FindingKind::Panic,
        family: Some("unwrap".to_string()),
        path: PathBuf::from("src/lib.rs"),
        span: Some(allow_core::Span { line: 1, column: 1 }),
        identity: allow_core::StructuralIdentity::new("file", "method_call"),
        message: "test finding".to_string(),
        ledger: None,
    };
    let add_entry = allow_entry_from_finding(AddEntryRequest {
        finding: &add_finding,
        id: "allow-add-json".to_string(),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates the input before unwrapping.".to_string(),
        evidence: vec!["test:parser_validates_input".to_string()],
        review_after: "2026-11-01".to_string(),
        expires: None,
    });
    render_add_summary_json(
        &add_entry,
        Some(&add_finding),
        Some("policy/allow.proposed.toml"),
        false,
        false,
        false,
        AddContext {
            selection: crate::core_command_summary::CommandScope {
                root: std::path::Path::new("H:/Code/Rust/cargo-allow"),
                config: Some(std::path::Path::new("policy/allow.proposed.toml")),
                include_untracked: false,
            },
            inventory: allow_report::InventoryContext::source_syntax(
                "git_tracked",
                Some("H:/Code/Rust/cargo-allow"),
                Some(48),
            ),
            repo_root: Some("H:/Code/Rust/cargo-allow".to_string()),
            config_source: Some("policy/allow.toml".to_string()),
        },
    )
}

#[cfg(test)]
pub(crate) fn sample_add_plan_application_json_for_contract_test() -> String {
    let digest = "sha256:v1:0000000000000000000000000000000000000000000000000000000000000000";
    let after = "sha256:v1:1111111111111111111111111111111111111111111111111111111111111111";
    allow_report::render_add_plan_application_json(&allow_report::AddPlanApplicationV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        inventory: allow_report::InventoryContext::source_syntax(
            "git_tracked",
            Some("H:/repo"),
            Some(3),
        )
        .with_completeness("complete"),
        plan_digest: digest.to_string(),
        repository_identity: digest.to_string(),
        finding_digest: digest.to_string(),
        target_ledger: "policy/allow.toml".to_string(),
        policy_before_digest: digest.to_string(),
        policy_after_digest: after.to_string(),
        changed_region: allow_report::ChangedRegionV1 {
            byte_start: 4096,
            byte_end: 4224,
        },
        added_allow_id: "allow-0007".to_string(),
        targeted_recheck: "not_executed".to_string(),
        full_check_argv: vec![
            "check".to_string(),
            "--mode".to_string(),
            "no-new".to_string(),
        ],
    })
}

#[cfg(test)]
#[path = "add_artifact_tests.rs"]
mod artifact_tests;
#[cfg(test)]
#[path = "add_test_support.rs"]
mod test_support;
#[cfg(test)]
#[path = "add_tests.rs"]
mod tests;
