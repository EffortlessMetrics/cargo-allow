use allow_core::{
    AllowConfig, AllowEntry, CargoAllowError, CargoAllowErrorKind, CargoAllowResult, Finding,
    MatchOutcome, MatchStatus,
};
use allow_match::{CheckMode, evaluate};
#[cfg(test)]
use std::path::Path;

use crate::{
    EvidenceValidationMode, HumanJsonFormat, ProfileArg, SourceTreeReportContext, emit_text,
    evidence_inventory::current_evidence_source_tree_files, load_read_only_world, spec_system,
};

#[path = "explain_args.rs"]
mod explain_args;
#[path = "explain_render.rs"]
mod explain_render;
#[path = "explain_steps.rs"]
mod explain_steps;
#[path = "explain_types.rs"]
mod explain_types;
pub(crate) use explain_args::ExplainArgs;
#[cfg(test)]
use explain_render::{render_explain_entry_json, render_explain_entry_styled};
pub(super) use explain_types::ExplainContext;

pub(crate) fn cmd_explain(args: &ExplainArgs) -> CargoAllowResult<()> {
    if matches!(args.profile, Some(ProfileArg::SpecSystem)) {
        if args.include_untracked {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--include-untracked is not supported with --profile spec-system; remove --include-untracked or drop --profile spec-system",
            ));
        }
        return spec_system::cmd_spec_system_explain(spec_system::SpecSystemExplainCommandArgs {
            artifact_id: &args.id,
            root: &args.root,
            config: args.config.as_deref(),
            format_json: matches!(args.format, HumanJsonFormat::Json),
            output: args.output.as_deref(),
        });
    }

    let crate::world::CoreWorldContext {
        root,
        cfg,
        findings,
        inventory_facts,
        federation: _federation,
    } = load_read_only_world(
        args.root.root.as_deref(),
        args.config.as_deref(),
        true,
        None,
        args.include_untracked,
        EvidenceValidationMode::ReportOnly,
    )?;
    // A follow-up from why or worklist carries the literal ID. A ledger can
    // contain both "42" and "allow-0042", so shorthand is only a fallback.
    let lookup = |id: &str| cfg.allow.iter().find(|entry| entry.id == id);
    let entry = if let Some(exact) = lookup(&args.id) {
        exact
    } else {
        let expanded = normalize_allow_id_shorthand(&args.id);
        lookup(&expanded).ok_or_else(|| missing_allow_entry_error(&expanded))?
    };
    let source_context = SourceTreeReportContext::new(&root, inventory_facts);
    let evidence_source_tree_files =
        current_evidence_source_tree_files(&root, args.include_untracked);
    // One date per command (#4237): evaluation and every lifecycle projection
    // in the detailed renderers plus the common summary read this snapshot,
    // never a fresh clock sample, so a UTC-day rollover mid-command cannot
    // split the surfaces' statuses.
    let as_of = allow_core::SimpleDate::today_utc_approx();
    let scope = crate::core_command_summary::CommandScope {
        root: &root,
        config: args.config.as_deref(),
        include_untracked: args.include_untracked,
    };
    let context = ExplainContext {
        proofs: crate::worklist::ProofCommands(Some(scope)),
        inventory: source_context.inventory(),
        as_of,
    };
    let style = if matches!(args.format, HumanJsonFormat::Human) && args.output.is_none() {
        crate::reporting::output_style()
    } else {
        allow_report::Style::PLAIN
    };
    let (matching_findings, outcomes) = explain_entry_state(&cfg, entry, &findings, as_of);
    // One report build serves both renderings and the summary projection, so
    // the evidence and traceability references are read exactly once.
    let (detail_json, detail_human, suggested_actions) = explain_render::render_explain_report(
        &root,
        entry,
        &matching_findings,
        &outcomes,
        evidence_source_tree_files.as_ref(),
        context,
        |report| {
            (
                allow_report::render_explain_json(report),
                matches!(args.format, HumanJsonFormat::Human)
                    .then(|| allow_report::render_explain_human_styled(report, style)),
                report.suggested_actions.to_vec(),
            )
        },
    );
    // Common operator grammar (#3149). The detailed explain artifact remains
    // authoritative; this projection is additive and derived from the same
    // in-memory entry state without rescanning source or reloading policy.
    let summary = explain_summary(
        &detail_json,
        scope,
        &source_context,
        ExplainEntryFacts {
            entry,
            outcome_statuses: outcomes.iter().map(|outcome| outcome.status).collect(),
            matching_finding_count: matching_findings.len(),
            suggested_actions,
            inventory_facts,
            calendar_expiry_blocks_no_new: cfg.requirements.calendar_expiry_blocks_no_new,
        },
    )?;
    crate::core_command_router::write_summary_artifact(&root, &summary)?;

    let text = match args.format {
        HumanJsonFormat::Human => {
            let mut rendered =
                crate::core_command_summary::render_core_command_summary_human(&summary);
            rendered.push('\n');
            rendered.push_str(detail_human.as_deref().unwrap_or_default());
            rendered
        }
        HumanJsonFormat::Json => detail_json,
    };
    emit_text(args.output.as_deref(), &text)?;
    Ok(())
}

