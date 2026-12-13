//! Regression coverage for the source-tree containment guard on `check`
//! `--output`/`--receipt` paths (#1791).
//!
//! The guard must (a) accept paths nested under an out-of-tree `--root` whose
//! parent directories do not yet exist, and (b) reject `..` traversal that
//! would write outside the resolved source-tree root. The first case is what
//! broke when the guard compared against the process cwd instead of the
//! resolved root and used `canonicalize` (which fails on missing parents).
//!
//! This is a focused test: per the repo convention for focused tests
//! (version_output, policy_discovery) it inlines its own subprocess helpers and
//! does not pull in the shared `tests/support` module.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn cargo_allow_command() -> Command {
    Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
}

fn temp_root(label: &str) -> PathBuf {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "cargo-allow-{label}-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("create temp root: {err}")));
    root
}

fn remove_temp_root(root: PathBuf) {
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => std::panic::panic_any(format!("remove temp root {}: {err}", root.display())),
    }
}

fn write_minimal_policy(root: &std::path::Path) {
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    fs::write(root.join("policy/allow.toml"), "policy = \"cargo-allow\"\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write policy: {err}")));
}

/// A receipt nested under an out-of-tree `--root`, with a not-yet-existing
/// `target/cargo-allow/` parent, must be accepted and written (#1791 regression).
#[test]
fn receipt_under_out_of_tree_root_is_accepted() {
    let root = temp_root("containment-receipt-under-root");
    write_minimal_policy(&root);
    let receipt_output = root.join("target/cargo-allow/check.receipt.json");

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("audit")
        .arg("--receipt")
        .arg(&receipt_output)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run check: {err}")));

    // Audit mode is informational -> check succeeds (exit 0) and writes the
    // receipt even though its parent dir did not pre-exist.
    assert!(
        result.status.success(),
        "check should succeed; stderr=`{}`",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        receipt_output.exists(),
        "receipt should be written under the out-of-tree root"
    );

    remove_temp_root(root);
}

/// An `--output` path that escapes the root via `..` must be rejected before
/// any file is written (#1791 containment contract).
#[test]
fn output_escaping_root_via_parent_traversal_is_rejected() {
    let root = temp_root("containment-output-traversal");
    write_minimal_policy(&root);
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let escaping_name = format!("escape-{unique}.md");
    // `../{name}` joined to the absolute root normalizes to a sibling of the
    // root — outside the source-tree root.
    let escaping = root.join(format!("../{escaping_name}"));
    let landing = root
        .parent()
        .map(|p| p.join(&escaping_name))
        .unwrap_or_else(|| root.join(&escaping_name));

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("no-new")
        .arg("--output")
        .arg(&escaping)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run check: {err}")));

    assert!(
        !result.status.success(),
        "check should fail for an escaping --output path; stdout=`{}` stderr=`{}`",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(
        stderr.contains("outside the source-tree root"),
        "stderr should explain the containment rejection: `{stderr}`"
    );
    assert!(
        !landing.exists(),
        "no file should be written outside the root at {}",
        landing.display()
    );

    remove_temp_root(root);
}

/// A `--receipt` path that escapes the root via `..` must be rejected; the
/// error receipt itself must not be written at the escaping location.
#[test]
fn receipt_escaping_root_via_parent_traversal_is_rejected() {
    let root = temp_root("containment-receipt-traversal");
    write_minimal_policy(&root);
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let escaping_name = format!("escaped-{unique}.receipt.json");
    // `../{name}` (joined to an absolute root) normalizes to a sibling of the
    // root — one level above the source-tree root, i.e. outside the root.
    let escaping_arg = root.join(format!("../{escaping_name}"));
    let landing = root
        .parent()
        .map(|p| p.join(&escaping_name))
        .unwrap_or_else(|| root.join(&escaping_name));

    let result = cargo_allow_command()
        .arg("check")
        .arg("--root")
        .arg(&root)
        .arg("--mode")
        .arg("no-new")
        .arg("--receipt")
        .arg(&escaping_arg)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run check: {err}")));

    assert!(
        !result.status.success(),
        "check should fail for an escaping --receipt path; stderr=`{}`",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(
        !landing.exists(),
        "no receipt (not even an error receipt) should be written outside the root at {}",
        landing.display()
    );

    remove_temp_root(root);
}

/// A bad `--emit` token is a typed usage error (#4505) that exits 2 without
/// ever creating the artifact directory: the late parse (deliberately after
/// the report/sidecar writes, see the #4393 sidecar contract) still precedes
/// every artifact write.
#[test]
fn check_bad_emit_value_writes_no_artifact_directory() {
    let root = temp_root("check-bad-emit-no-artifacts");
    write_minimal_policy(&root);
    fs::write(
        root.join("tracked.txt"),
        "tracked
",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write tracked file: {err}")));
    let output = cargo_allow_command()
        .current_dir(&root)
        .args([
            "check",
            "--mode",
            "no-new",
            "--artifact-dir",
            "artifacts",
            "--emit",
            "bogus-format",
            "--output",
            "report.md",
        ])
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run check: {err}")));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(
        output.status.code(),
        Some(2),
        "usage mistakes exit 2 like the #4505 contract: {stderr}"
    );
    assert!(
        stderr.contains("error[E0001_USAGE]: unsupported --emit format"),
        "the typed usage error must render: {stderr}"
    );
    assert!(
        !root.join("artifacts").exists(),
        "the artifact directory must not be created by a usage-refused run"
    );
    remove_temp_root(root);
}

