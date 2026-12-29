use crate::audit_remediation::audit_remediation_items;
use crate::evidence_repair::{
    BROKEN_EVIDENCE_LINK_COMMAND, WEAK_EVIDENCE_REFERENCE_COMMAND, evidence_repair_queues,
};
use crate::non_rust::{render_non_rust_human, render_non_rust_markdown};
use crate::text::markdown_inline_code;
use crate::{
    AUDIT_REVIEW_QUEUE_STATUSES, CLAIM_BOUNDARY_TEXT, ReportContext, ReviewSignals,
    STATUS_COUNT_ORDER, Summary, baseline_debt_count, broken_evidence_link_count,
    policy_missing_evidence_count, render_source_inventory_human, render_source_inventory_markdown,
    weak_evidence_reference_count,
};
use allow_core::{Finding, MatchOutcome, MatchStatus, json_escape};

const HUMAN_NON_MATCHED_OUTCOME_LIMIT: usize = 80;
pub(crate) const REPORT_NON_MATCHED_OUTCOME_LIMIT: usize = 100;
const AUDIT_REVIEW_QUEUE_LIMIT: usize = 20;
const EXAMPLE_SCOPE: &str =
    "\nRun examples from the repo root. Keep --config and --include-untracked if used.\n";
const NEW_FINDING_HINT: &str =
    "To inspect a new finding, pass its --kind, --path and --line to cargo-allow why.";

pub fn render_human(
    command: &str,
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    failed: bool,
) -> String {
    render_human_with_context(
        command,
        findings,
        outcomes,
        failed,
        ReportContext::default(),
    )
}

pub fn render_human_with_context(
    command: &str,
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    failed: bool,
    context: ReportContext<'_>,
) -> String {
    render_human_with_guidance(
        command,
        findings,
        outcomes,
        failed,
        context,
        crate::ReportGuidance::default(),
    )
}

/// Render human output using the observed gate failures and selected next step.
pub fn render_human_with_guidance(
    command: &str,
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    failed: bool,
    context: ReportContext<'_>,
    guidance: crate::ReportGuidance<'_>,
) -> String {
    let summary = Summary::from_outcomes(outcomes);
    let mut out = String::new();
    out.push_str(&format!("cargo-allow {command}\n\n"));
    out.push_str(&format!("Findings scanned: {}\n", findings.len()));
    out.push_str(&format!(
        "Inventory: {}/{} via {}{}\n",
        context.inventory.scope,
        context.inventory.scanner,
        context.inventory.source,
        inventory_files_suffix(context)
    ));
    if let Some(root) = context.inventory.root {
        out.push_str(&format!(
            "Source tree root: {}\n",
            crate::sanitize_terminal_text(root)
        ));
    }
    append_empty_git_tracked_warning_human(context, &mut out);
    for status in STATUS_COUNT_ORDER {
        let count = summary.count(status);
        if count > 0 {
            // Pad before styling: escape sequences have no display width, so
            // colouring first would break column alignment.
            let label = format!("{:24}", status.as_str());
            out.push_str(&format!(
                "  {} {}\n",
                style_status(context.style, status, &label),
                count
            ));
        }
    }
    for (name, count) in policy_context_count_rows(&summary, context) {
        out.push_str(&format!("  {name:24} {count}\n"));
    }
    if outcomes.is_empty() {
        out.push_str("  no outcomes\n");
    }
    if context.rust_files_skipped > 0 {
        out.push_str(&format!(
            "  warning: {} rust source file{} skipped (oversized, binary, or unreadable); \
             check --mode no-new fails closed when files are skipped\n",
            context.rust_files_skipped,
            if context.rust_files_skipped == 1 {
                ""
            } else {
                "s"
            }
        ));
    }
    if command == "audit" {
        render_source_inventory_human(findings, outcomes, &mut out);
        render_audit_summary_human(
            &summary,
            outcomes,
            context,
            guidance.next_step.is_none(),
            &mut out,
        );
    }
    render_non_rust_human(findings, outcomes, context.style, &mut out);
    if let Some(legacy) = context.legacy_compatibility_for(command) {
        legacy.push_human(&mut out);
    }
    if command == "check" && context.inventory.is_staged() {
        out.push_str(&format!("\n{}\n", crate::contracts::STAGED_REVIEW));
    }
    if guidance.next_step.is_none() && context.uses_worktree_roadmap(command) {
        let signals = ReviewSignals::from_summary(&summary, context);
        append_remediation_roadmap_human(&summary, signals, &mut out);
        append_evidence_repair_queues_human(&summary, signals, &mut out);
    }
    out.push('\n');
    // `--quiet` drops advisory outcomes but never the blocking ones: those are
    // the reason the run failed, and hiding them would leave an operator
    // staring at a bare non-zero exit (#2785).
    let quiet = crate::contracts::is_quiet();
    // `audit` already printed every review-queue status under "Audit review
    // queue:". Repeating them verbatim here doubled the length of the report
    // and made the tail look like a second, different set of problems. Keep
    // only the statuses the queue does not carry (`invalid_selector`) so
    // nothing is dropped (#3021).
    let non_matched = outcomes
        .iter()
        .enumerate()
        .filter(|(_, o)| command != "audit" || !AUDIT_REVIEW_QUEUE_STATUSES.contains(&o.status));
    let non_matched_lines = outcome_lines(non_matched, command, failed, quiet, &context, guidance);
    for (status, message, count) in non_matched_lines
        .iter()
        .take(HUMAN_NON_MATCHED_OUTCOME_LIMIT)
    {
        // The message is repository-derived (paths, symbols, reasons). It is
        // sanitized and never wrapped in escapes, so it cannot inject terminal
        // control sequences; only the tool-authored status word is styled.
        out.push_str(&format!(
            "{}: {}{}\n",
            style_status(context.style, *status, status.as_str()),
            crate::style::sanitize_terminal_text(message),
            occurrence_suffix(*count)
        ));
    }
    append_human_omitted_outcome_note(&mut out, non_matched_lines.len());
    if !crate::contracts::is_quiet() {
        out.push('\n');
        out.push_str(CLAIM_BOUNDARY_TEXT);
        out.push('\n');
    }
    if failed {
        let label = match check_failure_reason(&summary, &context, guidance.outcome_failures) {
            Some(reason) => format!("failed ({reason})"),
            None => "failed".to_string(),
        };
        out.push_str(&format!(
            "Result: {}\n",
            context.style.blocking(&context.style.strong(&label))
        ));
    } else {
        let label = crate::contracts::passed_result_label(context.enforcement);
        out.push_str(&format!(
            "Result: {}\n",
            context.style.ok(&context.style.strong(&label))
        ));
    }
    out
}

/// Map a match status to the shared style vocabulary.
///
/// Colour is supplemental: the caller passes the exact text to render, and
/// this only decides which escape wraps it. With styling off the text is
/// returned unchanged, so plain and styled output carry identical words.
fn style_status(style: crate::style::Style, status: MatchStatus, text: &str) -> String {
    style.status(status.as_str(), text)
}

