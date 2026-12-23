//! #4655: a parseable-but-invalid `.allow/config.toml` registry must not
//! silently revert `check` to the discovered ledger. The gate has to fail and
//! name the invalid registry instead of degrading to a green check that no
//! longer enforces the registered canonical ledger.

// Each test binary compiles `support` and `json_assertions` separately, so the
// helpers this one does not call would otherwise warn as dead code under
// `-D warnings`. Each attribute names its own ledger entry so the two
// identical-shaped attributes stay uniquely receipted (policy:allow-1173 /
// policy:allow-1174).
#[expect(
    dead_code,
    reason = "policy:allow-1173: shared json_assertions module; this binary uses a subset"
)]
mod json_assertions;
#[expect(
    dead_code,
    reason = "policy:allow-1174: shared support module; this binary uses a subset"
)]
mod support;

use std::fs;
use std::process::Command;

use json_assertions::assert_json_str;
use support::{
    assert_saved_json_artifact, assert_status, cargo_allow_command, remove_temp_root, temp_root,
};

fn policy() -> &'static str {
    r#"policy = "cargo-allow"

[[allow]]
id = "allow-policy"
kind = "non_rust_file"
family = "configuration"
path = "policy/allow.toml"
owner = "core"
classification = "fixture"
reason = "fixture policy file"
review_after = "2026-08-01"

[allow.selector]
ast_kind = "tracked_file"
symbol = "policy/allow.toml"
target_fingerprint = "toml"
glob = "policy/allow.toml"

[[allow]]
id = "allow-federation-registry"
kind = "non_rust_file"
family = "configuration"
path = ".allow/config.toml"
owner = "core"
classification = "fixture"
reason = "fixture federation registry file"
review_after = "2026-08-01"

[allow.selector]
ast_kind = "tracked_file"
symbol = ".allow/config.toml"
target_fingerprint = "toml"
glob = ".allow/config.toml"
"#
}

fn registry(id: &str) -> String {
    format!(
        r#"schema_version = "1.0"

[[ledgers]]
id = "{id}"
path = "policy/allow.toml"
dialect = "cargo-allow"
role = "canonical"
lanes = ["source-exception"]
mode = "blocking"
priority = 10

[[ledgers]]
id = "{id}"
path = "policy/allow.toml"
dialect = "cargo-allow"
role = "canonical"
lanes = ["source-exception"]
mode = "blocking"
priority = 10
"#
    )
}

fn valid_registry() -> &'static str {
    r#"schema_version = "1.0"

[[ledgers]]
id = "source-policy"
path = "policy/allow.toml"
dialect = "cargo-allow"
role = "canonical"
lanes = ["source-exception"]
mode = "blocking"
priority = 10
"#
}

