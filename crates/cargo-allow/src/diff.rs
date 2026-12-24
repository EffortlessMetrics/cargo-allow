use allow_core::{
    AllowConfig, CargoAllowError, CargoAllowErrorKind, CargoAllowResult, Finding, MatchOutcome,
    MatchStatus, normalize_path, read_text_file_capped, source_tree_path_is_ignored,
};
use allow_inventory::{InventorySource, resolve_source_tree_root};
use allow_match::{CheckMode, evaluate};
use allow_report::{DiffInspectionScope, MissingChangeNote};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

#[path = "diff_args.rs"]
mod diff_args;
#[path = "diff_render.rs"]
mod diff_render;
#[path = "diff_row.rs"]
mod diff_row;
pub(crate) use diff_args::DiffArgs;
pub(crate) use diff_render::DiffLedgerContext;
#[cfg(test)]
pub(crate) use diff_render::render_diff_json_with_posture;
use diff_render::{
    append_diff_posture_summary_styled, append_finding_posture_changes_styled,
    append_policy_changes_styled, insert_markdown_pr_summary, render_diff_json_report,
    render_diff_pr_summary_markdown, render_finding_posture_changes_human,
    render_policy_changes_human,
};

use crate::artifact_emit;
use crate::policy_config::git_relative_selected_config_path;
use crate::{
    EvidenceReportSummary, EvidenceValidationMode, InventoryFacts, OutputFormat,
    SourceTreeReportContext, assert_path_within_root, current_dir, emit_text,
    git_relative_config_path, load_read_only_world_with_selected_policy, parse_kind_filter,
    policy_baseline_debt_entries, reject_compat_only_kind_filter, report_config,
};

struct CurrentWorld {
    root: PathBuf,
    selected_policy_path: Option<PathBuf>,
    federation: crate::federation_report::FederationGate,
    cfg: AllowConfig,
    findings: Vec<Finding>,
    inventory_facts: InventoryFacts,
}

