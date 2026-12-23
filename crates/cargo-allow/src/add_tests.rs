use super::test_support::test_finding_at_line;
use super::*;
use crate::{CargoAllowCli, CargoAllowCommand, HumanJsonFormat, RootArgs};
use allow_core::{AllowConfig, AllowEntry, CargoAllowErrorKind, MatchOutcome, MatchStatus};
use allow_policy::render_policy;
use clap::Parser;
use std::fs;
use std::path::Path;

// Non-lifecycle add fixtures use a fixed future review date so current-day
// creation cannot become invalid after a calendar rollover. Actual review
// cadence and date validation are verified by their dedicated tests.

#[test]
fn candidate_stderr_note_skips_capture_and_sidecar_writes() {
    // #4509: the note is terminal-only — captured output (tests, wrappers)
    // and sidecar writes stay silent, interactive candidates get it.
    let note = candidate_stderr_note(None, true)
        .expect("interactive candidate without sidecar must get the note");
    assert!(note.contains("summary follows below on stderr"));
    assert_eq!(candidate_stderr_note(None, false), None);
    assert_eq!(
        candidate_stderr_note(Some(Path::new("summary.json")), true),
        None
    );
    assert_eq!(
        candidate_stderr_note(Some(Path::new("summary.json")), false),
        None
    );
    // Executing the print path keeps the terminal-only branch
    // coverage-measured; the note text itself is pinned above.
    print_candidate_entry_with_note("candidate entry", None, true)
        .unwrap_or_else(|err| std::panic::panic_any(format!("print candidate: {err}")));
    print_candidate_entry_with_note("candidate entry", Some(Path::new("s.json")), false)
        .unwrap_or_else(|err| std::panic::panic_any(format!("print candidate: {err}")));
}

#[test]
fn clap_parses_add_from_finding() {
    let parsed = CargoAllowCli::try_parse_from(argv(vec![
        "cargo-allow",
        "add",
        "--kind",
        "panic",
        "--path",
        "src/lib.rs",
        "--line",
        "42",
        "--owner",
        "parser",
        "--reason",
        "validated invariant",
        "--evidence",
        "test:parser_invariant",
        "--write",
        "policy/allow.proposed.toml",
        "--force",
        "--summary-format",
        "json",
        "--summary-output",
        "target/add-summary.json",
    ]))
    .unwrap_or_else(|err| std::panic::panic_any(format!("CLI should parse: {err}")));

    assert!(matches!(
        parsed.command,
        Some(CargoAllowCommand::Add(AddArgs {
            kind,
            path: Some(path),
            line: Some(42),
            glob: _,
            family: _,
            callee: _,
            owner,
            reason,
            evidence,
            write: Some(write),
            force: true,
        dry_run: false,
            summary_format: HumanJsonFormat::Json,
            summary_output: Some(summary_output),
            ..
        })) if kind.as_deref() == Some("panic")
            && path.as_path() == Path::new("src/lib.rs")
            && owner == "parser"
            && reason == "validated invariant"
            && evidence == vec!["test:parser_invariant".to_string()]
            && write == Path::new("policy/allow.proposed.toml")
            && summary_output == Path::new("target/add-summary.json")
    ));
}

#[test]
fn select_add_finding_picks_nearest_path_and_kind() {
    let findings = vec![
        test_finding_at_line(
            FindingKind::Panic,
            Some("unwrap"),
            "src/lib.rs",
            "method_call",
            10,
        ),
        test_finding_at_line(
            FindingKind::Panic,
            Some("expect"),
            "src/lib.rs",
            "method_call",
            40,
        ),
        test_finding_at_line(
            FindingKind::Unsafe,
            Some("unsafe_fn"),
            "src/lib.rs",
            "unsafe_fn",
            39,
        ),
    ];
    let kind = parse_kind_filter("panic")
        .unwrap_or_else(|err| std::panic::panic_any(format!("kind should parse: {err}")));

    let scope = crate::core_command_summary::CommandScope::for_test(Path::new("."));
    let path = Path::new("src/lib.rs");
    let (_index, selected) = select_add_finding(&findings, kind, path, 39, scope)
        .unwrap_or_else(|err| std::panic::panic_any(format!("finding should select: {err}")));

    assert_eq!(selected.family.as_deref(), Some("expect"));
    assert_eq!(selected.span.as_ref().map(|span| span.line), Some(40));
}

