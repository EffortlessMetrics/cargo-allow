use super::*;
use allow_core::{Finding, FindingKind, MatchOutcome, MatchStatus, Span, StructuralIdentity};
use std::path::PathBuf;

fn context(source: &'static str) -> ReportContext<'static> {
    ReportContext::source_syntax(source, None, None, None)
}

#[test]
fn human_report_summarizes_non_rust_inventory() {
    let findings = vec![
        file_finding(FindingKind::NonRustFile, "configuration", ".gitignore"),
        file_finding(
            FindingKind::GeneratedCode,
            "generated_code",
            "schemas/api.yaml",
        ),
    ];
    let outcomes = vec![
        outcome(MatchStatus::Matched, Some(0)),
        outcome(MatchStatus::New, Some(1)),
    ];

    let text = render_human_with_context(
        "audit",
        &findings,
        &outcomes,
        false,
        ReportContext::source_syntax(
            "filesystem_fallback",
            Some("fixtures/snapshot"),
            Some(2),
            None,
        ),
    );

    assert!(text.contains(
        "Inventory: source_tree/source_syntax via filesystem_fallback; files scanned: 2"
    ));
    assert!(text.contains("Source tree root: fixtures/snapshot"));
    assert!(text.contains("Non-Rust file inventory:"));
    assert!(text.contains("files scanned              2"));
    assert!(text.contains("new                        1"));
    assert!(text.contains("generated                  1"));
    assert!(text.contains("configuration"));
    assert!(text.contains("generated_code"));
    assert!(text.contains("    matched      configuration            .gitignore"));
    assert!(text.contains("schemas/api.yaml"));
    assert!(text.contains("did not invoke Cargo metadata"));
    assert!(text.contains("external evidence tools"));
    assert!(text.contains("repository code"));
}

#[test]
fn human_report_discloses_inventory_completeness() {
    let context = ReportContext::source_syntax(
        "filesystem_fallback",
        Some("fixtures/snapshot"),
        Some(2),
        None,
    )
    .with_inventory_completeness("fallback");
    let text = render_human_with_context("audit", &[], &[], false, context);

    assert!(text.contains("completeness: fallback"));
}

#[test]
fn markdown_report_summarizes_non_rust_inventory() {
    let findings = vec![file_finding(
        FindingKind::NonRustFile,
        "ci_declarative",
        ".github/workflows/ci.yml",
    )];
    let outcomes = vec![outcome(MatchStatus::Matched, Some(0))];

    let text = render_markdown_with_context(
        "audit",
        &findings,
        &outcomes,
        false,
        ReportContext::source_syntax(
            "git_tracked",
            Some("H:/Code/Rust/cargo-allow"),
            Some(1),
            None,
        ),
    );

    assert!(text.contains(
        "Inventory: `source_tree` / `source_syntax` via `git_tracked`; files scanned: `1`"
    ));
    assert!(text.contains("Source tree root: `H:/Code/Rust/cargo-allow`"));
    assert!(text.contains("## Non-Rust File Inventory"));
    assert!(text.contains("| Files scanned | 1 |"));
    assert!(text.contains("| `ci_declarative` | 1 |"));
    assert!(text.contains("| `matched` | `ci_declarative` | `.github/workflows/ci.yml` |"));
    assert!(!text.contains("## Non-matched outcomes"));
    assert!(text.contains("did not invoke Cargo metadata"));
    assert!(text.contains("external evidence tools"));
    assert!(text.contains("proc macros"));
}

#[test]
fn human_report_discloses_omitted_non_rust_inventory_rows() {
    // HUMAN_FILE_ROW_LIMIT is 20; we render 21 findings so exactly one is omitted.
    let findings = (0..21)
        .map(|index| {
            file_finding(
                FindingKind::NonRustFile,
                "documentation",
                &format!("docs/{index}.md"),
            )
        })
        .collect::<Vec<_>>();
    let outcomes = (0..21)
        .map(|index| outcome(MatchStatus::Matched, Some(index)))
        .collect::<Vec<_>>();

    let text = render_human_with_context(
        "audit",
        &findings,
        &outcomes,
        false,
        ReportContext::source_syntax("git_tracked", None, Some(21), None),
    );

    assert!(text.contains("... 1 additional non-Rust file omitted from this listing"));
}

#[test]
fn markdown_report_discloses_omitted_non_rust_inventory_rows() {
    // MARKDOWN_FILE_ROW_LIMIT is 30; we render 31 findings so exactly one is omitted.
    let findings = (0..31)
        .map(|index| {
            file_finding(
                FindingKind::NonRustFile,
                "documentation",
                &format!("docs/{index}.md"),
            )
        })
        .collect::<Vec<_>>();
    let outcomes = (0..31)
        .map(|index| outcome(MatchStatus::Matched, Some(index)))
        .collect::<Vec<_>>();

    let text = render_markdown_with_context(
        "audit",
        &findings,
        &outcomes,
        false,
        ReportContext::source_syntax("git_tracked", None, Some(31), None),
    );

    assert!(text.contains("1 additional non-Rust file omitted from this listing."));
}

#[test]
fn markdown_audit_report_includes_review_summary() {
    let findings = vec![
        file_finding(FindingKind::NonRustFile, "shell_script", "scripts/new.sh"),
        file_finding(FindingKind::Unsafe, "unsafe_block", "src/ffi.rs"),
    ];
    let outcomes = vec![
        MatchOutcome {
            status: MatchStatus::New,
            allow_id: None,
            candidate_ids: Vec::new(),
            finding_index: Some(0),
            message: "unreceipted shell script at scripts/new.sh".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::EvidenceMissing,
            allow_id: Some("allow-unsafe-ffi".to_string()),
            candidate_ids: Vec::new(),
            finding_index: Some(1),
            message: "allow-unsafe-ffi matched unsafe finding but has no evidence".to_string(),
            score: 0,
        },
    ];

    let text =
        render_markdown_with_context("audit", &findings, &outcomes, false, context("git_tracked"));

    assert!(text.contains("## Audit Summary"));
    assert!(text.contains("| Match outcomes | 2 |"));
    assert!(text.contains("| Review items | 2 |"));
    assert!(text.contains("| New unreceipted | 1 |"));
    assert!(text.contains("| Review due | 0 |"));
    assert!(text.contains("| Stale | 0 |"));
    assert!(text.contains("| Ambiguous | 0 |"));
    assert!(text.contains("| Invalid selectors | 0 |"));
    assert!(text.contains("| Missing required fields | 0 |"));
    assert!(text.contains("| Evidence gaps | 1 |"));
    assert!(
        text.contains("Recommended next step: review the queue below before tightening policy.")
    );
    assert!(text.contains("## Audit Remediation Roadmap"));
    assert!(
        text.contains("| new unreceipted | `cargo-allow worklist --status new --format json` |")
    );
    assert!(text.contains(
        "| missing evidence | `cargo-allow worklist --missing-evidence --format json` |"
    ));
    assert!(text.contains("## Audit Review Queue"));
    assert!(text.contains("- `new`: unreceipted shell script at scripts/new.sh"));
    assert!(text.contains(
        "- `evidence_missing`: allow-unsafe-ffi matched unsafe finding but has no evidence"
    ));
}

#[test]
fn human_audit_report_summarizes_source_exception_inventory() {
    let findings = vec![
        file_finding(FindingKind::Panic, "unwrap", "src/lib.rs"),
        file_finding(FindingKind::Unsafe, "unsafe_block", "src/ffi.rs"),
    ];
    let outcomes = vec![
        outcome(MatchStatus::Matched, Some(0)),
        outcome(MatchStatus::New, Some(1)),
    ];

    let text =
        render_human_with_context("audit", &findings, &outcomes, false, context("git_tracked"));

    assert!(text.contains("Source exception inventory:"));
    assert!(text.contains("findings                 2"));
    assert!(text.contains("panic"));
    assert!(text.contains("unsafe"));
    assert!(text.contains("panic.unwrap"));
    assert!(text.contains("unsafe.unsafe_block"));
    assert!(text.contains("total=1 matched=1 new=0 review_items=0"));
    assert!(text.contains("total=1 matched=0 new=1 review_items=1"));
}

#[test]
fn markdown_audit_report_summarizes_source_exception_inventory() {
    let findings = vec![
        file_finding(FindingKind::Panic, "unwrap", "src/lib.rs"),
        file_finding(FindingKind::Unsafe, "unsafe_block", "src/ffi.rs"),
    ];
    let outcomes = vec![
        outcome(MatchStatus::Matched, Some(0)),
        outcome(MatchStatus::New, Some(1)),
    ];

    let text =
        render_markdown_with_context("audit", &findings, &outcomes, false, context("git_tracked"));

    assert!(text.contains("## Source Exception Inventory"));
    assert!(text.contains("Findings inventoried: `2`"));
    assert!(text.contains("| `panic` | 1 | 1 | 0 | 0 |"));
    assert!(text.contains("| `unsafe` | 1 | 0 | 1 | 1 |"));
    assert!(text.contains("| `panic.unwrap` | 1 | 1 | 0 | 0 |"));
    assert!(text.contains("| `unsafe.unsafe_block` | 1 | 0 | 1 | 1 |"));
}

#[test]
fn human_audit_report_discloses_omitted_review_queue_items() {
    let outcomes = audit_review_queue_outcomes(21);

    let text = render_human_with_context("audit", &[], &outcomes, false, context("git_tracked"));

    assert!(text.contains("Audit review queue:"));
    assert!(text.contains("... 1 additional audit review item omitted from this queue"));
}

#[test]
fn markdown_audit_report_discloses_omitted_review_queue_items() {
    let outcomes = audit_review_queue_outcomes(21);

    let text = render_markdown_with_context("audit", &[], &outcomes, false, context("git_tracked"));

    assert!(text.contains("## Audit Review Queue"));
    assert!(text.contains("1 additional audit review item omitted from this queue."));
}

#[test]
fn reports_keep_worktree_repairs_out_of_commit_diffs() -> Result<(), String> {
    let mut report = context("git_tracked");
    report.broken_evidence_links = Some(1);
    for head_revision in [None, Some("HEAD")] {
        report.diff_analysis = Some(DiffAnalysisContext {
            head_revision,
            ..DiffAnalysisContext::default()
        });
        for (format, output) in [
            (
                "human",
                render_human_with_context("diff", &[], &[], true, report),
            ),
            (
                "markdown",
                render_markdown_with_context("diff", &[], &[], true, report),
            ),
            (
                "html",
                render_html_with_context("diff", &[], &[], true, report),
            ),
        ] {
            if output.contains("cargo-allow worklist --broken-evidence") != head_revision.is_none()
            {
                return Err(format!(
                    "wrong {format} repair queue for {head_revision:?}: {output}"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn staged_reports_never_direct_a_worktree_repair() -> Result<(), String> {
    let mut staged = context("git_index_staged_candidate");
    staged.policy_missing_evidence_entries = Some(2);
    let outcomes = [
        outcome(MatchStatus::Stale, None),
        outcome(MatchStatus::New, None),
    ];
    for text in [
        render_human_with_context("check", &[], &outcomes, true, staged),
        render_markdown_with_context("check", &[], &outcomes, true, staged),
        render_html_with_context("check", &[], &outcomes, true, staged),
    ] {
        if !text.contains("git diff --cached")
            || ["worklist", "prune", "propose", "why"]
                .iter()
                .any(|verb| text.contains(&format!("cargo-allow {verb} ")))
        {
            return Err(format!("expected only staged review guidance: {text}"));
        }
    }
    Ok(())
}

#[test]
fn failed_check_prioritizes_denied_and_new_rows_before_truncation() -> Result<(), String> {
    let mut outcomes = (0..120)
        .map(|index| MatchOutcome {
            status: MatchStatus::ReviewDue,
            message: format!("routine review {index}"),
            ..outcome(MatchStatus::ReviewDue, None)
        })
        .collect::<Vec<_>>();
    for (status, message) in [
        (MatchStatus::New, "new in <first.rs>"),
        (MatchStatus::New, "new in second.rs"),
        (MatchStatus::Stale, "denied stale row"),
        (MatchStatus::New, "new in <first.rs>"),
    ] {
        outcomes.push(MatchOutcome {
            message: message.to_string(),
            ..outcome(status, None)
        });
    }
    let denied = ["review_items".to_string(), "stale".to_string()];
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.denied_classes = Some(&denied);
    for (text, omitted) in [
        (
            render_human_with_context("check", &[], &outcomes, true, context),
            43,
        ),
        (
            render_markdown_with_context("check", &[], &outcomes, true, context),
            23,
        ),
    ] {
        let mut rest = text.as_str();
        for expected in [
            "denied stale row",
            "new in <first.rs> (2 occurrences)",
            "new in second.rs",
            "routine review 0",
            "routine review 1",
        ] {
            rest = rest
                .split_once(expected)
                .ok_or_else(|| format!("missing or misplaced {expected}: {text}"))?
                .1;
        }
        if !rest.contains(&format!(
            "{omitted} additional non-matched outcomes omitted"
        )) {
            return Err(format!("wrong omitted count: {text}"));
        }
    }
    // HTML keeps individual rows. Sorting must preserve duplicates and
    // escaping and the omission count must use the undeduplicated total.
    let html = render_html_with_context("check", &[], &outcomes, true, context);
    let mut rest = html.as_str();
    for expected in [
        "denied stale row",
        "new in &lt;first.rs&gt;",
        "new in second.rs",
        "new in &lt;first.rs&gt;",
        "routine review 0",
        "24 more non-matched outcomes omitted",
    ] {
        rest = rest
            .split_once(expected)
            .ok_or_else(|| format!("missing or misplaced {expected}: {html}"))?
            .1;
    }
    let audit = render_html_with_context("audit", &[], &outcomes, true, context);
    let rows = audit
        .split_once("<h2>Non-matched Outcomes</h2>")
        .ok_or("missing non-matched outcomes")?
        .1;
    if !rows.contains("routine review 0") || rows.contains("denied stale row") {
        return Err("failed audit changed the original row order".into());
    }
    Ok(())
}

#[test]
fn human_report_discloses_omitted_non_matched_outcomes() {
    let outcomes = (0..81)
        .map(|index| MatchOutcome {
            status: MatchStatus::New,
            allow_id: None,
            candidate_ids: Vec::new(),
            finding_index: None,
            message: format!("new source exception {index}"),
            score: 0,
        })
        .collect::<Vec<_>>();

    let text = render_human_with_context("check", &[], &outcomes, true, context("git_tracked"));

    assert!(text.contains("... 1 additional non-matched outcome omitted from this listing"));
}

#[test]
fn markdown_report_discloses_omitted_non_matched_outcomes() {
    let outcomes = (0..101)
        .map(|index| MatchOutcome {
            status: MatchStatus::New,
            allow_id: None,
            candidate_ids: Vec::new(),
            finding_index: None,
            message: format!("new source exception {index}"),
            score: 0,
        })
        .collect::<Vec<_>>();

    let text = render_markdown_with_context("check", &[], &outcomes, true, context("git_tracked"));

    assert!(text.contains("1 additional non-matched outcome omitted from this listing."));
}

#[test]
fn human_audit_report_includes_review_summary() {
    let findings = vec![
        file_finding(FindingKind::NonRustFile, "shell_script", "scripts/new.sh"),
        file_finding(FindingKind::Unsafe, "unsafe_block", "src/ffi.rs"),
    ];
    let outcomes = vec![
        MatchOutcome {
            status: MatchStatus::New,
            allow_id: None,
            candidate_ids: Vec::new(),
            finding_index: Some(0),
            message: "unreceipted shell script at scripts/new.sh".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::EvidenceMissing,
            allow_id: Some("allow-unsafe-ffi".to_string()),
            candidate_ids: Vec::new(),
            finding_index: Some(1),
            message: "allow-unsafe-ffi matched unsafe finding but has no evidence".to_string(),
            score: 0,
        },
    ];

    let text =
        render_human_with_context("audit", &findings, &outcomes, false, context("git_tracked"));

    assert!(text.contains("Audit summary:"));
    assert!(text.contains("match_outcomes"));
    assert!(text.contains("review_items"));
    assert!(text.contains("new_unreceipted"));
    assert!(text.contains("review_due"));
    assert!(text.contains("stale"));
    assert!(text.contains("ambiguous"));
    assert!(text.contains("invalid_selector"));
    assert!(text.contains("missing_required_field"));
    assert!(text.contains("evidence_gaps"));
    assert!(
        text.contains("Recommended next step: review the queue below before tightening policy.")
    );
    assert!(text.contains("Audit remediation roadmap:"));
    assert!(text.contains("new unreceipted: cargo-allow worklist --status new --format json"));
    assert!(
        text.contains("missing evidence: cargo-allow worklist --missing-evidence --format json")
    );
    assert!(text.contains("Audit review queue:"));
    assert!(text.contains("new: unreceipted shell script at scripts/new.sh"));
    assert!(
        text.contains(
            "evidence_missing: allow-unsafe-ffi matched unsafe finding but has no evidence"
        )
    );
}

#[test]
fn human_audit_report_routes_evidence_repairs_even_with_review_queue() {
    let outcomes = vec![MatchOutcome {
        status: MatchStatus::New,
        allow_id: None,
        candidate_ids: Vec::new(),
        finding_index: None,
        message: "unreceipted source exception".to_string(),
        score: 0,
    }];
    let mut context = context("git_tracked");
    context.policy_missing_evidence_entries = Some(2);
    context.broken_evidence_links = Some(1);
    context.weak_evidence_references = Some(1);

    let text = render_human_with_context("audit", &[], &outcomes, false, context);

    assert!(
        text.contains("Recommended next step: review the queue below before tightening policy.")
    );
    assert!(text.contains("Audit remediation roadmap:"));
    assert!(text.contains("new unreceipted: cargo-allow worklist --status new --format json"));
    assert!(
        text.contains("missing evidence: cargo-allow worklist --missing-evidence --format json")
    );
    assert!(
        text.contains(
            "broken evidence links: cargo-allow worklist --broken-evidence --format json"
        )
    );
    assert!(
        text.contains(
            "weak evidence references: cargo-allow worklist --weak-evidence --format json"
        )
    );
    assert!(text.contains("Evidence repair queues:"));
    assert!(text.contains("cargo-allow worklist --broken-evidence --format json"));
    assert!(text.contains("cargo-allow worklist --missing-evidence --format json"));
    assert!(text.contains("cargo-allow worklist --weak-evidence --format json"));
    assert!(text.contains("Audit review queue:"));
}

#[test]
fn markdown_audit_report_routes_evidence_repairs_even_with_review_queue() {
    let outcomes = vec![MatchOutcome {
        status: MatchStatus::New,
        allow_id: None,
        candidate_ids: Vec::new(),
        finding_index: None,
        message: "unreceipted source exception".to_string(),
        score: 0,
    }];
    let mut context = context("git_tracked");
    context.policy_missing_evidence_entries = Some(2);
    context.broken_evidence_links = Some(1);
    context.weak_evidence_references = Some(1);

    let text = render_markdown_with_context("audit", &[], &outcomes, false, context);

    assert!(
        text.contains("Recommended next step: review the queue below before tightening policy.")
    );
    assert!(text.contains("## Audit Remediation Roadmap"));
    assert!(
        text.contains("| new unreceipted | `cargo-allow worklist --status new --format json` |")
    );
    assert!(text.contains(
        "| missing evidence | `cargo-allow worklist --missing-evidence --format json` |"
    ));
    assert!(text.contains(
        "| broken evidence links | `cargo-allow worklist --broken-evidence --format json` |"
    ));
    assert!(text.contains(
        "| weak evidence references | `cargo-allow worklist --weak-evidence --format json` |"
    ));
    assert!(text.contains("### Evidence Repair Queues"));
    assert!(text.contains("`cargo-allow worklist --broken-evidence --format json`"));
    assert!(text.contains("`cargo-allow worklist --missing-evidence --format json`"));
    assert!(text.contains("`cargo-allow worklist --weak-evidence --format json`"));
    assert!(text.contains("## Audit Review Queue"));
}

#[test]
fn human_audit_report_routes_clean_policy_to_no_new_ci() {
    let text = render_human_with_context("audit", &[], &[], false, context("git_tracked"));

    assert!(text.contains("Audit summary:"));
    assert!(text.contains("review_items"));
    assert!(text.contains(" 0\n"));
    assert!(text.contains("Recommended next step: keep `cargo-allow check --mode no-new` in CI."));
    assert!(!text.contains("Audit remediation roadmap:"));
    assert!(!text.contains("Audit review queue:"));
}

#[test]
fn markdown_audit_report_routes_lifecycle_and_selector_remediation() {
    let outcomes = vec![
        MatchOutcome {
            status: MatchStatus::Expired,
            allow_id: Some("allow-expired".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-expired is expired".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::ReviewDue,
            allow_id: Some("allow-review".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-review is due for review".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::Stale,
            allow_id: Some("allow-stale".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-stale is stale".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::Ambiguous,
            allow_id: Some("allow-ambiguous".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-ambiguous is ambiguous".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::InvalidSelector,
            allow_id: Some("allow-invalid".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-invalid selector is invalid".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::MissingRequiredField,
            allow_id: Some("allow-missing".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-missing lacks required policy fields".to_string(),
            score: 0,
        },
    ];

    let text = render_markdown_with_context("audit", &[], &outcomes, false, context("git_tracked"));

    assert!(text.contains("| Expired | 1 |"));
    assert!(text.contains("| Review due | 1 |"));
    assert!(text.contains("| Stale | 1 |"));
    assert!(text.contains("| Ambiguous | 1 |"));
    assert!(text.contains("| Invalid selectors | 1 |"));
    assert!(text.contains("| Missing required fields | 1 |"));
    assert!(text.contains("## Audit Remediation Roadmap"));
    assert!(text.contains("| expired | `cargo-allow worklist --status expired --format json` |"));
    assert!(
        text.contains("| review due | `cargo-allow worklist --status review_due --format json` |")
    );
    assert!(text.contains("| stale | `cargo-allow prune --stale --dry-run --format json --output target/cargo-allow/prune.json` |"));
    assert!(
        text.contains("| ambiguous | `cargo-allow worklist --status ambiguous --format json` |")
    );
    assert!(text.contains(
        "| invalid selectors | `cargo-allow worklist --status invalid_selector --format json` |"
    ));
    assert!(text.contains("| missing required fields | `cargo-allow worklist --status missing_required_field --format json` |"));
}

#[test]
fn markdown_audit_report_counts_policy_baseline_debt_context() {
    let text = render_markdown_with_context(
        "audit",
        &[],
        &[],
        false,
        ReportContext::source_syntax("git_tracked", None, None, Some(3)),
    );

    assert!(text.contains("| Review items | 3 |"));
    assert!(text.contains("| Baseline debt | 3 |"));
    assert!(text.contains("cargo-allow worklist --baseline-debt --format json"));
    assert!(!text.contains("## Audit Review Queue"));
}

#[test]
fn markdown_audit_report_counts_broken_evidence_links_context() {
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.broken_evidence_links = Some(2);
    let text = render_markdown_with_context("audit", &[], &[], false, context);

    assert!(text.contains("| Review items | 2 |"));
    assert!(text.contains("| Broken evidence links | 2 |"));
    assert!(text.contains("worklist --broken-evidence --format json"));
    assert!(text.contains("repair broken local evidence/link references"));
    assert!(!text.contains("## Audit Review Queue"));
}

#[test]
fn markdown_audit_report_counts_weak_evidence_references_context() {
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.weak_evidence_references = Some(2);
    let text = render_markdown_with_context("audit", &[], &[], false, context);

    assert!(text.contains("| Review items | 2 |"));
    assert!(text.contains("| Weak evidence/link references | 2 |"));
    assert!(text.contains("worklist --weak-evidence --format json"));
    assert!(text.contains("replace unstructured or unknown-prefix evidence/link references"));
    assert!(!text.contains("## Audit Review Queue"));
}

#[test]
fn markdown_audit_report_counts_policy_missing_evidence_context() {
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.policy_missing_evidence_entries = Some(4);
    let text = render_markdown_with_context("audit", &[], &[], false, context);

    assert!(text.contains("| Review items | 4 |"));
    assert!(text.contains("| Policy missing evidence | 4 |"));
    assert!(text.contains("worklist --format json"));
    assert!(text.contains("add `--missing-evidence` to focus that queue"));
    assert!(!text.contains("## Audit Review Queue"));
}

#[test]
fn text_reports_include_review_due_and_invalid_selector_counts() {
    let outcomes = vec![
        MatchOutcome {
            status: MatchStatus::ReviewDue,
            allow_id: Some("allow-review".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-review is due for review".to_string(),
            score: 0,
        },
        MatchOutcome {
            status: MatchStatus::InvalidSelector,
            allow_id: Some("allow-invalid".to_string()),
            candidate_ids: Vec::new(),
            finding_index: None,
            message: "allow-invalid selector is invalid".to_string(),
            score: 0,
        },
    ];

    let human = render_human("check", &[], &outcomes, true);
    let markdown = render_markdown("check", &[], &outcomes, true);

    assert!(human.contains("review_due"));
    assert!(human.contains("invalid_selector"));
    assert!(markdown.contains("| `review_due` | 1 |"));
    assert!(markdown.contains("| `invalid_selector` | 1 |"));
}

#[test]
fn check_text_reports_policy_baseline_debt_context() {
    let context = ReportContext::source_syntax("git_tracked", None, None, Some(3));
    let human = render_human_with_context("check", &[], &[], false, context);
    let markdown = render_markdown_with_context("check", &[], &[], false, context);

    assert!(human.contains("policy_baseline_debt"));
    assert!(human.contains("3"));
    assert!(markdown.contains("| `baseline_debt` | 0 |"));
    assert!(markdown.contains("| `policy_baseline_debt` | 3 |"));
}

#[test]
fn check_text_reports_broken_evidence_links_context() {
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.broken_evidence_links = Some(2);
    let human = render_human_with_context("check", &[], &[], false, context);
    let markdown = render_markdown_with_context("check", &[], &[], false, context);

    assert!(human.contains("broken_evidence_links"));
    assert!(human.contains("2"));
    assert!(markdown.contains("| `broken_evidence_links` | 2 |"));
}

#[test]
fn check_text_reports_weak_evidence_references_context() {
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.weak_evidence_references = Some(2);
    let human = render_human_with_context("check", &[], &[], false, context);
    let markdown = render_markdown_with_context("check", &[], &[], false, context);

    assert!(human.contains("weak_evidence_references"));
    assert!(human.contains("2"));
    assert!(markdown.contains("| `weak_evidence_references` | 2 |"));
}

#[test]
fn check_text_reports_policy_missing_evidence_context() {
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.policy_missing_evidence_entries = Some(4);
    let human = render_human_with_context("check", &[], &[], false, context);
    let markdown = render_markdown_with_context("check", &[], &[], false, context);

    assert!(human.contains("policy_missing_evidence"));
    assert!(human.contains("4"));
    assert!(markdown.contains("| `policy_missing_evidence` | 4 |"));
}

#[test]
fn check_text_reports_evidence_repair_queues_without_audit_queue() {
    let mut context = ReportContext::source_syntax("git_tracked", None, None, None);
    context.policy_missing_evidence_entries = Some(2);
    context.broken_evidence_links = Some(1);
    context.weak_evidence_references = Some(1);
    let human = render_human_with_context("check", &[], &[], true, context);
    let markdown = render_markdown_with_context("check", &[], &[], true, context);

    assert!(human.contains("Evidence repair queues:"));
    assert!(human.contains("cargo-allow worklist --broken-evidence --format json"));
    assert!(human.contains("cargo-allow worklist --missing-evidence --format json"));
    assert!(human.contains("cargo-allow worklist --weak-evidence --format json"));
    assert!(!human.contains("Audit review queue:"));
    assert!(markdown.contains("### Evidence Repair Queues"));
    assert!(markdown.contains("`cargo-allow worklist --missing-evidence --format json`"));
    assert!(!markdown.contains("## Audit Review Queue"));
}

fn file_finding(kind: FindingKind, family: &str, path: &str) -> Finding {
    Finding {
        kind,
        family: Some(family.to_string()),
        path: PathBuf::from(path),
        span: Some(Span { line: 1, column: 1 }),
        identity: StructuralIdentity::new("file", "tracked_file"),
        message: "tracked non-Rust file".to_string(),
        ledger: None,
    }
}

fn outcome(status: MatchStatus, finding_index: Option<usize>) -> MatchOutcome {
    MatchOutcome {
        status,
        allow_id: None,
        candidate_ids: Vec::new(),
        finding_index,
        message: String::new(),
        score: 0,
    }
}

fn audit_review_queue_outcomes(count: usize) -> Vec<MatchOutcome> {
    (0..count)
        .map(|index| MatchOutcome {
            status: MatchStatus::New,
            allow_id: None,
            candidate_ids: Vec::new(),
            finding_index: None,
            message: format!("new source exception {index}"),
            score: 0,
        })
        .collect()
}

#[test]
fn audit_dedupes_identical_review_queue_lines_with_count() {
    let dup = |index: usize| MatchOutcome {
        status: MatchStatus::ReviewDue,
        allow_id: Some("allow-0284".to_string()),
        candidate_ids: Vec::new(),
        finding_index: Some(index),
        message: "allow-0284 matched but review is due after 2026-09-22".to_string(),
        score: 90,
    };
    let outcomes = vec![dup(0), dup(1), dup(2), dup(3)];
    // Human audit prints review_due only in the queue (trailing list excludes
    // queue statuses), so the deduped message appears exactly once, counted.
    let text = render_human_with_context("audit", &[], &outcomes, false, context("git_tracked"));
    assert_eq!(
        text.matches("review is due after 2026-09-22").count(),
        1,
        "{text}"
    );
    assert_eq!(text.matches("(4 occurrences)").count(), 1, "{text}");
    // Markdown renders queue + non-matched sections; each dedupes to one line.
    let md = render_markdown_with_context("audit", &[], &outcomes, false, context("git_tracked"));
    assert_eq!(
        md.matches("review is due after 2026-09-22").count(),
        2,
        "{md}"
    );
    assert_eq!(md.matches("(4 occurrences)").count(), 2, "{md}");
}
