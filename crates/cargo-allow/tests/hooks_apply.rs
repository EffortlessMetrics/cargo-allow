#[path = "support/writer_checks.rs"]
mod writer_checks;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

#[cfg(unix)]
use std::os::unix::fs::symlink;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const GIT_REPOSITORY_ENV: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
];

#[test]
fn hooks_verify_accepts_explicit_preview_binary_and_reports_digest_mismatch() -> TestResult {
    let fixture = Fixture::new("verify")?;
    let binary = path_arg(Path::new(env!("CARGO_BIN_EXE_cargo-allow")));
    let identity = run_success(&fixture.path, &["tool", "identity", "--format", "json"])?;
    let identity: Value = serde_json::from_slice(&identity.stdout)?;
    let digest = identity
        .get("executable_digest")
        .and_then(Value::as_str)
        .ok_or("tool identity omitted executable_digest")?;
    let report = fixture.path.join("target/verification.json");
    let report_arg = path_arg(&report);
    run_success(
        &fixture.path,
        &[
            "hooks",
            "verify",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--format",
            "json",
            "--output",
            &report_arg,
        ],
    )?;
    let report_value: Value = serde_json::from_slice(&fs::read(&report)?)?;
    require(
        report_value.get("selected").and_then(Value::as_bool) == Some(true)
            && report_value.get("result").and_then(Value::as_str)
                == Some("ToolPrebuiltAndSelected")
            && report_value
                .get("preview_evidence")
                .and_then(Value::as_bool)
                == Some(true),
        "explicit preview verification did not report a selected tool",
    )?;

    let human = run_success(
        &fixture.path,
        &[
            "hooks",
            "verify",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--format",
            "human",
        ],
    )?;
    let human = String::from_utf8(human.stdout)?;
    require(
        human.contains("Hook binary verification")
            && human.contains("selected: true")
            && human.contains("preview evidence: true"),
        "human verification output omitted selected-tool evidence",
    )?;

    let release_report = fixture.path.join("target/release-mode.json");
    let release_report_arg = path_arg(&release_report);
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "verify",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--format",
            "json",
            "--output",
            &release_report_arg,
        ],
    )?;
    require(
        !output.status.success(),
        "source-preview binary unexpectedly passed installed-pinned verification",
    )?;
    let release_report_value: Value = serde_json::from_slice(&fs::read(&release_report)?)?;
    require(
        release_report_value.get("result").and_then(Value::as_str)
            == Some("PreviewToolNotAuthorized"),
        "installed-pinned verification did not reject source-preview identity",
    )?;

    let mismatch = fixture.path.join("target/mismatch.json");
    let mismatch_arg = path_arg(&mismatch);
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "verify",
            "--binary",
            &binary,
            "--digest",
            "sha256:v1:deliberate-mismatch",
            "--mode",
            "explicit-tool-under-test",
            "--format",
            "json",
            "--output",
            &mismatch_arg,
        ],
    )?;
    require(
        !output.status.success(),
        "binary verification unexpectedly accepted a mismatched digest",
    )?;
    let mismatch_value: Value = serde_json::from_slice(&fs::read(&mismatch)?)?;
    require(
        mismatch_value.get("selected").and_then(Value::as_bool) == Some(false)
            && mismatch_value.get("result").and_then(Value::as_str) == Some("ToolIdentityMismatch"),
        "digest mismatch report did not preserve the fail-closed result",
    )?;

    let missing = fixture.path.join("target/missing-cargo-allow.exe");
    let missing_arg = path_arg(&missing);
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "verify",
            "--binary",
            &missing_arg,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
        ],
    )?;
    require(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("failed to invoke selected"),
        "missing selected executable did not produce a clear invocation failure",
    )?;

    let output = run(
        &fixture.path,
        &[
            "hooks",
            "verify",
            "--binary",
            "cargo-allow",
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
        ],
    )?;
    require(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("absolute path"),
        "relative selected executable was not rejected before PATH lookup",
    )?;
    Ok(())
}