pub(crate) fn cmd_diff(args: &DiffArgs) -> CargoAllowResult<()> {
    // #4632: `diff` has no compat lane, so a compat-only kind filter could
    // only describe a diff that scanned nothing for that kind.
    reject_compat_only_kind_filter("diff", false, args.kind.as_deref())?;
    // Auto-detect merge-base when --base is omitted (#2788).
    let base = match &args.base {
        Some(base) => base.clone(),
        None => {
            let root = resolve_diff_root(args.root.root.as_deref())?;
            auto_detect_merge_base(&root)?.ok_or_else(|| {
                CargoAllowError::with_kind(
                    CargoAllowErrorKind::Usage,
                    "diff requires --base <revision>; \
                     no upstream was auto-detected for merge-base",
                )
                .with_next_step(
                    "pass --base <revision> (for example `origin/main`) or set an upstream with `git branch --set-upstream-to`, then retry.",
                )
            })?
        }
    };
    let current_world = if args.head.is_none() {
        Some(load_current_world(args)?)
    } else {
        None
    };
    let root = current_world
        .as_ref()
        .map(|world| world.root.clone())
        .map(Ok)
        .unwrap_or_else(|| resolve_diff_root(args.root.root.as_deref()))?;
    if let Some(receipt) = &args.receipt {
        assert_path_within_root(&root, receipt)?;
    }
    let policy_path = git_relative_config_path_for_diff(
        &root,
        args.config.as_deref(),
        &base,
        args.head.as_deref(),
        current_world
            .as_ref()
            .and_then(|world| world.selected_policy_path.as_deref()),
    )?;
    // #4592: refuse an artifact directory that would contain the selected
    // policy BEFORE any report/receipt output is written, so a refusal
    // never leaves success-shaped evidence on disk.
    if let (Some(artifact_dir), Some(_)) = (&args.artifact_dir, &args.emit) {
        artifact_emit::ensure_artifact_dir_separate(artifact_dir, Some(&root.join(&policy_path)))
            .map_err(|error| {
            CargoAllowError::with_kind(allow_core::CargoAllowErrorKind::Usage, error)
        })?;
    }

    let base_cfg = allow_diff::policy_config_at_revision(&root, &base, &policy_path)?
        .unwrap_or_else(AllowConfig::empty);
    let head_policy = if let Some(head) = &args.head {
        allow_diff::policy_config_at_revision(&root, head, &policy_path)?
    } else {
        Some(current_world_loaded(&current_world)?.cfg.clone())
    };
    let head_policy_path = head_policy.as_ref().map(|_| policy_path.as_path());
    let head_cfg_for_diff = head_policy.unwrap_or_else(AllowConfig::empty);
    let base_revision_scan = allow_diff::scan_at_revision(&root, &base, &base_cfg)?;
    let mut base_findings = base_revision_scan.findings.clone();
    if let Some(kind) = &args.kind {
        let parsed = parse_kind_filter(kind)?;
        base_findings.retain(|finding| parsed.matches_finding(finding));
    }
    let head_revision_scan = if let Some(head) = &args.head {
        Some(allow_diff::scan_at_revision(
            &root,
            head,
            &head_cfg_for_diff,
        )?)
    } else {
        None
    };
    // An inspection needs the observed path and every call on the target line,
    // including unchanged calls. A normalized diff row cannot supply either.
    let head_findings = if let Some(scan) = &head_revision_scan {
        &scan.findings
    } else {
        &current_world_loaded(&current_world)?.findings
    };
    let inspection = if args.head.is_some() {
        // A revision comparison can run in a different checkout, including CI.
        // Never direct a reviewer to that checkout or the base-only policy.
        DiffInspectionScope::Revision {
            config: head_policy_path,
            findings: head_findings,
        }
    } else {
        DiffInspectionScope::WorkingTree {
            root: &root,
            config: &policy_path,
            include_untracked: args.include_untracked,
            findings: head_findings,
        }
    };
    let mut head_findings_for_diff = head_findings.clone();
    if let Some(kind) = &args.kind {
        let parsed = parse_kind_filter(kind)?;
        head_findings_for_diff.retain(|finding| parsed.matches_finding(finding));
    }
    let evidence_source_tree_files = if let Some(revision) = args.head.as_deref() {
        Some(source_tree_files_at_revision(&root, revision)?)
    } else {
        crate::evidence_inventory::current_evidence_source_tree_files(&root, args.include_untracked)
    };
    let report_cfg = if args.head.is_some() {
        report_config(&head_cfg_for_diff, args.kind.as_deref())?
    } else {
        report_config(
            &current_world_loaded(&current_world)?.cfg,
            args.kind.as_deref(),
        )?
    };
    let findings_for_report = if args.head.is_some() {
        head_findings_for_diff.clone()
    } else {
        current_world_loaded(&current_world)?.findings.clone()
    };
    let as_of = allow_core::SimpleDate::today_utc_approx();
    let outcomes = evaluate(&report_cfg, &findings_for_report, CheckMode::NoNew, as_of);
    let projected_outcomes = allow_report::ledger_project_outcomes(&report_cfg, &outcomes, as_of);
    let head_coverage = if let Some(scan) = &head_revision_scan {
        allow_diff::DiffScanCoverage {
            inventory_complete: scan.inventory_completeness == "complete",
            scanner_complete: scan.rust_files_skipped == 0
                && scan.rust_files_with_parse_errors == 0,
        }
    } else {
        let facts = current_world_loaded(&current_world)?.inventory_facts;
        allow_diff::DiffScanCoverage {
            inventory_complete: matches!(
                facts.completeness,
                allow_inventory::InventoryCompleteness::Complete
                    | allow_inventory::InventoryCompleteness::Scoped
            ),
            scanner_complete: facts.rust_files_skipped == 0
                && facts.rust_files_with_parse_errors == 0,
        }
    };
    let base_inventory_complete = base_revision_scan.inventory_completeness == "complete";
    let base_scanner_complete = base_revision_scan.rust_files_skipped == 0
        && base_revision_scan.rust_files_with_parse_errors == 0;
    let result_class = allow_diff::classify_diff_result(
        allow_diff::DiffScanCoverage {
            inventory_complete: base_inventory_complete,
            scanner_complete: base_scanner_complete,
        },
        head_coverage,
    );
    let finding_changes = allow_diff::retain_confident_finding_changes(
        result_class,
        allow_diff::finding_posture_changes(&base_findings, &head_findings_for_diff),
    );
    let head_inventory_complete = head_coverage.inventory_complete;
    let head_scanner_complete = head_coverage.scanner_complete;
    let mut policy_changes = policy_changes_for_diff(
        Some(base_cfg.clone()),
        &head_cfg_for_diff,
        args.kind.as_deref(),
    )?;
    promote_broken_added_local_reference_policy_changes(
        &root,
        evidence_source_tree_files.as_ref(),
        &head_cfg_for_diff,
        &mut policy_changes,
    )?;
    let policy_failed = policy_changes.iter().any(|change| change.severity.fails());
    // #2075: when --require-change-note is set, every weakening policy edit
    // (severity Fail or Review) must have a matching revision note in the
    // revisions dir. Missing notes produce a blocking diagnostic naming the
    // allow_id + change_kind.
    let missing_change_notes = if args.require_change_note {
        check_change_notes(
            &root,
            &args.revisions_dir,
            head_revision_scan.as_ref(),
            &base_cfg,
            &head_cfg_for_diff,
            &policy_changes,
        )?
    } else {
        Vec::new()
    };
    let change_note_failed = !missing_change_notes.is_empty();
    if let Some(template_path) = args.write_change_note_template.as_deref() {
        if !args.require_change_note {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--write-change-note-template requires --require-change-note",
            ));
        }
        write_change_note_template(&root, template_path, &missing_change_notes)?;
        if args.format != OutputFormat::Json {
            eprintln!(
                "change note template written: {}",
                root.join(template_path).display()
            );
        }
    }
    let evidence = evidence_summary_for_diff(
        &root,
        evidence_source_tree_files.as_ref(),
        &report_cfg,
        &outcomes,
    );
    // The diff gate hardwires the no-new law (#4238): expired outcomes are
    // annotation-only unless the evaluated (head) policy opts back into the
    // legacy calendar-expiry-blocking posture via
    // `requirements.calendar_expiry_blocks_no_new`.
    let current_failures = projected_outcomes
        .iter()
        .filter(|outcome| CheckMode::NoNew.fails(outcome.status))
        .count()
        + projected_outcomes
            .iter()
            .filter(|outcome| {
                outcome.status == MatchStatus::Expired
                    && report_cfg.requirements.calendar_expiry_blocks_no_new
            })
            .count()
        + evidence.broken_evidence_links;
    let current_failures =
        current_failures + usize::from(result_class.is_blocking() && current_failures == 0);
    // A required note is the authorization for a bounded weakening. Without
    // the flag, preserve the ordinary posture failure. With the flag, only a
    // missing or stale note keeps the diff blocked.
    let policy_change_failure = policy_failed && (!args.require_change_note || change_note_failed);
    let failed = current_failures > 0 || policy_change_failure || change_note_failed;
    let report_inventory_facts = if let Some(head) = args.head.as_deref() {
        let mut facts = InventoryFacts::scanned(
            InventorySource::GitTracked,
            source_tree_file_count_at_revision(&root, head, &report_cfg)?,
        );
        if let Some(scan) = &head_revision_scan {
            facts = facts
                .with_rust_files_considered(scan.rust_files_considered)
                .with_rust_files_skipped(scan.rust_files_skipped)
                .with_rust_files_with_parse_errors(scan.rust_files_with_parse_errors);
        }
        // #4565: the explicit-head branch bypasses the world load, so these
        // facts carried no policy digest and every --emit request failed the
        // artifact-set identity gate with `resolved_config_identity is
        // missing` while its artifacts were already written to disk. Bind
        // the exact head policy bytes this diff evaluated; a head revision
        // that removed the selected policy digests the empty text, which is
        // the content it was evaluated against (#4572 review).
        let head_policy_text = allow_diff::read_file_at_revision(&root, head, &policy_path)?;
        facts = facts.with_policy_digest(allow_core::sha256_v1_bytes(
            head_policy_text.as_deref().unwrap_or_default().as_bytes(),
        ));
        facts
    } else {
        current_world_loaded(&current_world)?.inventory_facts
    };
    let source_context = SourceTreeReportContext::new(&root, report_inventory_facts);
    let mut report_context = source_context.report(Some(policy_baseline_debt_entries(&report_cfg)));
    evidence.apply_to(&mut report_context);
    let provisional_ledger = DiffLedgerContext::new(
        &base_cfg,
        &head_cfg_for_diff,
        &finding_changes,
        &policy_changes,
        allow_report::DiffAnalysisContext::default(),
    );
    let movement = provisional_ledger.ledger_movement_summary().movement;
    let diff_analysis = allow_report::DiffAnalysisContext {
        result_class: result_class.as_str(),
        base_revision: Some(&base),
        head_revision: args.head.as_deref(),
        base_inventory_complete,
        base_scanner_complete,
        head_inventory_complete,
        head_scanner_complete,
        introduced: movement.introduced,
        retained: movement.retained,
        removed: movement.removed,
    };
    report_context.diff_analysis = Some(diff_analysis);
    let receipt_context = report_context;
    let ledger = DiffLedgerContext::new(
        &base_cfg,
        &head_cfg_for_diff,
        &finding_changes,
        &policy_changes,
        diff_analysis,
    );
    // Replay failures with the original inputs. Pin a successful worktree
    // selection against CARGO_ALLOW_CONFIG only when discovery succeeded.
    // A revision pair tells us nothing about the checkout's registry.
    let follow_up_policy = if failed {
        args.config.as_deref()
    } else if args.config.is_some()
        || current_world
            .as_ref()
            .is_some_and(|world| world.federation.failure().is_none())
    {
        Some(policy_path.as_path())
    } else {
        None
    };
    let summary = diff_summary(
        &root,
        &base,
        args.head.as_deref(),
        result_class,
        current_failures,
        failed,
        crate::core_command_summary::DiffSelection {
            config: follow_up_policy,
            kind: args.kind.as_deref(),
            include_untracked: args.include_untracked,
            revisions_dir: args.require_change_note.then_some(&args.revisions_dir),
            missing_change_notes: missing_change_notes.len(),
        },
    )?;
    let proof = summary.next_proof.as_ref().map(|action| {
        allow_report::sanitize_terminal_text(&crate::core_command_summary::render_action_display(
            action,
        ))
    });
    let guidance = allow_report::ReportGuidance {
        next_step: proof.as_deref(),
        outcome_failures: None,
    };
    let mut text = match args.format {
        OutputFormat::Json => render_diff_json_report(
            &findings_for_report,
            &projected_outcomes,
            failed,
            report_context,
            current_failures,
            &ledger,
            args.require_change_note.then_some(&missing_change_notes),
        ),
        OutputFormat::Html => allow_report::render_html_with_guidance(
            "diff",
            &findings_for_report,
            &projected_outcomes,
            failed,
            report_context,
            guidance,
        ),
        OutputFormat::Sarif => allow_report::render_sarif_with_context(
            "diff",
            &findings_for_report,
            &projected_outcomes,
            failed,
            report_context,
        ),
        OutputFormat::Markdown => allow_report::render_markdown_with_guidance(
            "diff",
            &findings_for_report,
            &projected_outcomes,
            failed,
            report_context,
            guidance,
        ),
        OutputFormat::Human => allow_report::render_human_with_context(
            "diff",
            &findings_for_report,
            &projected_outcomes,
            failed,
            report_context,
        ),
    };
    if args.format == OutputFormat::Markdown {
        let summary = render_diff_pr_summary_markdown(
            current_failures,
            evidence,
            &projected_outcomes,
            &ledger,
        );
        insert_markdown_pr_summary(&mut text, &summary);
    }
    let style = if args.format == OutputFormat::Human && args.output.is_none() {
        crate::reporting::output_style()
    } else {
        allow_report::Style::PLAIN
    };
    append_diff_posture_summary_styled(
        &mut text,
        args.format,
        current_failures,
        evidence,
        &projected_outcomes,
        &ledger,
        style,
    );
    append_finding_posture_changes_styled(
        &mut text,
        args.format,
        &finding_changes,
        &head_cfg_for_diff,
        style,
        inspection,
    );
    append_policy_changes_styled(
        &mut text,
        args.format,
        &policy_changes,
        &head_cfg_for_diff,
        style,
    );
    crate::core_command_router::write_summary_artifact(&root, &summary)?;
    if args.format == OutputFormat::Human {
        text = format!(
            "{}\n{text}",
            crate::core_command_summary::render_core_command_summary_human(&summary)
        );
    }
    match allow_diff::changed_files(&root, &base, args.head.as_deref()) {
        Ok(changed) => {
            if args.format == OutputFormat::Human {
                text.push_str("\nChanged files from git diff:\n");
                for path in changed.iter().take(80) {
                    // Display the Git filename, not its comparison key. A newline
                    // belongs to this path and must not start another report row.
                    let name = allow_report::sanitize_terminal_text(&path.to_string_lossy());
                    text.push_str(&format!("  {name}\n"));
                }
            }
        }
        Err(err) => {
            if args.format == OutputFormat::Human {
                let message = allow_report::sanitize_terminal_text(&err.to_string());
                text.push_str(&format!(
                    "\nwarning: could not compute git diff: {message}\n"
                ));
            }
        }
    }
    // Suppress human-readable diagnostics on stderr when format is JSON to avoid
    // corrupting JSON pipeline scripts (#3218).
    if args.format != OutputFormat::Json {
        report_revision_read_warnings("base", &base_revision_scan);
        if let Some(scan) = &head_revision_scan {
            report_revision_read_warnings("head", scan);
        }
        if result_class.is_blocking() {
            crate::emit_stderr_text(
                None,
                &format!(
                    "diff result: {} (non-complete evidence is non-clean; repair the indicated revision input before relying on movement)",
                    result_class.as_str()
                ),
            )?;
        }
        if !policy_changes.is_empty() {
            crate::emit_stderr_text(
                None,
                &render_policy_changes_human(&policy_changes, &head_cfg_for_diff),
            )?;
        }
        if !finding_changes.is_empty() {
            crate::emit_stderr_text(
                None,
                &render_finding_posture_changes_human(
                    &finding_changes,
                    &head_cfg_for_diff,
                    inspection,
                ),
            )?;
        }
    }
    // Surface missing change notes as a clear stderr diagnostic (#2075).
    // Guarded by format check so JSON pipelines see clean stderr (#3218).
    if args.format != OutputFormat::Json {
        for missing in &missing_change_notes {
            let fingerprint_hint = format_fingerprint_hint(
                missing.before_fingerprint.as_deref(),
                missing.after_fingerprint.as_deref(),
            );
            eprintln!(
                "change note required: {allow_id} {kind} ({severity}) — add a revision note in {dir} \
             covering allow_id=\"{allow_id}\" change_kind=\"{kind}\"",
                allow_id = missing.allow_id,
                kind = missing.change_kind,
                severity = missing.severity,
                dir = args.revisions_dir.display()
            );
            if !fingerprint_hint.is_empty() {
                eprintln!("change note fingerprint template:{fingerprint_hint}");
            }
        }
    }
    emit_text(args.output.as_deref(), &text)?;
    if let Some(path) = &args.receipt {
        let receipt = allow_report::render_receipt_with_context_and_inventory(
            "diff",
            &findings_for_report,
            &projected_outcomes,
            failed,
            receipt_context,
        );
        crate::report_outputs::write(path, &receipt)?;
    }
    if let (Some(artifact_dir), Some(emit_raw)) = (&args.artifact_dir, &args.emit) {
        // The identical mistake on `check` exits 2 with a typed Usage error
        // (#4505): route bad --emit values through the same typed path.
        // (#4592: the collision guard runs before the report/receipt writes,
        // so a refusal writes no new outputs beside the live policy.)
        // The parse is deliberately late: the router's usage-failure contract
        // requires the evaluation flow's route outputs (the report, the
        // receipt, the sidecar) to exist before the failure lands. The
        // sidecar itself is safe either way — the CLI error path writes an
        // error-classified summary for any failure (#4393) — but the parse
        // must not preempt the flow that produces the rest.
        let formats = artifact_emit::parse_emit_formats(emit_raw).map_err(|error| {
            CargoAllowError::with_kind(allow_core::CargoAllowErrorKind::Usage, error)
        })?;
        let emit_ctx = artifact_emit::ArtifactEmitContext {
            command: "diff",
            findings: &findings_for_report,
            outcomes: &projected_outcomes,
            failed,
            guidance,
            report_context: &receipt_context,
            receipt_context: Some(&receipt_context),
        };
        let artifacts = artifact_emit::emit_artifact_set(
            artifact_dir,
            &artifact_emit::EmitConfig {
                operation: "diff",
                formats: &formats,
                result_class: if failed {
                    allow_report::EvaluationResultClassV2::Blocking
                } else {
                    allow_report::EvaluationResultClassV2::Passed
                },
                blocking: failed,
                resolved_config_identity: &report_inventory_facts
                    .policy_digest_text()
                    .unwrap_or_default(),
                source_subject: &format!("diff:{}", args.base.as_deref().unwrap_or("HEAD")),
                // Diff has no mode; the base revision is recorded in
                // source_subject, not here (#4597).
                mode: None,
            },
            &emit_ctx,
        )
        .map_err(|error| {
            CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Artifact,
                format!("artifact emit: {error}"),
            )
        })?;
        // Validate the emitted set like check does (#4526): a parser-accepted
        // format whose render fails (for example `--emit human`) must fail
        // the invocation, not exit 0 with a RenderFailed manifest.
        let validation = artifacts.validate();
        if !matches!(
            validation.result,
            allow_report::EvaluationArtifactSetResultV2::Complete
                | allow_report::EvaluationArtifactSetResultV2::SemanticNonGreen
        ) {
            let details = validation
                .gaps
                .into_iter()
                .chain(
                    artifacts
                        .artifacts
                        .iter()
                        .flat_map(|artifact| artifact.render_errors.iter().cloned()),
                )
                .collect::<Vec<_>>();
            let error = CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Artifact,
                format!(
                    "artifact emit {:?}: {}",
                    validation.result,
                    details.join("; ")
                ),
            );
            if artifacts
                .artifacts
                .iter()
                .any(|artifact| !artifact.render_errors.is_empty())
            {
                // RenderFailure details name the format-level remedy (drop the
                // failing format or use its dedicated command); type it so the
                // Next line doesn't fall back to the generic output-path hint
                // (#4526/#4503-class).
                return Err(error.with_next_step(
                    "drop the failing format from --emit (or use that format's dedicated command), then retry.",
                ));
            }
            // Non-render failures (for example InstrumentFailure structural
            // gaps) cannot be fixed by dropping a format; point at the
            // manifest's reported gaps instead (#4551).
            return Err(error.with_next_step(
                "inspect the failing gaps recorded in the artifact-set manifest, resolve the reported condition, then retry.",
            ));
        }
    }
    if failed {
        process::exit(1);
    }
    Ok(())
}

