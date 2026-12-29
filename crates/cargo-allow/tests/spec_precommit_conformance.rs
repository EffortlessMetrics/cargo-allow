//! Retained end-to-end evidence for the staged pre-commit gate (#2363 / #2568).
//!
//! Embedded evaluator removed; precommit requires cargo-intent delegation.

#[path = "support/isolated_command.rs"]
mod isolated_command;
#[path = "support/repository_environment.rs"]
mod repository_environment;

use effortless_repo_snapshot::{StagedPathRead, read_staged_path, staged_repository_snapshot};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::time::{SystemTime, UNIX_EPOCH};

struct FixtureRepo {
    root: PathBuf,
}

impl FixtureRepo {
    fn new(label: &str) -> Result<Self, String> {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "cargo-allow-precommit-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).map_err(|error| error.to_string())?;
        let repo = Self { root };
        repo.git(&["init", "-q"])?;
        repo.git(&["config", "user.name", "Cargo Allow"])?;
        repo.git(&["config", "user.email", "cargo-allow@example.invalid"])?;
        Ok(repo)
    }

    fn write(&self, relative: &str, contents: &str) -> Result<(), String> {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        fs::write(path, contents).map_err(|error| error.to_string())
    }

    fn git(&self, args: &[&str]) -> Result<Output, String> {
        let output = repository_environment::isolated("git")
            .arg("-C")
            .arg(&self.root)
            .args(args)
            .output()
            .map_err(|error| error.to_string())?;
        if output.status.success() {
            Ok(output)
        } else {
            Err(format!(
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&output.stderr)
            ))
        }
    }
}

impl Drop for FixtureRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn run_precommit(repo: &FixtureRepo) -> Result<Output, String> {
    repository_environment::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .args([
            "check",
            "--root",
            repo.root
                .to_str()
                .ok_or_else(|| "non-UTF-8 fixture root".to_string())?,
            "--profile",
            "spec-system",
            "--phase",
            "precommit",
            "--staged",
            "--format",
            "json",
            "--output",
            repo.root
                .join("target/precommit.json")
                .to_str()
                .ok_or_else(|| "non-UTF-8 output path".to_string())?,
        ])
        .output()
        .map_err(|error| error.to_string())
}

#[test]
fn staged_snapshot_reads_index_not_worktree() -> Result<(), String> {
    // The in-process snapshot API intentionally honors a hook's index.
    // Give this fixture a clean process without changing parallel tests.
    if isolated_command::REPOSITORY_ENV
        .iter()
        .any(|key| std::env::var_os(key).is_some())
    {
        return repository_environment::run_fixture_test(
            "staged_snapshot_reads_index_not_worktree",
            |_| {},
        );
    }
    let repo = FixtureRepo::new("candidate")?;
    repo.write("README.md", "base\n")?;
    repo.git(&["add", "--all"])?;
    repo.git(&["commit", "-qm", "base"])?;

    repo.write("candidate.txt", "staged bytes\n")?;
    repo.git(&["add", "--", "candidate.txt"])?;
    repo.write("candidate.txt", "unstaged worktree bytes\n")?;
    repo.write("unstaged.txt", "never staged\n")?;

    let snapshot = staged_repository_snapshot(&repo.root).map_err(|error| error.to_string())?;
    if read_staged_path(&snapshot, "candidate.txt").map_err(|error| error.to_string())?
        != StagedPathRead::Regular(b"staged bytes\n".to_vec())
    {
        return Err("snapshot did not read staged bytes".to_string());
    }
    if snapshot
        .changes
        .iter()
        .any(|change| change.path.as_deref() == Some(Path::new("unstaged.txt")))
    {
        return Err("unstaged path leaked into the candidate".to_string());
    }
    Ok(())
}

#[test]
fn staged_options_cannot_silently_select_the_worktree() -> Result<(), Box<dyn std::error::Error>> {
    let repo = FixtureRepo::new("unpaired")?;
    repo.write(
        "policy/allow.toml",
        "schema_version = 1\npolicy = \"cargo-allow\"\n",
    )?;
    repo.git(&["add", "--all"])?;
    repo.git(&["commit", "-qm", "base"])?;
    let report = repo.root.join("target/not-staged.json");
    for options in [
        ["--expect-staged-identity", "stale"].as_slice(),
        &["--phase", "precommit"],
        &["--staged"],
    ] {
        let out = repository_environment::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(&repo.root)
            .args(["check", "--mode", "audit", "--format", "json"])
            .args(options)
            .arg("--output")
            .arg(&report)
            .output()?;
        let err = String::from_utf8_lossy(&out.stderr);
        if out.status.code() != Some(2)
            || report.exists()
            || !out.stdout.is_empty()
            || !err.contains("E0001_USAGE")
            || !err.lines().any(|line| {
                line.starts_with("Next:") && line.contains("--phase precommit --staged")
            })
        {
            return Err(format!(
                "{options:?} must refuse before writing a worktree report: {out:?}"
            )
            .into());
        }
    }
    Ok(())
}