#[test]
fn rejected_report_cannot_delete_an_existing_external_file()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = temp_root("external-output-sentinel");
    let root = fixture.join("repository");
    write_minimal_policy(&root);
    let sentinel = fixture.join("keep.md");
    fs::write(&sentinel, "prior content")?;
    for extra in [vec![], vec!["--staged", "--phase", "precommit"]] {
        for (cwd, path) in [(&root, "../keep.md"), (&fixture, "keep.md")] {
            let result = cargo_allow_command()
                .current_dir(cwd)
                .arg("check")
                .args(&extra)
                .arg("--root")
                .arg(&root)
                .args(["--output", path])
                .output()?;
            assert!(!result.status.success());
            assert!(
                String::from_utf8_lossy(&result.stderr).contains("outside the source-tree root"),
                "{result:?}"
            );
            assert_eq!(fs::read_to_string(&sentinel)?, "prior content");
        }
    }
    remove_temp_root(fixture);
    Ok(())
}

#[test]
fn direct_and_nested_commands_protect_the_ledger_before_dispatch()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("protect-ledger");
    write_minimal_policy(&root);
    let ledger = root.join("policy/allow.toml");
    let before = fs::read(&ledger)?;
    for command in [
        "adopt",
        "audit",
        "check --mode audit",
        "diff --base HEAD",
        "list",
        "explain allow-0001",
        "worklist",
        "why --path lib.rs --line 1 --kind panic",
        "doctor",
        "cadence",
        "capabilities",
        "vocabulary",
        "tool identity",
        "completions bash",
        "reference",
        "hooks plan",
        "changie lint",
        "changie schema --fragments",
        "prune --stale",
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(command.split_whitespace())
            .args(["--output", "policy/../policy/allow.toml"])
            .output()?;
        let stderr = String::from_utf8_lossy(&result.stderr);
        assert_eq!(result.status.code(), Some(2), "{command}: {stderr}");
        assert!(
            stderr.contains("--output") && stderr.contains("policy"),
            "{command}: {stderr}"
        );
        assert_eq!(fs::read(&ledger)?, before, "{command}");
    }
    let explicit = root.join("custom.toml");
    fs::write(&explicit, &before)?;
    for argv in [
        vec![
            "check",
            "--config",
            "custom.toml",
            "--receipt",
            "./custom.toml",
        ],
        vec![
            "audit",
            "--compat",
            "--config",
            "custom.toml",
            "--output",
            "custom.toml",
        ],
        vec![
            "check",
            "--compat",
            "--receipt",
            "policy/non-rust-allowlist.toml",
        ],
        vec!["doctor", "--support-bundle", "policy/allow.toml"],
        vec![
            "hooks",
            "status",
            "--plan",
            "custom.toml",
            "--output",
            "custom.toml",
        ],
        vec![
            "migrate",
            "--from",
            "custom.toml",
            "--summary-output",
            "custom.toml",
        ],
        vec![
            "why",
            "--path",
            "custom.toml",
            "--line",
            "1",
            "--kind",
            "panic",
            "--output",
            "custom.toml",
        ],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(&argv)
            .output()?;
        assert_eq!(result.status.code(), Some(2), "{argv:?}: {result:?}");
        let error = String::from_utf8_lossy(&result.stderr);
        assert!(
            error.contains("may not overwrite") || error.contains("--summary-output must differ"),
            "{argv:?}: {result:?}"
        );
        assert_eq!(fs::read(&explicit)?, before);
        assert_eq!(fs::read(&ledger)?, before);
        assert!(!root.join("policy/non-rust-allowlist.toml").exists());
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn aliases_are_rejected_before_reports_receipts_or_artifacts_are_written()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("report-aliases");
    write_minimal_policy(&root);
    for argv in [
        vec!["check", "--output", "report", "--receipt", "./report"],
        vec!["check", "--output", "report", "--receipt", "report/sub"],
        vec![
            "doctor",
            "--output",
            "report",
            "--support-bundle",
            "./report",
        ],
        vec![
            "check",
            "--output",
            "report",
            "--receipt",
            "out/check-json.json",
            "--artifact-dir",
            "out",
            "--emit",
            "md,json",
        ],
        vec![
            "audit",
            "--output",
            "report",
            "--command-summary-output",
            "out/audit-artifact_set_manifest.json",
            "--artifact-dir",
            "out",
            "--emit",
            "json",
        ],
        vec![
            "diff",
            "--base",
            "HEAD",
            "--output",
            "report",
            "--receipt",
            "report",
        ],
        vec![
            "why", "--path", "lib.rs", "--line", "1", "--kind", "panic", "--plan", "report",
            "--output", "report",
        ],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(&argv)
            .output()?;
        assert_eq!(result.status.code(), Some(2), "{argv:?}: {result:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("differ"),
            "{argv:?}: {result:?}"
        );
        assert!(!root.join("report").exists() && !root.join("out").exists());
    }
    let sentinel = root.join("report");
    fs::write(&sentinel, "prior")?;
    fs::hard_link(&sentinel, root.join("alias"))?;
    let result = cargo_allow_command()
        .current_dir(&root)
        .args(["check", "--output", "report", "--receipt", "alias"])
        .output()?;
    assert!(!result.status.success());
    assert_eq!(fs::read_to_string(&sentinel)?, "prior");
    assert_eq!(fs::read_to_string(root.join("alias"))?, "prior");
    remove_temp_root(root);
    Ok(())
}

#[cfg(unix)]
#[test]
fn redirected_parents_and_artifact_links_preserve_their_targets()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::symlink;
    let fixture = temp_root("report-redirection");
    let root = fixture.join("repository");
    write_minimal_policy(&root);
    fs::create_dir_all(root.join("out"))?;
    let ledger = root.join("policy/allow.toml");
    let before = fs::read(&ledger)?;
    symlink(&ledger, root.join("out/check-json.json"))?;
    symlink(root.join("policy"), root.join("ledger-dir"))?;
    symlink(&fixture, root.join("external"))?;
    fs::write(fixture.join("prior"), "prior")?;
    for argv in [
        vec![
            "check",
            "--output",
            "report",
            "--artifact-dir",
            "out",
            "--emit",
            "md,json",
        ],
        vec!["list", "--output", "ledger-dir/allow.toml"],
        vec!["check", "--output", "external/prior"],
        vec!["check", "--receipt", "external/receipt"],
        vec!["check", "--output", "out/check-json.json"],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(&argv)
            .output()?;
        assert!(!result.status.success(), "{argv:?}: {result:?}");
        assert_eq!(fs::read(&ledger)?, before);
        assert!(root.join("out/check-json.json").is_symlink());
        assert_eq!(fs::read_to_string(fixture.join("prior"))?, "prior");
        assert!(!fixture.join("receipt").exists() && !root.join("report").exists());
        assert_eq!(fs::read_dir(root.join("out"))?.count(), 1);
    }
    remove_temp_root(fixture);
    Ok(())
}

