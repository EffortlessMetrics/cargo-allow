mod support;

use std::fs;
use std::path::Path;
use std::process::Command;

use support::{
    assert_saved_json_artifact, assert_status, assert_stderr_empty, assert_stdout_empty,
    cargo_allow_command, remove_temp_root, temp_root,
};

fn git(root: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap_or_else(|error| std::panic::panic_any(format!("git {args:?}: {error}")));
    assert_status("git fixture", &output, true);
}

#[test]
fn why_writes_a_new_only_bound_plan_without_overwriting_it() {
    let root = temp_root("add-finding-plan");
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|error| std::panic::panic_any(format!("create source dir: {error}")));
    git(&root, &["init"]);
    let init = cargo_allow_command()
        .args(["init", "--root"])
        .arg(&root)
        .output()
        .unwrap_or_else(|error| std::panic::panic_any(format!("init fixture: {error}")));
    assert_status("init fixture", &init, true);
    fs::write(
        root.join("src/lib.rs"),
        "pub fn load() -> usize { Some(1).unwrap() }\n",
    )
    .unwrap_or_else(|error| std::panic::panic_any(format!("write source: {error}")));
    git(&root, &["add", "policy/allow.toml", "src/lib.rs"]);

    let plan_path = root.join("add-plan.json");
    let why_path = root.join("why.json");
    let output = cargo_allow_command()
        .args(["why", "--root"])
        .arg(&root)
        .args(["--kind", "panic", "--path", "src/lib.rs", "--line", "1"])
        .args(["--format", "json", "--output"])
        .arg(&why_path)
        .arg("--include-untracked")
        .arg("--plan")
        .arg(&plan_path)
        .output()
        .unwrap_or_else(|error| std::panic::panic_any(format!("why plan: {error}")));
    assert_status("why plan", &output, true);
    assert_stdout_empty("why plan", &output, "should save explanation output");
    assert_stderr_empty("why plan", &output, "should not emit diagnostics");

    let plan = assert_saved_json_artifact(
        &plan_path,
        "add-finding-plan",
        "cargo-allow.add-finding-plan.v1",
        "why",
    );
    assert_eq!(
        plan.pointer("/outcome/status")
            .and_then(serde_json::Value::as_str),
        Some("new")
    );
    assert_eq!(
        plan.pointer("/evaluation/scope")
            .and_then(serde_json::Value::as_str),
        Some("scoped")
    );
    assert_eq!(
        plan.pointer("/evaluation/locality")
            .and_then(serde_json::Value::as_str),
        Some("proven")
    );
    assert_eq!(
        plan.pointer("/proof_plans/0/args/0")
            .and_then(serde_json::Value::as_str),
        Some("add")
    );
    let proof_args = plan
        .pointer("/proof_plans/0/args")
        .and_then(serde_json::Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("add proof args should be an array"));
    for required in ["--root", "--config", "--include-untracked"] {
        assert!(
            proof_args
                .iter()
                .any(|argument| argument.as_str() == Some(required)),
            "add proof argv should preserve {required}"
        );
    }
    for pointer in [
        "/repository/identity",
        "/inventory_basis_identity",
        "/policy/digest",
        "/finding/digest",
        "/finding/source_file_digest",
    ] {
        assert!(
            plan.pointer(pointer)
                .and_then(serde_json::Value::as_str)
                .is_some_and(|value| value.starts_with("sha256:v1:") && value.len() == 74),
            "{pointer} should be a versioned SHA-256 binding"
        );
    }

    let original = fs::read(&plan_path)
        .unwrap_or_else(|error| std::panic::panic_any(format!("read plan: {error}")));
    let overwrite = cargo_allow_command()
        .args(["why", "--root"])
        .arg(&root)
        .args(["--kind", "panic", "--path", "src/lib.rs", "--line", "1"])
        .arg("--plan")
        .arg(&plan_path)
        .output()
        .unwrap_or_else(|error| std::panic::panic_any(format!("repeat why plan: {error}")));
    assert_status("repeat why plan", &overwrite, false);
    assert_eq!(
        fs::read(&plan_path)
            .unwrap_or_else(|error| std::panic::panic_any(format!("reread plan: {error}"))),
        original
    );

    let alias = cargo_allow_command()
        .args(["why", "--root"])
        .arg(&root)
        .args(["--kind", "panic", "--path", "src/lib.rs", "--line", "1"])
        .arg("--plan")
        .arg(root.join("alias.json"))
        .arg("--output")
        .arg(root.join("./alias.json"))
        .output()
        .unwrap_or_else(|error| std::panic::panic_any(format!("alias why plan: {error}")));
    assert_status("alias why plan", &alias, false);

    let add = cargo_allow_command()
        .args(["add", "--root"])
        .arg(&root)
        .args([
            "--kind",
            "panic",
            "--path",
            "src/lib.rs",
            "--line",
            "1",
            "--owner",
            "fixture",
            "--reason",
            "covered by the add-finding-plan output test",
            "--update",
        ])
        .output()
        .unwrap_or_else(|error| std::panic::panic_any(format!("add fixture entry: {error}")));
    assert_status("add fixture entry", &add, true);
    let matched_plan_path = root.join("matched-plan.json");
    let matched = cargo_allow_command()
        .args(["why", "--root"])
        .arg(&root)
        .args(["--kind", "panic", "--path", "src/lib.rs", "--line", "1"])
        .arg("--plan")
        .arg(&matched_plan_path)
        .output()
        .unwrap_or_else(|error| std::panic::panic_any(format!("matched why plan: {error}")));
    assert_status("matched why plan", &matched, false);
    assert!(
        !matched_plan_path.exists(),
        "matched plan must not be written"
    );

    remove_temp_root(root);
}