fn report_revision_read_warnings(side: &str, scan: &allow_diff::RevisionScanResult) {
    for status in &scan.rust_file_statuses {
        if let allow_rust::RustFileScanOutcome::Skipped { reason } = &status.outcome {
            eprintln!(
                "warning: {side} revision {} skipped `{}` (read error: {reason})",
                scan.revision.commit,
                normalize_path(&status.path),
            );
        }
    }
}

fn diff_summary(
    root: &Path,
    base: &str,
    head: Option<&str>,
    result_class: allow_diff::DiffResultClass,
    current_failures: usize,
    failed: bool,
    selection: crate::core_command_summary::DiffSelection<'_>,
) -> CargoAllowResult<crate::core_command_summary::CoreCommandSummaryV1> {
    use effortless_repo_protocol::{CompletenessV1, CurrentnessV1, ResultClassV1};
    let (result_class_v1, completeness, currentness) = match result_class {
        allow_diff::DiffResultClass::Complete => (
            ResultClassV1::Completed,
            CompletenessV1::Complete,
            CurrentnessV1::Current,
        ),
        allow_diff::DiffResultClass::StaleInput => (
            ResultClassV1::StaleInput,
            CompletenessV1::Unknown,
            CurrentnessV1::Stale,
        ),
        allow_diff::DiffResultClass::Unsupported => (
            ResultClassV1::Unsupported,
            CompletenessV1::Unknown,
            CurrentnessV1::PartialOrUnavailable,
        ),
        allow_diff::DiffResultClass::InstrumentFailure => (
            ResultClassV1::InstrumentFailure,
            CompletenessV1::Unknown,
            CurrentnessV1::PartialOrUnavailable,
        ),
        allow_diff::DiffResultClass::BasePartial
        | allow_diff::DiffResultClass::HeadPartial
        | allow_diff::DiffResultClass::BothPartial => (
            ResultClassV1::PartialData,
            CompletenessV1::Partial,
            CurrentnessV1::PartialOrUnavailable,
        ),
    };
    crate::core_command_summary::core_command_summary_from_diff(
        crate::core_command_summary::DiffSummaryFactsV1 {
            repository_identity: "local-repository:current".to_string(),
            portable_identity: format!("diff:{base}:{}", head.unwrap_or("current-worktree")),
            root_path: root,
            selection,
            base: base.to_string(),
            head: head.map(str::to_string),
            result_class: result_class_v1,
            completeness,
            currentness,
            current_failures,
            failed,
        },
    )
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to build diff command summary: {error}"),
        )
    })
}