#[test]
fn git_inputs_are_preserved_on_success_and_failure_paths() -> Result<(), Box<dyn std::error::Error>>
{
    let root = temp_root("selected-inventory");
    write_minimal_policy(&root);
    fs::write(root.join("src.rs"), "fn tracked() {}")?;
    fs::write(root.join("local.rs"), "fn local() {}")?;
    for args in [["init", "-q"].as_slice(), &["add", "--", "src.rs"]] {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .env_remove("GIT_DIR")
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_WORK_TREE")
                .status()?
                .success()
        );
    }
    for args in [
        vec!["check", "--mode", "audit", "--output", "src.rs"],
        vec![
            "check",
            "--staged",
            "--phase",
            "precommit",
            "--receipt",
            "./src.rs",
        ],
        vec!["check", "--include-untracked", "--output", "local.rs"],
        vec!["check", "--config", "missing.toml", "--output", "src.rs"],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(&args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()?;
        assert_eq!(result.status.code(), Some(2), "{args:?}: {result:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("Git inventory"),
            "{result:?}"
        );
        assert_eq!(fs::read(root.join("src.rs"))?, b"fn tracked() {}");
        assert_eq!(fs::read(root.join("local.rs"))?, b"fn local() {}");
    }
    remove_temp_root(root);
    Ok(())
}