/// Entry-scoped facts `explain` has already computed for the common summary.
struct ExplainEntryFacts<'a> {
    entry: &'a AllowEntry,
    /// Full-ledger finding states remain independent of the entry lifecycle.
    outcome_statuses: Vec<MatchStatus>,
    matching_finding_count: usize,
    suggested_actions: Vec<String>,
    inventory_facts: crate::InventoryFacts,
    /// Legacy calendar-expiry posture of the loaded policy (#4238).
    calendar_expiry_blocks_no_new: bool,
}

/// Build the common operator summary from the entry state explain already holds.
///
/// The relocation-stable semantic identity comes from explain's own JSON
/// artifact, exactly as `audit`, `check`, and `doctor` derive theirs, so the
/// summary never rescans source or reloads policy to describe itself.
fn explain_summary(
    detail_json: &str,
    scope: crate::core_command_summary::CommandScope<'_>,
    source_context: &SourceTreeReportContext,
    facts: ExplainEntryFacts<'_>,
) -> CargoAllowResult<crate::core_command_summary::CoreCommandSummaryV1> {
    let current_status = rendered_explain_current_status(detail_json)?;
    let semantic_identity =
        crate::core_command_router::canonical_semantic_identity(detail_json, Some(scope.root))?;
    let completeness = crate::core_command_router::summary_completeness(&facts.inventory_facts);
    let coverage_limitation = (completeness != effortless_repo_protocol::CompletenessV1::Complete)
        .then(|| crate::core_command_router::partial_coverage_reason(&facts.inventory_facts));
    let inventory_source = source_context.inventory_source();

    // The subject is the explained ledger entry, named in the shared
    // `<subject>:<inventory mode>:current-unpinned` grammar the worktree
    // commands use, with the entry's own scope carried in `paths`.
    let mut subject = crate::core_command_summary::CoreSourceSubjectV1 {
        kind: crate::core_command_summary::CoreSourceSubjectKindV1::ScopedPath,
        repository_identity: format!("local-repository:{semantic_identity}"),
        portable_identity: format!(
            "scoped:allow-entry:{}:{inventory_source}:current-unpinned",
            facts.entry.id
        ),
        base: None,
        head: None,
        paths: entry_scope_paths(facts.entry),
        limitations: Vec::new(),
    };
    subject.limitations.push(
        "the current worktree result is not bound to a commit, tree, or Git-index identity"
            .to_string(),
    );

    crate::core_command_summary::core_command_summary_from_explain(
        crate::core_command_summary::ExplainSummaryFactsV1 {
            tool_version: env!("CARGO_PKG_VERSION").to_string(),
            subject,
            scope,
            completeness,
            coverage_limitation,
            allow_id: facts.entry.id.clone(),
            current_status,
            outcome_statuses: facts.outcome_statuses,
            matching_finding_count: facts.matching_finding_count,
            suggested_actions: facts.suggested_actions,
            calendar_expiry_blocks_no_new: facts.calendar_expiry_blocks_no_new,
            claim_boundary: effortless_repo_protocol::ClaimBoundaryV1::new(
                "cargo-allow explained one source-exception ledger entry against current source-tree syntax only",
            )
            .with_limitations(vec![
                "cargo metadata, rustc, Clippy, build scripts, proc macros, tests, and repository code were not invoked"
                    .to_string(),
                "macro expansion, type information, MIR, control flow, and data flow were not analyzed"
                    .to_string(),
                "one healthy entry does not prove the repository passes the no-new gate".to_string(),
            ]),
        },
    )
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to build core command summary: {error}"),
        )
    })
}