#[test]
fn hooks_plan_can_wire_the_verified_runtime_into_an_applied_hook() -> TestResult {
    let fixture = Fixture::new("verified-plan")?;
    init_git(&fixture.path)?;
    // Run the CLI from one path and select a separately installed tool.
    // Only the plan (not the status/apply/remove arguments) names that input.
    let source = Path::new(env!("CARGO_BIN_EXE_cargo-allow"));
    fs::create_dir_all(fixture.path.join("target"))?;
    let installed = fixture
        .path
        .join("target")
        .join(source.file_name().ok_or("missing tool name")?);
    fs::copy(source, &installed)?;
    let binary = path_arg(&installed);
    let identity = run_success(&fixture.path, &["tool", "identity", "--format", "json"])?;
    let identity: Value = serde_json::from_slice(&identity.stdout)?;
    let digest = identity
        .get("executable_digest")
        .and_then(Value::as_str)
        .ok_or("tool identity omitted executable_digest")?;
    let plan = fixture.path.join("target/verified-hook-plan.json");
    let plan_arg = path_arg(&plan);
    let rejected_plan = fixture.path.join("target/rejected-hook-plan.json");
    let rejected_plan_arg = path_arg(&rejected_plan);

    let rejected = run(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--binary",
            &binary,
            "--digest",
            "sha256:v1:deliberate-mismatch",
            "--mode",
            "explicit-tool-under-test",
            "--format",
            "json",
            "--output",
            &rejected_plan_arg,
        ],
    )?;
    require(
        !rejected.status.success()
            && String::from_utf8_lossy(&rejected.stderr).contains("was not accepted"),
        "runtime-verified plan accepted a mismatched executable digest",
    )?;

    run_success(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-commit",
            "--format",
            "json",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--output",
            &plan_arg,
        ],
    )?;

    let plan_value: Value = serde_json::from_slice(&fs::read(&plan)?)?;
    require(
        plan_value.get("binary_resolution").and_then(Value::as_str)
            == Some("explicit_verified_executable")
            && plan_value
                .get("verified_runtime")
                .and_then(Value::as_object)
                .is_some_and(|runtime| {
                    runtime.get("binary").and_then(Value::as_str) == Some(binary.as_str())
                        && runtime.get("digest").and_then(Value::as_str) == Some(digest)
                }),
        "verified hook plan omitted its selected runtime identity",
    )?;
    let argv = plan_value
        .get("argv")
        .and_then(Value::as_array)
        .ok_or("verified hook plan omitted argv")?;
    require(
        argv.iter().any(|value| value.as_str() == Some("hooks"))
            && argv.iter().any(|value| value.as_str() == Some("run"))
            && argv.iter().any(|value| value.as_str() == Some("--digest"))
            && argv.iter().any(|value| value.as_str() == Some("check")),
        "verified hook plan did not emit the closed runtime argv",
    )?;

    let status_mismatch = run(
        &fixture.path,
        &[
            "hooks", "status", "--stage", "pre-push", "--plan", &plan_arg,
        ],
    )?;
    require(
        !status_mismatch.status.success()
            && String::from_utf8_lossy(&status_mismatch.stderr)
                .contains("status plan targets `pre-commit`, but `--stage` selected `pre-push`"),
        "status accepted a plan for a different hook stage",
    )?;

    let receipt = fixture.path.join("target/verified-hook-receipt.json");
    let receipt_arg = path_arg(&receipt);
    for args in [
        vec!["hooks", "status", "--plan", &plan_arg, "--output", &binary],
        vec![
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &binary,
        ],
    ] {
        let refused = run(&fixture.path, &args)?;
        require(
            !refused.status.success()
                && String::from_utf8_lossy(&refused.stderr).contains("may not overwrite")
                && !fixture.path.join(".git/hooks/pre-commit").exists()
                && fs::read(&installed)? == fs::read(source)?,
            &format!("plan runtime must survive {args:?}: {refused:?}"),
        )?;
    }
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &receipt_arg,
        ],
    )?;
    let hook = fs::read_to_string(fixture.path.join(".git/hooks/pre-commit"))?;
    require(
        hook.contains(&format!("exec '{binary}' 'hooks' 'run'"))
            && hook.contains(&format!("'{digest}'")),
        "applied hook did not preserve the verified runtime argv",
    )?;
    let refused = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &receipt_arg,
            "--plan",
            &plan_arg,
            "--accept",
            "--result-receipt",
            &binary,
        ],
    )?;
    require(
        !refused.status.success()
            && String::from_utf8_lossy(&refused.stderr).contains("may not overwrite")
            && fs::read_to_string(fixture.path.join(".git/hooks/pre-commit"))? == hook
            && fs::read(&installed)? == fs::read(source)?,
        &format!("removal must preserve the runtime and hook: {refused:?}"),
    )?;

    let mismatch_plan = fixture.path.join("target/verified-pre-push-plan.json");
    let mismatch_plan_arg = path_arg(&mismatch_plan);
    run_success(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-push",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--format",
            "json",
            "--output",
            &mismatch_plan_arg,
        ],
    )?;

    let removal_mismatch = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &receipt_arg,
            "--plan",
            &mismatch_plan_arg,
            "--accept",
        ],
    )?;
    require(
        !removal_mismatch.status.success()
            && String::from_utf8_lossy(&removal_mismatch.stderr)
                .contains("remove plan targets `pre-push`, but apply receipt targets `pre-commit`"),
        &format!(
            "remove accepted a plan for a different hook stage: status={}, stdout={}, stderr={}",
            removal_mismatch.status,
            String::from_utf8_lossy(&removal_mismatch.stdout),
            String::from_utf8_lossy(&removal_mismatch.stderr)
        ),
    )?;

    let status = run_success(
        &fixture.path,
        &[
            "hooks",
            "status",
            "--stage",
            "pre-commit",
            "--plan",
            &plan_arg,
            "--format",
            "json",
        ],
    )?;
    let status: Value = serde_json::from_slice(&status.stdout)?;
    require(
        status.get("disposition").and_then(Value::as_str) == Some("AlreadyPresent")
            && status.get("plan_identity").and_then(Value::as_str)
                == plan_value.get("plan_identity").and_then(Value::as_str),
        "verified plan status did not recognize the applied hook",
    )?;

    let removal = fixture.path.join("target/verified-hook-removal.json");
    let removal_arg = path_arg(&removal);
    run_success(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &receipt_arg,
            "--plan",
            &plan_arg,
            "--accept",
            "--result-receipt",
            &removal_arg,
        ],
    )?;
    let removal: Value = serde_json::from_slice(&fs::read(&removal)?)?;
    require(
        removal.get("removed").and_then(Value::as_bool) == Some(true)
            && !fixture.path.join(".git/hooks/pre-commit").exists(),
        "verified apply receipt did not remove the exact managed hook",
    )?;
    Ok(())
}