#[test]
fn source_exception_staged_check_reads_index_bytes_and_binds_identity() -> Result<(), String> {
    let repo = FixtureRepo::new("source-exception-staged")?;
    repo.write(
        "policy/allow.toml",
        "schema_version = 1\n\n[workspace]\nignored = [\"ignored\"]\ngenerated = []\n",
    )?;
    repo.write(
        "Cargo.toml",
        "[package]\nname = \"staged-fixture\"\nversion = \"0.0.0\"\nedition = \"2021\"\n",
    )?;
    repo.write("src/candidate.rs", "fn candidate() { let _ = 1u8; }\n")?;
    repo.git(&["add", "--all"])?;
    repo.git(&["commit", "-qm", "base"])?;

    repo.write(
        "src/candidate.rs",
        "\u{feff}#![allow(clippy::unwrap_used)]\nfn candidate() { let _ = 1u8.unwrap(); }\n",
    )?;
    repo.git(&["add", "--", "src/candidate.rs"])?;
    repo.write("src/candidate.rs", "fn candidate() { let _ = 1u8; }\n")?;

    let report_path = repo.root.join("target/staged-report.json");
    let receipt_path = repo.root.join("target/staged-receipt.json");
    let identity = repository_environment::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(&repo.root)
        .args(["check", "--staged-identity-only", "--format", "json"])
        .output()
        .map_err(|error| error.to_string())?;
    let observed: serde_json::Value =
        serde_json::from_slice(&identity.stdout).map_err(|error| error.to_string())?;
    let expected = observed
        .get("staged_identity")
        .and_then(serde_json::Value::as_str)
        .filter(|id| identity.status.success() && !id.is_empty())
        .ok_or("expected the Git index identity")?;
    let command = repository_environment::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .args([
            "check",
            "--root",
            repo.root
                .to_str()
                .ok_or_else(|| "non-UTF-8 fixture root".to_string())?,
            "--config",
            "policy/allow.toml",
            "--staged",
            "--phase",
            "precommit",
            "--expect-staged-identity",
            expected,
            "--mode",
            "audit",
            "--format",
            "json",
            "--output",
            report_path
                .to_str()
                .ok_or_else(|| "non-UTF-8 report path".to_string())?,
            "--receipt",
            receipt_path
                .to_str()
                .ok_or_else(|| "non-UTF-8 receipt path".to_string())?,
        ])
        .output()
        .map_err(|error| error.to_string())?;
    if !command.status.success() {
        return Err(format!(
            "exact staged source-exception check failed: {}",
            String::from_utf8_lossy(&command.stderr)
        ));
    }
    let report = fs::read_to_string(&report_path).map_err(|error| error.to_string())?;
    let receipt = fs::read_to_string(&receipt_path).map_err(|error| error.to_string())?;
    for (name, text) in [("report", report), ("receipt", receipt)] {
        if !text.contains("git_index_staged_candidate") {
            return Err(format!("{name} did not identify the staged inventory"));
        }
        if !text.contains("source_identity") {
            return Err(format!("{name} did not bind the staged source identity"));
        }
        if !text.contains("unwrap") {
            return Err(format!(
                "{name} did not observe the staged Rust bytes; worktree bytes may have leaked"
            ));
        }
        if !text.contains("allow_attribute") {
            return Err(format!("{name} did not normalize the staged UTF-8 BOM"));
        }
    }

    let mismatch = repository_environment::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .args([
            "check",
            "--root",
            repo.root
                .to_str()
                .ok_or_else(|| "non-UTF-8 fixture root".to_string())?,
            "--config",
            "policy/allow.toml",
            "--staged",
            "--phase",
            "precommit",
            "--mode",
            "audit",
            "--format",
            "json",
            "--output",
            report_path
                .to_str()
                .ok_or_else(|| "non-UTF-8 report path".to_string())?,
            "--receipt",
            receipt_path
                .to_str()
                .ok_or_else(|| "non-UTF-8 receipt path".to_string())?,
            "--expect-staged-identity",
            "not-the-staged-identity",
        ])
        .output()
        .map_err(|error| error.to_string())?;
    if mismatch.status.success() {
        return Err("a mismatched staged identity should fail".to_string());
    }
    let diagnostic = String::from_utf8_lossy(&mismatch.stderr);
    if !diagnostic.contains("staged identity did not match")
        || !diagnostic
            .lines()
            .any(|line| line.starts_with("Next:") && line.contains("--staged-identity-only"))
        || diagnostic.contains("writable")
    {
        return Err(format!(
            "unexpected staged identity diagnostic: {}",
            String::from_utf8_lossy(&mismatch.stderr)
        ));
    }
    if report_path.exists() {
        return Err("staged failure left a stale report output".to_string());
    }
    if !fs::read_to_string(&receipt_path)
        .map_err(|error| error.to_string())?
        .contains("staged identity did not match")
    {
        return Err("staged failure did not write an error receipt".to_string());
    }

    let unsupported_tool = repository_environment::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .args([
            "check",
            "--root",
            repo.root
                .to_str()
                .ok_or_else(|| "non-UTF-8 fixture root".to_string())?,
            "--config",
            "policy/allow.toml",
            "--staged",
            "--phase",
            "precommit",
            "--tool-digest",
            "digest",
        ])
        .output()
        .map_err(|error| error.to_string())?;
    if unsupported_tool.status.success()
        || !String::from_utf8_lossy(&unsupported_tool.stderr)
            .contains("does not support self-hosted tool selection")
    {
        return Err("staged source checks should reject self-hosted tool selection".to_string());
    }
    Ok(())
}