/// Read the canonical status already rendered for this report. Recomputing
/// lifecycle here would sample the clock again after the detailed artifact.
fn rendered_explain_current_status(detail_json: &str) -> CargoAllowResult<MatchStatus> {
    let detail: serde_json::Value = serde_json::from_str(detail_json).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!("failed to parse explain status input: {error}"),
        )
    })?;
    let status = detail
        .pointer("/summary/current_status")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                "explain detail is missing its string summary.current_status",
            )
        })?;
    MatchStatus::ALL
        .iter()
        .copied()
        .find(|candidate| candidate.as_str() == status)
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!("explain detail contains an unknown current status `{status}`"),
            )
        })
}

/// The entry's own declared scope, if it declares one.
fn entry_scope_paths(entry: &AllowEntry) -> Vec<String> {
    if let Some(path) = entry.path.as_deref() {
        return vec![allow_core::normalize_path(path)];
    }
    entry
        .glob
        .as_deref()
        .map(|glob| vec![glob.to_string()])
        .unwrap_or_default()
}

pub(crate) fn missing_allow_entry_error(id: &str) -> CargoAllowError {
    // The generic Usage Next line (review the command syntax) contradicts
    // this failure, whose syntax was correct and whose fix is an existing
    // ID (#4485). Carry the remedy as the typed next step (#4488/#4490);
    // the rendered output is unchanged.
    CargoAllowError::with_kind(CargoAllowErrorKind::Usage, format!("no allow entry `{id}`"))
        .with_next_step("run `cargo-allow list` to see valid IDs, then retry with an existing ID.")
}

/// Expand numeric shorthand after an exact ledger lookup misses (#3166).
///
/// If `raw` is purely numeric, expands to `allow-{raw:04}` (zero-padded to 4
/// digits, matching the ledger's standard id format). Non-numeric ids pass
/// through unchanged. So "42" → "allow-0042", "allow-0272" → "allow-0272".
/// Digits past `usize::MAX` cannot name a real ledger slot, but the unknown-id
/// error must still echo the id the user typed, not silently rewrite it to
/// `allow-0000` (#4497).
fn normalize_allow_id_shorthand(raw: &str) -> String {
    if raw.chars().all(|c| c.is_ascii_digit()) && !raw.is_empty() {
        match raw.parse::<usize>() {
            Ok(n) => format!("allow-{n:04}"),
            Err(_) => format!("allow-{raw}"),
        }
    } else {
        raw.to_string()
    }
}

#[cfg(test)]
fn explain_entry_text(
    root: &Path,
    cfg: &AllowConfig,
    entry: &AllowEntry,
    findings: &[Finding],
    as_of: allow_core::SimpleDate,
) -> String {
    explain_entry_text_with_source_tree_files(
        root,
        cfg,
        entry,
        findings,
        None,
        as_of,
        allow_report::Style::PLAIN,
    )
}

#[cfg(test)]
fn explain_entry_text_with_source_tree_files(
    root: &Path,
    cfg: &AllowConfig,
    entry: &AllowEntry,
    findings: &[Finding],
    evidence_source_tree_files: Option<&std::collections::BTreeSet<String>>,
    as_of: allow_core::SimpleDate,
    style: allow_report::Style,
) -> String {
    let (matching_findings, outcomes) = explain_entry_state(cfg, entry, findings, as_of);
    render_explain_entry_styled(
        root,
        entry,
        &matching_findings,
        &outcomes,
        evidence_source_tree_files,
        as_of,
        style,
    )
}