#[cfg(windows)]
#[test]
fn windows_output_aliases_are_refused_before_writes() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("windows-output");
    write_minimal_policy(&root);
    let policy = root.join("policy/allow.toml");
    let before = fs::read(&policy)?;
    for name in [
        "policy/ALLOW.toml",
        "policy/allow.toml.",
        "policy/allow.toml ",
        "policy/allow.toml:report",
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--output", name, "--receipt", "untouched.json"])
            .output()?;
        assert!(!result.status.success(), "{name:?}: {result:?}");
        assert_eq!(fs::read(&policy)?, before);
        assert!(!root.join("untouched.json").exists());
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn filesystem_and_caller_inputs_survive_reports_and_error_cleanup()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("report-input-roots");
    write_minimal_policy(&root);
    write_minimal_policy(&root.join("other"));
    let policy = fs::read(root.join("policy/allow.toml"))?;
    fs::write(root.join("source.rs"), "fn f() {}")?;
    fs::create_dir(root.join("target"))?;
    fs::write(root.join("target/keep"), "unrelated")?;
    for args in [
        vec!["check", "--output", "source.rs"],
        vec!["check", "--config", "missing.toml", "--output", "source.rs"],
        vec!["audit", "--root", "other", "--output", "policy/allow.toml"],
        vec![
            "check",
            "--output",
            "target/report.md",
            "--receipt",
            "missing/../receipt.json",
        ],
        vec![
            "check",
            "--output",
            "target/keep/../report.md",
            "--receipt",
            "receipt.json",
        ],
        vec![
            "check",
            "--config",
            "missing.toml",
            "--output",
            "target/keep",
        ],
    ] {
        let output = cargo_allow_command()
            .current_dir(&root)
            .args(&args)
            .output()?;
        assert!(!output.status.success(), "{args:?}: {output:?}");
        assert_eq!(fs::read(root.join("source.rs"))?, b"fn f() {}");
        assert_eq!(fs::read(root.join("policy/allow.toml"))?, policy);
        assert_eq!(fs::read(root.join("target/keep"))?, b"unrelated");
        assert!(
            !root.join("receipt.json").exists() && !root.join("target/report.md").exists(),
            "{args:?}: {output:?}"
        );
    }
    // A prior real report must still be cleared after a failed evaluation.
    for format in ["json", "human", "markdown", "html", "sarif"] {
        let report = root.join("target/prior");
        let saved = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--mode", "audit", "--format", format, "--output"])
            .arg(&report)
            .output()?;
        assert!(
            saved.status.success() && report.is_file(),
            "{format}: {saved:?}"
        );
        let failed = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--config", "missing.toml", "--output"])
            .arg(&report)
            .output()?;
        assert!(
            !failed.status.success() && !report.exists(),
            "{format}: {failed:?}"
        );
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn untracked_federation_and_bootstrap_files_are_reserved() -> Result<(), Box<dyn std::error::Error>>
{
    let root = temp_root("untracked-ledgers");
    let mut git = Command::new("git");
    git.current_dir(&root).args(["init", "-q"]);
    for key in [
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
    ] {
        git.env_remove(key);
    }
    assert!(git.status()?.success());
    let init = cargo_allow_command()
        .current_dir(&root)
        .args(["init", "--profile", "spec-system"])
        .output()?;
    assert!(init.status.success(), "{init:?}");
    fs::write(root.join(".allow/profiles/spec-system.toml.bak"), "prior")?;
    for name in [
        ".allow/artifacts/doc-artifacts.toml",
        "docs/status/SUPPORT_TIERS.md",
        "docs/templates/pr-body.md",
        ".allow/profiles/spec-system.toml.bak",
    ] {
        let saved = fs::read(root.join(name))?;
        for args in [
            vec!["doctor", "--profile", "spec-system", "--output", name],
            vec!["doctor", "--output", name],
            vec!["audit", "--output", name],
            vec!["reference", "--output", name],
        ] {
            let result = cargo_allow_command()
                .current_dir(&root)
                .args(&args)
                .output()?;
            assert!(!result.status.success(), "{args:?}: {result:?}");
            assert_eq!(fs::read(root.join(name))?, saved);
        }
    }
    write_minimal_policy(&root);
    fs::write(
        root.join(".allow/config.toml"),
        r#"schema_version = "1.0"
[[ledgers]]
id = "source"
path = "policy/allow.toml"
dialect = "cargo-allow"
role = "canonical"
lanes = ["source-exception"]
priority = 10
[[ledgers]]
id = "copy"
path = "mirror.toml"
dialect = "cargo-allow"
role = "mirror"
mirrors = "source"
lanes = ["source-exception"]
priority = 20
"#,
    )?;
    fs::write(root.join("mirror.toml"), "policy = \"cargo-allow\"\n")?;
    for args in [
        ["check", "--output", "mirror.toml"],
        ["doctor", "--support-bundle", "mirror.toml"],
        ["check", "--receipt", "mirror.toml.bak"],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(args)
            .output()?;
        assert!(!result.status.success(), "{args:?}: {result:?}");
        assert_eq!(
            fs::read(root.join("mirror.toml"))?,
            b"policy = \"cargo-allow\"\n"
        );
        assert!(!root.join("mirror.toml.bak").exists());
    }
    remove_temp_root(root);
    Ok(())
}

#[cfg(unix)]
#[test]
fn receipt_cannot_activate_a_dangling_ledger() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("report-dangling");
    fs::create_dir(root.join("policy"))?;
    std::os::unix::fs::symlink("../report.json", root.join("policy/allow.toml"))?;
    let result = cargo_allow_command()
        .current_dir(&root)
        .args(["check", "--receipt", "report.json"])
        .output()?;
    assert!(
        !result.status.success() && !root.join("report.json").exists(),
        "{result:?}"
    );
    remove_temp_root(root);
    Ok(())
}

#[test]
fn reports_and_candidate_replacements_preserve_custom_recovery_files()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("custom-backup");
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["init", "-q"])
            .status()?
            .success()
    );
    fs::write(root.join("custom.toml"), "before")?;
    let first = cargo_allow_command()
        .current_dir(&root)
        .args(["init", "--config", "custom.toml", "--force"])
        .output()?;
    assert!(first.status.success(), "{first:?}");
    let before = fs::read(root.join("custom.toml"))?;
    for args in [
        vec![
            "check",
            "--mode",
            "audit",
            "--config",
            "custom.toml",
            "--output",
            "custom.toml.bak",
        ],
        vec![
            "check",
            "--mode",
            "audit",
            "--config",
            "custom.toml",
            "--receipt",
            "custom.toml.bak",
        ],
        vec![
            "audit",
            "--config",
            "custom.toml",
            "--output",
            "custom.toml.bak",
        ],
        vec!["propose", "--write", "custom.toml", "--force"],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(&args)
            .output()?;
        assert!(!result.status.success(), "{args:?}: {result:?}");
        assert_eq!(fs::read(root.join("custom.toml"))?, before);
        assert_eq!(fs::read(root.join("custom.toml.bak"))?, b"before");
    }
    // A collision must fail before replacing the candidate, including on
    // the first --force when the backup is still absent.
    fs::write(root.join("candidate.toml"), "held candidate")?;
    write_minimal_policy(&root);
    for op in ["propose", "add"] {
        for flag in ["--summary-output", "--command-summary-output"] {
            let result = cargo_allow_command()
                .current_dir(&root)
                .args([
                    op,
                    "--write",
                    "candidate.toml",
                    "--force",
                    flag,
                    "candidate.toml.bak",
                ])
                .output()?;
            assert!(!result.status.success(), "{op} {flag}: {result:?}");
            assert!(
                String::from_utf8_lossy(&result.stderr).contains(flag),
                "{result:?}"
            );
            assert_eq!(fs::read(root.join("candidate.toml"))?, b"held candidate");
            assert!(!root.join("candidate.toml.bak").exists());
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn policy_writers_refuse_nested_git_metadata() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("nested-git");
    fs::create_dir_all(root.join("sub/.git"))?;
    fs::write(root.join("sub/.git/config"), "before")?;
    for args in [
        ["init", "--config", "sub/.git/config", "--force"],
        ["propose", "--write", "sub/.git/config", "--force"],
        ["migrate", "--out", "sub/.git/config", "--force"],
    ] {
        let mut command = cargo_allow_command();
        command.current_dir(&root).args(args);
        if args.first() == Some(&"migrate") {
            write_minimal_policy(&root);
            command.args(["--from", "policy/allow.toml"]);
        }
        let result = command.output()?;
        assert!(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains("Git metadata"),
            "{args:?}: {result:?}"
        );
        assert_eq!(fs::read(root.join("sub/.git/config"))?, b"before");
        assert!(!root.join("sub/.git/config.toml.bak").exists());
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn executable_cannot_be_its_own_identity_report() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("tool-identity");
    let executable = root.join(format!("copy{}", std::env::consts::EXE_SUFFIX));
    let original = env!("CARGO_BIN_EXE_cargo-allow");
    // Some Windows copy providers report zero progress even on success.
    // Compare the on-disk lengths with the source before and after the probe.
    let size = fs::metadata(original)?.len();
    fs::copy(original, &executable)?;
    assert_eq!(fs::metadata(&executable)?.len(), size);
    let mut command = Command::new(&executable);
    command
        .current_dir(&root)
        .args(["tool", "identity", "--format", "json", "--output"])
        .arg(&executable);
    // A concurrent fork can inherit the writable descriptor during copy
    // until exec closes it. Retry only a refused launch of the fresh copy.
    // Once the CLI starts there is exactly one attempt at the report.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let output = loop {
        match command.output() {
            Err(error)
                if error.kind() == std::io::ErrorKind::ExecutableFileBusy
                    && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            result => break result?,
        }
    };
    assert!(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("running executable"),
        "{output:?}"
    );
    assert_eq!(fs::metadata(&executable)?.len(), size);
    assert!(
        Command::new(&executable)
            .current_dir(&root)
            .arg("--version")
            .output()?
            .status
            .success()
    );
    remove_temp_root(root);
    Ok(())
}

#[cfg(unix)]
#[test]
fn aliased_candidates_and_discovered_ledgers_preserve_resolved_backups()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::symlink;
    let root = temp_root("recovery-alias");
    fs::create_dir_all(root.join("docs"))?;
    fs::write(root.join("docs/test.md"), "fixture")?;
    for args in [vec!["init", "-q"], vec!["add", "--", "docs/test.md"]] {
        assert!(
            Command::new("git")
                .current_dir(&root)
                .args(args)
                .status()?
                .success()
        );
    }
    let policy = "policy = \"cargo-allow\"\n# prior bytes\n";
    fs::write(root.join("custom.toml"), policy)?;
    fs::write(root.join("custom.toml.bak"), "prior backup")?;
    symlink("custom.toml", root.join("alias.toml"))?;
    write_minimal_policy(&root);
    for args in [
        vec!["propose", "--write", "alias.toml", "--force"],
        vec![
            "add",
            "--write",
            "alias.toml",
            "--force",
            "--kind",
            "non-rust",
            "--path",
            "docs/test.md",
            "--line",
            "1",
            "--owner",
            "team",
            "--reason",
            "reviewed fixture",
            "--classification",
            "reviewed_documentation",
        ],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(&args)
            .output()?;
        assert!(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains("custom.toml.bak"),
            "{args:?}: {result:?}"
        );
        assert_eq!(fs::read_to_string(root.join("custom.toml"))?, policy);
        assert_eq!(fs::read(root.join("custom.toml.bak"))?, b"prior backup");
        assert!(root.join("alias.toml").is_symlink());
        assert!(!root.join("alias.toml.bak").exists());
    }
    fs::remove_file(root.join("policy/allow.toml"))?;
    symlink("../custom.toml", root.join("policy/allow.toml"))?;
    for flag in ["--output", "--receipt", "--command-summary-output"] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--mode", "audit", flag, "custom.toml.bak"])
            .output()?;
        assert!(!result.status.success(), "{flag}: {result:?}");
        assert_eq!(fs::read(root.join("custom.toml.bak"))?, b"prior backup");
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn policy_writes_require_usable_summary_paths_before_creating_backups()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("unusable-policy-summary");
    fs::create_dir_all(root.join("src"))?;
    let source = ["pub fn f() { panic", "!(\"test\"); }\n"].concat();
    fs::write(root.join("src/lib.rs"), source)?;
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["init", "-q"])
            .status()?
            .success()
    );
    assert!(
        Command::new("git")
            .current_dir(&root)
            .args(["add", "src/lib.rs"])
            .status()?
            .success()
    );
    assert!(
        cargo_allow_command()
            .current_dir(&root)
            .arg("init")
            .status()?
            .success()
    );
    let ledger = root.join("policy/allow.toml");
    let original = fs::read(&ledger)?;
    let candidate = root.join("candidate.toml");
    fs::write(&candidate, b"prior candidate")?;
    fs::create_dir_all(root.join("target/directory"))?;
    fs::write(root.join("target/file"), "blocker")?;
    for args in [
        vec![
            "migrate",
            "--from",
            "policy/allow.toml",
            "--output",
            "candidate.toml",
            "--force",
        ],
        vec!["propose", "--write", "candidate.toml", "--force"],
        vec![
            "add",
            "--kind",
            "panic",
            "--path",
            "src/lib.rs",
            "--line",
            "1",
            "--owner",
            "team",
            "--reason",
            "Reviewed fixture",
            "--evidence",
            "test:fixture",
            "--update",
        ],
    ] {
        for flag in ["--summary-output", "--command-summary-output"] {
            for path in ["target/directory", "target/file/summary.json"] {
                let output = cargo_allow_command()
                    .current_dir(&root)
                    .args(&args)
                    .args([flag, path])
                    .output()?;
                assert!(
                    !output.status.success(),
                    "{args:?} {flag} {path}: {output:?}"
                );
                assert!(
                    String::from_utf8_lossy(&output.stderr).contains(flag),
                    "{output:?}"
                );
                assert_eq!(fs::read(&ledger)?, original);
                assert_eq!(fs::read(&candidate)?, b"prior candidate");
                assert_eq!(fs::read(root.join("target/file"))?, b"blocker");
                assert!(!ledger.with_extension("toml.bak").exists());
                assert!(!candidate.with_extension("toml.bak").exists());
            }
        }
        // Ensure this is an otherwise usable mutation, not an unrelated
        // validation refusal. Reset just the disposable candidate between cases.
        let valid = cargo_allow_command()
            .current_dir(&root)
            .args(&args)
            .args(["--summary-output", "target/summary.json"])
            .output()?;
        assert!(valid.status.success(), "{args:?}: {valid:?}");
        assert!(root.join("target/summary.json").is_file());
        fs::remove_file(root.join("target/summary.json"))?;
        if args.contains(&"--update") {
            assert_ne!(fs::read(&ledger)?, original);
        } else {
            let backup = candidate.with_extension("toml.bak");
            assert_eq!(fs::read(&backup)?, b"prior candidate");
            fs::remove_file(&candidate)?;
            fs::rename(backup, &candidate)?;
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn error_cleanup_only_clears_owned_check_reports() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("check-error-cleanup");
    write_minimal_policy(&root);
    let output = root.join("target/saved");
    let fail = || -> Result<(), Box<dyn std::error::Error>> {
        let failed = cargo_allow_command()
            .current_dir(&root)
            .args([
                "check",
                "--config",
                "missing.toml",
                "--output",
                "target/saved",
            ])
            .output()?;
        assert!(!failed.status.success(), "{failed:?}");
        assert!(
            String::from_utf8_lossy(&failed.stderr).contains("missing.toml"),
            "{failed:?}"
        );
        Ok(())
    };
    for format in ["json", "sarif", "html", "markdown", "human"] {
        for command in ["audit", "check"] {
            let report = cargo_allow_command()
                .current_dir(&root)
                .args([
                    command,
                    "--kind",
                    "panic",
                    "--format",
                    format,
                    "--output",
                    "target/saved",
                ])
                .output()?;
            assert!(report.status.success(), "{command} {format}: {report:?}");
            let bytes = fs::read(&output)?;
            fail()?;
            if command == "check" {
                assert!(!output.exists(), "stale {format} check survived");
            } else {
                assert_eq!(fs::read(&output)?, bytes, "lost the {format} audit");
            }
            if matches!(format, "json" | "sarif") {
                let embedded = format!("{{\"example\": {}}}", String::from_utf8(bytes)?);
                fs::write(&output, &embedded)?;
                fail()?;
                assert_eq!(fs::read_to_string(&output)?, embedded);
            }
        }
    }
    for unrelated in [
        r#"{"schema_id": "cargo-allow.report.v1", "command": "check","#,
        r#"{"schema_version": 1, "schema_id": "cargo-allow.report.v1", "tool": "cargo-allow", "command": "check"}"#,
        r#"{"example": "sarif-2.1.0.json", "name": "cargo-allow"}"#,
        "<!doctype html><title>cargo-allow check</title>",
        "# cargo-allow check\n\n**Result:** user notes\n",
        "cargo-allow check\n\nFindings scanned: manual test\n",
    ] {
        fs::write(&output, unrelated)?;
        fail()?;
        assert_eq!(fs::read_to_string(&output)?, unrelated);
    }
    remove_temp_root(root);
    Ok(())
}

#[cfg(unix)]
#[test]
fn init_must_agree_with_the_physical_parent_before_locking()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("init-linked-traversal");
    fs::create_dir_all(root.join("nested/sub"))?;
    std::os::unix::fs::symlink("nested/sub", root.join("alias"))?;
    for args in [
        vec!["init", "--config", "alias/../fresh.toml"],
        vec!["init", "--config", "alias/../fresh.toml", "--force"],
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(&args)
            .output()?;
        assert_eq!(result.status.code(), Some(2), "{args:?} {result:?}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("ambiguous path alias"));
        for name in [
            "fresh.toml",
            "nested/fresh.toml",
            "fresh.toml.bak",
            "nested/fresh.toml.bak",
        ] {
            assert!(!root.join(name).exists(), "{name}");
        }
    }
    let result = cargo_allow_command()
        .current_dir(&root)
        .args(["init", "--config", "nested/sub/../fresh.toml"])
        .output()?;
    assert!(result.status.success(), "{result:?}");
    assert!(fs::read_to_string(root.join("nested/fresh.toml"))?.contains("nested/fresh.toml"));
    assert!(!root.join("fresh.toml").exists());

    // A forced replacement must not back up or change either file.
    fs::write(root.join("fresh.toml"), "lexical")?;
    fs::write(root.join("nested/fresh.toml"), "physical")?;
    let result = cargo_allow_command()
        .current_dir(&root)
        .args(["init", "--config", "alias/../fresh.toml", "--force"])
        .output()?;
    assert_eq!(result.status.code(), Some(2), "{result:?}");
    assert_eq!(fs::read_to_string(root.join("fresh.toml"))?, "lexical");
    assert_eq!(
        fs::read_to_string(root.join("nested/fresh.toml"))?,
        "physical"
    );
    assert!(!root.join("fresh.toml.bak").exists());
    assert!(!root.join("nested/fresh.toml.bak").exists());
    remove_temp_root(root);
    Ok(())
}

#[test]
fn init_accepts_only_resolvable_parent_traversals() -> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("init-unresolved-traversal");
    let caller = temp_root("init-distinct-caller");
    for (path, valid) in [
        ("missing/../fresh.toml", false),
        ("new/../new/fresh.toml", true),
    ] {
        let result = cargo_allow_command()
            .current_dir(&caller)
            .args(["init", "--root"])
            .arg(&root)
            .args(["--config", path])
            .output()?;
        assert_eq!(
            result.status.code(),
            Some(if valid { 0 } else { 2 }),
            "{path}: {result:?}"
        );
        assert_eq!(root.join(path).is_file(), valid);
        assert!(!root.join("fresh.toml").exists());
        assert!(!caller.join("fresh.toml").exists());
    }
    assert!(root.join("new/fresh.toml").is_file());
    remove_temp_root(caller);
    remove_temp_root(root);
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn missing_output_case_aliases_stop_before_the_first_write()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("case-variants");
    fs::create_dir(root.join("target"))?;
    for (policy, summary) in [
        ("target/Out.toml", "target/out.toml"),
        ("target/Out.toml", "target/out.toml/result"),
        ("target/Ä.toml", "target/a\u{308}.toml"),
        ("target/FOlder/Out.toml", "target/folder/out.toml"),
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args([
                "init",
                "--config",
                policy,
                "--command-summary-output",
                summary,
            ])
            .output()?;
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert_eq!(
            fs::read_dir(root.join("target"))?.count(),
            0,
            "{policy} {summary}"
        );
    }
    write_minimal_policy(&root);
    for receipt in [
        "target/out.json",
        "target/OUT.JSON/detail",
        "target/out.JSON",
    ] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args([
                "check",
                "--mode",
                "audit",
                "--output",
                "target/Out.json",
                "--receipt",
                receipt,
            ])
            .output()?;
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert_eq!(fs::read_dir(root.join("target"))?.count(), 0, "{receipt}");
    }
    let result = cargo_allow_command()
        .current_dir(&root)
        .args([
            "check",
            "--mode",
            "audit",
            "--output",
            "target/Out.json",
            "--receipt",
            "target/out.json.receipt",
        ])
        .output()?;
    assert!(result.status.success(), "{result:?}");
    assert!(root.join("target/Out.json").is_file());
    assert!(root.join("target/out.json.receipt").is_file());
    remove_temp_root(root);
    Ok(())
}