fn git(root: &std::path::Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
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

/// `registry_text` of `None` commits no `.allow/config.toml`, so the staged
/// federation-input guard (which rejects any indexed `.allow` entry) cannot
/// pre-empt the staged gate; the caller then writes the registry untracked.
fn tracked_fixture(label: &str, registry_text: Option<&str>) -> std::path::PathBuf {
    let root = temp_root(label);
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    fs::create_dir_all(root.join(".allow"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create allow dir: {err}")));
    fs::write(root.join("policy/allow.toml"), policy())
        .unwrap_or_else(|err| std::panic::panic_any(format!("write policy: {err}")));
    if let Some(registry_text) = registry_text {
        fs::write(root.join(".allow/config.toml"), registry_text)
            .unwrap_or_else(|err| std::panic::panic_any(format!("write registry: {err}")));
    }
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-m", "fixture"]);
    root
}

fn matched_policy() -> String {
    policy()
        .replace(
            "2026-08-01",
            &allow_core::SimpleDate::today_utc_approx()
                .add_days(60)
                .to_string(),
        )
        .replace("reason =", "evidence = [\"test:registry\"]\nreason =")
}

#[test]
fn failed_check_points_to_the_registry_even_if_every_finding_matched()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tracked_fixture("registry-guidance", Some(&registry("source-policy")));
    fs::write(root.join("policy/allow.toml"), matched_policy())?;
    for format in ["human", "markdown", "html", "json"] {
        let sidecar = root.join(format!("target/{format}.summary.json"));
        let result = cargo_allow_command()
            .current_dir(&root)
            .args([
                "check",
                "--mode",
                "no-new",
                "--format",
                format,
                "--command-summary-output",
            ])
            .arg(&sidecar)
            .output()?;
        let summary: serde_json::Value = serde_json::from_slice(&fs::read(sidecar)?)?;
        let text = std::str::from_utf8(&result.stdout)?;
        if result.status.code() != Some(1)
            || !summary
                .pointer("/reason/message")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|reason| reason.contains("federation configuration"))
            || !summary
                .pointer("/primary_action/title")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|title| title.contains(".allow/config.toml"))
            || summary
                .pointer("/primary_action/program")
                .is_some_and(serde_json::Value::is_string)
        {
            return Err(format!("missing registry decision for {format}: {summary}").into());
        }
        if format == "json" {
            let report: serde_json::Value = serde_json::from_str(text)?;
            for field in ["/summary/matched", "/summary/outcomes"] {
                if report.pointer(field).and_then(serde_json::Value::as_u64) != Some(2) {
                    return Err(format!("expected two matched rows at {field}").into());
                }
            }
        } else if !text.contains("federation configuration invalid")
            || !text.contains(".allow/config.toml")
            || text.contains("cargo-allow worklist")
        {
            return Err(format!("misleading {format} report: {text}").into());
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn advisory_commands_cannot_turn_invalid_discovery_into_a_passing_override()
-> Result<(), Box<dyn std::error::Error>> {
    use serde_json::Value;

    for invalid in [true, false] {
        let registry_text = if invalid {
            registry("duplicate")
        } else {
            valid_registry().to_owned()
        };
        let root = tracked_fixture("follow-up-registry", Some(&registry_text));
        fs::write(root.join("policy/allow.toml"), matched_policy())?;
        git(&root, &["add", "policy/allow.toml"]);
        git(&root, &["commit", "-m", "match both files"]);
        let baseline = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--mode", "no-new"])
            .output()?;
        if baseline.status.code() != Some(i32::from(invalid)) {
            return Err(format!("unexpected no-new baseline: {baseline:?}").into());
        }
        for command in [
            &["audit"] as &[&str],
            &["diff", "--base", "HEAD"],
            &["diff", "--base", "HEAD", "--head", "HEAD"],
        ] {
            for explicit in [false, true] {
                let sidecar = root.join("target/follow-up.json");
                let mut run = cargo_allow_command();
                run.current_dir(&root).args(command);
                if explicit {
                    run.args(["--config", "policy/allow.toml"]);
                }
                let result = run.arg("--command-summary-output").arg(&sidecar).output()?;
                assert_status("read-only comparison or audit", &result, true);
                let summary: Value = serde_json::from_slice(&fs::read(&sidecar)?)?;
                fs::remove_file(sidecar)?;
                let proof = summary.get("next_proof").filter(|value| !value.is_null());
                if !explicit && (invalid || command.contains(&"--head")) {
                    let decision = if command == ["audit"] {
                        if summary.get("posture").and_then(Value::as_str) != Some("advisory")
                            || proof.is_some()
                        {
                            return Err(format!("expected an advisory audit: {summary}").into());
                        }
                        summary
                            .get("primary_action")
                            .ok_or("missing primary action")?
                    } else {
                        proof.ok_or("missing next proof")?
                    };
                    let title = decision
                        .get("title")
                        .and_then(Value::as_str)
                        .ok_or("missing decision title")?;
                    if decision.get("kind").and_then(Value::as_str) != Some("decision")
                        || decision
                            .get("program")
                            .is_some_and(|value| !value.is_null())
                        || (command != ["audit"] && !title.contains("CARGO_ALLOW_CONFIG unset"))
                        || !title.contains(".allow/config.toml")
                        || !std::str::from_utf8(&result.stdout)?.contains(".allow/config.toml")
                    {
                        return Err(format!("unsafe {command:?} follow-up: {summary}").into());
                    }
                } else {
                    let args: Vec<String> = serde_json::from_value(
                        proof
                            .and_then(|value| value.get("args"))
                            .ok_or("missing proof arguments")?
                            .clone(),
                    )?;
                    let check = cargo_allow_command()
                        .current_dir(&root)
                        .env("CARGO_ALLOW_CONFIG", "policy/missing.toml")
                        .args(&args)
                        .output()?;
                    if args.first().map(String::as_str) != Some("check") || !check.status.success()
                    {
                        return Err(
                            format!("lost policy for {command:?}: {args:?} {check:?}").into()
                        );
                    }
                }
            }
        }
        remove_temp_root(root);
    }
    Ok(())
}

#[test]
fn emitted_reports_keep_the_registry_decision_even_without_a_sidecar()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tracked_fixture("registry-reports", Some(&registry("duplicate")));
    fs::write(root.join("policy/allow.toml"), matched_policy())?;
    git(&root, &["add", "policy/allow.toml"]);
    git(&root, &["commit", "-m", "match both files"]);

    for (label, args, code) in [
        ("audit", &["audit"] as &[&str], 0),
        ("gate", &["check", "--mode", "no-new"], 1),
        (
            "silent",
            &["check", "--mode", "no-new", "--receipt", "target/gate.json"],
            1,
        ),
        ("worktree", &["diff", "--base", "HEAD"], 0),
        (
            "revisions",
            &["diff", "--base", "HEAD", "--head", "HEAD"],
            0,
        ),
    ] {
        let dir = root.join("target").join(label);
        let output = cargo_allow_command()
            .current_dir(&root)
            .args(args)
            .args(["--emit", "markdown,html", "--artifact-dir"])
            .arg(&dir)
            .output()?;
        if output.status.code() != Some(code) || (label == "silent" && !output.stdout.is_empty()) {
            return Err(format!("incorrect {label} outcome: {output:?}").into());
        }
        let command = *args.first().ok_or("missing command")?;
        for name in ["markdown.md", "html.html"] {
            let report = fs::read_to_string(dir.join(format!("{command}-{name}")))?;
            if !report.contains(".allow/config.toml")
                || !report.contains(if command == "diff" {
                    "CARGO_ALLOW_CONFIG unset"
                } else {
                    "Review .allow/config.toml"
                })
                || report.contains("cargo-allow worklist")
                || (command == "check" && !report.contains("federation configuration invalid"))
            {
                return Err(format!("{label} lost registry guidance in {name}").into());
            }
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn invalid_registry_fails_check_and_names_the_condition() {
    let root = tracked_fixture("federation-invalid-gate", Some(&registry("source-policy")));
    let receipt = root.join("target/cargo-allow/check.receipt.json");

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("no-new")
        .arg("--format")
        .arg("json")
        .arg("--receipt")
        .arg(&receipt)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow check: {err}")));

    assert_status("check", &result, false);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        stderr.contains("federation configuration is invalid"),
        "stderr must name the invalid federation configuration: `{stderr}`"
    );

    let saved =
        assert_saved_json_artifact(&receipt, "check receipt", "cargo-allow.receipt.v1", "check");
    assert_json_str(
        &saved,
        "/federation/registry_validity",
        "invalid",
        "receipt registry validity",
    );
    assert_json_str(
        &saved,
        "/federation/precedence_applied",
        "discovery_fallback",
        "receipt precedence",
    );

    remove_temp_root(root);
}

#[test]
fn repaired_registry_enforces_from_the_registered_ledger() {
    let root = tracked_fixture("federation-repaired-gate", Some(valid_registry()));
    let receipt = root.join("target/cargo-allow/check.receipt.json");

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("no-new")
        .arg("--format")
        .arg("json")
        .arg("--receipt")
        .arg(&receipt)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow check: {err}")));

    assert_status("check", &result, true);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        !stderr.contains("federation configuration is invalid"),
        "a repaired registry must not raise the invalid-registry signal: `{stderr}`"
    );

    let saved =
        assert_saved_json_artifact(&receipt, "check receipt", "cargo-allow.receipt.v1", "check");
    assert_json_str(
        &saved,
        "/federation/registry_validity",
        "valid",
        "receipt registry validity",
    );
    assert_json_str(
        &saved,
        "/federation/precedence_applied",
        "federation_registry",
        "receipt precedence",
    );

    remove_temp_root(root);
}

#[test]
fn staged_check_fails_on_invalid_registry() {
    // The staged lane shares the same evaluator. A tracked or valid registry
    // is rejected earlier by the staged federation-input guard, but an invalid
    // registry parses with empty contributors, slipped past that guard, and
    // used to run the staged gate on the discovered ledger silently (#4655).
    // The registry is deliberately untracked: staged evaluation reads the
    // index, and the federation evaluator reads the working tree.
    let root = tracked_fixture("federation-invalid-staged-gate", None);
    fs::write(root.join(".allow/config.toml"), registry("source-policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write registry: {err}")));

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--staged")
        .arg("--phase")
        .arg("precommit")
        .arg("--mode")
        .arg("audit")
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run staged check: {err}")));

    assert_status("check", &result, false);
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        stderr.contains("federation configuration is invalid"),
        "staged stderr must name the invalid federation configuration: `{stderr}`"
    );

    remove_temp_root(root);
}