fn load_current_world(args: &DiffArgs) -> CargoAllowResult<CurrentWorld> {
    let (context, selected_policy_path) = load_read_only_world_with_selected_policy(
        args.root.root.as_deref(),
        args.config.as_deref(),
        true,
        args.kind.as_deref(),
        args.include_untracked,
        EvidenceValidationMode::ReportOnly,
    )?;
    Ok(CurrentWorld {
        root: context.root,
        selected_policy_path,
        federation: crate::federation_report::FederationGate::from_evaluation(&context.federation),
        cfg: context.cfg,
        findings: context.findings,
        inventory_facts: context.inventory_facts,
    })
}

fn current_world_loaded(current_world: &Option<CurrentWorld>) -> CargoAllowResult<&CurrentWorld> {
    current_world.as_ref().ok_or_else(|| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "internal error: current diff world was not loaded",
        )
    })
}

fn resolve_diff_root(explicit_root: Option<&Path>) -> CargoAllowResult<PathBuf> {
    let cwd = current_dir()?;
    resolve_source_tree_root(explicit_root, cwd)
}

/// Auto-detect the merge-base of HEAD and its upstream branch (@{u}).
/// Returns Ok(None) if no upstream is configured (detached HEAD, no @{u}).
/// Returns Err if git cannot be spawned (e.g. not on PATH).
fn auto_detect_merge_base(root: &Path) -> CargoAllowResult<Option<String>> {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .arg("merge-base")
        .arg("HEAD")
        .arg("@{u}")
        .output()
        .map_err(|e| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Inventory,
                format!("failed to run git merge-base: {e}"),
            )
        })?;
    if !output.status.success() {
        return Ok(None);
    }
    let oid = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if oid.is_empty() {
        Ok(None)
    } else {
        Ok(Some(oid))
    }
}

