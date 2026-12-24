#[path = "support/isolated_command.rs"]
mod isolated_command;

use std::fs;
use std::path::Path;
use std::process::Output;

/// The passing result line must state the mode that produced it (#2832).
///
/// `check --mode no-new` enforces; `check --mode audit` and `audit` do not.
/// Both branches are asserted here on purpose: the previous label was wrong
/// for a long time precisely because only the advisory shape was ever
/// exercised, so a fix that covered one branch could regress the other
/// unnoticed.
fn run(root: &Path, args: &[&str]) -> Output {
    isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow {args:?}: {err}")))
}

fn git_add(root: &Path) {
    let out = isolated_command::isolated("git")
        .current_dir(root)
        .args(["add", "."])
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("git add: {err}")));
    assert!(out.status.success(), "git add should succeed");
}

fn stdout_of(result: &Output) -> String {
    String::from_utf8_lossy(&result.stdout).into_owned()
}

/// A clean repository with a policy, so every mode passes and the only thing
/// that varies between runs is the enforcement label.
fn fixture(label: &str) -> std::path::PathBuf {
    // Per-test path: these tests run in parallel and would otherwise delete
    // each other's fixture.
    let root = std::env::temp_dir().join(format!(
        "cargo-allow-result-label-{label}-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create fixture: {err}")));
    fs::write(root.join("src/lib.rs"), "pub fn ok() -> u32 {\n    1\n}\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write source: {err}")));

    for args in [
        vec!["init"],
        vec!["config", "user.email", "t@example.invalid"],
        vec!["config", "user.name", "cargo-allow test"],
    ] {
        let out = isolated_command::isolated("git")
            .current_dir(&root)
            .args(&args)
            .output()
            .unwrap_or_else(|err| std::panic::panic_any(format!("git {args:?}: {err}")));
        assert!(out.status.success(), "git {args:?} should succeed");
    }

    assert!(
        run(&root, &["init"]).status.success(),
        "init should succeed"
    );
    git_add(&root);

    // init receipts the policy itself. A second, broader entry gives us a
    // stale receipt and a passing no-new check with outstanding review work.
    let receipt = run(
        &root,
        &[
            "add",
            "--update",
            "--kind",
            "non-rust",
            "--glob",
            "policy/*.toml",
            "--owner",
            "core/test",
            "--reason",
            "fixture policy file for result-label characterization",
        ],
    );
    assert!(receipt.status.success(), "receipting policy should succeed");
    git_add(&root);

    root
}

#[test]
fn an_enforcing_pass_and_an_advisory_pass_are_labelled_differently() {
    let root = fixture("modes");

    let enforcing = stdout_of(&run(&root, &["check", "--mode", "no-new"]));
    let advisory = stdout_of(&run(&root, &["check", "--mode", "audit"]));
    let audited = stdout_of(&run(&root, &["audit"]));

    assert!(enforcing.contains("passed (enforcing)"), "no-new enforces");
    assert!(
        !enforcing.contains("passed (advisory)"),
        "no-new is not advisory"
    );
    assert!(
        advisory.contains("passed (advisory)"),
        "audit mode is advisory"
    );
    assert!(audited.contains("passed (advisory)"), "audit is advisory");

    let _ = fs::remove_dir_all(&root);
}