#[test]
fn why_proof_commands_replay_against_the_selected_checkout_and_policy()
-> Result<(), Box<dyn std::error::Error>> {
    let caller = temp_root("why-proof-caller");
    let selected = temp_root("why-proof-selected");
    let policy = "policy = \"cargo-allow\"\n";
    let source = "pub fn f() { panic!(\"fixture\"); }\n";
    for root in [&caller, &selected] {
        fs::create_dir_all(root.join("policy"))?;
        git(root, &["init"]);
        fs::write(root.join("policy/allow.toml"), policy)?;
        fs::write(root.join("-custom policy.toml"), policy)?;
        fs::write(root.join("-leading.rs"), source)?;
        git(
            root,
            &["add", "--", "policy/allow.toml", "-custom policy.toml"],
        );
    }
    // The same finding exists in a different checkout. Leaving out any selector
    // either hides the untracked file or addresses a different ledger.
    let query = || {
        let mut cmd = cargo_allow_command();
        cmd.current_dir(&caller)
            .args(["why", "--root"])
            .arg(&selected)
            .args([
                "--config=-custom policy.toml",
                "--include-untracked",
                "--kind",
                "panic",
                "--path",
                "./-leading.rs",
                "--line",
                "1",
            ]);
        cmd
    };
    let plan = selected.join("add-plan.json");
    let result = query()
        .args(["--format", "json", "--plan"])
        .arg(&plan)
        .output()?;
    assert_status("scoped why", &result, true);
    let detail: serde_json::Value = serde_json::from_slice(&result.stdout)?;
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(plan)?)?;
    assert_eq!(
        detail.pointer("/next/proof_plans"),
        saved.pointer("/proof_plans")
    );

    let human = query().output()?;
    assert_status("scoped why human", &human, true);
    let human = String::from_utf8(human.stdout)?;
    let gate = human
        .lines()
        .find(|s| s.starts_with("Then:"))
        .ok_or("missing gate")?;
    assert!(
        gate.contains("-custom policy.toml") && gate.contains("--include-untracked"),
        "{gate}"
    );

    let replay = |index: usize| -> Result<(), Box<dyn std::error::Error>> {
        let args = detail
            .pointer(&format!("/next/proof_plans/{index}/args"))
            .ok_or("no argv")?;
        let args: Vec<String> = serde_json::from_value(args.clone())?;
        for option in ["--root", "--config", "--include-untracked"] {
            assert_eq!(args.iter().filter(|a| *a == option).count(), 1, "{args:?}");
        }
        let output = cargo_allow_command()
            .current_dir(&caller)
            .args(args.iter().map(|arg| match arg.as_str() {
                "<owner>" => "maintainers",
                "..." => "exercising the recovery workflow",
                "<ref>" => "policy/allow.toml",
                other => other,
            }))
            .output()?;
        if args.first().is_some_and(|verb| verb == "add") {
            assert_status("scoped why add", &output, true);
        } else {
            // The newly created plan and both policies remain unreceipted.
            // Only the chosen checkout has the plan and the matched source.
            assert_eq!(args.first().map(String::as_str), Some("check"));
            assert_eq!(output.status.code(), Some(1), "{output:?}");
            let report = String::from_utf8(output.stdout)?;
            assert!(
                report.contains("add-plan.json")
                    && report
                        .lines()
                        .any(|line| line.split_whitespace().eq(["matched", "1"])),
                "{report}"
            );
        }
        Ok(())
    };
    replay(0)?;
    replay(1)?;
    assert!(fs::read_to_string(selected.join("-custom policy.toml"))?.contains("maintainers"));
    assert_eq!(
        fs::read_to_string(selected.join("policy/allow.toml"))?,
        policy
    );
    assert_eq!(
        fs::read_to_string(caller.join("policy/allow.toml"))?,
        policy
    );
    assert_eq!(
        fs::read_to_string(caller.join("-custom policy.toml"))?,
        policy
    );
    remove_temp_root(caller);
    remove_temp_root(selected);
    Ok(())
}