fn git_relative_config_path_for_diff(
    root: &Path,
    config: Option<&Path>,
    base: &str,
    head: Option<&str>,
    selected_policy_path: Option<&Path>,
) -> CargoAllowResult<PathBuf> {
    if head.is_none() {
        let selected = selected_policy_path.ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::InvalidConfig,
                "current policy selection did not provide a policy path",
            )
        })?;
        assert_path_within_root(root, selected)?;
        return git_relative_selected_config_path(root, selected);
    }
    let head = head.unwrap_or(base);
    if let Some(config) = config {
        let path = explicit_diff_config_path(root, config)?;
        if revision_has_config(root, head, &path)? || revision_has_config(root, base, &path)? {
            return Ok(path);
        }
        let label = match path.to_str() {
            Some(name) if !name.contains(char::is_control) => name.to_owned(),
            _ => format!("{path:?}"),
        };
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!("policy config {label} not found in compared revisions"),
        ));
    }
    for candidate in default_diff_policy_paths() {
        let candidate = PathBuf::from(candidate);
        if revision_has_config(root, head, &candidate)? {
            return Ok(candidate);
        }
    }
    for candidate in default_diff_policy_paths() {
        let candidate = PathBuf::from(candidate);
        if revision_has_config(root, base, &candidate)? {
            return Ok(candidate);
        }
    }
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::InvalidConfig,
        "no policy config found in compared revisions; pass --config",
    ))
}

fn default_diff_policy_paths() -> [&'static str; 4] {
    [
        "policy/cargo-allow.toml",
        "policy/allow.toml",
        ".cargo/allow.toml",
        "allow.toml",
    ]
}

fn explicit_diff_config_path(root: &Path, config: &Path) -> CargoAllowResult<PathBuf> {
    crate::policy_config::require_ledger_filename(config, "--config")?;
    if config.is_absolute() {
        return git_relative_config_path(root, Some(config));
    }
    let text = config.to_string_lossy().replace('\\', "/");
    if text.trim().is_empty() || text.trim() != text {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "explicit --config path must be source-tree-relative",
        ));
    }
    if text.starts_with('/') || text.contains(':') || text.split('/').any(|part| part == "..") {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "explicit --config path must stay inside the source tree",
        ));
    }
    // Git looks up the actual tree entry. Collapse redundant separators
    // and "." components without rewriting Unicode, native bytes or a
    // literal Unix backslash into the name of a different policy.
    Ok(config
        .components()
        .filter(|part| *part != std::path::Component::CurDir)
        .collect())
}

fn revision_has_config(root: &Path, revision: &str, path: &Path) -> CargoAllowResult<bool> {
    allow_diff::read_file_at_revision(root, revision, path).map(|text| text.is_some())
}

fn policy_changes_for_diff(
    base_cfg: Option<AllowConfig>,
    head_cfg: &AllowConfig,
    kind_filter: Option<&str>,
) -> CargoAllowResult<Vec<allow_diff::PolicyChange>> {
    let base_cfg = base_cfg.unwrap_or_else(AllowConfig::empty);
    let base_cfg = report_config(&base_cfg, kind_filter)?;
    let head_cfg = report_config(head_cfg, kind_filter)?;
    Ok(allow_diff::policy_changes(&base_cfg, &head_cfg))
}

fn promote_broken_added_local_reference_policy_changes(
    root: &Path,
    head_files: Option<&BTreeSet<String>>,
    head_cfg: &AllowConfig,
    changes: &mut [allow_diff::PolicyChange],
) -> CargoAllowResult<()> {
    for change in changes {
        let Some(reference_kind) = AddedLocalReferenceKind::from_policy_change_kind(change.kind)
        else {
            continue;
        };
        if change.severity.fails() {
            continue;
        }
        let Some(evidence) = change.evidence.as_ref() else {
            continue;
        };
        let Some(message) = added_reference_broken_local_link_message(
            root,
            head_files,
            head_cfg,
            &change.allow_id,
            &evidence.added,
            reference_kind,
        ) else {
            continue;
        };
        change.severity = allow_diff::PolicyChangeSeverity::Fail;
        change.message = format!("{} {message}", change.allow_id);
    }
    Ok(())
}