#[cfg(test)]
fn explain_entry_json(
    root: &Path,
    cfg: &AllowConfig,
    entry: &AllowEntry,
    findings: &[Finding],
    context: ExplainContext<'_>,
) -> String {
    explain_entry_json_with_source_tree_files(root, cfg, entry, findings, None, context)
}

#[cfg(test)]
fn explain_entry_json_with_source_tree_files(
    root: &Path,
    cfg: &AllowConfig,
    entry: &AllowEntry,
    findings: &[Finding],
    evidence_source_tree_files: Option<&std::collections::BTreeSet<String>>,
    context: ExplainContext<'_>,
) -> String {
    let (matching_findings, outcomes) = explain_entry_state(cfg, entry, findings, context.as_of);
    render_explain_entry_json(
        root,
        entry,
        &matching_findings,
        &outcomes,
        evidence_source_tree_files,
        context,
    )
}

fn explain_entry_state(
    cfg: &AllowConfig,
    entry: &AllowEntry,
    findings: &[Finding],
    as_of: allow_core::SimpleDate,
) -> (Vec<Finding>, Vec<MatchOutcome>) {
    // Resolve competition and occurrence limits in the complete ledger before
    // projecting this entry. Evaluating it alone would turn tied candidates
    // into authorizing matches and discard stronger neighboring entries.
    let mut matching_findings = Vec::new();
    let outcomes = evaluate(cfg, findings, CheckMode::NoNew, as_of)
        .into_iter()
        .filter(|outcome| {
            outcome.allow_id.as_deref() == Some(entry.id.as_str())
                || (outcome.status == MatchStatus::Ambiguous
                    && outcome.candidate_ids.contains(&entry.id))
        })
        .map(|mut outcome| {
            // Renderers index the entry-local finding list. Candidate IDs, status,
            // score, and message remain the full-ledger evaluator's result.
            if let Some(finding) = outcome.finding_index.and_then(|index| findings.get(index)) {
                outcome.finding_index = Some(matching_findings.len());
                matching_findings.push(finding.clone());
            }
            outcome
        })
        .collect();
    (matching_findings, outcomes)
}

#[cfg(test)]
pub(crate) fn sample_explain_json_for_contract_test() -> String {
    use allow_core::{FindingKind, Lifecycle, Selector, Span, StructuralIdentity};
    use std::path::PathBuf;

    let mut cfg = AllowConfig::empty();
    let entry = AllowEntry {
        id: "allow-json".to_string(),
        kind: FindingKind::NonRustFile,
        family: None,
        path: Some(PathBuf::from("tracked.file")),
        glob: None,
        owner: "owner".to_string(),
        classification: "classification".to_string(),
        reason: "reason".to_string(),
        evidence: Vec::new(),
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: Lifecycle::empty(),
        selector: Selector {
            ast_kind: Some("tracked_file".to_string()),
            ..Selector::default()
        },
        last_seen: None,
    };
    cfg.allow.push(entry.clone());
    let finding = Finding {
        kind: FindingKind::NonRustFile,
        family: None,
        path: PathBuf::from("tracked.file"),
        span: Some(Span { line: 1, column: 1 }),
        identity: StructuralIdentity::new("file", "tracked_file"),
        message: "test finding".to_string(),
        ledger: None,
    };
    explain_entry_json_with_source_tree_files(
        Path::new("."),
        &cfg,
        &entry,
        &[finding],
        None,
        ExplainContext {
            proofs: Default::default(),
            inventory: allow_report::InventoryContext::source_syntax(
                "git_tracked",
                Some("H:/Code/Rust/cargo-allow"),
                Some(47),
            ),
            as_of: test_support::EXPLAIN_TEST_AS_OF,
        },
    )
}

#[cfg(test)]
#[path = "explain_artifact_tests.rs"]
mod artifact_tests;
#[cfg(test)]
#[path = "explain_test_support.rs"]
mod test_support;
#[cfg(test)]
#[path = "explain_tests.rs"]
mod tests;
