use allow_core::{AllowEntry, Finding, MatchOutcome, MatchStatus, normalize_path};
use allow_match::finding_location;
use allow_report::EvaluationContext;

use super::why_shell::{ProofPlan, render_proof_command};

pub(super) struct WhyCandidate<'a> {
    pub entry: &'a AllowEntry,
    pub reasons: Vec<String>,
}

/// Optional scan and targeting metadata for the human Why report.
#[derive(Default)]
pub(super) struct WhyRenderMetadata<'a> {
    pub scope: Option<crate::core_command_summary::CommandScope<'a>>,
    pub scanner_completeness: Option<&'a str>,
    pub line_targeting: Option<allow_report::WhyLineTargeting>,
}

pub(super) struct WhyNextSteps {
    pub suggested_actions: Vec<String>,
    pub proof_plans: Vec<ProofPlan>,
    pub offers_add: bool,
}

impl WhyNextSteps {
    pub(super) fn with_scope(
        mut self,
        scope: Option<crate::core_command_summary::CommandScope<'_>>,
    ) -> Self {
        if let Some(scope) = scope {
            let plans = self
                .proof_plans
                .into_iter()
                .map(|plan| {
                    Some(ProofPlan {
                        program: plan.program,
                        args: scope.command_args(plan.args)?,
                    })
                })
                .collect::<Option<Vec<_>>>();
            let Some(proof_plans) = plans else {
                // A lossy root or policy would redirect every proposed action.
                return Self {
                    suggested_actions: vec![
                        "Select the same repository and policy manually. A non-UTF-8 path prevents generating exact command arguments.".into(),
                    ],
                    proof_plans: Vec::new(),
                    offers_add: false,
                };
            };
            self.proof_plans = proof_plans;
        }
        self
    }

    pub(super) fn proof_commands(&self) -> Vec<String> {
        self.proof_plans.iter().map(render_proof_command).collect()
    }
}