/// Standalone reports have no mode or lane decision. Use the legacy
/// display classes only when the command has not supplied the failing rows.
const BLOCKING_STATUSES: [MatchStatus; 7] = [
    MatchStatus::New,
    MatchStatus::Expired,
    MatchStatus::Ambiguous,
    MatchStatus::InvalidSelector,
    MatchStatus::MissingRequiredField,
    MatchStatus::EvidenceMissing,
    MatchStatus::BaselineDebt,
];

pub(crate) fn blocks_check(status: MatchStatus) -> bool {
    BLOCKING_STATUSES.contains(&status)
}

/// Classify a status rendered as a string.
///
/// The non-Rust file rows carry `status` as `&'static str` (including the
/// synthetic `"unmatched"`, which is not a `MatchStatus`). Routing them back
/// through the same `BLOCKING_STATUSES` decision keeps one vocabulary: a
/// blocking file finding is red in the rows exactly as in the summary counts.
pub(crate) fn blocks_check_str(status: &str) -> bool {
    MatchStatus::ALL
        .iter()
        .find(|candidate| candidate.as_str() == status)
        .is_some_and(|candidate| blocks_check(*candidate))
}

/// Use the gate's effective status for each failed row. Denials,
/// incomplete coverage and registry failures have their own triggers.
pub(crate) fn check_failure_reason(
    summary: &Summary,
    context: &ReportContext<'_>,
    failures: Option<&std::collections::BTreeMap<usize, MatchStatus>>,
) -> Option<String> {
    let mut parts = Vec::new();
    let mut blocking = Summary::default();
    if let Some(rows) = failures {
        for status in rows.values() {
            *blocking.by_status.entry(*status).or_default() += 1;
        }
    }
    for status in STATUS_COUNT_ORDER {
        let count = if failures.is_some() {
            blocking.count(status)
        } else if blocks_check(status) {
            summary.count(status)
        } else {
            0
        };
        if count > 0 {
            parts.push(format!("{count} {}", status.as_str().replace('_', " ")));
        }
    }
    if context.federation_registry_invalid {
        parts.push("federation configuration invalid".to_string());
    }
    if let Some(count) = context
        .blocking_divergence_entries
        .filter(|count| *count > 0)
    {
        let suffix = if count == 1 { "" } else { "s" };
        parts.push(format!("{count} blocking federation divergence{suffix}"));
    }
    let broken = broken_evidence_link_count(*context);
    if failures.is_some() && broken > 0 {
        let suffix = if broken == 1 { "" } else { "s" };
        parts.push(format!("{broken} broken evidence link{suffix}"));
    }
    let denied_classes = context.denied_classes.unwrap_or(&[]);
    if !denied_classes.is_empty() {
        // The deny list promotes advisory count classes to blocking failures,
        // so the label must name them: `--mode audit --deny stale` exits 1
        // even though every blocking count is advisory-only there, and the
        // old label blamed counts that did not trigger the exit.
        parts.push(format!("{}, denied", denied_classes.join(", ")));
    }
    if let Some(reason) = context.partial_coverage_reason {
        // The gate can fail a run with zero blocking outcomes — a skipped,
        // truncated, or alias-skipped input never reaches matching, so no
        // status count explains the exit. Name the coverage cause instead of
        // leaving a bare `failed` (#4677).
        parts.push(format!("partial coverage: {reason}"));
    }
    if parts.is_empty() {
        return None;
    }
    Some(parts.join(", "))
}

fn render_audit_summary_human(
    summary: &Summary,
    outcomes: &[MatchOutcome],
    context: ReportContext<'_>,
    default_guidance: bool,
    out: &mut String,
) {
    let signals = ReviewSignals::from_summary(summary, context);
    let queue = outcomes
        .iter()
        .filter(|outcome| AUDIT_REVIEW_QUEUE_STATUSES.contains(&outcome.status))
        .collect::<Vec<_>>();
    out.push_str("\nAudit summary:\n");
    out.push_str(&format!("  {:24} {}\n", "match_outcomes", summary.total));
    out.push_str(&format!(
        "  {:24} {}\n",
        "review_items", signals.review_items
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "new_unreceipted",
        summary.count(MatchStatus::New)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "expired",
        summary.count(MatchStatus::Expired)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "review_due",
        summary.count(MatchStatus::ReviewDue)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "stale",
        summary.count(MatchStatus::Stale)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "ambiguous",
        summary.count(MatchStatus::Ambiguous)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "invalid_selector",
        summary.count(MatchStatus::InvalidSelector)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "missing_required_field",
        summary.count(MatchStatus::MissingRequiredField)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "evidence_gaps",
        summary.count(MatchStatus::EvidenceMissing)
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "policy_missing_evidence", signals.policy_missing_evidence
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "broken_evidence_links", signals.broken_evidence_links
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "weak_evidence_references", signals.weak_evidence_references
    ));
    out.push_str(&format!(
        "  {:24} {}\n",
        "baseline_debt", signals.baseline_debt
    ));
    if default_guidance {
        out.push_str(EXAMPLE_SCOPE);
        out.push_str(&audit_recommended_next_step(
            summary,
            signals,
            queue.is_empty(),
        ));
        append_audit_remediation_roadmap_human(summary, signals, out);
        append_evidence_repair_queues_human(summary, signals, out);
    }
    let queue_lines = deduped_outcome_lines(queue.iter().map(|o| (o.status, o.message.as_str())));
    if !queue_lines.is_empty() {
        out.push_str("\nAudit review queue:\n");
        for (status, message, count) in queue_lines.iter().take(AUDIT_REVIEW_QUEUE_LIMIT) {
            out.push_str(&format!(
                "  {}: {}{}\n",
                status.as_str(),
                crate::sanitize_terminal_text(message),
                occurrence_suffix(*count)
            ));
        }
        append_human_omitted_review_queue_note(out, queue_lines.len());
    }
}

pub fn render_markdown(
    command: &str,
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    failed: bool,
) -> String {
    render_markdown_with_context(
        command,
        findings,
        outcomes,
        failed,
        ReportContext::default(),
    )
}

pub fn render_markdown_with_context(
    command: &str,
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    failed: bool,
    context: ReportContext<'_>,
) -> String {
    render_markdown_with_guidance(
        command,
        findings,
        outcomes,
        failed,
        context,
        crate::ReportGuidance::default(),
    )
}

