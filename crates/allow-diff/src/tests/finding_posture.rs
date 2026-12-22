use super::*;
use allow_core::Finding;

#[test]
fn finding_posture_ignores_line_movement_for_same_identity() {
    let base = vec![finding("src/lib.rs", 10, "load")];
    let head = vec![finding("src/lib.rs", 99, "load")];

    let changes = finding_posture_changes(&base, &head);

    assert!(changes.is_empty());
}

#[test]
fn finding_posture_reports_new_and_removed_findings() {
    let base = vec![finding("src/old.rs", 10, "old")];
    let head = vec![finding("src/new.rs", 10, "new")];

    let changes = finding_posture_changes(&base, &head);

    assert!(
        changes.iter().any(|change| {
            change.kind == FindingPostureKind::New && change.path == "src/new.rs"
        })
    );
    assert!(changes.iter().any(|change| {
        change.kind == FindingPostureKind::Removed && change.path == "src/old.rs"
    }));
}

#[test]
fn finding_posture_reports_count_changes_for_same_identity() {
    let base = vec![finding("src/lib.rs", 10, "load")];
    let head = vec![
        finding("src/lib.rs", 10, "load"),
        finding("src/lib.rs", 20, "load"),
    ];

    let changes = finding_posture_changes(&base, &head);

    assert_eq!(changes.len(), 1);
    let change = changes
        .first()
        .unwrap_or_else(|| std::panic::panic_any("expected one posture change"));
    assert_eq!(change.kind, FindingPostureKind::New);
    assert_eq!(change.path, "src/lib.rs");
}

#[test]
fn repeated_findings_keep_their_own_navigation_hints_in_both_directions() -> Result<(), String> {
    let at = |line, column| {
        let mut row = finding("src/lib.rs", line, "load");
        row.span = Some(allow_core::Span { line, column });
        row.identity.line_hint = Some(line);
        row.identity.column_hint = Some(column);
        row
    };
    let check = |fewer: &[Finding], more: &[Finding], want: &[(u32, u32)]| {
        for (base, head, direction) in [
            (fewer, more, FindingPostureKind::New),
            (more, fewer, FindingPostureKind::Removed),
        ] {
            let changes = finding_posture_changes(base, head);
            let hints: Vec<_> = changes.iter().map(|row| (row.line, row.column)).collect();
            let expected = want
                .iter()
                .map(|&(line, column)| (Some(line), Some(column)));
            if !hints.iter().copied().eq(expected)
                || changes.iter().any(|row| {
                    row.kind != direction
                        || row.line != row.identity.line_hint
                        || row.column != row.identity.column_hint
                })
            {
                return Err(format!(
                    "expected {direction:?} at {want:?}, got {changes:?}"
                ));
            }
        }
        Ok(())
    };

    let all = [at(2, 5), at(5, 5), at(5, 21), at(10, 5)];
    check(&[], &all, &[(2, 5), (5, 5), (5, 21), (10, 5)])?;
    check(&[at(5, 5), at(2, 5)], &all, &[(5, 21), (10, 5)])?;
    check(&[at(5, 5)], &[at(5, 5), at(5, 5)], &[(5, 5)])?;
    // Changes in location alone never create a new or removed finding.
    check(&[at(2, 5), at(5, 5)], &[at(3, 5), at(6, 5)], &[])
}

#[test]
fn count_delta_survives_ambiguous_or_absent_coordinates() -> Result<(), String> {
    let mut unlocated = finding("src/lib.rs", 1, "load");
    unlocated.span = None;
    let base = [unlocated.clone(), finding("src/lib.rs", 30, "load")];
    let head = [
        unlocated.clone(),
        finding("src/lib.rs", 40, "load"),
        finding("src/lib.rs", 50, "load"),
    ];
    let changes = finding_posture_changes(&base, &head);
    if changes.len() != 1 || changes.first().and_then(|row| row.line) != Some(40) {
        return Err(format!(
            "expected one unmatched hint in scan order, got {changes:?}"
        ));
    }

    let removed = finding_posture_changes(&[unlocated.clone(), unlocated], &[]);
    if removed.len() != 2
        || removed
            .iter()
            .any(|row| row.line.is_some() || row.column.is_some())
    {
        return Err(format!("missing spans must stay absent, got {removed:?}"));
    }
    Ok(())
}

#[test]
fn finding_posture_preserves_source_package_context() {
    let mut head = finding("src/lib.rs", 10, "load");
    head.identity.crate_name = Some("parser".to_string());

    let changes = finding_posture_changes(&[], &[head]);

    let change = changes
        .first()
        .unwrap_or_else(|| std::panic::panic_any("expected one posture change"));
    assert_eq!(change.source_package.as_deref(), Some("parser"));
}

#[test]
fn finding_posture_preserves_source_location_hints() {
    let head = finding("src/lib.rs", 42, "load");

    let changes = finding_posture_changes(&[], &[head]);

    let change = changes
        .first()
        .unwrap_or_else(|| std::panic::panic_any("expected one posture change"));
    assert_eq!(change.line, Some(42));
    assert_eq!(change.column, Some(1));
}

#[test]
fn finding_posture_preserves_structural_identity_context() {
    let head = finding("src/lib.rs", 42, "load");

    let changes = finding_posture_changes(&[], &[head]);

    let change = changes
        .first()
        .unwrap_or_else(|| std::panic::panic_any("expected one posture change"));
    assert_eq!(change.identity.ast_kind, "unsafe_fn");
    assert_eq!(change.identity.container.as_deref(), Some("load"));
    assert_eq!(
        change.identity.normalized_snippet_hash.as_deref(),
        Some("fnv1a64:load")
    );
}
