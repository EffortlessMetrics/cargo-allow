mod json_assertions;
mod support;

use std::fs;

use allow_core::SimpleDate;
use json_assertions::{assert_json_str, assert_json_u64};
use support::{
    assert_saved_json_artifact, assert_status, assert_stderr_empty, assert_stdout_empty,
    cargo_allow_command, remove_temp_root, temp_root,
};

#[test]
fn advisory_only_check_passes_without_deny() {
    let root = temp_root("deny-advisory-only-pass");
    write_policy_missing_evidence_fixture(&root);

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("no-new")
        .arg("--format")
        .arg("json")
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow check: {err}")));

    assert_status("check", &result, true);
    assert_stderr_empty(
        "check",
        &result,
        "advisory-only check should stay quiet on stderr",
    );
    let report = serde_json::from_slice::<serde_json::Value>(&result.stdout)
        .unwrap_or_else(|err| std::panic::panic_any(format!("check stdout should be JSON: {err}")));
    assert_json_str(&report, "/status", "passed", "report status");
    assert_json_u64(
        &report,
        "/trend/policy_missing_evidence",
        1,
        "report policy_missing_evidence trend",
    );

    remove_temp_root(root);
}

#[test]
fn advisory_only_check_fails_when_denied_status_count_is_positive() {
    let root = temp_root("deny-advisory-only-fail");
    write_policy_missing_evidence_fixture(&root);

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("no-new")
        .arg("--deny")
        .arg("policy_missing_evidence")
        .arg("--format")
        .arg("json")
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow check: {err}")));

    assert_status("check", &result, false);
    assert_stderr_empty(
        "check",
        &result,
        "deny escalation should surface in the report",
    );
    let report = serde_json::from_slice::<serde_json::Value>(&result.stdout)
        .unwrap_or_else(|err| std::panic::panic_any(format!("check stdout should be JSON: {err}")));
    assert_json_str(&report, "/status", "failed", "report status");
    assert_json_u64(
        &report,
        "/trend/policy_missing_evidence",
        1,
        "report policy_missing_evidence trend",
    );

    remove_temp_root(root);
}

#[test]
fn check_receipt_records_advisory_count_used_by_deny() {
    let root = temp_root("deny-receipt-advisory");
    write_policy_missing_evidence_fixture(&root);
    let receipt_output = root.join("target/cargo-allow/check.receipt.json");

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("no-new")
        .arg("--deny")
        .arg("policy_missing_evidence")
        .arg("--receipt")
        .arg(&receipt_output)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow check: {err}")));

    assert_status("check", &result, false);
    assert_stdout_empty(
        "check",
        &result,
        "--receipt should not emit report JSON to stdout",
    );
    let receipt = assert_saved_json_artifact(
        &receipt_output,
        "check receipt",
        "cargo-allow.receipt.v1",
        "check",
    );
    assert_json_str(&receipt, "/status", "failed", "receipt status");
    assert_json_u64(
        &receipt,
        "/advisory/policy_missing_evidence",
        1,
        "receipt advisory policy_missing_evidence",
    );

    remove_temp_root(root);
}

#[test]
fn advisory_only_check_fails_when_denied_occurrence_headroom_is_positive() {
    let root = temp_root("deny-occurrence-headroom-fail");
    write_counted_headroom_fixture(&root);
    let receipt_output = root.join("target/cargo-allow/check.receipt.json");

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--config")
        .arg("policy/allow.toml")
        .arg("--kind")
        .arg("non-rust")
        .arg("--mode")
        .arg("no-new")
        .arg("--deny")
        .arg("occurrence_headroom")
        .arg("--receipt")
        .arg(&receipt_output)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow check: {err}")));

    assert_status("check", &result, false);
    assert_stdout_empty(
        "check",
        &result,
        "--receipt should not emit report JSON to stdout",
    );
    let receipt = assert_saved_json_artifact(
        &receipt_output,
        "check receipt",
        "cargo-allow.receipt.v1",
        "check",
    );
    assert_json_str(&receipt, "/status", "failed", "receipt status");
    assert_json_u64(
        &receipt,
        "/advisory/occurrence_headroom",
        1,
        "receipt advisory occurrence_headroom",
    );

    remove_temp_root(root);
}