/// Render markdown output using the observed gate failures and selected next step.
pub fn render_markdown_with_guidance(
    command: &str,
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    failed: bool,
    context: ReportContext<'_>,
    guidance: crate::ReportGuidance<'_>,
) -> String {
    let summary = Summary::from_outcomes(outcomes);
    let mut out = String::new();
    out.push_str(&format!("# cargo-allow {command}\n\n"));
    out.push_str(&format!(
        "**Result:** {}\n\n",
        if failed {
            match check_failure_reason(&summary, &context, guidance.outcome_failures) {
                Some(reason) => format!("failed ({reason})"),
                None => "failed".to_string(),
            }
        } else {
            crate::contracts::passed_result_label(context.enforcement)
        }
    ));
    out.push_str(&format!("Findings scanned: `{}`\n\n", findings.len()));
    out.push_str(&format!(
        "Inventory: `{}` / `{}` via `{}`{}\n\n",
        json_escape(context.inventory.scope),
        json_escape(context.inventory.scanner),
        json_escape(context.inventory.source),
        inventory_files_markdown_suffix(context)
    ));
    if let Some(root) = context.inventory.root {
        out.push_str(&format!(
            "Source tree root: `{}`\n\n",
            markdown_inline_code(root)
        ));
    }
    append_empty_git_tracked_warning_markdown(context, &mut out);
    out.push_str("| Status | Count |\n|---|---:|\n");
    for status in STATUS_COUNT_ORDER {
        let count = summary.count(status);
        out.push_str(&format!("| `{}` | {} |\n", status.as_str(), count));
    }
    for (name, count) in policy_context_count_rows(&summary, context) {
        out.push_str(&format!("| `{name}` | {count} |\n"));
    }
    if command == "audit" {
        render_source_inventory_markdown(findings, outcomes, &mut out);
        render_audit_summary_markdown(
            &summary,
            outcomes,
            context,
            guidance.next_step.is_none(),
            &mut out,
        );
    } else if command == "check" {
        render_advisory_summary_markdown(&summary, context, &mut out);
    }
    render_non_rust_markdown(findings, outcomes, &mut out);
    if let Some(legacy) = context.legacy_compatibility_for(command) {
        legacy.push_markdown(&mut out);
    }
    if command == "check" && context.inventory.is_staged() {
        out.push_str(&format!("\n{}\n", crate::contracts::STAGED_REVIEW));
    }
    if let Some(step) = guidance.next_step {
        // Indentation keeps quotes, pipes and backticks in the argv literal.
        out.push_str("\n### Next step\n\n");
        for line in step.lines() {
            out.push_str(&format!("    {line}\n"));
        }
    } else if context.uses_worktree_roadmap(command) {
        let signals = ReviewSignals::from_summary(&summary, context);
        append_remediation_roadmap_markdown(&summary, signals, &mut out);
        append_evidence_repair_queues_markdown(&summary, signals, &mut out);
    }
    let non_matched_lines = outcome_lines(
        outcomes.iter().enumerate(),
        command,
        failed,
        false,
        &context,
        guidance,
    );
    if !non_matched_lines.is_empty() {
        out.push_str("\n## Non-matched outcomes\n\n");
        for (status, message, count) in non_matched_lines
            .iter()
            .take(REPORT_NON_MATCHED_OUTCOME_LIMIT)
        {
            out.push_str(&format!(
                "- `{}`: {}{}\n",
                status.as_str(),
                crate::sanitize_terminal_text(message),
                occurrence_suffix(*count)
            ));
        }
        append_markdown_omitted_outcome_note(&mut out, non_matched_lines.len());
    }
    out.push_str("\n> ");
    out.push_str(CLAIM_BOUNDARY_TEXT);
    out.push('\n');
    out
}

fn append_human_omitted_outcome_note(out: &mut String, outcome_count: usize) {
    if outcome_count > HUMAN_NON_MATCHED_OUTCOME_LIMIT {
        let omitted = outcome_count - HUMAN_NON_MATCHED_OUTCOME_LIMIT;
        let plural = if omitted == 1 { "" } else { "s" };
        out.push_str(&format!(
            "... {omitted} additional non-matched outcome{plural} omitted from this listing\n"
        ));
    }
}

fn append_markdown_omitted_outcome_note(out: &mut String, outcome_count: usize) {
    if outcome_count > REPORT_NON_MATCHED_OUTCOME_LIMIT {
        let omitted = outcome_count - REPORT_NON_MATCHED_OUTCOME_LIMIT;
        let plural = if omitted == 1 { "" } else { "s" };
        out.push_str(&format!(
            "\n{omitted} additional non-matched outcome{plural} omitted from this listing.\n"
        ));
    }
}

fn render_advisory_summary_markdown(
    summary: &Summary,
    context: ReportContext<'_>,
    out: &mut String,
) {
    let signals = ReviewSignals::from_summary(summary, context);
    out.push_str("\n## Advisory counts\n\n");
    out.push_str("| Signal | Count |\n|---|---:|\n");
    out.push_str(&format!("| Review items | {} |\n", signals.review_items));
    out.push_str(&format!(
        "| New unreceipted | {} |\n",
        summary.count(MatchStatus::New)
    ));
    out.push_str(&format!(
        "| Expired | {} |\n",
        summary.count(MatchStatus::Expired)
    ));
    out.push_str(&format!(
        "| Review due | {} |\n",
        summary.count(MatchStatus::ReviewDue)
    ));
    out.push_str(&format!(
        "| Stale | {} |\n",
        summary.count(MatchStatus::Stale)
    ));
    out.push_str(&format!(
        "| Ambiguous | {} |\n",
        summary.count(MatchStatus::Ambiguous)
    ));
    out.push_str(&format!(
        "| Invalid selectors | {} |\n",
        summary.count(MatchStatus::InvalidSelector)
    ));
    out.push_str(&format!(
        "| Missing required fields | {} |\n",
        summary.count(MatchStatus::MissingRequiredField)
    ));
    out.push_str(&format!(
        "| Evidence gaps | {} |\n",
        summary.count(MatchStatus::EvidenceMissing)
    ));
    out.push_str(&format!(
        "| Policy missing evidence | {} |\n",
        signals.policy_missing_evidence
    ));
    if signals.broken_evidence_links > 0 {
        out.push_str(&format!(
            "| Broken evidence links | {} |\n",
            signals.broken_evidence_links
        ));
    }
    if signals.weak_evidence_references > 0 {
        out.push_str(&format!(
            "| Weak evidence references | {} |\n",
            signals.weak_evidence_references
        ));
    }
    out.push_str(&format!("| Baseline debt | {} |\n", signals.baseline_debt));
}