fn governance_check(
    root: &std::path::Path,
    flag: &str,
    path: &str,
) -> std::io::Result<std::process::Output> {
    isolated_command(cargo_allow_command(), root)
        .args(["check", "--mode", "no-new", flag, path])
        .output()
}

fn isolated_command(mut command: Command, root: &std::path::Path) -> Command {
    for key in [
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    ] {
        command.env_remove(key);
    }
    command.current_dir(root);
    command
}

fn governance_checkout(label: &str) -> std::io::Result<PathBuf> {
    let root = temp_root(label);
    write_minimal_policy(&root);
    fs::write(root.join("lib.rs"), "fn f() {}\n")?;
    for args in [["init", "-q"], ["add", "lib.rs"]] {
        let git = isolated_command(Command::new("git"), &root)
            .args(args)
            .output()?;
        assert!(git.status.success(), "{git:?}");
    }
    Ok(root)
}

fn protected_governance_file(root: &std::path::Path, name: &str) -> std::io::Result<()> {
    let before = fs::read(root.join(name))?;
    for flag in ["--receipt", "--output"] {
        let result = governance_check(root, flag, name)?;
        assert_eq!(fs::read(root.join(name))?, before, "{flag} {name}");
        assert_eq!(result.status.code(), Some(2), "{flag} {name}: {result:?}");
        assert!(
            String::from_utf8_lossy(&result.stderr).contains("command input"),
            "{result:?}"
        );
    }
    Ok(())
}