/// #4631: a `--deny` escalation must name the denied class in the human
/// `Result: failed (...)` label. The label previously counted only the
/// blocking statuses, so `--mode audit --deny stale` exited 1 while blaming
/// counts that never gated the run.
#[test]
fn audit_deny_failure_label_names_the_denied_class() {
    let root = temp_root("deny-label-names-class");
    write_stale_deny_label_fixture(&root);
    // One unreceipted tracked file so the run also carries a blocking `new`
    // count: the label must name the denied class, not (only) that count.
    fs::write(root.join("docs/unreceipted.md"), "# unreceipted\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write unreceipted doc: {err}")));

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("audit")
        .arg("--deny")
        .arg("stale")
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow check: {err}")));

    assert_status("check", &result, false);
    let stdout = String::from_utf8_lossy(&result.stdout).into_owned();
    assert!(
        stdout.contains("Result: failed (") && stdout.contains("stale, denied"),
        "the failure label should name the denied class:\n{stdout}"
    );

    remove_temp_root(root);
}

#[test]
fn audit_mode_respects_explicit_lifecycle_requirements() -> Result<(), Box<dyn std::error::Error>> {
    for (requirement, reason) in [
        ("stale_entries_fail", "1 stale"),
        ("calendar_expiry_blocks_no_new", "1 expired"),
    ] {
        let root = temp_root(requirement);
        if requirement == "stale_entries_fail" {
            write_stale_deny_label_fixture(&root);
        } else {
            write_headroom_fixture_at(&root, SimpleDate::today_utc_approx().add_days(-120));
        }
        let path = root.join("policy/allow.toml");
        let policy = fs::read_to_string(&path)?;
        for enabled in [false, true] {
            fs::write(
                &path,
                format!("{policy}\n[requirements]\n{requirement} = {enabled}\n"),
            )?;
            let check = cargo_allow_command()
                .current_dir(&root)
                .args(["check", "--mode", "audit"])
                .output()?;
            let text = std::str::from_utf8(&check.stdout)?;
            if check.status.code() != Some(i32::from(enabled))
                || (enabled && !text.contains(&format!("failed ({reason})")))
            {
                return Err(format!("{requirement}={enabled} in check audit mode: {text}").into());
            }
            let audit = cargo_allow_command()
                .current_dir(&root)
                .arg("audit")
                .output()?;
            assert_status("audit", &audit, true);
        }
        remove_temp_root(root);
    }
    Ok(())
}

#[test]
fn quiet_check_keeps_the_stale_row_only_when_it_blocks() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("quiet-stale");
    write_stale_deny_label_fixture(&root);
    fs::write(root.join("docs/new.md"), "new file\n")?;
    let cases: &[(&[&str], i32, &str, bool)] = &[
        (&["audit"], 0, "Result: passed", false),
        (&["audit", "--deny", "stale"], 1, "stale, denied", false),
        (
            &["audit", "--deny", "review_items"],
            1,
            "review_items, denied",
            true,
        ),
        (&["strict"], 1, "1 stale", true),
        (&["release"], 1, "1 stale", true),
    ];
    for &(args, status, label, show_new) in cases {
        let output = cargo_allow_command()
            .args(["check", "--quiet", "--root"])
            .arg(&root)
            .arg("--mode")
            .args(args)
            .output()?;
        let text = std::str::from_utf8(&output.stdout)?;
        let row = text
            .lines()
            .any(|line| line.starts_with("stale: ") && line.contains("allow-removed"));
        // Denying all review items includes the new file. Denying only
        // stale entries must leave every new row out of the quiet audit.
        let mut new_rows = text.lines().filter(|line| line.starts_with("new: "));
        let expected_rows = if show_new {
            new_rows.any(|line| line.contains("docs/new.md"))
        } else {
            new_rows.next().is_none()
        };
        if output.status.code() != Some(status)
            || row != (status == 1)
            || !text.contains(label)
            || !expected_rows
        {
            return Err(format!("unexpected quiet result for {args:?}: {text}").into());
        }
    }
    remove_temp_root(root);
    Ok(())
}

