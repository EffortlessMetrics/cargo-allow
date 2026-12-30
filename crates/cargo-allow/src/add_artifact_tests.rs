use super::test_support::test_finding_at_line;
use super::*;
use crate::artifact_contract_support::{assert_inventory_contract, parse_json_artifact};
use serde_json::Value;

#[test]
fn render_broad_add_summary_json_matches_the_governed_schema() -> Result<(), String> {
    // #4604: the broad (glob) route emits the same governed
    // `cargo-allow.add.v1` shape as the path/line route — no second,
    // drift-prone hand-rolled shape. The route is marked by a null
    // `selected_finding`, and the mutation receipt's own `result` is the
    // single source of posture truth (no redundant `action` field).
    let mut entry = allow_entry_broad(AddBroadRequest {
        id: "allow-\\\"quoted".to_string(),
        kind: FindingKind::Panic,
        family: Some("family\\\"quoted".to_string()),
        callee: None,
        glob: "src/\\\"quoted\\\\path\n.rs".to_string(),
        owner: "owner".to_string(),
        classification: "classification".to_string(),
        reason: "reason".to_string(),
        evidence: vec!["test:json".to_string()],
        review_after: "2026-11-01".to_string(),
        expires: None,
    });
    entry.occurrence_limit = Some(2);

    let json = render_add_summary_json(
        &entry,
        None,
        Some("policy/\\\"quoted\\\\output.toml"),
        true,
        false,
        false,
        AddContext {
            selection: crate::core_command_summary::CommandScope {
                root: std::path::Path::new("H:/Code/Rust/cargo-allow"),
                config: Some(std::path::Path::new("policy/\\\"quoted\\\\output.toml")),
                include_untracked: false,
            },
            inventory: allow_report::InventoryContext::source_syntax(
                "git_tracked",
                Some("H:/Code/Rust/cargo-allow"),
                Some(52),
            ),
            repo_root: Some("H:/Code/Rust/cargo-allow".to_string()),
            config_source: Some("policy/allow.toml".to_string()),
        },
    );
    // The governed schema must accept the broad route's summary outright.
    let value = parse_json_artifact("add", &json, allow_report::ADD_SCHEMA_ID, "add");

    assert_eq!(
        value.pointer("/selected_finding").map(|v| v.is_null()),
        Some(true),
        "the broad route marks itself with a null selected_finding: {json}"
    );
    assert_eq!(
        value.pointer("/summary/selected_finding"),
        Some(&Value::Null),
        "the summary carries the same null route marker: {json}"
    );
    assert_eq!(
        value.pointer("/allow_entry/glob").and_then(Value::as_str),
        entry.glob.as_deref(),
        "the glob scope lives in the governed allow_entry: {json}"
    );
    assert_eq!(
        value
            .pointer("/allow_entry/occurrence_limit")
            .and_then(Value::as_u64),
        entry.occurrence_limit.map(u64::from),
        "the broad ratchet floor rides the governed allow_entry: {json}"
    );
    assert_eq!(
        value.pointer("/options/force").and_then(Value::as_bool),
        Some(true),
        "options carry the force posture: {json}"
    );
    assert_eq!(
        value
            .pointer("/mutation_receipt/result")
            .and_then(Value::as_str),
        Some("written"),
        "the receipt's own result is the posture truth: {json}"
    );
    assert_eq!(
        value.get("action"),
        None,
        "the redundant drift-prone action field is gone: {json}"
    );
    validate_add_schema(&json, &value)?;
    Ok(())
}

/// Full governed-schema validation for an add summary: `parse_json_artifact`
/// pins identity fields, and this rejects extra/invalid fields against the
/// checked-in `docs/schemas/add.schema.json` itself (PR #4619 review).
fn validate_add_schema(json: &str, value: &Value) -> Result<(), String> {
    let schema =
        serde_json::from_str::<Value>(include_str!("../../../docs/schemas/add.schema.json"))
            .map_err(|error| format!("add schema JSON: {error}"))?;
    let validator = jsonschema::validator_for(&schema)
        .map_err(|error| format!("add schema compilation: {error}"))?;
    validator.validate(value).map_err(|error| {
        format!("add summary does not validate against the governed schema: {error}\n{json}")
    })
}

#[test]
fn render_broad_add_summary_human_styles_fixed_baseline_marker() {
    let mut entry = allow_entry_broad(AddBroadRequest {
        id: "allow-broad".to_string(),
        kind: FindingKind::Panic,
        family: Some("unwrap".to_string()),
        callee: Some("unwrap".to_string()),
        glob: "src/**/*.rs".to_string(),
        owner: "owner".to_string(),
        classification: "baseline_debt".to_string(),
        reason: "reason".to_string(),
        evidence: vec!["test:broad".to_string()],
        review_after: "2026-11-01".to_string(),
        expires: None,
    });
    entry.occurrence_limit = Some(2);

    let styled = render_add_summary_broad_human(
        &entry,
        Some("policy/allow.toml"),
        false,
        allow_report::Style::ANSI,
    );

    assert_eq!(
        styled,
        "added \u{1b}[31mbroad baseline\u{1b}[0m allow-broad (kind=panic, scope=src/**/*.rs, occurrence_limit=2); policy written to policy/allow.toml\n"
    );
    assert_eq!(styled.matches('\u{1b}').count(), 2);

    // #4549/#4554 review: the dry-run branch keeps the preview tense and
    // never claims a write.
    let dry_run_plain = render_add_summary_broad_human(
        &entry,
        Some("policy/allow.toml"),
        true,
        allow_report::Style::PLAIN,
    );
    assert_eq!(
        dry_run_plain,
        "would add broad baseline allow-broad (kind=panic, scope=src/**/*.rs, occurrence_limit=2); dry-run: nothing written (candidate on stdout)\n"
    );
}