fn render_audit_summary_markdown(
    summary: &Summary,
    outcomes: &[MatchOutcome],
    context: ReportContext<'_>,
    default_guidance: bool,
    out: &mut String,
) {
    let signals = ReviewSignals::from_summary(summary, context);
    let queue = outcomes
        .iter()
        .filter(|outcome| AUDIT_REVIEW_QUEUE_STATUSES.contains(&outcome.status))
        .collect::<Vec<_>>();
    out.push_str("\n## Audit Summary\n\n");
    out.push_str("| Signal | Count |\n|---|---:|\n");
    out.push_str(&format!("| Match outcomes | {} |\n", summary.total));
    out.push_str(&format!("| Review items | {} |\n", signals.review_items));
    out.push_str(&format!(
        "| New unreceipted | {} |\n",
        summary.count(MatchStatus::New)
    ));
    out.push_str(&format!(
        "| Expired | {} |\n",
        summary.count(MatchStatus::Expired)
    ));
    out.push_str(&format!(
        "| Review due | {} |\n",
        summary.count(MatchStatus::ReviewDue)
    ));
    out.push_str(&format!(
        "| Stale | {} |\n",
        summary.count(MatchStatus::Stale)
    ));
    out.push_str(&format!(
        "| Ambiguous | {} |\n",
        summary.count(MatchStatus::Ambiguous)
    ));
    out.push_str(&format!(
        "| Invalid selectors | {} |\n",
        summary.count(MatchStatus::InvalidSelector)
    ));
    out.push_str(&format!(
        "| Missing required fields | {} |\n",
        summary.count(MatchStatus::MissingRequiredField)
    ));
    out.push_str(&format!(
        "| Evidence gaps | {} |\n",
        summary.count(MatchStatus::EvidenceMissing)
    ));
    out.push_str(&format!(
        "| Policy missing evidence | {} |\n",
        signals.policy_missing_evidence
    ));
    out.push_str(&format!(
        "| Broken evidence links | {} |\n",
        signals.broken_evidence_links
    ));
    out.push_str(&format!(
        "| Weak evidence/link references | {} |\n",
        signals.weak_evidence_references
    ));
    out.push_str(&format!("| Baseline debt | {} |\n", signals.baseline_debt));
    if default_guidance {
        out.push_str(EXAMPLE_SCOPE);
        out.push_str(&audit_recommended_next_step(
            summary,
            signals,
            queue.is_empty(),
        ));
        append_audit_remediation_roadmap_markdown(summary, signals, out);
        append_evidence_repair_queues_markdown(summary, signals, out);
    }

    let queue_lines = deduped_outcome_lines(queue.iter().map(|o| (o.status, o.message.as_str())));
    if !queue_lines.is_empty() {
        out.push_str("\n## Audit Review Queue\n\n");
        for (status, message, count) in queue_lines.iter().take(AUDIT_REVIEW_QUEUE_LIMIT) {
            out.push_str(&format!(
                "- `{}`: {}{}\n",
                status.as_str(),
                crate::sanitize_terminal_text(message),
                occurrence_suffix(*count)
            ));
        }
        append_markdown_omitted_review_queue_note(out, queue_lines.len());
    }
}

fn outcome_lines<'a>(
    outcomes: impl Iterator<Item = (usize, &'a MatchOutcome)>,
    command: &str,
    failed: bool,
    quiet: bool,
    context: &ReportContext<'_>,
    guidance: crate::ReportGuidance<'_>,
) -> Vec<(MatchStatus, &'a str, usize)> {
    deduped_outcome_lines(ordered_outcome_rows(
        outcomes, command, failed, quiet, context, guidance,
    ))
}

/// Order before applying any format-specific grouping or display limit.
pub(crate) fn ordered_outcome_rows<'a>(
    outcomes: impl Iterator<Item = (usize, &'a MatchOutcome)>,
    command: &str,
    failed: bool,
    quiet: bool,
    context: &ReportContext<'_>,
    guidance: crate::ReportGuidance<'_>,
) -> impl ExactSizeIterator<Item = (MatchStatus, &'a str)> {
    let mut lines = Vec::new();
    let denied = |name: &str| {
        context
            .denied_classes
            .is_some_and(|classes| classes.iter().any(|class| class == name))
    };
    let reviews_denied = denied(crate::AdvisoryClass::ReviewItems.field_name());
    for (index, outcome) in outcomes {
        let failure = guidance
            .outcome_failures
            .and_then(|rows| rows.get(&index))
            .copied();
        let status = failure.unwrap_or(outcome.status);
        let explicitly_denied = denied(outcome.status.as_str());
        // review_items counts several statuses plus policy-level signals.
        // Keep its contributing rows in quiet mode without letting an
        // aggregate denial outrank a specifically requested status.
        let review_denied = reviews_denied
            && (crate::summary::REVIEW_ITEM_STATUSES.contains(&outcome.status)
                || outcome.status == MatchStatus::BaselineDebt);
        let blocking = failure.is_some()
            || review_denied
            || (guidance.outcome_failures.is_none() && blocks_check(status));
        if status == MatchStatus::Matched || (quiet && !blocking && !explicitly_denied) {
            continue;
        }
        // Do not let a long list of review dates hide new or explicitly
        // denied rows beyond the display cap. Keep first-seen order within
        // each group and never promote an advisory lane to a gate failure.
        let priority = if explicitly_denied {
            0
        } else if blocking && status.is_failure_in_no_new() {
            1
        } else if blocking {
            2
        } else {
            3
        };
        lines.push((priority, status, outcome.message.as_str()));
    }
    if command == "check" && failed {
        lines.sort_by_key(|(priority, _, _)| *priority);
    }
    lines
        .into_iter()
        .map(|(_, status, message)| (status, message))
}

fn deduped_outcome_lines<'a>(
    outcomes: impl Iterator<Item = (MatchStatus, &'a str)>,
) -> Vec<(MatchStatus, &'a str, usize)> {
    // Avoid a quadratic scan through the entire list for every distinct
    // message. Only the vector is rendered, in first-seen order.
    let mut positions = std::collections::HashMap::<_, usize>::new();
    let mut lines: Vec<(MatchStatus, &str, usize)> = Vec::new();
    for key in outcomes {
        if let Some(existing) = positions.get(&key).and_then(|index| lines.get_mut(*index)) {
            existing.2 += 1;
        } else {
            positions.insert(key, lines.len());
            lines.push((key.0, key.1, 1));
        }
    }
    lines
}

fn occurrence_suffix(count: usize) -> String {
    if count > 1 {
        format!(" ({count} occurrences)")
    } else {
        String::new()
    }
}

fn append_evidence_repair_queues_human(
    summary: &Summary,
    signals: ReviewSignals,
    out: &mut String,
) {
    let commands = evidence_repair_commands(summary, signals);
    if commands.is_empty() {
        return;
    }
    out.push_str("\nEvidence repair queues:\n");
    for command in commands {
        out.push_str(&format!("  {command}\n"));
    }
}

fn append_evidence_repair_queues_markdown(
    summary: &Summary,
    signals: ReviewSignals,
    out: &mut String,
) {
    let commands = evidence_repair_commands(summary, signals);
    if commands.is_empty() {
        return;
    }
    out.push_str("\n### Evidence Repair Queues\n\n");
    for command in commands {
        out.push_str(&format!("- `{command}`\n"));
    }
}

fn evidence_repair_commands(summary: &Summary, signals: ReviewSignals) -> Vec<&'static str> {
    evidence_repair_queues(summary, signals)
        .into_iter()
        .map(|queue| queue.command)
        .collect()
}

fn append_audit_remediation_roadmap_human(
    summary: &Summary,
    signals: ReviewSignals,
    out: &mut String,
) {
    let items = audit_remediation_items(summary, signals);
    if items.is_empty() {
        return;
    }
    out.push_str("\nAudit remediation roadmap:\n");
    for item in items {
        out.push_str(&format!("  {}: {}\n", item.label, item.command));
    }
}