#[test]
fn hooks_run_executes_only_the_verified_check_command() -> TestResult {
    let fixture = Fixture::new("run")?;
    init_git(&fixture.path)?;
    let binary = path_arg(Path::new(env!("CARGO_BIN_EXE_cargo-allow")));
    run_success(&fixture.path, &["init", "--strict"])?;
    git_add(&fixture.path, "policy/allow.toml")?;
    let identity = run_success(&fixture.path, &["tool", "identity", "--format", "json"])?;
    let identity: Value = serde_json::from_slice(&identity.stdout)?;
    let digest = identity
        .get("executable_digest")
        .and_then(Value::as_str)
        .ok_or("tool identity omitted executable_digest")?;

    let output = run(
        &fixture.path,
        &[
            "hooks",
            "run",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--",
            "check",
            "--mode",
            "no-new",
        ],
    )?;
    require(
        output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains("Result: passed (enforcing)"),
        &format!(
            "verified hook runner did not execute the closed check command: status={}, stdout=`{}`, stderr=`{}`",
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )?;

    let output = run(
        &fixture.path,
        &[
            "hooks",
            "run",
            "--binary",
            &binary,
            "--digest",
            "sha256:v1:deliberate-mismatch",
            "--mode",
            "explicit-tool-under-test",
            "--",
            "check",
            "--mode",
            "no-new",
        ],
    )?;
    require(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("was not accepted"),
        "verified hook runner accepted a mismatched executable digest",
    )?;

    fs::create_dir_all(fixture.path.join("src"))?;
    fs::write(
        fixture.path.join("src/lib.rs"),
        "pub fn finding() { let _ = Some(1).unwrap(); }\n",
    )?;
    git_add(&fixture.path, "src/lib.rs")?;
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "run",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--",
            "check",
            "--mode",
            "no-new",
        ],
    )?;
    require(
        !output.status.success()
            && String::from_utf8_lossy(&output.stdout).contains("Result: failed"),
        "verified hook runner did not preserve a child policy failure",
    )?;

    let output = run(
        &fixture.path,
        &[
            "hooks",
            "run",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--",
            "audit",
        ],
    )?;
    require(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("only permits"),
        "verified hook runner accepted a command outside the closed contract",
    )?;
    Ok(())
}

#[test]
fn hooks_run_inherits_fixture_root_from_the_outer_process() -> TestResult {
    let fixture = Fixture::new("run-env-root")?;
    let outside = Fixture::new("run-env-outside")?;
    init_git(&fixture.path)?;
    let outside_git =
        fixture_git_command(&outside.path, &["rev-parse", "--show-toplevel"]).output()?;
    require(
        !outside_git.status.success(),
        "outside hook fixture unexpectedly resolves a Git repository",
    )?;
    init_fixture_policy(&fixture.path)?;
    fs::create_dir_all(fixture.path.join("src"))?;
    fs::write(
        fixture.path.join("src/lib.rs"),
        "pub fn clean() -> u32 { 1 }\n",
    )?;
    git_add(&fixture.path, "policy/allow.toml")?;
    git_add(&fixture.path, "src/lib.rs")?;

    let binary = path_arg(Path::new(env!("CARGO_BIN_EXE_cargo-allow")));
    let identity = run_success(&outside.path, &["tool", "identity", "--format", "json"])?;
    let identity: Value = serde_json::from_slice(&identity.stdout)?;
    let digest = identity
        .get("executable_digest")
        .and_then(Value::as_str)
        .ok_or("tool identity omitted executable_digest")?;
    let expected_root = format!(
        "Source tree root: {}",
        allow_report::source_tree_path_text(&fixture.path.canonicalize()?)
    );
    let mut outer = command(
        &outside.path,
        &[
            "hooks",
            "run",
            "--binary",
            &binary,
            "--digest",
            digest,
            "--mode",
            "explicit-tool-under-test",
            "--",
            "check",
            "--mode",
            "no-new",
        ],
    );
    outer.env_remove("CARGO_ALLOW_CONFIG");
    for variable in GIT_REPOSITORY_ENV {
        outer.env_remove(variable);
    }
    // Set the root only on the actual outer CLI. Its production executor
    // must pass it to the verified child; no test executor supplies it.
    outer.env("CARGO_ALLOW_ROOT", &fixture.path);
    let clean = outer.output()?;
    let clean_report = String::from_utf8_lossy(&clean.stdout);
    require(
        clean.status.success()
            && clean_report.lines().any(|line| line == expected_root)
            && clean_report.contains("Result: passed (enforcing)"),
        &format!(
            "outer hooks run did not inherit the clean fixture root: status={}, stdout=`{clean_report}`, stderr=`{}`",
            clean.status,
            String::from_utf8_lossy(&clean.stderr)
        ),
    )?;

    fs::write(
        fixture.path.join("src/lib.rs"),
        "pub fn finding() { let _ = Some(1).unwrap(); }\n",
    )?;
    let finding = outer.output()?;
    let finding_report = String::from_utf8_lossy(&finding.stdout);
    require(
        finding.status.code() == Some(1)
            && finding_report.lines().any(|line| line == expected_root)
            && finding_report.contains("Result: failed")
            && finding_report.contains("panic.unwrap at src/lib.rs:1"),
        &format!(
            "outer hooks run did not report the selected fixture finding: status={}, stdout=`{finding_report}`, stderr=`{}`",
            finding.status,
            String::from_utf8_lossy(&finding.stderr)
        ),
    )?;

    // The same non-repository cwd cannot reach the fixture without the
    // environment variable. A generic nonzero exit is insufficient proof.
    let missing_root = outer.env_remove("CARGO_ALLOW_ROOT").output()?;
    let missing_report = String::from_utf8_lossy(&missing_root.stdout);
    let missing_error = String::from_utf8_lossy(&missing_root.stderr);
    require(
        missing_root.status.code() == Some(1)
            && missing_error.contains("no policy config found")
            && !missing_report.contains(&expected_root)
            && !missing_report.contains("panic.unwrap at src/lib.rs:1")
            && !missing_report.contains("Result: passed"),
        &format!(
            "hooks run without CARGO_ALLOW_ROOT did not reject the outside cwd: status={}, stdout=`{missing_report}`, stderr=`{missing_error}`",
            missing_root.status
        ),
    )?;
    Ok(())
}

