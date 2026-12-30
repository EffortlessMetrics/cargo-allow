use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use allow_core::{AllowConfig, FindingKind, MatchStatus};

use super::{list_rows, list_rows_with_source_tree_files};
use crate::list::test_support::{test_entry, test_finding, test_outcome};

fn list_fixture_dir() -> PathBuf {
    let mut path = std::env::temp_dir();
    path.push(format!(
        "cargo-allow-list-rows-tests-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&path);
    path
}

#[test]
fn entry_reference_diagnostics_for_source_tree_call_presence_observer() {
    let root = list_fixture_dir();
    fs::create_dir_all(root.join("docs"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture docs dir: {err}")));
    fs::write(root.join("docs/untracked.md"), "evidence")
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture evidence file: {err}")));
    let mut cfg = AllowConfig::empty();
    let mut entry = test_entry("allow-diagnostics", FindingKind::Unsafe);
    entry.evidence = vec!["doc:docs/untracked.md".to_string()];
    cfg.allow.push(entry);
    let source_tree_files = BTreeSet::new();

    let rows = list_rows_with_source_tree_files(
        &root,
        &cfg,
        &[],
        &[],
        Some(&source_tree_files),
        allow_core::SimpleDate::today_utc_approx(),
    );

    match rows.as_slice() {
        [row] => {
            assert_eq!(row.id, "allow-diagnostics");
            assert_eq!(row.broken_evidence_references, 1);
        }
        other => assert_eq!(other.len(), 1),
    }

    let _ = fs::remove_dir_all(root);
}

#[test]
fn list_entry_status_call_presence_observer() {
    let mut cfg = AllowConfig::empty();
    let entry = test_entry("allow-new", FindingKind::Panic);
    cfg.allow.push(entry);
    let outcomes = vec![test_outcome(
        MatchStatus::New,
        Some("allow-new"),
        None,
        "new finding",
    )];

    let rows = list_rows(Path::new("."), &cfg, &[], &outcomes);

    match rows.as_slice() {
        [row] => assert_eq!(row.status, MatchStatus::New),
        other => assert_eq!(other.len(), 1),
    }
}

#[test]
fn list_projects_expiry_for_a_matched_entry() {
    let mut cfg = AllowConfig::empty();
    let mut entry = test_entry("allow-expired", FindingKind::Panic);
    entry.lifecycle.expires = Some("2020-01-01".to_string());
    cfg.allow.push(entry);
    let outcomes = vec![test_outcome(
        MatchStatus::Matched,
        Some("allow-expired"),
        Some(0),
        "allow-expired matched",
    )];
    let findings = vec![test_finding(
        FindingKind::Panic,
        Some("unwrap"),
        "tracked.file",
        "unwrap",
    )];

    let rows = list_rows(Path::new("."), &cfg, &findings, &outcomes);
    match rows.as_slice() {
        [row] => assert_eq!(row.status, MatchStatus::Expired),
        rows => assert_eq!(rows.len(), 1),
    }
}

#[test]
fn list_uses_only_assigned_findings_for_counts_and_source_packages() -> Result<(), String> {
    let mut cfg = AllowConfig::empty();
    for id in ["a", "b"] {
        cfg.allow.push(test_entry(id, FindingKind::Panic));
    }
    let findings = ["tied", "assigned"].map(|name| {
        let mut finding = test_finding(FindingKind::Panic, Some("unwrap"), "src/lib.rs", "call");
        finding.identity.crate_name = Some(name.into());
        finding
    });
    let mut tie = test_outcome(MatchStatus::Ambiguous, None, Some(0), "tie");
    tie.candidate_ids = vec!["a".into(), "b".into()];
    let matched = test_outcome(MatchStatus::Matched, Some("a"), Some(1), "winner");
    let rows = list_rows(Path::new("."), &cfg, &findings, &[tie, matched]);
    let actual = rows
        .iter()
        .map(|row| (row.status, row.matches, row.source_package.as_deref()))
        .collect::<Vec<_>>();
    let expected = [
        (MatchStatus::Ambiguous, 1, Some("assigned")),
        (MatchStatus::Ambiguous, 0, None),
    ];
    if actual != expected {
        return Err(format!("mixed tie and assignment: {actual:?}"));
    }
    Ok(())
}

#[test]
fn list_uses_the_evaluation_date_and_preserves_entry_order_and_counts() -> Result<(), String> {
    let mut cfg = AllowConfig::empty();
    let mut expired = test_entry("z", FindingKind::Panic);
    expired.lifecycle.expires = Some("2031-06-01".into());
    let mut due = test_entry("b", FindingKind::Panic);
    due.lifecycle.review_after = Some("2031-06-01".into());
    let mut debt = test_entry("a", FindingKind::Panic);
    debt.classification = "baseline_debt".into();
    cfg.allow
        .extend([expired, due, debt, test_entry("c", FindingKind::Panic)]);
    let outcomes = [
        test_outcome(MatchStatus::Matched, Some("a"), Some(0), "debt"),
        test_outcome(MatchStatus::Matched, Some("z"), Some(1), "first"),
        test_outcome(MatchStatus::Matched, Some("b"), Some(2), "due"),
        test_outcome(MatchStatus::New, None, Some(3), "unassigned"),
        test_outcome(MatchStatus::Matched, Some("z"), Some(4), "second"),
    ];
    for (month, day, expires, review) in [
        (5, 31, MatchStatus::Matched, MatchStatus::Matched),
        (6, 2, MatchStatus::Expired, MatchStatus::ReviewDue),
    ] {
        let today = allow_core::SimpleDate {
            year: 2031,
            month,
            day,
        };
        let rows =
            list_rows_with_source_tree_files(Path::new("."), &cfg, &[], &outcomes, None, today);
        let expected = [
            ("z", expires, 2),
            ("b", review, 1),
            ("a", MatchStatus::BaselineDebt, 1),
            ("c", MatchStatus::Matched, 0),
        ];
        let actual = rows
            .iter()
            .map(|row| (row.id.as_str(), row.status, row.matches))
            .collect::<Vec<_>>();
        if actual != expected {
            return Err(format!("entries at {today:?}: {actual:?}"));
        }
    }
    Ok(())
}