fn append_audit_remediation_roadmap_markdown(
    summary: &Summary,
    signals: ReviewSignals,
    out: &mut String,
) {
    let items = audit_remediation_items(summary, signals);
    if items.is_empty() {
        return;
    }
    out.push_str("\n## Audit Remediation Roadmap\n\n");
    out.push_str("| Signal | Command |\n|---|---|\n");
    for item in items {
        out.push_str(&format!("| {} | `{}` |\n", item.label, item.command));
    }
}

/// Status-neutral remediation roadmap for non-audit commands (e.g. `check`).
/// Surfaces the same copy-paste commands as the audit roadmap so a failed
/// `check --mode no-new` tells the operator what to run next.
fn append_remediation_roadmap_human(summary: &Summary, signals: ReviewSignals, out: &mut String) {
    let items = audit_remediation_items(summary, signals);
    if items.is_empty() {
        return;
    }
    out.push_str("\nRemediation roadmap:");
    out.push_str(EXAMPLE_SCOPE);
    for item in items {
        out.push_str(&format!("  {}: {}\n", item.label, item.command));
    }
    if summary.count(MatchStatus::New) > 0 {
        out.push_str(&format!("  {NEW_FINDING_HINT}\n"));
    }
    if let Some(hint) = unreceipted_ledger_bootstrap_hint(summary) {
        out.push_str(&format!("  {hint}\n"));
    }
}

/// A freshly created ledger fails `check --mode no-new` on the first run
/// against any tree that already carries exceptions, because every finding is
/// `new` and nothing is `matched`. The roadmap used to offer only the
/// one-finding `why`/`add` loop, which is the wrong tool for a repository with
/// existing debt. Point at the documented bulk bootstrap path instead (#3021).
fn unreceipted_ledger_bootstrap_hint(summary: &Summary) -> Option<&'static str> {
    let new = summary.count(MatchStatus::New);
    if new == 0 || summary.count(MatchStatus::Matched) > 0 {
        return None;
    }
    Some(
        "No allow entry matched any finding yet. Preview a baseline with cargo-allow propose. \
         Review the entries before using --write with your chosen policy path.",
    )
}

fn append_remediation_roadmap_markdown(
    summary: &Summary,
    signals: ReviewSignals,
    out: &mut String,
) {
    let items = audit_remediation_items(summary, signals);
    if items.is_empty() {
        return;
    }
    out.push_str("\n## Remediation Roadmap\n");
    out.push_str(EXAMPLE_SCOPE);
    out.push('\n');
    out.push_str("| Signal | Command |\n|---|---|\n");
    for item in items {
        out.push_str(&format!("| {} | `{}` |\n", item.label, item.command));
    }
    if summary.count(MatchStatus::New) > 0 {
        out.push_str(&format!("\n{NEW_FINDING_HINT}\n"));
    }
    if let Some(hint) = unreceipted_ledger_bootstrap_hint(summary) {
        out.push_str(&format!("\n{hint}\n"));
    }
}

fn append_human_omitted_review_queue_note(out: &mut String, queue_count: usize) {
    if queue_count > AUDIT_REVIEW_QUEUE_LIMIT {
        let omitted = queue_count - AUDIT_REVIEW_QUEUE_LIMIT;
        let plural = if omitted == 1 { "" } else { "s" };
        out.push_str(&format!(
            "  ... {omitted} additional audit review item{plural} omitted from this queue\n"
        ));
    }
}

fn append_markdown_omitted_review_queue_note(out: &mut String, queue_count: usize) {
    if queue_count > AUDIT_REVIEW_QUEUE_LIMIT {
        let omitted = queue_count - AUDIT_REVIEW_QUEUE_LIMIT;
        let plural = if omitted == 1 { "" } else { "s" };
        out.push_str(&format!(
            "\n{omitted} additional audit review item{plural} omitted from this queue.\n"
        ));
    }
}

// A matching entry can have unused capacity or a stale mirror even
// when there is no outcome queue to review below the recommendation.
pub(crate) fn policy_review_step(signals: ReviewSignals) -> Option<(&'static str, &'static str)> {
    if signals.mirror_divergence > 0 {
        Some((
            "cargo-allow worklist --item-kind mirror_divergence --format json",
            "compare the mirror with its canonical ledger",
        ))
    } else if signals.occurrence_headroom > 0 {
        Some((
            crate::evidence_repair::OCCURRENCE_HEADROOM_COMMAND,
            "review unused occurrence limits",
        ))
    } else {
        None
    }
}

fn audit_recommended_next_step(
    summary: &Summary,
    signals: ReviewSignals,
    queue_empty: bool,
) -> String {
    if signals.review_items == 0 {
        "\nRecommended next step: keep `cargo-allow check --mode no-new` in CI.\n".to_string()
    } else if queue_empty && signals.broken_evidence_links > 0 {
        format!(
            "\nRecommended next step: run `{BROKEN_EVIDENCE_LINK_COMMAND}` to repair broken local evidence/link references.\n"
        )
    } else if queue_empty
        && signals.policy_missing_evidence > summary.count(MatchStatus::EvidenceMissing)
    {
        "\nRecommended next step: run `cargo-allow worklist --format json` to route retained entries with no evidence references; add `--missing-evidence` to focus that queue.\n".to_string()
    } else if queue_empty && signals.weak_evidence_references > 0 {
        format!(
            "\nRecommended next step: run `{WEAK_EVIDENCE_REFERENCE_COMMAND}` to replace unstructured or unknown-prefix evidence/link references.\n"
        )
    } else if queue_empty && signals.baseline_debt > 0 {
        "\nRecommended next step: run `cargo-allow worklist --format json` to review generated baseline debt.\n".to_string()
    } else if queue_empty && let Some((command, purpose)) = policy_review_step(signals) {
        format!("\nRecommended next step: run `{command}` to {purpose}.\n")
    } else {
        "\nRecommended next step: review the queue below before tightening policy.\n".to_string()
    }
}

fn inventory_files_suffix(context: ReportContext<'_>) -> String {
    context.inventory.files_scanned_suffix()
}

fn inventory_files_markdown_suffix(context: ReportContext<'_>) -> String {
    let mut suffix = context
        .inventory
        .files_scanned
        .map(|files| format!("; files scanned: `{files}`"))
        .unwrap_or_default();
    if let Some(completeness) = context.inventory.completeness {
        suffix.push_str(&format!("; completeness: `{completeness}`"));
    }
    if let Some(identity) = context.inventory.source_identity {
        suffix.push_str(&format!("; source identity: `{identity}`"));
    }
    suffix
}

fn append_empty_git_tracked_warning_human(context: ReportContext<'_>, out: &mut String) {
    if context.inventory.empty_git_tracked {
        out.push_str(
            "Inventory warning: git reported no tracked files; newly initialized repos need `git add` or `--include-untracked` before cargo-allow scans source files.\n",
        );
    }
}