#[test]
fn select_add_finding_fails_closed_on_equal_nearest_findings() {
    let findings = vec![
        test_finding_at_line(
            FindingKind::Panic,
            Some("unwrap"),
            "src/lib.rs",
            "method_call",
            40,
        ),
        test_finding_at_line(
            FindingKind::Panic,
            Some("expect"),
            "src/lib.rs",
            "method_call",
            42,
        ),
    ];
    let kind = parse_kind_filter("panic")
        .unwrap_or_else(|err| std::panic::panic_any(format!("kind should parse: {err}")));

    let path = Path::new("src/lib.rs");
    let line = 41;
    let scope = crate::core_command_summary::CommandScope::for_test(Path::new("."));
    let err = select_add_finding(&findings, kind, path, line, scope)
        .expect_err("equally near findings should be ambiguous");

    assert_eq!(err.kind(), CargoAllowErrorKind::Usage);
}

#[test]
fn select_add_finding_reports_missing_nearby_findings() {
    let findings = vec![test_finding_at_line(
        FindingKind::Unsafe,
        Some("unsafe_fn"),
        "src/other.rs",
        "unsafe_fn",
        40,
    )];
    let kind = parse_kind_filter("panic")
        .unwrap_or_else(|err| std::panic::panic_any(format!("kind should parse: {err}")));
    let path = Path::new("src/lib.rs");
    let line = 39;

    let scope = crate::core_command_summary::CommandScope::for_test(Path::new("."));
    let err = select_add_finding(&findings, kind, path, line, scope)
        .expect_err("missing nearby panic finding should fail closed");

    assert_eq!(err.kind(), CargoAllowErrorKind::Usage);
}

#[test]
fn ensure_addable_outcome_rejects_already_matched_findings() {
    assert!(ensure_addable_outcome(MatchStatus::New).is_ok());

    let err = ensure_addable_outcome(MatchStatus::Matched)
        .expect_err("matched finding should not be addable");

    assert_eq!(err.kind(), CargoAllowErrorKind::Usage);
}

#[test]
fn allow_entry_from_finding_uses_structural_selector_and_review_metadata() {
    let mut finding = test_finding_at_line(
        FindingKind::Panic,
        Some("unwrap"),
        "src/lib.rs",
        "method_call",
        42,
    );
    finding.identity.container = Some("parse_span".to_string());
    finding.identity.callee = Some("unwrap".to_string());
    finding.identity.normalized_snippet_hash = Some("fnv1a64:1234".to_string());

    let entry = allow_entry_from_finding(AddEntryRequest {
        finding: &finding,
        id: "allow-0099".to_string(),
        owner: "parser".to_string(),
        classification: "validated_invariant".to_string(),
        reason: "Parser validates the span before unwrapping.".to_string(),
        evidence: vec!["test:parser_validates_span".to_string()],
        review_after: "2099-01-01".to_string(),
        expires: None,
    });

    assert_eq!(entry.id, "allow-0099");
    assert_eq!(entry.owner, "parser");
    assert_eq!(entry.selector.container.as_deref(), Some("parse_span"));
    assert_eq!(entry.selector.callee.as_deref(), Some("unwrap"));
    assert_eq!(
        entry.selector.normalized_snippet_hash.as_deref(),
        Some("fnv1a64:1234")
    );
    assert_eq!(entry.last_seen.as_ref().map(|last| last.line), Some(42));
}