#[test]
fn render_add_summary_json_records_entry_and_selected_finding() -> Result<(), String> {
    let mut finding = test_finding_at_line(
        FindingKind::Panic,
        Some("unwrap"),
        "src/lib.rs",
        "method_call",
        42,
    );
    finding.identity.crate_name = Some("parser".to_string());
    finding.identity.container = Some("parse_span".to_string());
    finding.identity.callee = Some("unwrap".to_string());
    let mut entry = allow_entry_from_finding(AddEntryRequest {
        finding: &finding,
        id: "allow-0101".to_string(),
        owner: "parser".to_string(),
        classification: "validated_invariant".to_string(),
        reason: "Parser validates the span before unwrapping.".to_string(),
        evidence: vec!["test:parser_validates_span".to_string()],
        review_after: "2026-11-01".to_string(),
        expires: Some("2027-01-01".to_string()),
    });
    entry.selector.normalized_snippet_hash = Some("fnv1a64:1234".to_string());

    let json = render_add_summary_json(
        &entry,
        Some(&finding),
        Some("policy/allow.proposed.toml"),
        true,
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
                Some(52),
            ),
            repo_root: Some("H:/Code/Rust/cargo-allow".to_string()),
            config_source: Some("policy/allow.toml".to_string()),
        },
    );
    let value = parse_json_artifact("add", &json, allow_report::ADD_SCHEMA_ID, "add");

    assert_inventory_contract(
        "add",
        &value,
        "git_tracked",
        Some("H:/Code/Rust/cargo-allow"),
        Some(52),
    );
    assert_eq!(
        value
            .pointer("/options/policy_output")
            .and_then(Value::as_str),
        Some("policy/allow.proposed.toml"),
        "add policy output"
    );
    assert_eq!(
        value.pointer("/options/force").and_then(Value::as_bool),
        Some(true),
        "add force"
    );
    assert_eq!(
        value.pointer("/summary/entry_id").and_then(Value::as_str),
        Some("allow-0101"),
        "add summary entry id"
    );
    assert_eq!(
        value
            .pointer("/summary/human_review_required")
            .and_then(Value::as_bool),
        Some(true),
        "add human_review_required"
    );
    assert_eq!(
        value.pointer("/allow_entry/id").and_then(Value::as_str),
        Some("allow-0101"),
        "add allow id"
    );
    assert_eq!(
        value
            .pointer("/allow_entry/evidence_count")
            .and_then(Value::as_u64),
        Some(1),
        "add evidence count"
    );
    assert_eq!(
        value
            .pointer("/selected_finding/source_package")
            .and_then(Value::as_str),
        Some("parser"),
        "add selected finding source package"
    );
    validate_add_schema(&json, &value)?;
    Ok(())
}

#[test]
fn render_add_summary_human_records_inventory_context() {
    let finding = test_finding_at_line(
        FindingKind::Panic,
        Some("unwrap"),
        "src/lib.rs",
        "method_call",
        42,
    );
    let entry = allow_entry_from_finding(AddEntryRequest {
        finding: &finding,
        id: "allow-0101".to_string(),
        owner: "parser".to_string(),
        classification: "validated_invariant".to_string(),
        reason: "Parser validates the span before unwrapping.".to_string(),
        evidence: vec!["test:parser_validates_span".to_string()],
        review_after: "2026-11-01".to_string(),
        expires: Some("2027-01-01".to_string()),
    });

    let text = render_add_summary(
        &entry,
        &finding,
        Some("policy/allow.proposed.toml"),
        AddContext {
            selection: crate::core_command_summary::CommandScope {
                root: std::path::Path::new("H:/Code/Rust/cargo-allow"),
                config: Some(std::path::Path::new("policy/allow.proposed.toml")),
                include_untracked: false,
            },
            inventory: allow_report::InventoryContext::source_syntax(
                "git_tracked",
                Some("H:/Code/Rust/cargo-allow"),
                Some(52),
            ),
            repo_root: Some("H:/Code/Rust/cargo-allow".to_string()),
            config_source: Some("policy/allow.toml".to_string()),
        },
    );

    assert!(
        text.contains("inventory: source_tree/source_syntax via git_tracked; files scanned: 52")
    );
    assert!(text.contains("source_tree_root: H:/Code/Rust/cargo-allow"));
    assert!(text.contains("matched finding: src/lib.rs:42:1"));
    assert!(text.contains("Claim boundary: scanned source-tree/source syntax only"));
}