#[test]
fn hooks_apply_creates_and_reports_a_managed_hook() -> TestResult {
    let fixture = Fixture::new("create")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let receipt = fixture.path.join("target/hook-receipt.json");
    let plan_arg = path_arg(&plan);
    let receipt_arg = path_arg(&receipt);

    run_success(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-commit",
            "--format",
            "json",
            "--output",
            &plan_arg,
        ],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &receipt_arg,
        ],
    )?;

    let hook = fixture.path.join(".git/hooks/pre-commit");
    let hook_text = fs::read_to_string(&hook)?;
    require(
        hook_text.contains("cargo-allow managed hook"),
        "created hook omitted its managed marker",
    )?;
    require(
        hook_text.contains("exec 'cargo-allow' 'check' '--mode' 'no-new'"),
        "created hook did not preserve quoted argv",
    )?;
    let receipt_text = fs::read_to_string(&receipt)?;
    require(
        receipt_text.contains("\"applied\": true"),
        "apply receipt did not record the create",
    )?;

    let status = run_success(
        &fixture.path,
        &[
            "hooks",
            "status",
            "--stage",
            "pre-commit",
            "--format",
            "json",
        ],
    )?;
    let status: Value = serde_json::from_slice(&status.stdout)?;
    require(
        status.get("disposition").and_then(Value::as_str) == Some("AlreadyPresent"),
        "status did not recognize the managed hook",
    )?;

    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &receipt_arg,
        ],
    )?;
    require(
        fs::read_to_string(&receipt)?.contains("\"operation\": \"none\""),
        "reapplying a matching managed hook did not record a no-op",
    )?;
    Ok(())
}

#[test]
fn hooks_apply_preserves_unmanaged_hook_and_records_manual_merge() -> TestResult {
    let fixture = Fixture::new("manual-merge")?;
    init_git(&fixture.path)?;
    let hook = fixture.path.join(".git/hooks/pre-commit");
    fs::write(&hook, "#!/bin/sh\ncustom hook\n")?;
    let plan = fixture.path.join("target/hook-plan.json");
    let receipt = fixture.path.join("target/hook-receipt.json");
    let plan_arg = path_arg(&plan);
    let receipt_arg = path_arg(&receipt);

    run_success(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-commit",
            "--format",
            "json",
            "--output",
            &plan_arg,
        ],
    )?;
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &receipt_arg,
        ],
    )?;
    require(
        !output.status.success(),
        "apply unexpectedly replaced an unmanaged hook",
    )?;
    let stderr = String::from_utf8_lossy(&output.stderr);
    require(
        stderr.contains("ManualMerge"),
        "manual-merge error did not name the disposition",
    )?;
    // #4524: the repository-state refusal is Unsupported (E0010) with a
    // typed next step, not the Artifact kind's output-path hint.
    require(
        stderr.contains("error[E0010_UNSUPPORTED]"),
        "the ManualMerge refusal must be Unsupported",
    )?;
    require(
        stderr.contains("Next: merge the managed block manually"),
        "the ManualMerge refusal must type its next step",
    )?;
    require(
        fs::read_to_string(&hook)? == "#!/bin/sh\ncustom hook\n",
        "unmanaged hook bytes changed",
    )?;
    require(
        fs::read_to_string(&receipt)?.contains("ManualMerge"),
        "manual-merge receipt was not retained",
    )?;

    fs::write(
        &hook,
        "#!/bin/sh\n# BEGIN cargo-allow managed hook: another-plan\n# END cargo-allow managed hook\n",
    )?;
    let conflict_receipt = fixture.path.join("target/conflict-receipt.json");
    let conflict_receipt_arg = path_arg(&conflict_receipt);
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &conflict_receipt_arg,
        ],
    )?;
    require(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("Conflict"),
        "mismatched managed hook did not report Conflict",
    )?;
    require(
        fs::read_to_string(&conflict_receipt)?.contains("Conflict"),
        "conflict receipt was not retained",
    )?;
    Ok(())
}