#[test]
fn add_evidence_requirement_covers_high_risk_policy_exceptions() {
    let unsafe_finding = test_finding_at_line(
        FindingKind::Unsafe,
        Some("unsafe_block"),
        "src/lib.rs",
        "unsafe_block",
        42,
    );
    let process_finding = test_finding_at_line(
        FindingKind::PolicyException,
        Some("process_spawn"),
        "src/lib.rs",
        "policy_exception",
        42,
    );
    let network_finding = test_finding_at_line(
        FindingKind::PolicyException,
        Some("network_destination"),
        "src/lib.rs",
        "policy_exception",
        42,
    );
    let workflow_finding = test_finding_at_line(
        FindingKind::PolicyException,
        Some("github_workflow"),
        ".github/workflows/ci.yml",
        "tracked_file",
        1,
    );

    let unsafe_err =
        require_add_evidence(&unsafe_finding, &[]).expect_err("unsafe add should require evidence");
    assert_eq!(unsafe_err.kind(), CargoAllowErrorKind::Usage);
    let process_err = require_add_evidence(&process_finding, &[])
        .expect_err("process policy add should require evidence");
    assert_eq!(process_err.kind(), CargoAllowErrorKind::Usage);
    let network_err = require_add_evidence(&network_finding, &[])
        .expect_err("network policy add should require evidence");
    assert_eq!(network_err.kind(), CargoAllowErrorKind::Usage);
    assert!(
        require_add_evidence(&workflow_finding, &[]).is_ok(),
        "lower-risk policy exceptions can still be added without immediate evidence"
    );
}

#[test]
fn add_required_evidence_must_be_typed() {
    let process_finding = test_finding_at_line(
        FindingKind::PolicyException,
        Some("process_spawn"),
        "src/lib.rs",
        "policy_exception",
        42,
    );
    let weak_references = vec![
        "manual review note".to_string(),
        "spreadsheet:manual-review".to_string(),
        "test:".to_string(),
    ];

    let err = require_add_evidence(&process_finding, &weak_references)
        .expect_err("weak evidence should not satisfy high-risk add evidence gate");

    assert_eq!(err.kind(), CargoAllowErrorKind::Usage);
    assert!(
        require_add_evidence(
            &process_finding,
            &["test:process_spawn_is_guarded".to_string()]
        )
        .is_ok(),
        "recognized non-empty evidence references should satisfy the gate"
    );
    assert!(
        require_add_evidence(
            &process_finding,
            &[
                "manual review note".to_string(),
                "doc:docs/policy/process-spawn.md".to_string()
            ]
        )
        .is_ok(),
        "one typed reference should satisfy the gate even if another retained reference is weak"
    );
}

#[test]
fn add_broad_evidence_requirement_classifies_usage_errors() {
    let missing = require_add_evidence_for_kind(FindingKind::Unsafe, &[])
        .expect_err("broad unsafe add should require evidence");
    assert_eq!(missing.kind(), CargoAllowErrorKind::Usage);

    let weak = require_add_evidence_for_kind(
        FindingKind::Unsafe,
        &["manual review note".to_string(), "test:".to_string()],
    )
    .expect_err("broad unsafe add should require typed evidence");
    assert_eq!(weak.kind(), CargoAllowErrorKind::Usage);

    assert!(
        require_add_evidence_for_kind(FindingKind::Unsafe, &["test:unsafe_is_guarded".to_string()])
            .is_ok(),
        "typed evidence should satisfy the broad unsafe add gate"
    );
}

#[test]
fn default_add_review_after_is_relative_to_current_date() {
    let before = allow_core::SimpleDate::today_utc_approx().add_days(ADD_REVIEW_AFTER_DEFAULT_DAYS);
    let review_after = default_add_review_after();
    let after = allow_core::SimpleDate::today_utc_approx().add_days(ADD_REVIEW_AFTER_DEFAULT_DAYS);
    let parsed = allow_core::SimpleDate::parse(&review_after)
        .unwrap_or_else(|| std::panic::panic_any("default review_after should be a valid date"));

    assert!(
        before <= parsed && parsed <= after,
        "default add review_after should stay relative to the current UTC date"
    );
}

#[test]
fn selected_add_outcome_errors_when_finding_index_missing() {
    let outcomes = vec![MatchOutcome {
        status: MatchStatus::Stale,
        allow_id: Some("allow-stale".to_string()),
        candidate_ids: Vec::new(),
        finding_index: None,
        message: "allow-stale is stale".to_string(),
        score: 0,
    }];

    let err =
        selected_add_outcome(&outcomes, 0).expect_err("missing finding_index should fail closed");

    assert_eq!(err.kind(), CargoAllowErrorKind::Internal);
    assert_eq!(err.code(), "E0008_INTERNAL");
}