/// The gate decision and the presence of findings are independent (#4477).
/// Keep the same findings while changing only the enforcement policy.
#[test]
fn enforcing_stdout_leads_with_the_gate_decision() -> Result<(), Box<dyn std::error::Error>> {
    let root = fixture("verdict");
    let passing = "Outcome: passed — advisory findings remain";
    let failing = "Outcome: failed — blocking findings";
    let advisory = "Outcome: findings (advisory)";
    let cases: &[(&[&str], i32, &str, &str)] = &[
        (
            &["check", "--mode", "no-new"],
            0,
            passing,
            "passed (enforcing)",
        ),
        (
            &["check", "--mode", "no-new", "--quiet"],
            0,
            passing,
            "passed (enforcing)",
        ),
        (
            &[
                "check",
                "--mode",
                "no-new",
                "--staged",
                "--phase",
                "precommit",
            ],
            0,
            passing,
            "passed (enforcing)",
        ),
        (
            &["check", "--mode", "no-new", "--deny", "stale"],
            1,
            failing,
            "failed (stale, denied)",
        ),
        (&["check", "--mode", "strict"], 1, failing, "failed"),
        (&["check", "--mode", "release"], 1, failing, "failed"),
        (
            &["check", "--mode", "audit"],
            0,
            advisory,
            "passed (advisory)",
        ),
        (&["audit"], 0, advisory, "passed (advisory)"),
    ];
    for &(args, exit, opening, result) in cases {
        let output = run(&root, args);
        let text = stdout_of(&output);
        // A passing check can leave stale entries to review. Worklist
        // reads the working tree, which may differ from the Git index.
        let guidance = if args.contains(&"--staged") {
            text.contains("\nNext: Review the source and policy in the Git index\n")
                && text.contains("git_index_staged_candidate")
                && !text.contains("cargo-allow worklist")
        } else {
            text.contains("\nNext: cargo-allow worklist ")
        };
        if output.status.code() != Some(exit)
            || text.lines().next() != Some(opening)
            || !guidance
            || !text.contains("\nNot proven: ")
            || !text.contains(&format!("\nResult: {result}"))
        {
            return Err(format!("{args:?} expected exit {exit}, {opening}, result {result}, guidance and claim boundary. Got {output:?}").into());
        }
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn verdict_is_stdout_only_and_keeps_the_advisory_summary() -> Result<(), Box<dyn std::error::Error>>
{
    let root = fixture("artifacts");
    let check = |extra: &[&str]| {
        let mut args = vec![
            "check",
            "--mode",
            "no-new",
            "--command-summary-output",
            "summary.json",
        ];
        args.extend_from_slice(extra);
        run(&root, &args)
    };
    let human = check(&[]);
    let sidecar = fs::read(root.join("summary.json"))?;
    let summary: serde_json::Value = serde_json::from_slice(&sidecar)?;
    if !human.status.success()
        || !stdout_of(&human).starts_with("Outcome: passed — advisory findings remain\n")
        || summary.get("result_class").and_then(|v| v.as_str()) != Some("findings")
        || summary.get("posture").and_then(|v| v.as_str()) != Some("advisory")
    {
        return Err(format!("expected a pass with advisory findings: {human:?}, {summary}").into());
    }

    fs::remove_file(root.join("summary.json"))?;
    let saved = check(&["--output", "report.txt"]);
    let report = fs::read_to_string(root.join("report.txt"))?;
    if !saved.status.success()
        || !saved.stdout.is_empty()
        || !report.starts_with("Outcome: findings (advisory)\n")
        || fs::read(root.join("summary.json"))? != sidecar
    {
        return Err(format!("saved report or summary changed: {saved:?}, {report}").into());
    }

    fs::remove_file(root.join("summary.json"))?;
    let json = check(&["--format", "json"]);
    let detail: serde_json::Value = serde_json::from_slice(&json.stdout)?;
    if !json.status.success()
        || detail.get("status").and_then(|v| v.as_str()) != Some("passed")
        || detail.pointer("/summary/stale").and_then(|v| v.as_u64()) != Some(1)
        || fs::read(root.join("summary.json"))? != sidecar
    {
        return Err(format!(
            "expected the same summary and a passing JSON report with one stale entry: {detail}"
        )
        .into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

/// Markdown and HTML must agree with human output. They previously carried
/// three independent copies of this string and disagreed.
#[test]
fn every_renderer_reports_the_same_enforcement() {
    let root = fixture("renderers");

    for format in ["human", "markdown", "html"] {
        let out = stdout_of(&run(
            &root,
            &["check", "--mode", "no-new", "--format", format],
        ));
        assert!(
            out.contains("passed (enforcing)"),
            "{format} states enforcing"
        );
    }

    let _ = fs::remove_dir_all(&root);
}