#[test]
fn hooks_remove_requires_exact_receipt_and_restores_apply_rollback_path() -> TestResult {
    let fixture = Fixture::new("remove")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let remove_receipt = fixture.path.join("target/remove-receipt.json");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    let remove_receipt_arg = path_arg(&remove_receipt);

    run_success(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-commit",
            "--format",
            "json",
            "--output",
            &plan_arg,
        ],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;

    let output = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &apply_receipt_arg,
            "--result-receipt",
            &remove_receipt_arg,
        ],
    )?;
    require(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("--accept"),
        "remove did not require explicit acceptance",
    )?;
    require(
        fixture.path.join(".git/hooks/pre-commit").is_file(),
        "preview remove changed the managed hook",
    )?;

    run_success(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &apply_receipt_arg,
            "--accept",
            "--result-receipt",
            &remove_receipt_arg,
        ],
    )?;
    require(
        !fixture.path.join(".git/hooks/pre-commit").exists(),
        "accepted remove did not remove the exact managed hook",
    )?;
    let removal: Value = serde_json::from_slice(&fs::read(&remove_receipt)?)?;
    require(
        removal.get("schema").and_then(Value::as_str)
            == Some("cargo-allow.local-hook-remove-receipt.v1")
            && removal.get("operation").and_then(Value::as_str) == Some("remove")
            && removal.get("removed").and_then(Value::as_bool) == Some(true),
        "removal receipt did not record the exact managed deletion",
    )?;
    require(
        removal
            .get("rollback")
            .and_then(Value::as_str)
            .is_some_and(|value| value.contains("hooks apply")),
        "removal receipt omitted the recreate rollback route",
    )?;
    Ok(())
}

#[test]
fn hooks_remove_refuses_changed_managed_content() -> TestResult {
    let fixture = Fixture::new("remove-changed")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let remove_receipt = fixture.path.join("target/remove-receipt.json");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    let remove_receipt_arg = path_arg(&remove_receipt);
    run_success(
        &fixture.path,
        &[
            "hooks", "plan", "--stage", "pre-push", "--format", "json", "--output", &plan_arg,
        ],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;
    let hook = fixture.path.join(".git/hooks/pre-push");
    fs::write(&hook, "#!/bin/sh\n# consumer change\n")?;

    let output = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &apply_receipt_arg,
            "--accept",
            "--result-receipt",
            &remove_receipt_arg,
        ],
    )?;
    require(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("Changed"),
        &format!(
            "remove did not report changed managed content: status={}, stderr={}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ),
    )?;
    require(
        fs::read_to_string(&hook)?.contains("# consumer change"),
        "changed hook was removed despite the identity mismatch",
    )?;
    require(
        fs::read_to_string(&remove_receipt)?.contains("\"removed\": false"),
        "changed-hook receipt did not record a non-mutating result",
    )?;
    Ok(())
}

#[test]
fn hooks_compose_recognized_block_and_remove_only_that_block() -> TestResult {
    let fixture = Fixture::new("compose")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let remove_receipt = fixture.path.join("target/remove-receipt.json");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    let remove_receipt_arg = path_arg(&remove_receipt);

    run_success(
        &fixture.path,
        &["hooks", "plan", "--format", "json", "--output", &plan_arg],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;

    let hook = fixture.path.join(".git/hooks/pre-commit");
    let managed = fs::read_to_string(&hook)?;
    let managed_block = managed.lines().skip(2).collect::<Vec<_>>().join("\r\n");
    fs::write(
        &hook,
        format!("#!/bin/sh\r\ncustom-before\r\n{managed_block}\r\ncustom-after\r\n"),
    )?;

    let status = run_success(&fixture.path, &["hooks", "status", "--format", "json"])?;
    let status: Value = serde_json::from_slice(&status.stdout)?;
    require(
        status.get("disposition").and_then(Value::as_str) == Some("Composed"),
        "status did not recognize the composed managed block",
    )?;

    let before_apply = fs::read_to_string(&hook)?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;
    require(
        fs::read_to_string(&hook)? == before_apply,
        "reapplying a composed managed block changed unrelated hook bytes",
    )?;

    run_success(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &apply_receipt_arg,
            "--accept",
            "--result-receipt",
            &remove_receipt_arg,
        ],
    )?;
    require(
        fs::read_to_string(&hook)? == "#!/bin/sh\r\ncustom-before\r\ncustom-after\r\n",
        "composed removal did not preserve unrelated hook bytes",
    )?;
    let removal: Value = serde_json::from_slice(&fs::read(&remove_receipt)?)?;
    require(
        removal.get("disposition").and_then(Value::as_str) == Some("Composed")
            && removal.get("operation").and_then(Value::as_str) == Some("remove_block")
            && removal.get("removed").and_then(Value::as_bool) == Some(true),
        "composed removal receipt did not describe block removal",
    )?;
    Ok(())
}