#[test]
fn malformed_untracked_governance_files_survive_error_receipts()
-> Result<(), Box<dyn std::error::Error>> {
    for (name, diagnostic) in [
        (
            "policy/product-move-ledger.toml",
            "failed to parse product move ledger",
        ),
        (
            "policy/extraction-shims.toml",
            "failed to parse extraction shim registry",
        ),
        ("policy/product-crates-v2.toml", "governance identity parse"),
        ("policy/product-crates.toml", "governance law parse"),
    ] {
        let root = governance_checkout("untracked-governance")?;
        let absent = governance_check(&root, "--receipt", name)?;
        assert_eq!(absent.status.code(), Some(2), "{name}: {absent:?}");
        assert!(!root.join(name).exists());
        fs::write(root.join("policy/product-crates-v2.toml"), "")?;
        fs::write(root.join("policy/product-crates.toml"), "")?;
        fs::write(root.join(name), "malformed = !\n")?;
        let result = governance_check(&root, "--receipt", "target/err.json")?;
        assert_eq!(result.status.code(), Some(1), "{name}: {result:?}");
        let receipt = fs::read_to_string(root.join("target/err.json"))?;
        assert!(
            receipt.contains(diagnostic) && receipt.contains(r#""status": "error""#),
            "{name}: {receipt}"
        );
        protected_governance_file(&root, name)?;
        remove_temp_root(root);
    }
    Ok(())
}

#[test]
fn untracked_governance_projections_and_active_shim_inputs_are_reserved()
-> Result<(), Box<dyn std::error::Error>> {
    let root = governance_checkout("untracked-projection")?;
    fs::write(
        root.join("policy/product-move-ledger.toml"),
        r#"
schema_id = "cargo-allow.three-product-move-ledger.v1"
schema_version = 1
ledger_id = "sample"
controlling_issue = 1
owner_issue = 1
topology_issue = 1
architecture_issue = 1
package_issue = 1
parity_issue = 1
shim_issue = 1
linked_plan = "sample"
linked_adr = "sample"
projection = "custom/map.md"
plan = "sample"
claim_boundary = "sample"
[discovery]
"#,
    )?;
    fs::create_dir(root.join("custom"))?;
    fs::write(root.join("custom/map.md"), "preserve the projection")?;
    protected_governance_file(&root, "custom/map.md")?;
    fs::write(
        root.join("policy/extraction-parity.toml"),
        "[[case]]\nid = \"compat\"\n",
    )?;
    protected_governance_file(&root, "policy/extraction-parity.toml")?;
    fs::write(root.join("policy/product-crates.toml"), "")?;
    fs::write(
        root.join("policy/product-crates-v2.toml"),
        r#"
[[crate_identity]]
logical_id = "sample"
workspace_path = "work/host"
cargo_package_name = "host"
rust_library_name = "host"
product_or_shared_owner = "sample"
"#,
    )?;
    fs::write(
        root.join("policy/extraction-shims.toml"),
        r#"
[[shim]]
id = "compat"
old_identity = "sample::facade"
new_identity = "owner::facade"
status = "active"
"#,
    )?;
    fs::create_dir_all(root.join("work/host/src"))?;
    fs::write(
        root.join("work/host/Cargo.toml"),
        "[package]\nname = \"host\"\n",
    )?;
    fs::write(
        root.join("work/host/src/facade.rs"),
        "pub use owner::facade;\n",
    )?;
    for name in ["work/host/Cargo.toml", "work/host/src/facade.rs"] {
        protected_governance_file(&root, name)?;
    }
    // Even a failed check should retain an error receipt at a distinct path.
    let result = governance_check(&root, "--receipt", "work/host/src/facade.rs.json")?;
    assert_eq!(result.status.code(), Some(1), "{result:?}");
    assert!(root.join("work/host/src/facade.rs.json").is_file());
    remove_temp_root(root);
    Ok(())
}

#[test]
fn separate_git_caller_inside_selected_root_keeps_its_own_inputs()
-> Result<(), Box<dyn std::error::Error>> {
    let root = governance_checkout("nested-caller")?;
    let child = root.join("nested");
    fs::create_dir(&child)?;
    fs::write(child.join("keep.json"), "child index input")?;
    for args in [["init", "-q"], ["add", "keep.json"]] {
        let git = isolated_command(Command::new("git"), &child)
            .args(args)
            .output()?;
        assert!(git.status.success(), "{git:?}");
    }
    let check = |args: &[&str]| {
        isolated_command(cargo_allow_command(), &child)
            .args(["check", "--root", "..", "--mode", "audit"])
            .args(args)
            .output()
    };
    for args in [
        vec!["--receipt", "keep.json"],
        vec!["--output", "keep.json", "--receipt", "sidecar.json"],
        vec!["--config", "missing.toml", "--receipt", "keep.json"],
    ] {
        let result = check(&args)?;
        assert_eq!(fs::read(child.join("keep.json"))?, b"child index input");
        assert_eq!(result.status.code(), Some(2), "{args:?}: {result:?}");
        assert!(String::from_utf8_lossy(&result.stderr).contains("Git inventory"));
        assert!(!child.join("sidecar.json").exists());
    }
    let separate = check(&["--receipt", "allowed.json"])?;
    assert!(separate.status.success(), "{separate:?}");
    assert!(child.join("allowed.json").is_file());
    remove_temp_root(root);
    Ok(())
}

#[test]
fn explicit_update_checks_parent_traversals_before_joining_the_root()
-> Result<(), Box<dyn std::error::Error>> {
    let root = governance_checkout("update-traversal")?;
    let file = root.join("policy/allow.toml");
    let before = fs::read(&file)?;
    fs::write(
        root.join("lib.rs"),
        ["pub fn f() { panic", "!(\"test\"); }\n"].concat(),
    )?;
    let update = |config: &str| {
        isolated_command(cargo_allow_command(), &root)
            .args([
                "add", "--config", config, "--kind", "panic", "--path", "lib.rs", "--line", "1",
                "--owner", "fixture", "--reason", "reviewed", "--update",
            ])
            .output()
    };
    let bad = update("missing/../policy/allow.toml")?;
    assert!(!bad.status.success(), "{bad:?}");
    assert_eq!(fs::read(&file)?, before);
    let good = update("policy/../policy/allow.toml")?;
    assert!(good.status.success(), "{good:?}");
    assert_ne!(fs::read(&file)?, before);
    remove_temp_root(root);
    Ok(())
}

#[cfg(unix)]
#[test]
fn linked_policy_leaves_refuse_forced_candidates_and_in_place_edits()
-> Result<(), Box<dyn std::error::Error>> {
    let root = governance_checkout("linked-write")?;
    let source = root.join("lib.rs");
    let text = ["pub fn f() { panic", "!(\"test\"); }\n"].concat();
    fs::write(&source, &text)?;
    let original = root.join("policy/allow.toml");
    let before = fs::read(&original)?;
    let link = root.join("alias.toml");
    std::os::unix::fs::symlink("policy/allow.toml", &link)?;
    std::os::unix::fs::symlink("policy", root.join("policies"))?;
    let run = |args: &[&str]| {
        isolated_command(cargo_allow_command(), &root)
            .args(args)
            .output()
    };
    let finding = ["--kind", "panic", "--path", "lib.rs", "--line", "1"];
    let review = ["--owner", "fixture", "--reason", "reviewed fixture"];
    let plan = run(&[&["why"][..], &finding, &["--plan", "plan.json"]].concat())?;
    assert!(plan.status.success(), "{plan:?}");
    let reject = |args: &[&str], expected: &[u8]| -> std::io::Result<()> {
        let result = run(args)?;
        assert!(!result.status.success(), "{args:?}: {result:?}");
        let err = String::from_utf8_lossy(&result.stderr);
        assert!(
            err.contains("symlink") && !err.contains("use --force"),
            "{args:?}: {err}"
        );
        assert!(link.is_symlink());
        assert_eq!(fs::read(&original)?, expected);
        assert!(!root.join("alias.toml.bak").exists());
        assert!(!root.join("policy/allow.toml.bak").exists());
        Ok(())
    };
    for extra in [vec![], vec!["--force"]] {
        let candidate = [&["--write", "alias.toml"][..], &extra].concat();
        reject(&[&["propose"][..], &candidate].concat(), &before)?;
        reject(
            &[&["add"][..], &finding, &review, &candidate].concat(),
            &before,
        )?;
    }
    let live = ["--config", "alias.toml", "--update"];
    reject(&[&["add"][..], &finding, &review, &live].concat(), &before)?;
    reject(
        &[&["add", "--from-plan", "plan.json"][..], &review, &live].concat(),
        &before,
    )?;
    // Keep parent links usable and prove the edits really have work to do.
    let add = run(&[
        &["add"][..],
        &finding,
        &review,
        &["--config", "policies/allow.toml", "--update"],
    ]
    .concat())?;
    assert!(add.status.success(), "{add:?}");
    let added = fs::read(&original)?;
    assert_ne!(added, before);
    for (edit, source_text) in [
        ("refresh", format!("\n\n\n\n\n{text}")),
        ("prune", "fn clean() {}\n".to_string()),
    ] {
        fs::write(&source, source_text)?;
        let applied = fs::read(&original)?;
        let args = [edit, "--write", "--allow-id", "allow-0001"];
        reject(&[&args[..], &["--config", "alias.toml"]].concat(), &applied)?;
        let direct = run(&args)?;
        assert!(direct.status.success(), "{edit}: {direct:?}");
        assert_ne!(fs::read(&original)?, applied);
    }
    remove_temp_root(root);
    Ok(())
}