fn added_reference_broken_local_link_message(
    root: &Path,
    head_files: Option<&BTreeSet<String>>,
    head_cfg: &AllowConfig,
    allow_id: &str,
    added: &[String],
    reference_kind: AddedLocalReferenceKind,
) -> Option<&'static str> {
    if let Some(head_files) = head_files {
        return added
            .iter()
            .filter_map(|reference| local_evidence_reference(reference))
            .find_map(|reference| {
                reference.broken_message_in_revision(head_files, reference_kind)
            });
    }
    let entry = head_cfg.allow.iter().find(|entry| entry.id == allow_id)?;
    let diagnostics = match reference_kind {
        AddedLocalReferenceKind::Evidence => {
            allow_policy::evidence_reference_diagnostics(root, entry)
        }
        AddedLocalReferenceKind::Link => {
            let mut entry = entry.clone();
            entry.evidence = added.to_vec();
            allow_policy::evidence_reference_diagnostics(root, &entry)
        }
    };
    diagnostics.iter().find_map(|diagnostic| {
        (added.iter().any(|item| item == &diagnostic.raw)
            && diagnostic.status.is_broken_local_link())
        .then_some(reference_kind.broken_message())
    })
}

fn evidence_summary_for_diff(
    root: &Path,
    head_files: Option<&BTreeSet<String>>,
    cfg: &AllowConfig,
    outcomes: &[MatchOutcome],
) -> EvidenceReportSummary {
    let mut evidence = EvidenceReportSummary::from_policy(root, cfg, outcomes);
    if let Some(head_files) = head_files {
        evidence.broken_evidence_links = broken_local_reference_count_in_files(head_files, cfg);
    }
    evidence
}

fn broken_local_reference_count_in_files(
    head_files: &BTreeSet<String>,
    cfg: &AllowConfig,
) -> usize {
    cfg.allow
        .iter()
        .flat_map(|entry| entry.evidence.iter().chain(entry.links.iter()))
        .filter_map(|reference| local_evidence_reference(reference))
        .filter(|reference| reference.is_broken_in_revision(head_files))
        .count()
}

fn source_tree_files_at_revision(
    root: &Path,
    revision: &str,
) -> CargoAllowResult<BTreeSet<String>> {
    Ok(allow_diff::git_tracked_files_at_revision(root, revision)?
        .into_iter()
        .map(normalize_path)
        .collect())
}

fn source_tree_file_count_at_revision(
    root: &Path,
    revision: &str,
    cfg: &AllowConfig,
) -> CargoAllowResult<usize> {
    Ok(allow_diff::git_tracked_files_at_revision(root, revision)?
        .into_iter()
        .filter(|path| !source_tree_path_is_ignored(path, &cfg.workspace.ignored))
        .count())
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LocalEvidenceReference {
    SourceTreePath(String),
    InvalidLocalPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AddedLocalReferenceKind {
    Evidence,
    Link,
}

impl AddedLocalReferenceKind {
    fn from_policy_change_kind(kind: allow_diff::PolicyChangeKind) -> Option<Self> {
        match kind {
            allow_diff::PolicyChangeKind::EvidenceAdded => Some(Self::Evidence),
            allow_diff::PolicyChangeKind::LinkAdded => Some(Self::Link),
            _ => None,
        }
    }

    fn inventory_message(self) -> &'static str {
        match self {
            Self::Evidence => "local evidence added outside compared source-tree inventory",
            Self::Link => "local link added outside compared source-tree inventory",
        }
    }

    fn broken_message(self) -> &'static str {
        match self {
            Self::Evidence => "broken local evidence added",
            Self::Link => "broken local link added",
        }
    }
}

impl LocalEvidenceReference {
    fn is_broken_in_revision(&self, head_files: &BTreeSet<String>) -> bool {
        self.broken_message_in_revision(head_files, AddedLocalReferenceKind::Evidence)
            .is_some()
    }

    fn broken_message_in_revision(
        &self,
        head_files: &BTreeSet<String>,
        reference_kind: AddedLocalReferenceKind,
    ) -> Option<&'static str> {
        match self {
            Self::SourceTreePath(target) if !head_files.contains(target) => {
                Some(reference_kind.inventory_message())
            }
            Self::SourceTreePath(_) => None,
            Self::InvalidLocalPath => Some(reference_kind.broken_message()),
        }
    }
}

fn local_evidence_reference(reference: &str) -> Option<LocalEvidenceReference> {
    let (prefix, target) = reference.split_once(':')?;
    let prefix = prefix.trim();
    if !allow_policy::local_file_evidence_prefixes().any(|known| known == prefix) {
        return None;
    }
    let target = target.trim().replace('\\', "/");
    if target.is_empty()
        || target.starts_with('/')
        || target.contains(':')
        || target.split('/').any(|part| part == "." || part == "..")
        || target.chars().any(|ch| matches!(ch, '*' | '?'))
    {
        return Some(LocalEvidenceReference::InvalidLocalPath);
    }
    Some(LocalEvidenceReference::SourceTreePath(normalize_path(
        target,
    )))
}

/// Read only direct TOML children, from one source. Explicit comparisons
/// use the scan's resolved commit even if a branch moves after the scan.
fn is_change_note(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "toml")
}

fn note_input_error(message: String) -> CargoAllowError {
    CargoAllowError::with_kind(CargoAllowErrorKind::Inventory, message)
        .with_next_step("check --revisions-dir and provide readable regular .toml files")
}

fn visit_change_notes(
    root: &Path,
    revisions_dir: &Path,
    head: Option<&allow_diff::RevisionScanResult>,
    mut visit: impl FnMut(&Path, &str) -> CargoAllowResult<()>,
) -> CargoAllowResult<()> {
    use std::path::Component;

    if let Some(scan) = head {
        // Lexical selection only. A directory present at the selected head
        // need not exist (or even be a directory) in the caller's checkout.
        let relative = revisions_dir.strip_prefix(root).unwrap_or(revisions_dir);
        let mut directory = PathBuf::new();
        for component in relative.components() {
            match component {
                Component::CurDir => {}
                Component::Normal(name) => directory.push(name),
                _ => {
                    return Err(CargoAllowError::with_kind(
                        CargoAllowErrorKind::Usage,
                        "--revisions-dir with --head must be inside the repository and contain no parent components",
                    )
                    .with_next_step("use a repository-relative directory in the selected commit, such as .allow/revisions"));
                }
            }
        }
        return scan.visit_regular_files(
            root,
            |path| path.parent() == Some(directory.as_path()) && is_change_note(path),
            visit,
        );
    }

    visit_local_note_paths(&root.join(revisions_dir), |path| {
        // A size cap alone cannot bound opening a named pipe. Preserve
        // local links to regular files while rejecting special targets.
        let metadata = fs::metadata(path)
            .map_err(|error| note_input_error(format!("inspect {}: {error}", path.display())))?;
        if !metadata.is_file() {
            return Err(note_input_error(format!(
                "read revision note {}: expected a regular file",
                path.display()
            )));
        }
        let text = read_text_file_capped(path)
            .map_err(|error| note_input_error(format!("read {}: {error}", path.display())))?;
        visit(path, &text)
    })
}