#[cfg(unix)]
#[test]
fn saved_plan_distinguishes_literal_policy_paths_from_matching_keys()
-> Result<(), Box<dyn std::error::Error>> {
    for (label, chosen, other) in [
        ("slash", r"review\custom.toml", "review/custom.toml"),
        #[cfg(target_os = "linux")]
        ("nfd", "cafe\u{301}.toml", "caf\u{e9}.toml"),
    ] {
        let root = temp_root(&format!("plan-policy-{label}"));
        fs::create_dir_all(root.join("review"))?;
        git(&root, &["init"]);
        fs::write(root.join("lib.rs"), "pub fn f() { panic!(\"fixture\"); }\n")?;
        git(&root, &["add", "lib.rs"]);
        let policy = "policy = \"cargo-allow\"\n";
        for name in [chosen, other] {
            fs::write(root.join(name), policy)?;
        }
        let plan = root.join("plan.json");
        let why = cargo_allow_command()
            .current_dir(&root)
            .args([
                "why", "--config", chosen, "--kind", "panic", "--path", "lib.rs", "--line", "1",
            ])
            .arg("--plan")
            .arg(&plan)
            .output()?;
        assert_status("plan exact policy", &why, true);
        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&plan)?)?;
        assert_eq!(
            saved
                .pointer("/policy/path")
                .and_then(serde_json::Value::as_str),
            Some(chosen)
        );
        let application = root.join("applied.json");
        let summary = root.join("summary.json");
        let apply = |name: &str| {
            cargo_allow_command()
                .current_dir(&root)
                .arg("--command-summary-output")
                .arg(&summary)
                .args(["add", "--config", name, "--from-plan"])
                .arg(&plan)
                .args([
                    "--update",
                    "--owner",
                    "maintainers",
                    "--reason",
                    "test",
                    "--evidence",
                    "lib.rs",
                    "--summary-format",
                    "json",
                    "--summary-output",
                ])
                .arg(&application)
                .output()
        };
        let wrong = apply(other)?;
        assert_status("reject identical policy at another path", &wrong, false);
        assert!(!application.exists());
        assert_eq!(fs::read_to_string(root.join(other))?, policy);
        assert_eq!(fs::read_to_string(root.join(chosen))?, policy);
        let applied = apply(chosen)?;
        assert_status("apply exact policy", &applied, true);
        assert!(fs::read_to_string(root.join(chosen))?.contains("maintainers"));
        assert_eq!(fs::read_to_string(root.join(other))?, policy);
        let receipt: serde_json::Value = serde_json::from_slice(&fs::read(application)?)?;
        let summary: serde_json::Value = serde_json::from_slice(&fs::read(summary)?)?;
        assert_eq!(
            receipt.get("full_check_argv"),
            summary.pointer("/next_proof/args")
        );
        let args: Vec<String> = serde_json::from_value(
            receipt
                .get("full_check_argv")
                .ok_or("missing check")?
                .clone(),
        )?;
        assert!(args.windows(2).any(|pair| pair == ["--config", chosen]));
        let check = cargo_allow_command()
            .args(args)
            .args(["--format", "json"])
            .output()?;
        assert_status("check applied policy", &check, true);
        let result: serde_json::Value = serde_json::from_slice(&check.stdout)?;
        assert_eq!(
            result.pointer("/summary/matched"),
            Some(&serde_json::json!(1))
        );
        remove_temp_root(root);
    }
    Ok(())
}