// /dev/full makes stdout fail with ENOSPC. A closed pipe would be a
// successful early exit under the CLI's broken-pipe policy.
#[cfg(target_os = "linux")]
#[test]
fn composed_hook_removal_keeps_the_receipt_on_stdout_failure() -> TestResult {
    for (operation, user) in [("remove_block", "#!/bin/sh\necho keep\n"), ("remove", "")] {
        let fixture = Fixture::new(operation)?;
        let root = &fixture.path;
        init_git(root)?;
        run_success(
            root,
            &["hooks", "plan", "--format", "json", "--output", "plan.json"],
        )?;
        run_success(
            root,
            &[
                "hooks",
                "apply",
                "--plan",
                "plan.json",
                "--accept",
                "--receipt",
                "apply.json",
            ],
        )?;

        let hook = root.join(".git/hooks/pre-commit");
        let managed = fs::read_to_string(&hook)?;
        // Extra whitespace alone also takes the Composed path. In that
        // case removal should delete the file instead of keeping a stub.
        let composed = if user.is_empty() {
            format!("{managed}\n")
        } else {
            format!("{user}{managed}")
        };
        fs::write(&hook, composed)?;
        let nested = root.join("src");
        fs::create_dir(&nested)?;
        let mut remove = command(
            &nested,
            &["hooks", "remove", "--receipt", "../apply.json", "--accept"],
        );
        // The same spelling can name two different files. The default
        // starts at the repository root, an explicit relative path at src.
        let receipt_path = "target/cargo-allow/hooks/pre-commit.remove.receipt.json";
        let (base, origin) = if user.is_empty() {
            (root, "repository root")
        } else {
            remove.args(["--result-receipt", receipt_path]);
            (&nested, "current directory")
        };
        let output = remove
            .stdout(fs::File::options().write(true).open("/dev/full")?)
            .output()?;
        let stderr = String::from_utf8(output.stderr)?;
        let hint =
            format!("inspect the saved removal receipt at {receipt_path:?} (from the {origin})");
        require(
            output.status.code() == Some(1) && stderr.contains(&hint),
            &format!("expected a report failure with the receipt location, got {stderr}"),
        )?;

        let saved = fs::read(base.join(receipt_path))?;
        let receipt: Value = serde_json::from_slice(&saved)?;
        let apply: Value = serde_json::from_slice(&fs::read(root.join("apply.json"))?)?;
        let plan_id = apply
            .get("plan_identity")
            .and_then(Value::as_str)
            .ok_or("apply receipt missing plan identity")?;
        require(
            receipt.get("disposition").and_then(Value::as_str) == Some("Composed")
                && receipt.get("operation").and_then(Value::as_str) == Some(operation)
                && receipt.get("removed").and_then(Value::as_bool) == Some(true)
                && receipt.get("plan_identity").and_then(Value::as_str) == Some(plan_id),
            &format!("wrong receipt after {operation} with failing stdout: {receipt}"),
        )?;
        if user.is_empty() {
            require(!hook.try_exists()?, "empty hook survived removal")?;
        } else {
            require(fs::read_to_string(hook)? == user, "user bytes changed")?;
        }
    }
    Ok(())
}

#[test]
fn hooks_remove_is_a_receipted_noop_when_the_exact_hook_is_missing() -> TestResult {
    let fixture = Fixture::new("remove-missing")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let remove_receipt = fixture.path.join("target/remove-receipt.json");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    let remove_receipt_arg = path_arg(&remove_receipt);
    run_success(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-commit",
            "--format",
            "json",
            "--output",
            &plan_arg,
        ],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;
    fs::remove_file(fixture.path.join(".git/hooks/pre-commit"))?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &apply_receipt_arg,
            "--accept",
            "--result-receipt",
            &remove_receipt_arg,
        ],
    )?;
    let removal: Value = serde_json::from_slice(&fs::read(&remove_receipt)?)?;
    require(
        removal.get("disposition").and_then(Value::as_str) == Some("Missing")
            && removal.get("operation").and_then(Value::as_str) == Some("none")
            && removal.get("removed").and_then(Value::as_bool) == Some(false),
        "missing-hook removal did not record a non-mutating no-op",
    )?;
    Ok(())
}

#[test]
fn hooks_remove_refuses_composed_managed_content() -> TestResult {
    let fixture = Fixture::new("remove-composed")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let remove_receipt = fixture.path.join("target/remove-receipt.json");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    let remove_receipt_arg = path_arg(&remove_receipt);
    run_success(
        &fixture.path,
        &["hooks", "plan", "--format", "json", "--output", &plan_arg],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;
    let hook = fixture.path.join(".git/hooks/pre-commit");
    let mut composed = fs::read_to_string(&hook)?;
    composed.push_str("# BEGIN cargo-allow managed hook: another-plan\n");
    fs::write(&hook, composed)?;
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &apply_receipt_arg,
            "--accept",
            "--result-receipt",
            &remove_receipt_arg,
        ],
    )?;
    require(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("Conflict"),
        "composed hook removal did not fail closed",
    )?;
    require(
        fs::read_to_string(&hook)?.contains("another-plan"),
        "composed hook was removed despite the conflict",
    )?;
    Ok(())
}

#[test]
fn hooks_remove_refuses_receipt_for_a_different_hook_path() -> TestResult {
    let fixture = Fixture::new("remove-path-mismatch")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let tampered_receipt = fixture.path.join("target/tampered-receipt.json");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    let tampered_receipt_arg = path_arg(&tampered_receipt);
    run_success(
        &fixture.path,
        &["hooks", "plan", "--format", "json", "--output", &plan_arg],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;
    let mut receipt: Value = serde_json::from_slice(&fs::read(&apply_receipt)?)?;
    receipt
        .as_object_mut()
        .ok_or("apply receipt was not a JSON object")?
        .insert(
            "hook_path".to_string(),
            Value::String(".git/hooks/pre-push".to_string()),
        );
    fs::write(&tampered_receipt, serde_json::to_vec_pretty(&receipt)?)?;
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &tampered_receipt_arg,
            "--accept",
        ],
    )?;
    require(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("targets"),
        "path-mismatched receipt was accepted",
    )?;
    require(
        fixture.path.join(".git/hooks/pre-commit").is_file(),
        "path-mismatched receipt removed the managed hook",
    )?;
    Ok(())
}