/// A receipted doc plus one entry whose target no longer exists, so the
/// unused-entry projection reports exactly one `stale`.
fn write_stale_deny_label_fixture(root: &std::path::Path) {
    let review_after = SimpleDate::today_utc_approx().add_days(30);
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    fs::create_dir_all(root.join("docs"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create docs dir: {err}")));
    fs::write(root.join("docs/policy.md"), "# Policy\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write doc fixture: {err}")));
    fs::write(
        root.join("policy/allow.toml"),
        format!(
            r#"policy = "cargo-allow"

[[allow]]
id = "allow-doc"
kind = "non_rust_file"
family = "documentation"
path = "docs/policy.md"
owner = "core"
classification = "fixture"
reason = "fixture policy documentation"
evidence = ["test:deny_escalation_output"]
created = "2026-06-01"
review_after = "{review_after}"

[allow.selector]
ast_kind = "tracked_file"
symbol = "docs/policy.md"
target_fingerprint = "md"
glob = "docs/policy.md"

[[allow]]
id = "allow-removed"
kind = "non_rust_file"
family = "documentation"
path = "legacy/removed.md"
owner = "core"
classification = "fixture"
reason = "fixture entry for a file that no longer exists"
created = "2026-06-01"
review_after = "{review_after}"

[allow.selector]
ast_kind = "tracked_file"
symbol = "legacy/removed.md"
target_fingerprint = "md"
glob = "legacy/removed.md"
"#
        ),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write policy: {err}")));
}

fn write_counted_headroom_fixture(root: &std::path::Path) {
    write_headroom_fixture_at(root, SimpleDate::today_utc_approx());
}

fn write_headroom_fixture_at(root: &std::path::Path, today: SimpleDate) {
    let created = today;
    let review_after = today.add_days(30);
    let expires = today.add_days(90);
    std::fs::create_dir_all(root.join("crates/alpha"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create alpha dir: {err}")));
    std::fs::write(
        root.join("crates/alpha/Cargo.toml"),
        "[package]\nname = \"alpha\"\nversion = \"0.1.0\"\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write alpha manifest: {err}")));
    std::fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    std::fs::write(
        root.join("policy/allow.toml"),
        format!(
            r#"policy = "cargo-allow"

[[allow]]
id = "allow-manifest"
kind = "non_rust_file"
family = "package_metadata"
glob = "crates/*/Cargo.toml"
owner = "core"
classification = "baseline_debt"
reason = "fixture counted baseline headroom"
occurrence_limit = 2
evidence = ["test:deny_escalation_output"]
created = "{created}"
review_after = "{review_after}"
expires = "{expires}"

[allow.selector]
ast_kind = "tracked_file"
target_fingerprint = "toml"
glob = "crates/*/Cargo.toml"
"#
        ),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write policy: {err}")));
}

fn write_policy_missing_evidence_fixture(root: &std::path::Path) {
    let review_after = SimpleDate::today_utc_approx().add_days(30);
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    fs::create_dir_all(root.join("docs"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create docs dir: {err}")));
    fs::write(root.join("docs/policy.md"), "# Policy\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write doc fixture: {err}")));
    fs::write(
        root.join("policy/allow.toml"),
        format!(
            r#"policy = "cargo-allow"

[[allow]]
id = "allow-policy"
kind = "non_rust_file"
family = "configuration"
path = "policy/allow.toml"
owner = "core"
classification = "fixture"
reason = "fixture policy file"
evidence = ["test:deny_escalation_output"]
created = "2026-06-01"
review_after = "{review_after}"

[allow.selector]
ast_kind = "tracked_file"
symbol = "policy/allow.toml"
target_fingerprint = "toml"
glob = "policy/allow.toml"

[[allow]]
id = "allow-doc"
kind = "non_rust_file"
family = "documentation"
path = "docs/policy.md"
owner = "core"
classification = "fixture"
reason = "fixture policy documentation"
created = "2026-06-01"
review_after = "{review_after}"

[allow.selector]
ast_kind = "tracked_file"
symbol = "docs/policy.md"
target_fingerprint = "md"
glob = "docs/policy.md"
"#
        ),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write policy: {err}")));
}