/// The CLI reserves report destinations before dispatch. Protect the same
/// local inputs a comparison will read, including links and untracked drafts.
pub(crate) fn visit_local_note_paths(
    dir: &Path,
    mut visit: impl FnMut(&Path) -> CargoAllowResult<()>,
) -> CargoAllowResult<()> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => {
            // A missing directory means there are no local notes. A
            // dangling link or a file at that path is an input error.
            if error.kind() == std::io::ErrorKind::NotFound
                && fs::symlink_metadata(dir)
                    .is_err_and(|meta| meta.kind() == std::io::ErrorKind::NotFound)
            {
                return Ok(());
            }
            return Err(note_input_error(format!(
                "read revisions dir {}: {error}",
                dir.display()
            )));
        }
    };
    for entry in entries {
        let path = entry
            .map_err(|error| note_input_error(format!("read entry in {}: {error}", dir.display())))?
            .path();
        if is_change_note(&path) {
            visit(&path)?;
        }
    }
    Ok(())
}

/// Check whether every weakening policy edit (`severity == Fail` or `Review`)
/// has a matching revision note in `revisions_dir`. Returns the list of missing
/// notes (empty when all are covered or the flag is not set).
///
/// A revision note is a `.toml` file in `revisions_dir` containing at least:
/// ```toml
/// [[records]]
/// allow_ids = ["allow-0001"]
/// change_kinds = ["scope_broadened"]
/// before_fingerprint = "sha256:v1:..."
/// after_fingerprint = "sha256:v1:..."
/// ```
/// Matching is structural on `(allow_id, change_kind, before_fingerprint,
/// after_fingerprint)` for retained entries. A note covers a change if the
/// change's identity and transition are both exact. Added entries have no
/// before fingerprint and still require the exact after fingerprint.
fn check_change_notes(
    root: &std::path::Path,
    revisions_dir: &std::path::Path,
    head: Option<&allow_diff::RevisionScanResult>,
    base_cfg: &AllowConfig,
    head_cfg: &AllowConfig,
    policy_changes: &[allow_diff::PolicyChange],
) -> CargoAllowResult<Vec<MissingChangeNote>> {
    let mut missing = Vec::new();
    for change in policy_changes {
        if !matches!(
            change.severity,
            allow_diff::PolicyChangeSeverity::Fail | allow_diff::PolicyChangeSeverity::Review
        ) {
            continue;
        }
        let kind_str = change.kind.as_str();
        let before_fingerprint = base_cfg
            .allow
            .iter()
            .find(|entry| entry.id == change.allow_id)
            .map(allow_core::allow_entry_content_fingerprint);
        let after_fingerprint = head_cfg
            .allow
            .iter()
            .find(|entry| entry.id == change.allow_id)
            .map(allow_core::allow_entry_content_fingerprint);
        missing.push(MissingChangeNote {
            allow_id: change.allow_id.clone(),
            change_kind: kind_str.to_string(),
            severity: change.severity.as_str().to_string(),
            before_fingerprint,
            after_fingerprint,
        });
    }
    // A read or syntax error interrupts matching. Show a bounded sample of
    // what the comparison requires, without claiming those notes are absent
    // or depending on the order in which the directory was read.
    let required = missing.len();
    let preview = missing.iter().take(3).cloned().collect::<Vec<_>>();
    // Only retain outstanding obligations. Avoid expanding every note into
    // a cross-product of IDs and kinds or retaining unrelated note content.
    visit_change_notes(root, revisions_dir, head, |path, text| {
        let table: toml::Table = toml::from_str(text).map_err(|error| {
            let next = if head.is_some() {
                "fix the revision note TOML, commit it and retry with that commit as --head"
            } else {
                "fix the revision note TOML and retry the comparison"
            };
            CargoAllowError::with_kind(
                CargoAllowErrorKind::InvalidConfig,
                format!("parse revision note {}: {error}", path.display()),
            )
            .with_next_step(next)
        })?;
        if let Some(records) = table.get("records").and_then(toml::Value::as_array) {
            missing.retain(|note| !records.iter().any(|record| note_covers(record, note)));
        }
        Ok(())
    })
    .map_err(|error| {
        if preview.is_empty()
            || !matches!(
                error.kind(),
                CargoAllowErrorKind::Inventory | CargoAllowErrorKind::InvalidConfig
            )
        {
            return error;
        }
        let mut context = format!(
            "\nPolicy changes requiring revision notes ({} of {required})",
            preview.len()
        );
        for note in preview {
            context.push_str(&format!(
                "\n  allow_id={:?} change_kind={:?}{}",
                note.allow_id,
                note.change_kind,
                format_fingerprint_hint(
                    note.before_fingerprint.as_deref(),
                    note.after_fingerprint.as_deref()
                ),
            ));
        }
        error.with_message_suffix(context)
    })?;
    Ok(missing)
}

fn note_covers(record: &toml::Value, note: &MissingChangeNote) -> bool {
    let contains = |field: &str, target: &str| {
        record
            .get(field)
            .and_then(toml::Value::as_array)
            .is_some_and(|items| items.iter().any(|item| item.as_str() == Some(target)))
    };
    let matches = |field: &str, expected: Option<&str>| match (record.get(field), expected) {
        (None, None) => true,
        (Some(actual), Some(expected)) => actual.as_str() == Some(expected),
        _ => false,
    };
    contains("allow_ids", &note.allow_id)
        && contains("change_kinds", &note.change_kind)
        && matches("before_fingerprint", note.before_fingerprint.as_deref())
        && matches("after_fingerprint", note.after_fingerprint.as_deref())
}

fn format_fingerprint_hint(before: Option<&str>, after: Option<&str>) -> String {
    let mut hint = String::new();
    if let Some(before) = before {
        hint.push_str(&format!(" before_fingerprint=\"{before}\""));
    }
    if let Some(after) = after {
        hint.push_str(&format!(" after_fingerprint=\"{after}\""));
    }
    hint
}