#[test]
fn hooks_remove_refuses_malformed_and_stale_apply_receipts() -> TestResult {
    let fixture = Fixture::new("remove-invalid-receipt")?;
    init_git(&fixture.path)?;
    fs::create_dir_all(fixture.path.join("target"))?;
    let malformed = fixture.path.join("target/malformed-receipt.json");
    let malformed_arg = path_arg(&malformed);
    fs::write(&malformed, "not-json")?;
    let output = run(
        &fixture.path,
        &["hooks", "remove", "--receipt", &malformed_arg, "--accept"],
    )?;
    require(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("parse"),
        "malformed apply receipt was accepted",
    )?;

    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let stale_receipt = fixture.path.join("target/stale-receipt.json");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    let stale_receipt_arg = path_arg(&stale_receipt);
    run_success(
        &fixture.path,
        &["hooks", "plan", "--format", "json", "--output", &plan_arg],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;
    let mut receipt: Value = serde_json::from_slice(&fs::read(&apply_receipt)?)?;
    receipt
        .as_object_mut()
        .ok_or("apply receipt was not a JSON object")?
        .insert(
            "plan_identity".to_string(),
            Value::String("stale-plan".to_string()),
        );
    fs::write(&stale_receipt, serde_json::to_vec_pretty(&receipt)?)?;
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &stale_receipt_arg,
            "--accept",
        ],
    )?;
    require(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("exact successful"),
        "stale apply receipt was accepted",
    )?;
    require(
        fixture.path.join(".git/hooks/pre-commit").is_file(),
        "stale apply receipt removed the managed hook",
    )?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn hooks_remove_refuses_symbolic_link_even_when_target_bytes_match() -> TestResult {
    let fixture = Fixture::new("remove-symlink")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let apply_receipt = fixture.path.join("target/hook-receipt.json");
    let target = fixture.path.join("target/managed-hook-target");
    let hook = fixture.path.join(".git/hooks/pre-commit");
    let plan_arg = path_arg(&plan);
    let apply_receipt_arg = path_arg(&apply_receipt);
    run_success(
        &fixture.path,
        &["hooks", "plan", "--format", "json", "--output", &plan_arg],
    )?;
    run_success(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &apply_receipt_arg,
        ],
    )?;
    let hook_bytes = fs::read(&hook)?;
    fs::write(&target, hook_bytes)?;
    fs::remove_file(&hook)?;
    symlink(&target, &hook)?;
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "remove",
            "--receipt",
            &apply_receipt_arg,
            "--accept",
        ],
    )?;
    require(
        !output.status.success() && String::from_utf8_lossy(&output.stderr).contains("symbolic"),
        "symbolic-link hook removal was not refused",
    )?;
    require(hook.exists(), "symbolic-link hook was removed")?;
    Ok(())
}

#[test]
fn hooks_apply_rejects_blocked_receipt_parent_before_creating_hook() -> TestResult {
    let fixture = Fixture::new("receipt-failure")?;
    init_git(&fixture.path)?;
    let plan = fixture.path.join("target/hook-plan.json");
    let receipt_parent = fixture.path.join("receipt-parent");
    fs::write(&receipt_parent, "not a directory")?;
    let plan_arg = path_arg(&plan);

    run_success(
        &fixture.path,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-commit",
            "--format",
            "json",
            "--output",
            &plan_arg,
        ],
    )?;
    let receipt = receipt_parent.join("receipt.json");
    let receipt_arg = path_arg(&receipt);
    let output = run(
        &fixture.path,
        &[
            "hooks",
            "apply",
            "--plan",
            &plan_arg,
            "--accept",
            "--receipt",
            &receipt_arg,
        ],
    )?;
    require(
        !output.status.success(),
        "apply unexpectedly wrote a receipt through a file parent",
    )?;
    require(
        String::from_utf8_lossy(&output.stderr).contains("hook receipt"),
        "apply did not identify the blocked receipt",
    )?;
    require(
        !fixture.path.join(".git/hooks/pre-commit").exists(),
        "apply created a hook despite a blocked receipt parent",
    )?;
    Ok(())
}

#[test]
fn hook_fixture_git_setup_preserves_the_callers_index() -> TestResult {
    const CHILD_ROOT: &str = "CARGO_ALLOW_HOOK_GIT_ISOLATION_CHILD_ROOT";
    if let Some(root) = std::env::var_os(CHILD_ROOT) {
        let root = PathBuf::from(root);
        init_git(&root)?;
        init_fixture_policy(&root)?;
        fs::write(root.join("canary.txt"), "fixture-only bytes\n")?;
        git_add(&root, "canary.txt")?;
        require(
            root.join(".git/index").is_file() && root.join("policy/allow.toml").is_file(),
            "fixture setup did not create its own index and policy",
        )?;
        return Ok(());
    }

    let caller = Fixture::new("git-caller-canary")?;
    init_git(&caller.path)?;
    fs::write(caller.path.join("canary.txt"), "caller bytes\n")?;
    git_add(&caller.path, "canary.txt")?;
    let caller_index = caller.path.join(".git/index");
    let original_index = fs::read(&caller_index)?;
    for repository_overrides in [false, true] {
        let fixture = Fixture::new("git-isolated-setup")?;
        // Re-enter only this test with process-local overrides. The child
        // calls the real setup helpers; no global test-process env is changed.
        let mut child = Command::new(std::env::current_exe()?);
        child.args([
            "--exact",
            "hook_fixture_git_setup_preserves_the_callers_index",
            "--nocapture",
        ]);
        for variable in GIT_REPOSITORY_ENV {
            child.env_remove(variable);
        }
        child
            .env(CHILD_ROOT, &fixture.path)
            .env("GIT_INDEX_FILE", &caller_index);
        if repository_overrides {
            child
                .env("GIT_DIR", caller.path.join(".git"))
                .env("GIT_WORK_TREE", &caller.path)
                .env("GIT_COMMON_DIR", caller.path.join(".git"))
                .env("GIT_OBJECT_DIRECTORY", caller.path.join(".git/objects"))
                .env(
                    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
                    caller.path.join(".git/objects"),
                );
        }
        let output = child.output()?;
        require(
            output.status.success()
                && fixture.path.join(".git/index").is_file()
                && fixture.path.join("policy/allow.toml").is_file()
                && fs::read_to_string(fixture.path.join("canary.txt"))? == "fixture-only bytes\n"
                && fs::read(&caller_index)? == original_index
                && !caller.path.join("policy").exists()
                && fs::read_to_string(caller.path.join("canary.txt"))? == "caller bytes\n",
            &format!(
                "fixture Git setup escaped its root with repository_overrides={repository_overrides}: status={}, stdout=`{}`, stderr=`{}`",
                output.status,
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )?;
    }
    Ok(())
}

fn fixture_git_command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    for variable in GIT_REPOSITORY_ENV {
        command.env_remove(variable);
    }
    command
}

