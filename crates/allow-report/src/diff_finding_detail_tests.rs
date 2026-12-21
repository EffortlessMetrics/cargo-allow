use allow_core::StructuralIdentity;

use crate::diff_finding_detail::structural_identity_summary;
use crate::{DiffFindingChange, DiffInspectionScope};

#[test]
fn structural_identity_summary_renders_stable_ordered_fields() {
    let mut identity = StructuralIdentity::new("rust", "call_expr");
    identity.module = Some("crate::module".to_string());
    identity.container = Some("impl Parser".to_string());
    identity.callee = Some("parse".to_string());
    identity.macro_name = Some("assert_eq".to_string());
    identity.lint = Some("clippy::unwrap_used".to_string());
    identity.symbol = Some("Parser::parse".to_string());
    identity.receiver_fingerprint = Some("receiver-123".to_string());
    identity.target_fingerprint = Some("target-456".to_string());
    identity.normalized_snippet_hash = Some("snippet-789".to_string());

    let summary = structural_identity_summary(&identity);

    assert_eq!(
        summary,
        "ast_kind=call_expr,module=crate::module,container=impl Parser,\
callee=parse,macro_name=assert_eq,lint=clippy::unwrap_used,\
symbol=Parser::parse,receiver_fingerprint=receiver-123,\
target_fingerprint=target-456,normalized_snippet_hash=snippet-789"
    );
}

#[test]
fn structural_identity_summary_trims_values_and_omits_empty_fields() {
    let mut identity = StructuralIdentity::new("rust", "  unsafe_block  ");
    identity.module = Some("  crate::scanner  ".to_string());
    identity.container = Some("   ".to_string());
    identity.callee = Some(" visit_unsafe ".to_string());
    identity.macro_name = Some(String::new());
    identity.lint = Some(" clippy::panic ".to_string());
    identity.symbol = Some(" ".to_string());
    identity.receiver_fingerprint = Some(" receiver ".to_string());
    identity.target_fingerprint = None;
    identity.normalized_snippet_hash = Some(" hash ".to_string());

    let summary = structural_identity_summary(&identity);

    assert_eq!(
        summary,
        "ast_kind=unsafe_block,module=crate::scanner,callee=visit_unsafe,\
lint=clippy::panic,receiver_fingerprint=receiver,\
normalized_snippet_hash=hash"
    );
}

#[test]
fn structural_identity_summary_returns_empty_for_blank_identity() {
    let identity = StructuralIdentity::new("rust", "   ");

    let summary = structural_identity_summary(&identity);

    assert_eq!(summary, "");
}

fn finding(path: &str, line: Option<u32>) -> DiffFindingChange<'_> {
    DiffFindingChange {
        change: "new",
        movement: "introduced",
        posture_delta: "review_required",
        changed_in_diff: true,
        subject: None,
        allow_id: None,
        ledger_id: None,
        lane: None,
        key: "panic|unwrap",
        kind: "panic",
        family: Some("unwrap"),
        path,
        line,
        column: None,
        source_package: None,
        identity: None,
    }
}

fn reports(rows: &[DiffFindingChange<'_>], scope: DiffInspectionScope<'_>) -> [String; 2] {
    [
        crate::render_diff_finding_changes_human_scoped(rows, crate::Style::PLAIN, scope),
        crate::render_diff_finding_changes_markdown_scoped(rows, scope),
    ]
}

#[test]
fn diff_only_suggests_inspection_of_introduced_findings() -> Result<(), String> {
    let removed = DiffFindingChange {
        change: "removed",
        movement: "removed",
        ..finding("old.rs", Some(4))
    };
    let rows = [removed, finding("--help", Some(9))];
    for text in reports(&rows, DiffInspectionScope::Unspecified) {
        let is_command = |row: &&str| row.starts_with("    cargo-allow ");
        let mut lines = text.lines().filter(is_command);
        let why = lines.next().ok_or("missing inspection")?;
        if !why.starts_with("    cargo-allow why --kind panic ")
            || !why.contains("--path=--help")
            || !why.ends_with("--line 9")
            || lines.next().is_some()
            || text.contains("cargo-allow add")
            || text.contains("--update")
        {
            return Err(text);
        }
    }
    for text in reports(&[removed], DiffInspectionScope::Unspecified) {
        if text.contains("Inspect introduced findings") {
            return Err(text);
        }
    }
    Ok(())
}

#[test]
fn diff_never_invents_a_location_or_policy() -> Result<(), String> {
    let rows = [
        finding("missing.rs", None),
        finding("zero.rs", Some(0)),
        finding("src/line\nbreak.rs", Some(4)),
        finding("src/lossy\u{fffd}.rs", Some(2)),
    ];
    for text in reports(&rows, DiffInspectionScope::Unspecified) {
        if text.contains("cargo-allow why")
            || text.contains("line\nbreak")
            || !text.contains("audit JSON")
        {
            return Err(text);
        }
    }
    let valid = finding("src/lib.rs", Some(6));
    let missing = DiffInspectionScope::Revision { config: None };
    for text in reports(&[valid], missing) {
        if text.contains("cargo-allow why") || !text.contains("policy change first") {
            return Err(text);
        }
    }
    let empty = std::path::Path::new("");
    for scope in [
        DiffInspectionScope::WorkingTree {
            root: empty,
            config: std::path::Path::new("team.toml"),
            include_untracked: false,
        },
        DiffInspectionScope::Revision {
            config: Some(empty),
        },
    ] {
        for text in reports(&[valid], scope) {
            if text.contains("cargo-allow why") || !text.contains("audit JSON") {
                return Err(text);
            }
        }
    }
    Ok(())
}

#[test]
fn diff_inspection_preserves_the_native_root_argument() -> Result<(), String> {
    use std::path::Path;

    for root in [
        ".",
        r"C:\",
        r"\\server\share",
        r"my\checkout",
        "cafe\u{301}",
        "link/../repo",
    ] {
        let scope = DiffInspectionScope::WorkingTree {
            root: Path::new(root),
            config: Path::new("team.toml"),
            include_untracked: false,
        };
        let expected = crate::try_render_argv_for_display(root, &[])?;
        for text in reports(&[finding("src/lib.rs", Some(1))], scope) {
            if !text.contains(&format!(" --root {expected} --config team.toml")) {
                return Err(format!("changed working tree {root:?}: {text}"));
            }
        }
    }
    Ok(())
}

#[test]
fn diff_preserves_command_text_outside_markdown_tables() -> Result<(), String> {
    let scope = DiffInspectionScope::Revision {
        config: Some(std::path::Path::new("policy/allow.toml")),
    };
    let path = "src/a | `tick`.rs";
    let rows = [finding(path, Some(2))];
    let [human, markdown] = reports(&rows, scope);
    let command = human
        .lines()
        .find(|line| line.starts_with("    cargo-allow why "))
        .ok_or("missing command")?;
    if !command.contains(path)
        || !command.contains("--config policy/allow.toml")
        || command.contains("--root")
        || !markdown.contains(&format!("\n\n{command}\n\n"))
    {
        return Err(markdown);
    }
    Ok(())
}

#[test]
fn diff_limits_inspections_to_the_visible_findings() -> Result<(), String> {
    let rows: Vec<_> = (1..=121).map(|n| finding("src/lib.rs", Some(n))).collect();
    for text in reports(&rows, DiffInspectionScope::Unspecified) {
        if text.matches("    cargo-allow why ").count() != 120
            || !text.contains("--line 120\n")
            || text.contains("--line 121")
        {
            return Err(text);
        }
    }
    Ok(())
}
