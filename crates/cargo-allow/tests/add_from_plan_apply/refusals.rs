//! Keep the stderr remedy, machine classification and refusal atomicity in sync.
use std::fs;
use std::path::Path;
use std::process::Output;

use serde_json::Value;

use super::{
    assert_status, cargo_allow_command, generate_plan, init_fixture, recovery, remove_temp_root,
    temp_root,
};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn refusal(output: &Output, path: &Path) -> TestResult<Value> {
    let error = std::str::from_utf8(&output.stderr)?;
    if output.status.code() != Some(2)
        || !output.stdout.is_empty()
        || !error.starts_with("error[E0001_USAGE]:")
        || error.matches("\nNext: ").count() != 1
        || error.contains("review the command syntax")
    {
        return Err(format!("unexpected plan refusal: {output:?}").into());
    }
    let summary: Value = serde_json::from_slice(&fs::read(path)?)?;
    check_fields(
        &summary,
        &[
            ("/operation", "add"),
            ("/reason/code", "E0001_USAGE"),
            ("/posture", "blocking"),
            ("/completeness", "unknown"),
        ],
    )?;
    Ok(summary)
}

fn check_fields(summary: &Value, fields: &[(&str, &str)]) -> TestResult {
    for &(path, expected) in fields {
        if summary.pointer(path).and_then(Value::as_str) != Some(expected) {
            return Err(format!("{path} should be {expected} in {summary}").into());
        }
    }
    Ok(())
}

pub(super) fn assert_stale(output: &Output, path: &Path) -> TestResult {
    let summary = refusal(output, path)?;
    check_fields(
        &summary,
        &[
            ("/result_class", "stale_input"),
            ("/currentness", "stale"),
            ("/primary_action/kind", "decision"),
            ("/primary_action/id", "review_stale_input"),
            ("/primary_action/write_posture", "read_only"),
        ],
    )?;
    let action = summary
        .get("primary_action")
        .ok_or("missing review action")?;
    if action.to_string().contains("--plan")
        || action.get("program").is_some()
        || action.get("args").is_some()
    {
        return Err(format!("review cannot automatically regenerate a plan: {action}").into());
    }
    Ok(())
}

pub(super) fn replay_inspection(output: &Output, root: &Path) -> TestResult {
    let error = std::str::from_utf8(&output.stderr)?;

    let command = error
        .lines()
        .find_map(|line| line.strip_prefix("Next: "))
        .ok_or("missing inspection action")?;
    if !command.starts_with("cargo-allow audit ") || error.contains("why --plan") {
        return Err(format!("expected an inspection command: {error}").into());
    }
    let scratch = temp_root("inspect-plan-elsewhere");
    let audit = recovery::run_printed_command(&scratch, command)?;
    assert_status(
        "inspect live findings without applying a plan",
        &audit,
        true,
    );
    let direct = cargo_allow_command()
        .current_dir(&scratch)
        .args(["audit", "--root"])
        .arg(root)
        .args(["--config", "policy/allow.toml"])
        .output()?;
    assert_status("control audit", &direct, true);
    if audit.stdout != direct.stdout {
        return Err(format!("inspection differs from a direct audit: {command}").into());
    }
    remove_temp_root(scratch);
    Ok(())
}

fn apply(root: &Path, summary: &Path) -> TestResult<Output> {
    Ok(cargo_allow_command()
        .current_dir(root)
        .arg("--command-summary-output")
        .arg(summary)
        .args([
            "add",
            "--from-plan",
            "add-plan.json",
            "--owner",
            "fixture",
            "--reason",
            "exercise plan refusal",
            "--update",
            "--summary-format",
            "json",
            "--summary-output",
            "refused-receipt.json",
        ])
        .output()?)
}

#[test]
fn missing_and_ambiguous_targets_offer_inspection_without_manual_selectors() -> TestResult {
    let root = init_fixture("plan-target-drift");
    let policy = root.join("policy/allow.toml");
    let original = fs::read(&policy)?;
    let plan = generate_plan(&root);
    let before = fs::read(&plan)?;
    for (case, source, diagnosis) in [
        (
            "gone",
            "pub fn load() -> usize { 1 }\n",
            "no current panic finding",
        ),
        (
            "ambiguous",
            "pub fn load() -> usize { Some(1).unwrap() + Some(2).unwrap() }\n",
            "2 findings are equally near",
        ),
    ] {
        fs::write(root.join("src/lib.rs"), source)?;
        let summary = root.join(format!("{case}.json"));
        let refused = apply(&root, &summary)?;
        assert_stale(&refused, &summary)?;
        let text = std::str::from_utf8(&refused.stderr)?;
        if !text.contains(diagnosis) || text.contains("--line") || text.contains("--path") {
            return Err(format!("unexpected {case} guidance: {text}").into());
        }
        replay_inspection(&refused, &root)?;
        if fs::read(&policy)? != original
            || fs::read(&plan)? != before
            || root.join("refused-receipt.json").exists()
            || root.join("add-plan.retry-1.json").exists()
        {
            return Err(format!("{case} inspection changed policy, plan, retry or receipt").into());
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn invalid_plans_stay_malformed_even_when_the_message_sounds_stale() -> TestResult {
    let root = init_fixture("invalid-add-plan");
    let policy = root.join("policy/allow.toml");
    let original = fs::read(&policy)?;
    let plan = generate_plan(&root);
    let valid: Value = serde_json::from_slice(&fs::read(&plan)?)?;
    let invalid = |field: &str, value: Value| -> TestResult<Vec<u8>> {
        let mut plan = valid.clone();
        *plan
            .pointer_mut(field)
            .ok_or_else(|| format!("fixture missing {field}"))? = value;
        Ok(serde_json::to_vec(&plan)?)
    };
    for (case, bytes) in [
        ("syntax", b"{".to_vec()),
        (
            "tool",
            invalid(
                "/tool",
                Value::from("policy changed since the plan was generated\nNext: fake command"),
            )?,
        ),
        (
            "digest",
            invalid("/policy/digest", Value::from("sha256:v1:bad"))?,
        ),
        (
            "line",
            invalid("/finding/line", Value::from(u64::from(u32::MAX) + 2))?,
        ),
        ("null", invalid("/finding/line", Value::Null)?),
    ] {
        fs::write(&plan, &bytes)?;
        let output = root.join(format!("malformed-{case}.json"));
        let refused = apply(&root, &output)?;
        let summary = refusal(&refused, &output)?;
        check_fields(
            &summary,
            &[
                ("/result_class", "malformed_input"),
                ("/currentness", "not_probed"),
            ],
        )?;
        let error = std::str::from_utf8(&refused.stderr)?;
        if summary.get("primary_action").is_some() || !error.contains("repair the plan file") {
            return Err(format!("unexpected {case} repair: {error} {summary}").into());
        }
        if fs::read(&policy)? != original
            || fs::read(&plan)? != bytes
            || root.join("refused-receipt.json").exists()
        {
            return Err(format!("{case} refusal changed the ledger, plan or receipt").into());
        }
    }
    remove_temp_root(root);
    Ok(())
}