fn init_fixture_policy(root: &Path) -> TestResult {
    let mut setup = command(root, &["init", "--strict"]);
    setup
        .env_remove("CARGO_ALLOW_ROOT")
        .env_remove("CARGO_ALLOW_CONFIG");
    for variable in GIT_REPOSITORY_ENV {
        setup.env_remove(variable);
    }
    let initialized = setup.output()?;
    require(
        initialized.status.success(),
        &format!(
            "fixture policy initialization failed: {}",
            String::from_utf8_lossy(&initialized.stderr)
        ),
    )
}

fn init_git(root: &Path) -> TestResult {
    let output = fixture_git_command(root, &["-c", "init.defaultBranch=main", "init", "--quiet"])
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "git init failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(())
}

fn git_add(root: &Path, path: &str) -> TestResult {
    let output = fixture_git_command(root, &["add", "--", path]).output()?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git add failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into())
    }
}

fn run_success(root: &Path, args: &[&str]) -> Result<Output, Box<dyn std::error::Error>> {
    let output = run(root, args)?;
    if !output.status.success() {
        return Err(format!(
            "cargo-allow failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    Ok(output)
}

fn run(root: &Path, args: &[&str]) -> Result<Output, Box<dyn std::error::Error>> {
    Ok(command(root, args).output()?)
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-allow"));
    command.current_dir(root).args(args);
    command
}

fn path_arg(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn require(condition: bool, message: &str) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

struct Fixture {
    path: PathBuf,
}

impl Fixture {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = std::env::temp_dir().join(format!("cargo-allow-hooks-{label}-{stamp}"));
        fs::create_dir_all(&path)?;
        Ok(Self { path })
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn hook_receipt_collisions_preserve_the_plan_hook_and_rollback_input() -> TestResult {
    let fixture = Fixture::new("receipt-collisions")?;
    init_git(&fixture.path)?;
    let root = fixture.path.as_path();
    let plan = "target/hook-plan.json";
    let receipt = "target/applied.json";
    let hook = ".git/hooks/pre-commit";
    run_success(
        root,
        &[
            "hooks",
            "plan",
            "--stage",
            "pre-commit",
            "--format",
            "json",
            "--output",
            plan,
        ],
    )?;
    let original = fs::read(root.join(plan))?;
    for collision in ["target/./hook-plan.json", hook, "policy/allow.toml"] {
        let output = run(
            root,
            &[
                "hooks",
                "apply",
                "--plan",
                plan,
                "--accept",
                "--receipt",
                collision,
            ],
        )?;
        require(
            !output.status.success(),
            "apply accepted a conflicting receipt",
        )?;
        writer_checks::equal(&fs::read(root.join(plan))?, &original, "contents of plan")?;
        writer_checks::require(
            !root.join(hook).exists(),
            "command left an unexpected managed hook",
        )?;
    }
    run_success(
        root,
        &[
            "hooks",
            "apply",
            "--plan",
            plan,
            "--accept",
            "--receipt",
            receipt,
        ],
    )?;
    let before = fs::read(root.join(hook))?;
    let rollback = fs::read(root.join(receipt))?;
    for collision in [plan, receipt, hook] {
        let output = run(
            root,
            &[
                "hooks",
                "remove",
                "--receipt",
                receipt,
                "--plan",
                plan,
                "--accept",
                "--result-receipt",
                collision,
            ],
        )?;
        require(
            !output.status.success(),
            "remove accepted a conflicting result receipt",
        )?;
        writer_checks::equal(&fs::read(root.join(plan))?, &original, "contents of plan")?;
        writer_checks::equal(&fs::read(root.join(hook))?, &before, "contents of hook")?;
        writer_checks::equal(
            &fs::read(root.join(receipt))?,
            &rollback,
            "contents of receipt",
        )?;
    }
    run_success(
        root,
        &[
            "hooks",
            "remove",
            "--receipt",
            receipt,
            "--plan",
            plan,
            "--accept",
        ],
    )?;
    writer_checks::require(
        !root.join(hook).exists(),
        "command left an unexpected managed hook",
    )?;
    Ok(())
}