#[test]
fn staged_no_new_fails_closed_for_product_move_ledger() -> Result<(), String> {
    let repo = FixtureRepo::new("product-move-boundary")?;
    repo.write(
        "policy/allow.toml",
        "schema_version = 1\n\n[workspace]\nignored = []\ngenerated = []\n",
    )?;
    repo.write(
        "policy/product-move-ledger.toml",
        "staged product move ledger fixture\n",
    )?;
    repo.write("candidate.rs", "fn candidate() {}\n")?;
    repo.git(&["add", "--all"])?;
    repo.git(&["commit", "-qm", "product move base"])?;

    let command = repository_environment::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .args([
            "check",
            "--root",
            repo.root
                .to_str()
                .ok_or_else(|| "non-UTF-8 fixture root".to_string())?,
            "--config",
            "policy/allow.toml",
            "--staged",
            "--phase",
            "precommit",
            "--mode",
            "no-new",
        ])
        .output()
        .map_err(|error| error.to_string())?;
    if command.status.success() {
        return Err("staged no-new should fail closed for product-move enforcement".to_string());
    }
    if !String::from_utf8_lossy(&command.stderr).contains("product-move ledger enforcement") {
        return Err(format!(
            "unexpected product-move boundary diagnostic: {}",
            String::from_utf8_lossy(&command.stderr)
        ));
    }
    Ok(())
}

#[test]
fn spec_precommit_requires_delegation() -> Result<(), String> {
    let repo = FixtureRepo::new("requires-delegation")?;
    repo.write("README.md", "base\n")?;
    repo.git(&["add", "--all"])?;
    repo.git(&["commit", "-qm", "base"])?;
    repo.write("candidate.txt", "staged bytes\n")?;
    repo.git(&["add", "--", "candidate.txt"])?;

    let command = run_precommit(&repo)?;
    if command.status.success() {
        return Err("precommit without delegation should fail".to_string());
    }
    let stderr = String::from_utf8_lossy(&command.stderr);
    if !stderr.contains("delegate_staged_precommit") {
        return Err(format!("unexpected stderr: {stderr}"));
    }
    Ok(())
}

#[test]
fn spec_precommit_no_project_execution() -> Result<(), String> {
    let repo = FixtureRepo::new("no-project-execution")?;
    repo.write("README.md", "base\n")?;
    repo.git(&["add", "--all"])?;
    repo.git(&["commit", "-qm", "base"])?;
    repo.write(
        "tools/not-run.sh",
        "echo executed > project-executed.marker\n",
    )?;
    repo.git(&["add", "--", "tools/not-run.sh"])?;

    let command = run_precommit(&repo)?;
    if command.status.success() {
        return Err("precommit without delegation should fail".to_string());
    }
    if repo.root.join("project-executed.marker").exists() {
        return Err("staged project script was executed".to_string());
    }
    Ok(())
}

#[test]
fn spec_precommit_conformance_leaves_the_callers_repository_untouched() -> Result<(), String> {
    repository_environment::require_isolated_fixture_test(
        "staged_snapshot_reads_index_not_worktree",
    )?;
    repository_environment::require_isolated_fixture_test(
        "staged_options_cannot_silently_select_the_worktree",
    )
}