fn write_change_note_template(
    root: &Path,
    template_path: &Path,
    missing: &[MissingChangeNote],
) -> CargoAllowResult<()> {
    if missing.is_empty() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "cannot write a change-note template when no note is required",
        ));
    }
    if template_path.is_absolute()
        || template_path
            .components()
            .any(|component| matches!(component, std::path::Component::ParentDir))
    {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "change-note template path must be repository-relative",
        ));
    }

    let destination = root.join(template_path);
    if destination.exists() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!(
                "change-note template already exists: {}",
                destination.display()
            ),
        ));
    }
    let mut contents = String::from(
        "# Generated starter only. Author and review the exact transition before merge.\n\n",
    );
    for note in missing {
        contents.push_str("[[records]]\n");
        contents.push_str(&format!("allow_ids = [\"{}\"]\n", note.allow_id));
        contents.push_str(&format!("change_kinds = [\"{}\"]\n", note.change_kind));
        if let Some(before) = note.before_fingerprint.as_deref() {
            contents.push_str(&format!("before_fingerprint = \"{before}\"\n"));
        }
        if let Some(after) = note.after_fingerprint.as_deref() {
            contents.push_str(&format!("after_fingerprint = \"{after}\"\n"));
        }
        contents.push('\n');
    }

    crate::report_outputs::create(&destination, &contents)
}

#[cfg(test)]
#[path = "diff_config_tests.rs"]
mod config_tests;
#[cfg(test)]
#[path = "diff_json_tests.rs"]
mod json_tests;
#[cfg(test)]
#[path = "diff_markdown_tests.rs"]
mod markdown_tests;
#[cfg(test)]
#[path = "diff_policy_filter_tests.rs"]
mod policy_filter_tests;

#[cfg(test)]
mod summary_tests {
    use std::path::Path;

    use super::{diff_summary, git_relative_config_path_for_diff};
    use allow_diff::DiffResultClass;
    use effortless_repo_protocol::ResultClassV1;

    #[test]
    fn diff_summary_preserves_each_revision_result_class() -> Result<(), String> {
        for (result_class, expected) in [
            (DiffResultClass::Complete, ResultClassV1::Findings),
            (DiffResultClass::BasePartial, ResultClassV1::PartialData),
            (DiffResultClass::HeadPartial, ResultClassV1::PartialData),
            (DiffResultClass::BothPartial, ResultClassV1::PartialData),
            (DiffResultClass::StaleInput, ResultClassV1::StaleInput),
            (DiffResultClass::Unsupported, ResultClassV1::Unsupported),
            (
                DiffResultClass::InstrumentFailure,
                ResultClassV1::InstrumentFailure,
            ),
        ] {
            let summary = diff_summary(
                Path::new("F:/fixture-root"),
                "base",
                Some("head"),
                result_class,
                1,
                true,
                Default::default(),
            )
            .map_err(|error| error.to_string())?;
            if summary.result_class != expected {
                return Err(format!(
                    "{result_class:?} mapped to {:?}, expected {expected:?}",
                    summary.result_class
                ));
            }
            if summary.posture != crate::core_command_summary::CoreCommandPostureV1::Blocking {
                return Err(format!("{result_class:?} must remain blocking"));
            }
        }
        let clean = diff_summary(
            Path::new("F:/fixture-root"),
            "base",
            Some("head"),
            DiffResultClass::Complete,
            0,
            false,
            Default::default(),
        )
        .map_err(|error| error.to_string())?;
        if clean.result_class != ResultClassV1::Completed
            || clean.posture != crate::core_command_summary::CoreCommandPostureV1::Satisfied
        {
            return Err("complete clean diff must be satisfied".to_string());
        }
        Ok(())
    }

    #[test]
    fn explicit_revision_config_keeps_native_filename_bytes() -> Result<(), String> {
        let verify = |name: &std::ffi::OsStr| -> Result<(), String> {
            let config = Path::new("./policy//").join(name);
            let path = super::explicit_diff_config_path(Path::new("."), &config)
                .map_err(|error| error.to_string())?;
            if path.as_os_str() != Path::new("policy").join(name).as_os_str() {
                return Err(format!("changed Git policy name {config:?} to {path:?}"));
            }
            Ok(())
        };
        verify("cafe\u{301}.toml".as_ref())?;
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            verify(r"team\ledger.toml".as_ref())?;
            verify(std::ffi::OsStr::from_bytes(b"team-\xff.toml"))?;
        }
        Ok(())
    }

    #[test]
    fn current_diff_reuses_selected_policy_path_without_reselection() -> Result<(), String> {
        let root = std::env::current_dir().map_err(|error| error.to_string())?;
        let selected = root.join("Cargo.toml");
        let path = git_relative_config_path_for_diff(&root, None, "base", None, Some(&selected))
            .map_err(|error| error.to_string())?;
        let expected = std::path::Path::new("Cargo.toml");
        if path != expected {
            return Err(format!("expected selected path {expected:?}, got {path:?}"));
        }
        let explicit = git_relative_config_path_for_diff(
            &root,
            Some(std::path::Path::new("policy/other.toml")),
            "base",
            None,
            Some(&selected),
        )
        .map_err(|error| error.to_string())?;
        if explicit != expected {
            return Err(format!(
                "explicit current config must reuse selected path {expected:?}, got {explicit:?}"
            ));
        }
        let external = root
            .parent()
            .ok_or_else(|| "repository root has no parent".to_string())?
            .join("outside-policy.toml");
        if git_relative_config_path_for_diff(&root, None, "base", None, Some(&external)).is_ok() {
            return Err("external selected policy path must be rejected".to_string());
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn current_diff_uses_tracked_target_for_selected_policy_symlink() -> Result<(), String> {
        use std::fs;
        use std::os::unix::fs::symlink;

        let root =
            std::env::temp_dir().join(format!("cargo-allow-diff-symlink-{}", std::process::id()));
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let target = root.join("target.toml");
        let link = root.join("selected.toml");
        fs::write(&target, "[allow]\n").map_err(|error| error.to_string())?;
        symlink(&target, &link).map_err(|error| error.to_string())?;

        let relative = git_relative_config_path_for_diff(&root, None, "base", None, Some(&link))
            .map_err(|error| error.to_string())?;
        fs::remove_dir_all(&root).map_err(|error| error.to_string())?;
        if relative != std::path::Path::new("target.toml") {
            return Err(format!("expected canonical target path, got {relative:?}"));
        }
        Ok(())
    }
}