fn append_empty_git_tracked_warning_markdown(context: ReportContext<'_>, out: &mut String) {
    if context.inventory.empty_git_tracked {
        out.push_str(
            "Inventory warning: Git reported no tracked files; newly initialized repos need `git add` or `--include-untracked` before cargo-allow scans source files.\n\n",
        );
    }
}

/// Additional counts outside the ordinary match status rows. Keep the
/// same labels and omission rules in terminal, Markdown and HTML reports.
pub(crate) fn policy_context_count_rows(
    summary: &Summary,
    context: ReportContext<'_>,
) -> impl Iterator<Item = (&'static str, usize)> {
    [
        (
            "policy_baseline_debt",
            policy_baseline_debt_note(summary, context).unwrap_or(0),
        ),
        (
            "policy_missing_evidence",
            policy_missing_evidence_note(summary, context).unwrap_or(0),
        ),
        ("broken_evidence_links", broken_evidence_link_count(context)),
        (
            "weak_evidence_references",
            weak_evidence_reference_count(context),
        ),
        (
            "occurrence_headroom",
            crate::summary::occurrence_headroom_count(context),
        ),
        (
            "mirror_divergence",
            crate::summary::mirror_divergence_count(context),
        ),
    ]
    .into_iter()
    .filter(|(_, count)| *count > 0)
}

fn policy_baseline_debt_note(summary: &Summary, context: ReportContext<'_>) -> Option<usize> {
    let baseline_debt = baseline_debt_count(summary, context);
    (baseline_debt > summary.count(MatchStatus::BaselineDebt)).then_some(baseline_debt)
}