#[test]
fn write_target_after_containment_errors_as_internal_when_missing() {
    let err = write_target_after_containment(None)
        .expect_err("a missing --write target should fail closed");

    assert_eq!(err.kind(), CargoAllowErrorKind::Internal);
    assert_eq!(err.code(), "E0008_INTERNAL");
    assert_eq!(
        err.to_string(),
        "internal error: --write target missing after containment check"
    );
}

#[test]
fn cmd_add_rejects_duplicate_allow_id() {
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let output = root.join("policy/allow.added.toml");
    let duplicate_id = "allow-0001".to_string();

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: Some(duplicate_id.clone()),
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("add should reject duplicate allow ids");

    assert_eq!(err.kind(), allow_core::CargoAllowErrorKind::Usage);
    assert!(
        !output.exists(),
        "add should not write policy output when id validation fails"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_summary_collision_rejects_before_candidate_write() {
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let live_config = root.join("policy/allow.toml");
    let summary_alias = root.join("policy").join(".").join("allow.toml");
    let candidate = root.join("policy/allow.added.toml");
    let sentinel = fs::read_to_string(&live_config)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read live policy: {err}")));

    let error = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(live_config),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(candidate.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: Some(summary_alias),
    })
    .expect_err("summary alias must reject before add candidate write");
    assert!(error.to_string().contains("--summary-output"));
    assert_eq!(
        fs::read_to_string(root.join("policy/allow.toml")).ok(),
        Some(sentinel)
    );
    assert!(!candidate.exists());
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_rejects_already_matched_finding() {
    let root = add_fixture_dir();
    write_add_fixture_with_matched_panic_finding(&root);
    let output = root.join("policy/allow.added.toml");

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("add should reject already matched findings");

    assert_eq!(err.kind(), CargoAllowErrorKind::Usage);
    assert!(
        !output.exists(),
        "add should not write policy output when match status blocks add"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_rejects_untracked_local_evidence_by_default() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    let root = add_fixture_dir();
    write_add_fixture_with_untracked_evidence(&root);
    let output = root.join("policy/allow.added.toml");

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("add should reject retained untracked local evidence by default");

    assert!(
        err.to_string()
            .contains("not in the default source-tree inventory"),
        "diagnostic should explain source-tree evidence boundary: {err}"
    );
    assert!(
        !output.exists(),
        "add should not write policy output when evidence validation fails"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_include_untracked_accepts_untracked_local_evidence() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    let root = add_fixture_dir();
    write_add_fixture_with_untracked_evidence(&root);
    let output = root.join("policy/allow.added.toml");

    cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: true,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .unwrap_or_else(|err| {
        std::panic::panic_any(format!(
            "add should accept include-untracked evidence: {err}"
        ))
    });

    let rendered = fs::read_to_string(&output)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read output policy: {err}")));
    assert!(rendered.contains("allow-0002"));
    assert!(rendered.contains("test:parser_validates"));
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_reports_missing_policy_config_with_exact_error() {
    let root = add_fixture_dir();
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("src dir: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("source write: {err}")));
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "src/lib.rs"]);
    git(&root, &["commit", "-m", "source only"]);
    let output = root.join("policy/allow.added.toml");

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: None,
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("add without policy config should fail at load_world");

    assert_eq!(err.kind(), CargoAllowErrorKind::InvalidConfig);
    assert!(
        !output.exists(),
        "add should not write policy output when load_world fails"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_validate_policy_rejects_unsupported_schema_version() {
    let root = add_fixture_dir();
    write_add_fixture_with_unsupported_schema_version(&root);
    let output = root.join("policy/allow.added.toml");
    let summary = root.join("target/add-error-summary.json");

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Json,
        summary_output: Some(summary.clone()),
    })
    .expect_err("add should fail closed when validate_policy rejects schema_version");

    assert_eq!(err.kind(), CargoAllowErrorKind::InvalidPolicy);
    assert!(
        !output.exists(),
        "add should not write policy output when validate_policy fails"
    );
    assert!(
        !summary.exists(),
        "failed add should not write a success JSON summary"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_rejects_write_to_existing_output_without_force() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let output = root.join("policy/allow.added.toml");
    fs::write(&output, "existing policy output")
        .unwrap_or_else(|err| std::panic::panic_any(format!("seed output policy: {err}")));

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("add should reject overwriting an existing output file without --force");

    let message = err.to_string();
    assert!(
        message.contains("already exists; use --force to overwrite"),
        "unexpected error: {message}"
    );
    assert!(
        message.contains("allow.added.toml"),
        "unexpected error path in: {message}"
    );
    assert_eq!(
        fs::read_to_string(&output).unwrap_or_else(|read_err| std::panic::panic_any(format!(
            "read output policy: {read_err}"
        ))),
        "existing policy output"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_update_writes_entry_into_live_policy() -> Result<(), Box<dyn std::error::Error>> {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let policy_path = root.join("policy/allow.toml");
    // Preserve a historical entry's exact spelling and line endings, not only
    // its parsed meaning (the previous line-membership check missed rewrites).
    let before = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read before: {err}")));
    let before = format!(
        "# Historical header\r\n{}\n# Recent comment without final newline",
        before
            .replace("owner = \"core\"", "owner = 'core'")
            .replace('\n', "\r\n")
    );
    fs::write(&policy_path, &before)?;

    cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: None,
        force: false,
        dry_run: false,
        update: true,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .unwrap_or_else(|err| {
        std::panic::panic_any(format!("add --update should write live policy: {err}"))
    });

    let after = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read after: {err}")));
    // New entry landed.
    assert!(
        after.contains("allow-0002") && after.contains("test:parser_validates"),
        "updated policy should contain the new entry"
    );
    // Existing entry preserved (allow-0001 block intact).
    assert!(
        after.as_bytes().starts_with(before.as_bytes()),
        "update must preserve every existing byte"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
    Ok(())
}

#[test]
fn cmd_add_update_preserves_crlf_ledger_byte_form() -> Result<(), Box<dyn std::error::Error>> {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    // #4279: the appended block must carry the ledger's CRLF byte-form instead
    // of planting an LF tail operators had to restore byte-level after every
    // add (#4037/#4050/#4337 recurrences).
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let policy_path = root.join("policy/allow.toml");
    let base = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read base policy: {err}")));
    let before = base.replace('\n', "\r\n");
    fs::write(&policy_path, &before)?;

    cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: None,
        force: false,
        dry_run: false,
        update: true,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .unwrap_or_else(|err| std::panic::panic_any(format!("add --update should write: {err}")));

    let after = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read updated policy: {err}")));
    assert!(
        after.as_bytes().starts_with(before.as_bytes()),
        "update must preserve every existing CRLF byte"
    );
    let (crlf_before, lone_before) = count_line_endings(before.as_bytes());
    let (crlf_after, lone_after) = count_line_endings(after.as_bytes());
    assert_eq!(lone_before, 0);
    assert_eq!(lone_after, 0, "a CRLF ledger must not grow lone LF bytes");
    assert!(
        crlf_after > crlf_before,
        "the appended block must be CRLF too"
    );
    assert!(
        after.contains("allow-0002") && after.contains("test:parser_validates"),
        "updated policy should contain the new entry"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
    Ok(())
}

#[test]
fn cmd_add_update_keeps_lf_ledger_byte_form() -> Result<(), Box<dyn std::error::Error>> {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    // The LF mirror of the CRLF guard: an LF ledger must not grow CR bytes.
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let policy_path = root.join("policy/allow.toml");
    let before = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read base policy: {err}")));
    assert!(!before.contains('\r'), "fixture must start LF-only");

    cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: None,
        force: false,
        dry_run: false,
        update: true,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .unwrap_or_else(|err| std::panic::panic_any(format!("add --update should write: {err}")));

    let after = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read updated policy: {err}")));
    assert!(
        after.as_bytes().starts_with(before.as_bytes()),
        "update must preserve every existing LF byte"
    );
    assert!(!after.contains('\r'), "an LF ledger must not grow CR bytes");
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
    Ok(())
}

#[test]
fn append_to_bound_policy_reports_the_exact_bounded_changed_region()
-> Result<(), Box<dyn std::error::Error>> {
    // #4279 receipt acceptance: the writer seam must report the appended byte
    // region so the add --from-plan receipt can record the exact bounded
    // changed region alongside its preimage/postimage digests.
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let policy_path = root.join("policy/allow.toml");
    let base = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read base policy: {err}")));
    let before = base.replace('\n', "\r\n");
    fs::write(&policy_path, &before)?;
    let entry = AllowEntry {
        id: "allow-0002".to_string(),
        ..test_policy_entry_with_untracked_evidence()
    };

    let applied = super::add_policy::append_to_bound_policy(
        &policy_path,
        &allow_core::sha256_v1_bytes(before.as_bytes()),
        &entry,
    )?;

    assert_eq!(
        applied.byte_start,
        before.len(),
        "the region must begin exactly at the preimage byte length"
    );
    assert_eq!(
        applied.byte_end,
        applied.rendered.len(),
        "the region must end exactly at the postimage byte length"
    );
    assert!(
        applied.rendered.as_bytes().starts_with(before.as_bytes()),
        "the preimage must be an exact byte prefix of the rendered postimage"
    );
    let region = &applied.rendered[applied.byte_start..applied.byte_end];
    assert!(
        region.contains(&entry.id) && region.contains("doc:policy/evidence.md"),
        "the region must be exactly the appended entry block: {region:?}"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
    Ok(())
}

#[test]
fn cmd_add_write_force_keeps_crlf_candidate_envelope() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    // #4337 acceptance: a --force overwrite of a CRLF candidate must not
    // rewrite it LF-only.
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let output = root.join("policy/allow.added.toml");
    fs::write(
        &output,
        "policy = \"cargo-allow\"\r\n# historical candidate\r\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("seed candidate policy: {err}")));

    cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: true,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .unwrap_or_else(|err| {
        std::panic::panic_any(format!("add --write --force should overwrite: {err}"))
    });

    let after = fs::read_to_string(&output)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read candidate policy: {err}")));
    let (crlf, lone) = count_line_endings(after.as_bytes());
    assert!(
        lone == 0 && crlf > 0,
        "a CRLF candidate must stay fully CRLF ({crlf} CRLF, {lone} lone LF)"
    );
    assert!(
        after.contains("allow-0002"),
        "overwritten candidate should contain the new entry"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_update_rejects_when_write_also_set() {
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(root.join("policy/allow.proposed.toml")),
        force: false,
        dry_run: false,
        update: true,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("--update and --write together should be rejected");

    assert_eq!(err.kind(), CargoAllowErrorKind::Usage);
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_update_requires_existing_policy() {
    let root = add_fixture_dir();
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("src dir: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("source write: {err}")));
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "src/lib.rs"]);
    git(&root, &["commit", "-m", "source only"]);

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: None,
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: None,
        force: false,
        dry_run: false,
        update: true,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("--update without a discovered policy should fail");

    assert_eq!(err.kind(), CargoAllowErrorKind::InvalidConfig);
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_rejects_empty_broad_scope_as_usage() {
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let output = root.join("policy/allow.added.toml");

    let err = cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: Some(root.join("policy/allow.toml")),
        kind: Some("panic".to_string()),
        glob: Some("src/does-not-exist/**/*.rs".to_string()),
        family: None,
        callee: None,
        path: None,
        line: None,
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: Some(output.clone()),
        force: false,
        dry_run: false,
        update: false,
        from_plan: None,
        summary_format: HumanJsonFormat::Human,
        summary_output: None,
    })
    .expect_err("add should reject a broad scope with no current findings");

    assert_eq!(err.kind(), CargoAllowErrorKind::Usage);
    assert!(
        err.to_string().contains("cannot baseline an empty scope"),
        "empty broad scope should explain the rejected request: {err}"
    );
    assert!(
        !output.exists(),
        "add should not write policy output for an empty broad scope"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn cmd_add_update_json_summary_reports_discovered_target_and_written() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    // Happy-path --update with `config: None`, exercising the advertised
    // discovered-policy flow (not a caller-supplied config path). Proves the
    // JSON summary reports the discovered target and `result=written` (#2413).
    let root = add_fixture_dir();
    write_add_fixture_with_new_panic_finding(&root);
    let policy_path = root.join("policy/allow.toml");
    let summary_path = root.join("add-summary.json");

    cmd_add(&AddArgs {
        root: RootArgs {
            root: Some(root.clone()),
        },
        config: None,
        kind: Some("panic".to_string()),
        glob: None,
        family: None,
        callee: None,
        path: Some(PathBuf::from("src/lib.rs")),
        line: Some(1),
        owner: "parser".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Parser validates before unwrap.".to_string(),
        evidence: vec!["test:parser_validates".to_string()],
        id: None,
        review_after: Some("2099-01-01".to_string()),
        expires: None,
        include_untracked: false,
        write: None,
        force: false,
        dry_run: false,
        update: true,
        from_plan: None,
        summary_format: HumanJsonFormat::Json,
        summary_output: Some(summary_path.clone()),
    })
    .unwrap_or_else(|err| {
        std::panic::panic_any(format!("add --update should write live policy: {err}"))
    });

    let summary = fs::read_to_string(&summary_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read summary: {err}")));
    // The mutation receipt records a write, not the stdout fallback.
    assert!(
        summary.contains("\"result\": \"written\""),
        "update summary must report result=written: {summary}"
    );
    // Assert on the update-specific `policy_output` field specifically, not the
    // always-present `config_source`: extract that field's value so the check
    // cannot pass on config_source alone. It must name the discovered live
    // policy target (a real `.../policy/allow.toml` path), never `stdout`.
    let policy_output_value = summary
        .split("\"policy_output\": \"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("summary missing policy_output field: {summary}"))
        });
    assert_ne!(
        policy_output_value, "stdout",
        "discovered --update target must not fall back to stdout: {summary}"
    );
    assert!(
        policy_output_value.contains("policy") && policy_output_value.ends_with("allow.toml"),
        "policy_output must name the discovered policy target, got `{policy_output_value}`: {summary}"
    );

    // The discovered live policy actually received the new entry.
    let after = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read after: {err}")));
    assert!(
        after.contains("allow-0002") && after.contains("test:parser_validates"),
        "discovered --update flow should write the new entry into the live policy"
    );
    fs::remove_dir_all(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("remove fixture dir: {err}")));
}

#[test]
fn clap_rejects_add_update_with_write() {
    // The --update/--write mutual exclusion is a Clap `conflicts_with`
    // contract, rejected at parse time (#2413).
    let parsed = CargoAllowCli::try_parse_from(argv(vec![
        "cargo-allow",
        "add",
        "--kind",
        "panic",
        "--path",
        "src/lib.rs",
        "--line",
        "1",
        "--owner",
        "parser",
        "--reason",
        "validated invariant",
        "--evidence",
        "test:parser_invariant",
        "--update",
        "--write",
        "policy/allow.proposed.toml",
    ]));

    let err = parsed.expect_err("--update and --write must conflict at parse time");
    assert_eq!(err.kind(), clap::error::ErrorKind::ArgumentConflict);
}

fn argv(items: Vec<&str>) -> Vec<String> {
    items.into_iter().map(String::from).collect()
}

fn write_add_fixture_with_new_panic_finding(root: &std::path::Path) {
    write_add_git_fixture(
        root,
        r#"policy = "cargo-allow"

[[allow]]
id = "allow-0001"
kind = "non_rust_file"
family = "configuration"
path = "policy/allow.toml"
owner = "core"
classification = "fixture"
reason = "fixture policy file"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "tracked_file"
"#,
    );
}

fn write_add_fixture_with_matched_panic_finding(root: &std::path::Path) {
    write_add_git_fixture(
        root,
        r#"policy = "cargo-allow"

[[allow]]
id = "allow-unwrap"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "fixture"
evidence = ["test:parser_validates"]
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "load"
callee = "unwrap"
"#,
    );
}

fn write_add_fixture_with_unsupported_schema_version(root: &std::path::Path) {
    write_add_git_fixture(
        root,
        r#"schema_version = "9.9"
policy = "cargo-allow"

[[allow]]
id = "allow-0001"
kind = "non_rust_file"
family = "configuration"
path = "policy/allow.toml"
owner = "core"
classification = "fixture"
reason = "fixture policy file"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "tracked_file"
"#,
    );
}

fn write_add_git_fixture(root: &std::path::Path, policy: &str) {
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("policy dir: {err}")));
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("src dir: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("source write: {err}")));
    fs::write(root.join("policy/allow.toml"), policy)
        .unwrap_or_else(|err| std::panic::panic_any(format!("policy write: {err}")));
    git(root, &["init"]);
    git(
        root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(root, &["config", "user.name", "cargo-allow test"]);
    git(root, &["add", "policy/allow.toml", "src/lib.rs"]);
    git(root, &["commit", "-m", "base policy"]);
}

fn write_add_fixture_with_untracked_evidence(root: &std::path::Path) {
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("policy dir: {err}")));
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("src dir: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "fn parse(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("source write: {err}")));
    let mut cfg = AllowConfig::empty();
    cfg.workspace.ignored = vec!["policy/evidence.md".to_string()];
    cfg.allow.push(test_policy_entry_with_untracked_evidence());
    fs::write(root.join("policy/allow.toml"), render_policy(&cfg))
        .unwrap_or_else(|err| std::panic::panic_any(format!("policy write: {err}")));
    git(root, &["init"]);
    git(
        root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(root, &["config", "user.name", "cargo-allow test"]);
    git(root, &["add", "policy/allow.toml", "src/lib.rs"]);
    git(root, &["commit", "-m", "base policy"]);
    fs::write(root.join("policy/evidence.md"), "untracked evidence")
        .unwrap_or_else(|err| std::panic::panic_any(format!("evidence doc: {err}")));
}

fn test_policy_entry_with_untracked_evidence() -> AllowEntry {
    AllowEntry {
        id: "allow-0001".to_string(),
        kind: FindingKind::NonRustFile,
        family: Some("configuration".to_string()),
        path: Some(PathBuf::from("policy/allow.toml")),
        glob: None,
        owner: "core".to_string(),
        classification: "fixture".to_string(),
        reason: "fixture policy file".to_string(),
        evidence: vec!["doc:policy/evidence.md".to_string()],
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: allow_core::Lifecycle {
            created: None,
            review_after: Some("2099-01-01".to_string()),
            expires: None,
        },
        selector: allow_core::Selector {
            ast_kind: Some("tracked_file".to_string()),
            ..allow_core::Selector::default()
        },
        last_seen: None,
    }
}

static FIXTURE_COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn add_fixture_dir() -> std::path::PathBuf {
    let count = FIXTURE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "cargo-allow-add-{}-{count}-{stamp}",
        std::process::id()
    ));
    match fs::remove_dir_all(&dir) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => std::panic::panic_any(format!("remove add fixture {}: {err}", dir.display())),
    }
    fs::create_dir_all(&dir)
        .unwrap_or_else(|err| std::panic::panic_any(format!("create add fixture: {err}")));
    dir
}

/// Count `\r\n` pairs and lone `\n` bytes, mirroring the writer's detector
/// (#4279).
fn count_line_endings(bytes: &[u8]) -> (usize, usize) {
    let mut crlf = 0;
    let mut lone_lf = 0;
    let mut previous = 0u8;
    for &byte in bytes {
        if byte == b'\n' {
            if previous == b'\r' {
                crlf += 1;
            } else {
                lone_lf += 1;
            }
        }
        previous = byte;
    }
    (crlf, lone_lf)
}

fn git(root: &std::path::Path, args: &[&str]) {
    let mut cmd = crate::repository_environment::isolated("git");
    cmd.arg("-C").arg(root);
    if args == ["init"] {
        cmd.args(["init", "--template="]);
    } else {
        cmd.args(args);
    }
    let output = cmd
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("git {args:?}: {err}")));
    if !output.status.success() {
        std::panic::panic_any(format!(
            "git {args:?} failed: stdout=`{}` stderr=`{}`",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
}