pub(super) fn why_next_steps(
    finding: &Finding,
    outcome: &MatchOutcome,
    candidates: &[WhyCandidate<'_>],
) -> WhyNextSteps {
    match outcome.status {
        // A counted rule can run out of slots and a broad rule can lapse.
        // In both cases inspect the selected entry via the linked-entry route.
        MatchStatus::New if outcome.allow_id.is_none() => {
            let mut proof_plans = Vec::new();
            let preview = crate::worklist::add_preview_args(finding);
            let offers_add = preview.is_some();
            let receipt = if let Some(args) = preview {
                proof_plans.push(ProofPlan::cargo_allow(args));
                "Receipt this occurrence with cargo-allow add. Replace the example owner, reason and evidence. Review the preview before choosing --update."
            } else {
                "Review this finding and its exact scope before adding a policy entry."
            };
            let mut suggested_actions = vec![
                receipt.to_string(),
                "Or repair the source and run the no-new check below.".to_string(),
            ];
            proof_plans.push(check_no_new_plan());
            if let Some(first) = candidates.first() {
                suggested_actions.push(format!(
                    "Inspect near-miss allow entry `{}` with cargo-allow explain.",
                    first.entry.id
                ));
                proof_plans.push(explain_plan(&first.entry.id));
            }
            WhyNextSteps {
                suggested_actions,
                proof_plans,
                offers_add,
            }
        }
        MatchStatus::Ambiguous => {
            let mut suggested_actions = Vec::new();
            let mut proof_plans = Vec::new();
            if outcome.candidate_ids.is_empty() {
                suggested_actions.push(
                    "Multiple allow entries compete, but no structured candidate IDs were recorded. \
Inspect the ledger with cargo-allow list or cargo-allow check."
                        .to_string(),
                );
            } else {
                suggested_actions.push(
                    "Multiple allow entries compete for this finding. \
Inspect every candidate with cargo-allow explain; do not treat any one as authoritative."
                        .to_string(),
                );
                for id in &outcome.candidate_ids {
                    suggested_actions.push(format!("Inspect candidate allow entry `{id}`."));
                    proof_plans.push(explain_plan(id));
                }
            }
            proof_plans.push(check_no_new_plan());
            proof_plans.push(ProofPlan::cargo_allow(["list"]));
            WhyNextSteps {
                suggested_actions,
                proof_plans,
                offers_add: false,
            }
        }
        _ => {
            let mut suggested_actions = Vec::new();
            let mut proof_plans = Vec::new();
            if let Some(id) = &outcome.allow_id {
                suggested_actions.push(format!(
                    "Inspect the linked allow entry `{id}` with cargo-allow explain."
                ));
                proof_plans.push(explain_plan(id));
            } else {
                suggested_actions.push(
                    "Inspect the broader ledger with cargo-allow list or cargo-allow check."
                        .to_string(),
                );
            }
            proof_plans.push(check_no_new_plan());
            proof_plans.push(ProofPlan::cargo_allow(["list"]));
            WhyNextSteps {
                suggested_actions,
                proof_plans,
                offers_add: false,
            }
        }
    }
}

fn explain_plan(id: &str) -> ProofPlan {
    ProofPlan::cargo_allow(["explain".to_string(), id.to_string()])
}

fn check_no_new_plan() -> ProofPlan {
    ProofPlan::cargo_allow([
        "check".to_string(),
        "--mode".to_string(),
        "no-new".to_string(),
    ])
}

#[cfg(test)]
pub(super) fn render_why_text(
    finding: &Finding,
    outcome: &MatchOutcome,
    candidates: &[WhyCandidate<'_>],
) -> String {
    render_why_text_styled(finding, outcome, candidates, allow_report::Style::PLAIN)
}

#[cfg(test)]
pub(super) fn render_why_text_styled(
    finding: &Finding,
    outcome: &MatchOutcome,
    candidates: &[WhyCandidate<'_>],
    style: allow_report::Style,
) -> String {
    render_why_text_styled_with_evaluation_and_scanner_completeness(
        allow_report::InventoryContext::source_syntax("git_tracked", None, None)
            .with_completeness("complete"),
        finding,
        outcome,
        candidates,
        style,
        EvaluationContext {
            scope: "scoped",
            locality: "proven",
            reasons: &[],
        },
        WhyRenderMetadata::default(),
    )
}

/// The human-report heading must tell the truth about the typed outcome.
/// Only `New` findings are unreceipted and only `Matched` findings may claim
/// a receipt; every other posture - expired, ambiguous, stale, review due,
/// baseline debt, and any unknown future state from the `#[non_exhaustive]`
/// enum - gets a neutral heading that asserts neither.
fn why_heading(status: MatchStatus) -> &'static str {
    match status {
        MatchStatus::New => "# Why this finding is unreceipted",
        MatchStatus::Matched => "# Why this finding is receipted",
        _ => "# Why this finding has its current status",
    }
}

pub(super) fn render_why_text_styled_with_evaluation_and_scanner_completeness(
    inventory: allow_report::InventoryContext<'_>,
    finding: &Finding,
    outcome: &MatchOutcome,
    candidates: &[WhyCandidate<'_>],
    style: allow_report::Style,
    evaluation: EvaluationContext<'_>,
    metadata: WhyRenderMetadata<'_>,
) -> String {
    fn terminal_text(text: &str) -> String {
        allow_report::sanitize_terminal_text(text)
    }

    let WhyRenderMetadata {
        scope,
        scanner_completeness,
        line_targeting,
    } = metadata;
    let next = why_next_steps(finding, outcome, candidates).with_scope(scope);
    let proof_commands = next.proof_commands();
    let mut out = String::new();
    out.push_str(why_heading(outcome.status));
    out.push_str("\n\n");
    out.push_str("## Finding\n\n");
    let location = finding_location(finding);
    out.push_str(&format!("- location: {}\n", terminal_text(&location)));
    if let Some(targeting) = line_targeting {
        out.push_str(&format!(
            "- requested_line: {} (did not exactly match; the selected finding is at line {})\n",
            targeting.requested, targeting.matched
        ));
    }
    out.push_str(&format!(
        "- kind: {}\n",
        terminal_text(finding.kind.as_str())
    ));
    match &finding.family {
        Some(family) => out.push_str(&format!("- family: {}\n", terminal_text(family))),
        None => out.push_str("- family: <none>\n"),
    }
    out.push_str(&format!("- message: {}\n", terminal_text(&finding.message)));
    out.push_str(&format!(
        "- identity.ast_kind: {}\n",
        terminal_text(&finding.identity.ast_kind)
    ));
    if let Some(container) = &finding.identity.container {
        out.push_str(&format!(
            "- identity.container: {}\n",
            terminal_text(container)
        ));
    }
    if let Some(callee) = &finding.identity.callee {
        out.push_str(&format!("- identity.callee: {}\n", terminal_text(callee)));
    }
    if let Some(hash) = &finding.identity.normalized_snippet_hash {
        out.push_str(&format!(
            "- identity.normalized_snippet_hash: {}\n",
            terminal_text(hash)
        ));
    }
    out.push('\n');

    out.push_str("## Evaluation scope\n\n");
    if let Some(result_class) =
        evaluation.result_class_with_scanner_completeness(inventory, scanner_completeness)
    {
        out.push_str(&format!(
            "- result_class: {}\n",
            terminal_text(result_class)
        ));
    }
    out.push_str(&format!("- scope: {}\n", terminal_text(evaluation.scope)));
    out.push_str(&format!(
        "- locality: {}\n",
        terminal_text(evaluation.locality)
    ));
    if evaluation.reasons.is_empty() {
        out.push_str("- locality reasons: none\n\n");
    } else {
        out.push_str("- locality reasons:\n");
        for reason in evaluation.reasons {
            out.push_str(&format!("  - {}\n", terminal_text(reason)));
        }
        out.push('\n');
    }

    out.push_str("## Current posture\n\n");
    out.push_str(&format!(
        "- status: {}\n",
        style.status(outcome.status.as_str(), outcome.status.as_str())
    ));
    match &outcome.allow_id {
        Some(id) => out.push_str(&format!("- allow_id: {}\n", terminal_text(id))),
        None => out.push_str("- allow_id: <none>\n"),
    }
    if !outcome.candidate_ids.is_empty() {
        out.push_str(&format!(
            "- candidate_ids: {}\n",
            terminal_text(&outcome.candidate_ids.join(", "))
        ));
    }
    if !outcome.message.is_empty() {
        out.push_str(&format!("- message: {}\n", terminal_text(&outcome.message)));
    }
    out.push('\n');

    match outcome.status {
        MatchStatus::New => {
            out.push_str("## Candidate allow entries\n\n");
            if let Some(id) = &outcome.allow_id {
                out.push_str(&format!(
                    "The selector for `{}` matched, but the entry does not cover this occurrence.\n\n",
                    terminal_text(id)
                ));
            } else if candidates.is_empty() {
                out.push_str(
                    "No same-kind allow entries look related to this finding. \
The finding is unreceipted because no policy entry covers it.\n\n",
                );
            }
            if !candidates.is_empty() {
                out.push_str(
                    "Nearby same-kind entries that do not match, with selector mismatch reasons:\n\n",
                );
                for candidate in candidates {
                    out.push_str(&format!("### `{}`\n\n", terminal_text(&candidate.entry.id)));
                    out.push_str(&format!(
                        "- kind/family: {} / {}\n",
                        terminal_text(candidate.entry.kind.as_str()),
                        terminal_text(candidate.entry.family.as_deref().unwrap_or("<none>"))
                    ));
                    let path = candidate
                        .entry
                        .path
                        .as_ref()
                        .map(normalize_path)
                        .unwrap_or_else(|| "<none>".to_string());
                    out.push_str(&format!("- path: {}\n", terminal_text(&path)));
                    if let Some(glob) = &candidate.entry.glob {
                        out.push_str(&format!("- glob: {}\n", terminal_text(glob)));
                    }
                    if let Some(glob) = &candidate.entry.selector.glob {
                        out.push_str(&format!("- selector.glob: {}\n", terminal_text(glob)));
                    }
                    out.push_str("- mismatch reasons:\n");
                    for reason in &candidate.reasons {
                        out.push_str(&format!("  - {}\n", terminal_text(reason)));
                    }
                    out.push('\n');
                }
            }
        }
        MatchStatus::Matched
        | MatchStatus::LocationDrift
        | MatchStatus::ReviewDue
        | MatchStatus::BaselineDebt
        | MatchStatus::EvidenceMissing => {
            out.push_str("## Already receipted\n\n");
            if let Some(id) = &outcome.allow_id {
                out.push_str(&format!(
                    "This finding is linked to `{}`. Use `explain` to inspect the entry.\n\n",
                    terminal_text(id)
                ));
            } else {
                out.push_str("Use `list` or `check` to review the selected ledger.\n\n");
            }
        }
        MatchStatus::Ambiguous => {
            out.push_str("## Ambiguous match\n\n");
            out.push_str(
                "Multiple allow entries compete for this finding. \
Compare the candidates and narrow the selectors. \
Until then, no candidate is selected as authoritative.\n\n",
            );
            if !outcome.candidate_ids.is_empty() {
                out.push_str("Candidate entries:\n\n");
                for id in &outcome.candidate_ids {
                    out.push_str(&format!("- `{}`\n", terminal_text(id)));
                }
                out.push('\n');
            }
        }
        MatchStatus::Stale
        | MatchStatus::Expired
        | MatchStatus::InvalidSelector
        | MatchStatus::MissingRequiredField => {
            out.push_str("## Policy health issue\n\n");
            out.push_str(
                "A policy issue blocks this finding. Inspect the linked entry if present. \
For a strict evaluation, use `check --mode strict`.\n\n",
            );
        }
        _ => {
            out.push_str("## Unknown match status\n\n");
            out.push_str(
                "This result state is newer than the renderer. Treat the finding as requiring review and inspect the machine-readable outcome before taking action.\n\n",
            );
        }
    }

    out.push_str("## Suggested next steps\n\n");
    for (index, action) in next.suggested_actions.iter().enumerate() {
        out.push_str(&format!("{}. {}\n", index + 1, terminal_text(action)));
    }
    out.push('\n');
    if !proof_commands.is_empty() {
        out.push_str("## Proof commands\n\n");
        out.push_str(
            "Commands below are rendered for the current platform shell when paste-safe. \
Structured argv is authoritative in `cargo-allow.why.v1` `next.proof_plans`.\n\n",
        );
        for command in &proof_commands {
            out.push_str(&format!("- `{}`\n", terminal_text(command)));
        }
        out.push('\n');
    }

    // `--quiet` drops the claim boundary the same way the check report does
    // (#4630): the finding, posture, and next-step sections stay. The JSON
    // artifact carries its own claim_boundary field and is untouched.
    if !allow_report::is_quiet() {
        out.push_str("## Claim boundary\n\n");
        out.push_str(
            "`why` reports source-tree / source-syntax matching posture only. \
It does not prove that an exception is safe, that tests are adequate, or that \
macro-expanded / type-aware behavior would match. Proof commands are guidance only \
and are not executed by cargo-allow.\n",
        );
    }
    out
}

#[cfg(test)]
pub(super) fn render_why_json(
    inventory: allow_report::InventoryContext<'_>,
    finding: &Finding,
    outcome: &MatchOutcome,
    candidates: &[WhyCandidate<'_>],
) -> String {
    let inventory = if inventory.completeness.is_some() {
        inventory
    } else {
        inventory.with_completeness("complete")
    };
    render_why_json_with_evaluation_and_scanner_completeness(
        inventory,
        EvaluationContext {
            scope: "scoped",
            locality: "proven",
            reasons: &[],
        },
        finding,
        outcome,
        candidates,
        WhyRenderMetadata::default(),
    )
}

pub(super) fn render_why_json_with_evaluation_and_scanner_completeness(
    inventory: allow_report::InventoryContext<'_>,
    evaluation: EvaluationContext<'_>,
    finding: &Finding,
    outcome: &MatchOutcome,
    candidates: &[WhyCandidate<'_>],
    metadata: WhyRenderMetadata<'_>,
) -> String {
    let WhyRenderMetadata {
        scope,
        scanner_completeness,
        line_targeting,
    } = metadata;
    let next = why_next_steps(finding, outcome, candidates).with_scope(scope);
    let proof_commands = next.proof_commands();
    let path_texts = candidates
        .iter()
        .map(|candidate| candidate.entry.path.as_ref().map(normalize_path))
        .collect::<Vec<_>>();
    let candidate_entries = candidates
        .iter()
        .enumerate()
        .map(|(index, candidate)| allow_report::WhyCandidateEntry {
            id: candidate.entry.id.as_str(),
            kind: candidate.entry.kind.as_str(),
            family: candidate.entry.family.as_deref(),
            path: path_texts.get(index).and_then(|path| path.as_deref()),
            glob: candidate.entry.glob.as_deref(),
            selector_glob: candidate.entry.selector.glob.as_deref(),
            mismatch_reasons: candidate.reasons.as_slice(),
        })
        .collect::<Vec<_>>();
    let proof_plans = next
        .proof_plans
        .iter()
        .map(|plan| allow_report::WhyProofPlan {
            program: plan.program.as_str(),
            args: plan.args.as_slice(),
        })
        .collect::<Vec<_>>();
    let result_class =
        evaluation.result_class_kind_with_scanner_completeness(inventory, scanner_completeness);
    allow_report::render_why_json_with_result_class(
        allow_report::WhyReport {
            inventory,
            evaluation,
            finding,
            outcome,
            line_targeting,
            candidate_entries: &candidate_entries,
            suggested_actions: &next.suggested_actions,
            proof_commands: &proof_commands,
            proof_plans: &proof_plans,
        },
        result_class,
        scanner_completeness,
    )
}

pub(super) fn render_why_target_scan_json(
    inventory: allow_report::InventoryContext<'_>,
    evaluation: EvaluationContext<'_>,
    path: &str,
    status: &str,
    reason: Option<&str>,
) -> String {
    let suggested_actions = vec![
        format!("Repair or reduce the target so the Rust scanner can inspect `{path}`."),
        "Re-run cargo-allow why after the target scan is complete.".to_string(),
        "No add-finding plan was written because the selected target was not fully scanned."
            .to_string(),
    ];
    allow_report::render_why_target_scan_json(allow_report::WhyTargetScanReport {
        inventory,
        evaluation,
        target: allow_report::WhyTargetScan {
            path,
            status,
            reason,
        },
        suggested_actions: &suggested_actions,
        proof_commands: &[],
        proof_plans: &[],
    })
}

pub(super) fn render_why_target_scan_text(
    evaluation: EvaluationContext<'_>,
    inventory: allow_report::InventoryContext<'_>,
    path: &str,
    status: &str,
    reason: Option<&str>,
) -> String {
    let mut out = String::new();
    out.push_str("# Why the selected target could not be fully scanned\n\n");
    out.push_str("## Target scan\n\n");
    out.push_str(&format!("- path: {path}\n- status: {status}\n"));
    if let Some(reason) = reason {
        out.push_str(&format!("- reason: {reason}\n"));
    }
    out.push_str("\n## Evaluation scope\n\n");
    if let Some(result_class) =
        evaluation.result_class_with_scanner_completeness(inventory, Some("partial"))
    {
        out.push_str(&format!("- result_class: {result_class}\n"));
    }
    out.push_str(&format!("- scope: {}\n", evaluation.scope));
    out.push_str(&format!("- locality: {}\n", evaluation.locality));
    out.push_str("- scanner_completeness: partial\n\n");
    out.push_str("No finding was selected and no add-finding plan was written. Repair the target or reduce its size, then re-run `cargo-allow why`.\n");
    out
}