fn policy_missing_evidence_note(summary: &Summary, context: ReportContext<'_>) -> Option<usize> {
    let policy_missing_evidence = policy_missing_evidence_count(summary, context);
    (policy_missing_evidence > summary.count(MatchStatus::EvidenceMissing))
        .then_some(policy_missing_evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(status: MatchStatus, message: &str) -> MatchOutcome {
        MatchOutcome {
            status,
            allow_id: None,
            candidate_ids: Vec::new(),
            finding_index: None,
            message: message.to_string(),
            score: 0,
        }
    }

    fn audit_queue_outcomes(count: usize) -> Vec<MatchOutcome> {
        (0..count)
            .map(|index| outcome(MatchStatus::New, &format!("new source exception {index}")))
            .collect()
    }

    fn review_outcomes() -> Vec<MatchOutcome> {
        vec![
            outcome(MatchStatus::New, "new source exception"),
            outcome(MatchStatus::Expired, "expired policy entry"),
            outcome(MatchStatus::ReviewDue, "policy entry review is due"),
            outcome(MatchStatus::Stale, "stale policy entry"),
            outcome(MatchStatus::Ambiguous, "ambiguous policy selector"),
            outcome(MatchStatus::InvalidSelector, "invalid selector"),
            outcome(MatchStatus::MissingRequiredField, "missing owner field"),
            outcome(MatchStatus::EvidenceMissing, "missing evidence reference"),
        ]
    }

    fn evidence_context() -> ReportContext<'static> {
        let mut context = ReportContext::source_syntax("git_tracked", None, None, Some(3));
        context.policy_missing_evidence_entries = Some(4);
        context.broken_evidence_links = Some(2);
        context.weak_evidence_references = Some(1);
        context
    }

    fn review_signals(
        baseline_debt: usize,
        policy_missing_evidence: usize,
        broken_evidence_links: usize,
        weak_evidence_references: usize,
        occurrence_headroom: usize,
        mirror_divergence: usize,
        review_items: usize,
    ) -> ReviewSignals {
        ReviewSignals {
            baseline_debt,
            policy_missing_evidence,
            broken_evidence_links,
            weak_evidence_references,
            occurrence_headroom,
            mirror_divergence,
            review_items,
        }
    }

    #[test]
    fn audit_summary_human_lists_review_counts_and_repair_routes() {
        let outcomes = review_outcomes();
        let summary = Summary::from_outcomes(&outcomes);
        let mut out = String::new();

        render_audit_summary_human(&summary, &outcomes, evidence_context(), true, &mut out);

        assert!(out.contains("Audit summary:"));
        assert!(out.contains("match_outcomes"));
        assert!(out.contains("review_items"));
        assert!(out.contains("new_unreceipted"));
        assert!(out.contains("expired"));
        assert!(out.contains("review_due"));
        assert!(out.contains("stale"));
        assert!(out.contains("ambiguous"));
        assert!(out.contains("invalid_selector"));
        assert!(out.contains("missing_required_field"));
        assert!(out.contains("evidence_gaps"));
        assert!(out.contains("policy_missing_evidence"));
        assert!(out.contains("broken_evidence_links"));
        assert!(out.contains("weak_evidence_references"));
        assert!(out.contains("baseline_debt"));
        assert!(out.contains("Recommended next step: review the queue below"));
        assert!(out.contains("Audit remediation roadmap:"));
        assert!(out.contains("cargo-allow worklist --status new --format json"));
        assert!(out.contains("cargo-allow prune --stale --dry-run --format json"));
        assert!(out.contains("cargo-allow worklist --broken-evidence --format json"));
        assert!(out.contains("Evidence repair queues:"));
        assert!(out.contains("cargo-allow worklist --missing-evidence --format json"));
        assert!(out.contains("cargo-allow worklist --weak-evidence --format json"));
        assert!(out.contains("Audit review queue:"));
        assert!(out.contains("new: new source exception"));
    }

    #[test]
    fn audit_summary_markdown_lists_review_counts_and_repair_routes() {
        let outcomes = review_outcomes();
        let summary = Summary::from_outcomes(&outcomes);
        let mut out = String::new();

        render_audit_summary_markdown(&summary, &outcomes, evidence_context(), true, &mut out);

        assert!(out.contains("## Audit Summary"));
        assert!(out.contains("| Match outcomes | 8 |"));
        assert!(out.contains("| Review items | 17 |"));
        assert!(out.contains("| New unreceipted | 1 |"));
        assert!(out.contains("| Expired | 1 |"));
        assert!(out.contains("| Review due | 1 |"));
        assert!(out.contains("| Stale | 1 |"));
        assert!(out.contains("| Ambiguous | 1 |"));
        assert!(out.contains("| Invalid selectors | 1 |"));
        assert!(out.contains("| Missing required fields | 1 |"));
        assert!(out.contains("| Evidence gaps | 1 |"));
        assert!(out.contains("| Policy missing evidence | 4 |"));
        assert!(out.contains("| Broken evidence links | 2 |"));
        assert!(out.contains("| Weak evidence/link references | 1 |"));
        assert!(out.contains("| Baseline debt | 3 |"));
        assert!(out.contains("## Audit Remediation Roadmap"));
        assert!(
            out.contains("| new unreceipted | `cargo-allow worklist --status new --format json` |")
        );
        assert!(out.contains(
            "| broken evidence links | `cargo-allow worklist --broken-evidence --format json` |"
        ));
        assert!(out.contains("### Evidence Repair Queues"));
        assert!(out.contains("- `cargo-allow worklist --missing-evidence --format json`"));
        assert!(out.contains("## Audit Review Queue"));
        assert!(out.contains("- `new`: new source exception"));
    }

    #[test]
    fn policy_only_reviews_name_the_queue_when_every_outcome_matches() -> Result<(), String> {
        let outcomes = [outcome(MatchStatus::Matched, "covered")];
        for (name, mirror, headroom) in [
            ("mirror_divergence", Some(1), None),
            ("occurrence_headroom", None, Some(1)),
        ] {
            let context = ReportContext {
                mirror_divergence_entries: mirror,
                occurrence_headroom_entries: headroom,
                ..Default::default()
            };
            let queue = format!("worklist --item-kind {name} --format json");
            for render in [
                render_human_with_context,
                render_markdown_with_context,
                crate::render_html_with_context,
            ] {
                let audit = render("audit", &[], &outcomes, false, context);
                let check = render("check", &[], &outcomes, false, context);
                if !audit.contains(&queue)
                    || audit.contains("review the queue below")
                    || !check.contains(name)
                {
                    return Err(format!("missing {name} guidance: {audit} {check}"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn audit_recommended_next_step_routes_empty_queue_evidence_signals() {
        let summary = Summary::from_outcomes(&[]);

        assert_eq!(
            audit_recommended_next_step(&summary, review_signals(0, 0, 0, 0, 0, 0, 0), true),
            "\nRecommended next step: keep `cargo-allow check --mode no-new` in CI.\n"
        );
        assert_eq!(
            audit_recommended_next_step(&summary, review_signals(0, 0, 1, 0, 0, 0, 1), true),
            "\nRecommended next step: run `cargo-allow worklist --broken-evidence --format json` to repair broken local evidence/link references.\n"
        );
        assert_eq!(
            audit_recommended_next_step(&summary, review_signals(0, 1, 0, 0, 0, 0, 1), true),
            "\nRecommended next step: run `cargo-allow worklist --format json` to route retained entries with no evidence references; add `--missing-evidence` to focus that queue.\n"
        );
        assert_eq!(
            audit_recommended_next_step(&summary, review_signals(0, 0, 0, 1, 0, 0, 1), true),
            "\nRecommended next step: run `cargo-allow worklist --weak-evidence --format json` to replace unstructured or unknown-prefix evidence/link references.\n"
        );
        assert_eq!(
            audit_recommended_next_step(&summary, review_signals(1, 0, 0, 0, 0, 0, 1), true),
            "\nRecommended next step: run `cargo-allow worklist --format json` to review generated baseline debt.\n"
        );
        assert_eq!(
            audit_recommended_next_step(&summary, review_signals(0, 0, 0, 0, 0, 0, 1), false),
            "\nRecommended next step: review the queue below before tightening policy.\n"
        );
    }

    #[test]
    fn outcome_messages_cannot_start_another_report_row() -> Result<(), String> {
        let message = "src/team\nnew: part\r\t.rs";
        let outcomes = [
            outcome(MatchStatus::New, message),
            outcome(MatchStatus::New, message),
        ];
        let context = ReportContext::source_syntax("git_tracked", None, None, Some(0));
        for command in ["audit", "check", "diff"] {
            for report in [
                render_human_with_context(command, &[], &outcomes, true, context),
                render_markdown_with_context(command, &[], &outcomes, true, context),
            ] {
                if report.contains(message)
                    || !report.contains(r"src/team\nnew: part\r\t.rs (2 occurrences)")
                {
                    return Err(format!("expected a single escaped outcome row: {report}"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn audit_human_lists_each_review_item_once() {
        let outcomes = review_outcomes();
        let human = render_human_with_context(
            "audit",
            &[],
            &outcomes,
            false,
            ReportContext::source_syntax("git_tracked", None, None, Some(0)),
        );

        // Every review-queue status is reported under the queue heading and
        // must not be repeated in the trailing non-matched listing (#3021).
        for message in [
            "new source exception",
            "expired policy entry",
            "policy entry review is due",
            "stale policy entry",
            "ambiguous policy selector",
            "missing owner field",
            "missing evidence reference",
        ] {
            assert_eq!(
                human.matches(message).count(),
                1,
                "audit repeated {message:?}:\n{human}"
            );
        }
        assert!(human.contains("Audit review queue:"));
        // `invalid_selector` is not a review-queue status, so the trailing
        // listing stays its only home. Dropping it would lose information.
        assert!(human.contains("invalid_selector: invalid selector"));
    }

    #[test]
    fn check_human_still_lists_non_matched_outcomes() {
        let outcomes = review_outcomes();
        let human = render_human_with_context(
            "check",
            &[],
            &outcomes,
            true,
            ReportContext::source_syntax("git_tracked", None, None, Some(0)),
        );

        // The audit-only de-duplication must not silence `check`, which has no
        // review-queue section to fall back on.
        assert!(human.contains("new: new source exception"));
        assert!(human.contains("expired: expired policy entry"));
        assert!(!human.contains("Audit review queue:"));
    }

    #[test]
    fn bootstrap_hint_routes_an_unreceipted_ledger_to_propose() {
        let unreceipted = Summary::from_outcomes(&audit_queue_outcomes(3));
        let hint = unreceipted_ledger_bootstrap_hint(&unreceipted);
        assert!(
            hint.is_some_and(|text| text.contains("cargo-allow propose")),
            "a ledger matching nothing should offer the baseline path: {hint:?}"
        );
        assert!(
            hint.is_some_and(|text| text.contains("--write") && !text.contains("policy/allow.toml")),
            "name the write step without choosing a different ledger for the user: {hint:?}"
        );

        // Once anything matches, the ledger is in use and the operator wants
        // the per-finding loop, not a bulk baseline.
        let mut partly_receipted = audit_queue_outcomes(3);
        partly_receipted.push(outcome(MatchStatus::Matched, "receipted exception"));
        assert!(
            unreceipted_ledger_bootstrap_hint(&Summary::from_outcomes(&partly_receipted)).is_none()
        );

        // A clean tree has nothing to baseline.
        assert!(unreceipted_ledger_bootstrap_hint(&Summary::from_outcomes(&[])).is_none());
    }

    #[test]
    fn omitted_review_queue_notes_report_extra_items() {
        let mut human = String::new();
        append_human_omitted_review_queue_note(&mut human, AUDIT_REVIEW_QUEUE_LIMIT + 2);
        assert!(human.contains("2 additional audit review items omitted from this queue"));

        let mut markdown = String::new();
        append_markdown_omitted_review_queue_note(&mut markdown, AUDIT_REVIEW_QUEUE_LIMIT + 1);
        assert!(markdown.contains("1 additional audit review item omitted from this queue."));
    }

    #[test]
    fn omitted_non_matched_notes_report_extra_items() {
        let mut human = String::new();
        append_human_omitted_outcome_note(&mut human, HUMAN_NON_MATCHED_OUTCOME_LIMIT + 1);
        assert!(human.contains("1 additional non-matched outcome omitted from this listing"));

        let mut markdown = String::new();
        append_markdown_omitted_outcome_note(&mut markdown, REPORT_NON_MATCHED_OUTCOME_LIMIT + 2);
        assert!(markdown.contains("2 additional non-matched outcomes omitted from this listing."));
    }

    #[test]
    fn audit_summary_omits_review_queue_only_when_queue_is_empty() {
        let outcomes = audit_queue_outcomes(AUDIT_REVIEW_QUEUE_LIMIT + 1);
        let summary = Summary::from_outcomes(&outcomes);
        let mut human = String::new();
        let mut markdown = String::new();

        render_audit_summary_human(
            &summary,
            &outcomes,
            ReportContext::default(),
            true,
            &mut human,
        );
        render_audit_summary_markdown(
            &summary,
            &outcomes,
            ReportContext::default(),
            true,
            &mut markdown,
        );

        assert!(human.contains("Audit review queue:"));
        assert!(human.contains("1 additional audit review item omitted from this queue"));
        assert!(markdown.contains("## Audit Review Queue"));
        assert!(markdown.contains("1 additional audit review item omitted from this queue."));

        let empty_summary = Summary::from_outcomes(&[]);
        let mut empty = String::new();
        render_audit_summary_human(
            &empty_summary,
            &[],
            ReportContext::default(),
            true,
            &mut empty,
        );
        assert!(!empty.contains("Audit review queue:"));
    }

    #[test]
    fn policy_context_notes_only_report_policy_excess() {
        let outcomes = vec![
            outcome(
                MatchStatus::EvidenceMissing,
                "matched entry has no evidence",
            ),
            outcome(MatchStatus::BaselineDebt, "generated baseline debt"),
        ];
        let summary = Summary::from_outcomes(&outcomes);
        let mut context = ReportContext::source_syntax("git_tracked", None, None, Some(3));
        context.policy_missing_evidence_entries = Some(4);

        assert_eq!(policy_baseline_debt_note(&summary, context), Some(3));
        assert_eq!(policy_missing_evidence_note(&summary, context), Some(4));

        let mut matching_context = ReportContext::source_syntax("git_tracked", None, None, Some(1));
        matching_context.policy_missing_evidence_entries = Some(1);

        assert_eq!(policy_baseline_debt_note(&summary, matching_context), None);
        assert_eq!(
            policy_missing_evidence_note(&summary, matching_context),
            None
        );
    }

    #[test]
    fn check_failure_reason_lists_blocking_status_counts() {
        let outcomes = review_outcomes();
        let summary = Summary::from_outcomes(&outcomes);
        let reason = check_failure_reason(&summary, &ReportContext::default(), None);

        assert!(reason.is_some(), "should have a reason");
        let reason = reason.unwrap_or_default();

        assert!(
            reason.contains("1 new"),
            "reason should include new count: {reason}"
        );
        assert!(
            reason.contains("1 expired"),
            "reason should include expired count: {reason}"
        );
        assert!(
            reason.contains("1 ambiguous"),
            "reason should include ambiguous count: {reason}"
        );
        assert!(
            reason.contains("1 evidence missing"),
            "reason should include evidence missing: {reason}"
        );
    }

    #[test]
    fn check_failure_reason_returns_none_when_all_matched() {
        let outcomes = vec![
            outcome(MatchStatus::Matched, "matched"),
            outcome(MatchStatus::Matched, "matched"),
        ];
        let summary = Summary::from_outcomes(&outcomes);

        assert!(check_failure_reason(&summary, &ReportContext::default(), None).is_none());
    }

    #[test]
    fn check_failure_reason_names_invalid_federation_registry_fallback() {
        // #4655: an invalid `.allow/config.toml` fails the gate without any
        // blocking status count, so the reason line must carry the condition
        // by itself.
        let outcomes = vec![outcome(MatchStatus::Matched, "matched")];
        let summary = Summary::from_outcomes(&outcomes);
        let context = ReportContext {
            federation_registry_invalid: true,
            ..ReportContext::default()
        };
        let reason = check_failure_reason(&summary, &context, None);

        let reason = reason.unwrap_or_else(|| {
            std::panic::panic_any("invalid federation registry should produce a reason")
        });
        assert!(
            reason.contains("federation configuration invalid"),
            "reason should name the invalid federation configuration: {reason}"
        );

        let text = render_human_with_context("check", &[], &outcomes, true, context);
        assert!(
            text.contains("Result: failed (federation configuration invalid)"),
            "human label should name the invalid registry fallback:\n{text}"
        );
    }

    #[test]
    fn check_failure_reason_ignores_valid_federation_registry() {
        let outcomes = vec![outcome(MatchStatus::Matched, "matched")];
        let summary = Summary::from_outcomes(&outcomes);

        assert!(
            check_failure_reason(&summary, &ReportContext::default(), None).is_none(),
            "a healthy run must not inherit the federation failure reason"
        );
    }

    #[test]
    fn check_failure_reason_names_denied_classes_on_deny_escalation() {
        // #4631: `--mode audit --deny stale` exits 1 because the denied class
        // fired, so the label must carry `stale ... denied` even though the
        // blocking counts alone are advisory in audit mode.
        let outcomes = vec![
            outcome(MatchStatus::New, "new source exception"),
            outcome(MatchStatus::Stale, "stale policy entry"),
        ];
        let summary = Summary::from_outcomes(&outcomes);
        let denied = vec!["stale".to_string()];
        let reason = check_failure_reason(
            &summary,
            &ReportContext {
                denied_classes: Some(&denied),
                ..ReportContext::default()
            },
            None,
        );

        let reason = reason.unwrap_or_else(|| {
            std::panic::panic_any("deny escalation should produce a reason".to_string())
        });
        assert!(
            reason.contains("stale") && reason.contains("denied"),
            "reason should name the denied class: {reason}"
        );

        let text = render_human_with_context(
            "check",
            &[],
            &outcomes,
            true,
            ReportContext {
                denied_classes: Some(&denied),
                ..ReportContext::default()
            },
        );
        assert!(
            text.contains("Result: failed (") && text.contains("stale, denied"),
            "human label should name the denied trigger:\n{text}"
        );
    }

    #[test]
    fn render_human_includes_failure_reason_on_failed_check() {
        let outcomes = vec![
            outcome(MatchStatus::New, "new source exception"),
            outcome(MatchStatus::Expired, "expired policy entry"),
        ];
        let text = render_human("check", &[], &outcomes, true);

        assert!(
            text.contains("Result: failed (1 new"),
            "failed result should include blocking reason: `{text}`"
        );
        assert!(
            text.contains("1 expired"),
            "failed result should include expired count: `{text}`"
        );
    }

    #[test]
    fn render_human_shows_plain_failed_when_no_blocking_outcomes() {
        // Failure can come from evidence links or federation, not just outcomes.
        let text = render_human("check", &[], &[], true);

        assert!(
            text.contains("Result: failed\n"),
            "failed with no blocking outcomes should be plain: `{text}`"
        );
    }
}
