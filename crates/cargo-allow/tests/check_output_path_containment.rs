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

#[path = "support/writer_checks.rs"]
mod writer_checks;

use std::fs;
use std::path::PathBuf;
use std::process::Command;

#[path = "support/isolated_command.rs"]
mod isolated_command;
use isolated_command::isolated;

fn cargo_allow_command() -> Command {
    isolated(env!("CARGO_BIN_EXE_cargo-allow"))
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
            writer_checks::require(
                !result.status.success(),
                format_args!("expected failure from {result:?}"),
            )?;
            let error = String::from_utf8_lossy(&result.stderr);
            writer_checks::require(
                error.contains("outside the source-tree root")
                    && error.matches("Next:").count() == 1
                    && error.contains("absolute destination inside the selected source-tree root")
                    && !error.contains("cargo-allow init"),
                format_args!("{result:?}"),
            )?;
            writer_checks::equal(
                &fs::read_to_string(&sentinel)?,
                &"prior content",
                format_args!("contents at {sentinel:?}"),
            )?;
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
        writer_checks::equal(
            &result.status.code(),
            &Some(2),
            format_args!("{command}: {stderr}"),
        )?;
        writer_checks::require(
            stderr.contains("--output") && stderr.contains("policy"),
            format_args!("{command}: {stderr}"),
        )?;
        writer_checks::equal(&fs::read(&ledger)?, &before, command)?;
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
        writer_checks::equal(
            &result.status.code(),
            &Some(2),
            format_args!("{argv:?}: {result:?}"),
        )?;
        let error = String::from_utf8_lossy(&result.stderr);
        writer_checks::require(
            error.contains("may not overwrite") || error.contains("--summary-output must differ"),
            format_args!("{argv:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read(&explicit)?,
            &before,
            format_args!("contents at {explicit:?}"),
        )?;
        writer_checks::equal(
            &fs::read(&ledger)?,
            &before,
            format_args!("contents at {ledger:?}"),
        )?;
        writer_checks::require(
            !root.join("policy/non-rust-allowlist.toml").exists(),
            "unexpected policy/non-rust-allowlist.toml in root checkout",
        )?;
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
        writer_checks::equal(
            &result.status.code(),
            &Some(2),
            format_args!("{argv:?}: {result:?}"),
        )?;
        writer_checks::require(
            String::from_utf8_lossy(&result.stderr).contains("differ"),
            format_args!("{argv:?}: {result:?}"),
        )?;
        writer_checks::require(
            !root.join("report").exists() && !root.join("out").exists(),
            "refused alias left partial outputs",
        )?;
    }
    let sentinel = root.join("report");
    fs::write(&sentinel, "prior")?;
    fs::hard_link(&sentinel, root.join("alias"))?;
    let result = cargo_allow_command()
        .current_dir(&root)
        .args(["check", "--output", "report", "--receipt", "alias"])
        .output()?;
    writer_checks::require(
        !result.status.success(),
        format_args!("expected failure from {result:?}"),
    )?;
    writer_checks::equal(
        &fs::read_to_string(&sentinel)?,
        &"prior",
        format_args!("contents at {sentinel:?}"),
    )?;
    writer_checks::equal(
        &fs::read_to_string(root.join("alias"))?,
        &"prior",
        "contents of alias",
    )?;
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
        writer_checks::require(
            !result.status.success(),
            format_args!("{argv:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read(&ledger)?,
            &before,
            format_args!("contents at {ledger:?}"),
        )?;
        writer_checks::require(
            root.join("out/check-json.json").is_symlink(),
            "command replaced the symlink at out/check-json.json",
        )?;
        writer_checks::equal(
            &fs::read_to_string(fixture.join("prior"))?,
            &"prior",
            "contents of prior",
        )?;
        writer_checks::require(
            !fixture.join("receipt").exists() && !root.join("report").exists(),
            "refused redirection left a receipt or report",
        )?;
        writer_checks::equal(
            &fs::read_dir(root.join("out"))?.count(),
            &1,
            "remaining output files",
        )?;
    }
    remove_temp_root(fixture);
    Ok(())
}

#[test]
fn changie_outputs_preserve_untracked_and_ignored_drafts() -> Result<(), Box<dyn std::error::Error>>
{
    let caller = temp_root("changie-output");
    let root = caller.join("repo");
    let queue = root.join("notes here/next");
    fs::create_dir_all(queue.join("nested"))?;
    fs::write(root.join(".gitignore"), "ignored.yml\n")?;
    fs::write(
        root.join(".changie.yaml"),
        "changesDir: drafts/../notes here\nunreleasedDir: old/../next\nkinds:\n  - label: Fixed\n",
    )?;
    let draft = "kind: Added\nbody: work in progress\n";
    fs::write(queue.join("draft.yaml"), draft)?;
    fs::write(queue.join("nested/ignored.yml"), draft)?;
    for args in [
        ["init", "-q"].as_slice(),
        &["add", "--", ".changie.yaml", ".gitignore"],
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "maintenance.auto=false",
            "commit",
            "-qm",
            "config",
        ],
    ] {
        writer_checks::require(
            isolated("git")
                .current_dir(&root)
                .args(args)
                .status()?
                .success(),
            "could not prepare the Changie fixture",
        )?;
    }
    let run = |args: &[&str]| {
        cargo_allow_command()
            .current_dir(&caller)
            .args(["changie", "--root", "repo"])
            .args(args)
            .output()
    };
    let index = || {
        isolated("git")
            .current_dir(&root)
            .args(["ls-files", "--stage"])
            .output()
    };
    let before = index()?;
    writer_checks::require(before.status.success(), "could not read fixture index")?;
    for command in [
        "lint",
        "lint --staged",
        "lint --committed HEAD",
        "schema --fragments",
        "schema --fragments --association",
    ] {
        for output in [
            "repo/notes here/next/nested/../draft.yaml",
            "repo/notes here/next/nested/ignored.yml",
            "repo/notes here/next/new.yaml",
        ] {
            let args = command
                .split_whitespace()
                .chain(["--output", output])
                .collect::<Vec<_>>();
            let result = run(&args)?;
            let stderr = String::from_utf8_lossy(&result.stderr);
            writer_checks::equal(
                &fs::read_to_string(queue.join("draft.yaml"))?,
                &draft,
                command,
            )?;
            writer_checks::equal(
                &fs::read_to_string(queue.join("nested/ignored.yml"))?,
                &draft,
                command,
            )?;
            writer_checks::require(!queue.join("new.yaml").exists(), "created a bogus fragment")?;
            writer_checks::require(
                result.status.code() == Some(2)
                    && stderr.contains("--output")
                    && stderr.contains("fragment"),
                format_args!("{args:?}: {stderr}"),
            )?;
        }
    }
    writer_checks::equal(
        &before.stdout,
        &index()?.stdout,
        "index after refused writes",
    )?;
    let association = run(&[
        "schema",
        "--fragments",
        "--association",
        "--config",
        "./.changie.yaml",
    ])?;
    writer_checks::require(
        association.status.success()
            && String::from_utf8_lossy(&association.stdout).contains("notes%20here/next/*.yaml"),
        "a relative config must select the same directory as lint",
    )?;
    for path in [
        "repo/target/schema.json",
        "repo/notes here/next/report.json",
        "repo/notes here/next-door/safe.yaml",
    ] {
        let result = run(&["schema", "--fragments", "--output", path])?;
        writer_checks::require(
            result.status.success(),
            String::from_utf8_lossy(&result.stderr),
        )?;
        let bytes = fs::read(caller.join(path))?;
        writer_checks::equal(&bytes, &run(&["schema", "--fragments"])?.stdout, path)?;
    }
    let saved = run(&["lint"])?;
    let text = String::from_utf8_lossy(&saved.stdout);
    writer_checks::require(
        saved.status.success()
            && text.contains("inspected: 0")
            && text.contains("untracked")
            && text.contains("--staged"),
        &text,
    )?;
    writer_checks::require(
        isolated("git")
            .current_dir(&root)
            .args(["add", "--", "notes here/next/draft.yaml"])
            .status()?
            .success(),
        "could not stage the new note",
    )?;
    fs::write(
        queue.join("draft.yaml"),
        "kind: Fixed\nbody: repaired in worktree\n",
    )?;
    let staged = run(&["lint", "--staged"])?;
    let text = String::from_utf8_lossy(&staged.stdout);
    writer_checks::require(
        staged.status.code() == Some(1)
            && text.contains("inspected: 1")
            && text.contains("draft.yaml")
            && !text.contains("untracked"),
        &text,
    )?;
    writer_checks::require(run(&["lint"])?.status.success(), "saved bytes must pass")?;
    for format in ["human", "json", "sarif"] {
        let args = ["lint", "--staged", "--format", format];
        let path = "repo/target/diagnostics";
        let stdout = run(&args)?;
        let report = run(&[args.as_slice(), &["--output", path]].concat())?;
        writer_checks::require(
            stdout.status.code() == Some(1)
                && report.status.code() == Some(1)
                && report.stdout.is_empty()
                && !stdout.stdout.is_empty(),
            format,
        )?;
        writer_checks::equal(&fs::read(caller.join(path))?, &stdout.stdout, format)?;
    }
    // With no derivable root, lint can explain the config error but
    // cannot rule out any in-repository YAML destination as a draft.
    fs::write(root.join(".changie.yaml"), "changesDir: notes here\n")?;
    let partial = run(&["lint", "--format", "json"])?;
    let diagnostics = String::from_utf8_lossy(&partial.stdout);
    writer_checks::require(
        partial.status.code() == Some(1)
            && diagnostics.contains("changie.config.path_invalid")
            && diagnostics.contains("unreleasedDir")
            && diagnostics.contains("partial"),
        &diagnostics,
    )?;
    let protected = "repo/notes here/next/nested/ignored.yml";
    for args in [
        ["lint", "--output", protected].as_slice(),
        &["schema", "--fragments", "--output", protected],
    ] {
        writer_checks::require(
            run(args)?.status.code() == Some(2),
            format_args!("unsafe YAML export: {args:?}"),
        )?;
        writer_checks::equal(
            &fs::read_to_string(caller.join(protected))?,
            &draft,
            protected,
        )?;
    }
    remove_temp_root(caller);
    Ok(())
}

#[test]
fn git_inputs_are_preserved_on_success_and_failure_paths() -> Result<(), Box<dyn std::error::Error>>
{
    let root = temp_root("selected-inventory");
    write_minimal_policy(&root);
    fs::write(root.join("src.rs"), "fn tracked() {}")?;
    fs::write(root.join("local.rs"), "fn local() {}")?;
    fs::write(root.join("missing.rs"), "fn recover() {}")?;
    fs::create_dir(root.join("missing"))?;
    fs::write(root.join("missing/lib.rs"), "fn recover() {}")?;
    for args in [
        ["init", "-q"].as_slice(),
        &["add", "--", "src.rs", "missing.rs", "missing/lib.rs"],
    ] {
        writer_checks::require(
            isolated("git")
                .current_dir(&root)
                .args(args)
                .status()?
                .success(),
            "could not prepare the Git fixture",
        )?;
    }
    fs::remove_file(root.join("missing.rs"))?;
    fs::remove_file(root.join("missing/lib.rs"))?;
    fs::remove_dir(root.join("missing"))?;
    for args in [
        vec!["vocabulary", "--output", "src.rs"],
        vec!["reference", "--output", "src.rs"],
        vec!["completions", "bash", "--output", "src.rs"],
        vec!["tool", "identity", "--output", "src.rs"],
        vec!["audit", "--output", "missing.rs/report.txt"],
        vec!["audit", "--output", "missing"],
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
            .output()?;
        writer_checks::equal(
            &result.status.code(),
            &Some(2),
            format_args!("{args:?}: {result:?}"),
        )?;
        writer_checks::require(
            String::from_utf8_lossy(&result.stderr).contains("Git inventory"),
            format_args!("{result:?}"),
        )?;
        writer_checks::require(
            !root.join("missing.rs").exists() && !root.join("missing").exists(),
            "output blocked restoration of deleted Git inputs",
        )?;
        writer_checks::equal(
            &fs::read(root.join("src.rs"))?,
            &b"fn tracked() {}",
            "contents of src.rs",
        )?;
        writer_checks::equal(
            &fs::read(root.join("local.rs"))?,
            &b"fn local() {}",
            "contents of local.rs",
        )?;
    }
    // Reserve both the default and selected indexes. Staging a second file
    // in the alternate index must not expose either of them to a write.
    let index = root.join(".git/alternate-index");
    writer_checks::require(
        isolated("git")
            .current_dir(&root)
            .env("GIT_INDEX_FILE", &index)
            .args(["add", "--", "local.rs"])
            .status()?
            .success(),
        "could not prepare the alternate index",
    )?;
    for flag in ["--output", "--receipt", "--command-summary-output"] {
        for name in ["src.rs", "local.rs"] {
            let path = root.join(name);
            let before = fs::read(&path)?;
            let result = cargo_allow_command()
                .current_dir(&root)
                .env("GIT_INDEX_FILE", &index)
                .args(["check", flag, name])
                .output()?;
            writer_checks::require(
                result.status.code() == Some(2)
                    && String::from_utf8_lossy(&result.stderr).contains("Git inventory"),
                format_args!("{flag} {name}: {result:?}"),
            )?;
            writer_checks::equal(&fs::read(&path)?, &before, name)?;
        }
    }
    remove_temp_root(root);
    Ok(())
}

fn init_checkout(root: &std::path::Path, separate: bool) -> std::io::Result<()> {
    fs::create_dir_all(root)?;
    let mut init = isolated("git");
    init.current_dir(root).args(["init", "-q"]);
    if separate {
        init.arg("--separate-git-dir=admin");
    }
    writer_checks::require(init.status()?.success(), "git init")?;
    fs::write(root.join("tracked.rs"), "fn tracked() {}")?;
    writer_checks::require(
        isolated("git")
            .current_dir(root)
            .args(["add", "tracked.rs"])
            .status()?
            .success(),
        "git add",
    )
}

#[test]
fn reports_and_error_receipts_leave_the_alternate_index_and_lock_intact() -> std::io::Result<()> {
    let root = temp_root("alternate-index");
    init_checkout(&root, false)?;
    fs::create_dir(root.join("target"))?;
    let index = root.join("target/review.index");
    let lock = root.join("target/review.index.lock");
    let bytes = fs::read(root.join(".git/index"))?;
    fs::write(&index, &bytes)?;
    for flag in ["--output", "--receipt", "--command-summary-output"] {
        // A missing policy exercises the early error-receipt path as well.
        let result = cargo_allow_command()
            .current_dir(&root)
            .env("GIT_INDEX_FILE", "target/review.index")
            .args(["check", flag, "target/review.index"])
            .output()?;
        writer_checks::require(
            result.status.code() == Some(2)
                && String::from_utf8_lossy(&result.stderr).contains("Git metadata"),
            format_args!("{flag}: {result:?}"),
        )?;
        writer_checks::equal(&fs::read(&index)?, &bytes, flag)?;
    }
    let export = |path: &std::path::Path| {
        cargo_allow_command()
            .current_dir(&root)
            .env("GIT_INDEX_FILE", &index)
            .args(["reference", "--output"])
            .arg(path)
            .output()
    };
    for path in [&index, &lock] {
        let result = export(path)?;
        writer_checks::require(
            result.status.code() == Some(2)
                && String::from_utf8_lossy(&result.stderr).contains("Git metadata"),
            format_args!("{path:?}: {result:?}"),
        )?;
        writer_checks::equal(&fs::read(&index)?, &bytes, "alternate index")?;
        writer_checks::require(!lock.try_exists()?, "created index lock")?;
    }
    let neighbor = index.with_extension("json");
    let result = export(&neighbor)?;
    writer_checks::require(
        result.status.success() && neighbor.is_file(),
        format_args!("neighbor: {result:?}"),
    )?;
    remove_temp_root(root);
    Ok(())
}

#[test]
fn separate_git_directory_is_reserved_for_reports_and_policies() -> std::io::Result<()> {
    let root = temp_root("separate-git");
    let checkout = root.join("checkout");
    init_checkout(&checkout, true)?;
    for name in ["index", "config", "HEAD"] {
        let path = checkout.join("admin").join(name);
        let before = fs::read(&path)?;
        for dir in [&checkout, &root] {
            let result = cargo_allow_command()
                .current_dir(dir)
                .args(["reference", "--output"])
                .arg(&path)
                .output()?;
            writer_checks::require(
                result.status.code() == Some(2)
                    && String::from_utf8_lossy(&result.stderr).contains("Git metadata"),
                format_args!("{dir:?} {name}: {result:?}"),
            )?;
            writer_checks::equal(&fs::read(&path)?, &before, name)?;
        }
        let result = cargo_allow_command()
            .current_dir(&checkout)
            .args(["init", "--force", "--config"])
            .arg(&path)
            .output()?;
        writer_checks::require(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains("Git metadata"),
            format_args!("{name}: {result:?}"),
        )?;
        writer_checks::equal(&fs::read(&path)?, &before, name)?;
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn foreign_checkout_uses_its_own_index_for_exports() -> std::io::Result<()> {
    let root = temp_root("two-checkouts");
    let caller = root.join("caller");
    let foreign = root.join("foreign");
    init_checkout(&caller, false)?;
    init_checkout(&foreign, false)?;
    // Only the destination tracks tracked.rs. Only the caller tracks report.json.
    writer_checks::require(
        isolated("git")
            .current_dir(&caller)
            .args(["rm", "--quiet", "--cached", "tracked.rs"])
            .status()?
            .success(),
        "git rm --cached in caller",
    )?;
    fs::write(caller.join("report.json"), "caller file")?;
    writer_checks::require(
        isolated("git")
            .current_dir(&caller)
            .args(["add", "report.json"])
            .status()?
            .success(),
        "git add caller report",
    )?;
    for (name, value) in [
        ("GIT_DIR", caller.join(".git")),
        ("GIT_INDEX_FILE", caller.join(".git/index")),
    ] {
        let export = |path: &std::path::Path| {
            cargo_allow_command()
                .current_dir(&caller)
                .env(name, &value)
                .args(["audit", "--format", "json", "--output"])
                .arg(path)
                .output()
        };
        let path = foreign.join("report.json");
        let result = export(&path)?;
        writer_checks::require(
            result.status.success() && path.is_file(),
            format_args!("{name}: {result:?}"),
        )?;
        fs::remove_file(path)?;
        let tracked = foreign.join("tracked.rs");
        let result = export(&tracked)?;
        writer_checks::require(
            result.status.code() == Some(2)
                && String::from_utf8_lossy(&result.stderr).contains("Git inventory"),
            format_args!("{name}: {result:?}"),
        )?;
        writer_checks::equal(&fs::read(&tracked)?, &b"fn tracked() {}", name)?;
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn redirected_common_directory_stays_reserved_across_nested_checkouts() -> std::io::Result<()> {
    let root = temp_root("redirected-common");
    let outer = root.join("outer");
    init_checkout(&outer, false)?;
    let git = outer.join(".git");
    let common = outer.join("shared-admin");
    fs::rename(&git, &common)?;
    fs::create_dir(&git)?;
    fs::copy(common.join("HEAD"), git.join("HEAD"))?;
    fs::write(git.join("commondir"), "../shared-admin\n")?;
    writer_checks::require(
        isolated("git")
            .current_dir(&outer)
            .args(["rev-parse", "--git-common-dir"])
            .output()?
            .status
            .success(),
        "unusable common directory fixture",
    )?;
    let config = common.join("config");
    let original = fs::read(&config)?;
    for nested in [false, true] {
        if nested {
            init_checkout(&common, false)?;
        }
        for cwd in [&outer, &root] {
            let result = cargo_allow_command()
                .current_dir(cwd)
                .args(["reference", "--output"])
                .arg(&config)
                .output()?;
            writer_checks::require(
                result.status.code() == Some(2)
                    && String::from_utf8_lossy(&result.stderr).contains("Git metadata"),
                format_args!("{cwd:?} nested={nested}: {result:?}"),
            )?;
            writer_checks::equal(&fs::read(&config)?, &original, "common config")?;
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn nested_check_resolves_reports_once_on_all_routes() -> std::io::Result<()> {
    let root = temp_root("relative-check");
    init_checkout(&root, false)?;
    write_minimal_policy(&root);
    writer_checks::require(
        isolated("git")
            .current_dir(&root)
            .args(["add", "policy/allow.toml"])
            .status()?
            .success(),
        "stage policy",
    )?;
    let tools = root.join("tools");
    fs::create_dir(&tools)?;
    for (name, extra) in [
        ("current", vec![]),
        ("staged", vec!["--phase", "precommit", "--staged"]),
    ] {
        let report = format!("target/{name}.json");
        let receipt = format!("target/{name}.receipt.json");
        let result = cargo_allow_command()
            .current_dir(&tools)
            .args([
                "check", "--root", "..", "--format", "json", "--mode", "audit",
            ])
            .args(extra)
            .arg("--output")
            .arg(format!("../{report}"))
            .arg("--receipt")
            .arg(format!("../{receipt}"))
            .output()?;
        writer_checks::require(
            result.status.success() && root.join(report).is_file() && root.join(receipt).is_file(),
            format_args!("caller-relative {name}: {result:?}"),
        )?;
    }
    let result = cargo_allow_command()
        .current_dir(&tools)
        .args([
            "check",
            "--root",
            "..",
            "--config",
            "missing.toml",
            "--receipt",
            "../target/error.json",
        ])
        .output()?;
    writer_checks::require(
        !result.status.success() && root.join("target/error.json").is_file(),
        format_args!("caller-relative failure: {result:?}"),
    )?;
    remove_temp_root(root);
    Ok(())
}

#[test]
fn nested_exports_check_the_outer_index_but_allow_real_submodule_outputs() -> std::io::Result<()> {
    let root = temp_root("enclosing-indices");
    let outer = root.join("outer");
    let inner = outer.join("inner");
    init_checkout(&outer, false)?;
    fs::create_dir(&inner)?;
    let tracked = inner.join("report.json");
    fs::write(&tracked, "tracked")?;
    writer_checks::require(
        isolated("git")
            .current_dir(&outer)
            .args(["add", "inner/report.json"])
            .status()?
            .success(),
        "track nested file",
    )?;
    init_checkout(&inner, false)?;
    let export = |cwd: &std::path::Path, path: &std::path::Path| {
        cargo_allow_command()
            .current_dir(cwd)
            .args(["reference", "--output"])
            .arg(path)
            .output()
    };
    fs::write(&tracked, "unsaved edits")?;
    for cwd in [&inner, &root] {
        let result = export(cwd, &tracked)?;
        writer_checks::require(
            result.status.code() == Some(2)
                && String::from_utf8_lossy(&result.stderr).contains("Git inventory"),
            format_args!("{cwd:?}: {result:?}"),
        )?;
        writer_checks::equal(&fs::read(&tracked)?, b"unsaved edits", "outer input")?;
    }
    fs::remove_file(&tracked)?;
    writer_checks::require(
        !export(&root, &tracked)?.status.success() && !tracked.exists(),
        "recreated a deleted outer input",
    )?;
    writer_checks::require(
        export(&root, &inner.join("free"))?.status.success(),
        "refused a fresh neighbor",
    )?;

    // A submodule is one gitlink in the outer index. The link names the
    // checkout, not the files inside. No fetch or remote is needed here.
    let module = outer.join("module");
    fs::create_dir(&module)?;
    let oid = isolated("git")
        .current_dir(&outer)
        .args(["write-tree"])
        .output()?;
    writer_checks::require(oid.status.success(), "write submodule tree")?;
    let entry = format!(
        "160000,{},module",
        String::from_utf8_lossy(&oid.stdout).trim()
    );
    writer_checks::require(
        isolated("git")
            .current_dir(&outer)
            .args(["update-index", "--add", "--cacheinfo", &entry])
            .status()?
            .success(),
        "index gitlink",
    )?;
    let fresh = module.join("fresh");
    writer_checks::require(
        !export(&root, &fresh)?.status.success() && fs::read_dir(&module)?.next().is_none(),
        "uninitialized submodule must stay empty",
    )?;
    fs::create_dir(module.join(".git"))?;
    writer_checks::require(
        !export(&root, &fresh)?.status.success() && !fresh.exists(),
        "an empty marker does not establish a separate worktree",
    )?;
    fs::remove_dir(module.join(".git"))?;
    init_checkout(&module, false)?;
    writer_checks::require(
        export(&root, &module.join("fresh"))?.status.success()
            && !export(&root, &module.join("tracked.rs"))?.status.success(),
        "gitlink hid a tracked child or blocked a new report",
    )?;
    remove_temp_root(root);
    Ok(())
}

#[test]
fn a_markerless_selected_worktree_reserves_its_deleted_files() -> std::io::Result<()> {
    let root = temp_root("selected-worktree");
    let work = root.join("work");
    let admin = root.join("admin");
    init_checkout(&work, false)?;
    fs::rename(work.join(".git"), &admin)?;
    let input = work.join("tracked.rs");
    fs::remove_file(&input)?;
    for (command, flag) in [
        ("reference", "--output"),
        ("check", "--receipt"),
        ("check", "--command-summary-output"),
    ] {
        let result = cargo_allow_command()
            .current_dir(&work)
            .env("GIT_DIR", &admin)
            .env("GIT_WORK_TREE", &work)
            .args([command, flag, "tracked.rs"])
            .output()?;
        writer_checks::require(
            result.status.code() == Some(2)
                && !input.exists()
                && String::from_utf8_lossy(&result.stderr).contains("Git inventory"),
            format_args!("{flag}: {result:?}"),
        )?;
    }
    let fresh = cargo_allow_command()
        .current_dir(&work)
        .env("GIT_DIR", &admin)
        .env("GIT_WORK_TREE", &work)
        .args(["reference", "--output", "report"])
        .output()?;
    writer_checks::require(
        fresh.status.success() && work.join("report").is_file(),
        "fresh output in a selected worktree",
    )?;
    remove_temp_root(root);
    Ok(())
}

#[test]
fn first_addition_requires_an_identifiable_tracked_ledger() -> std::io::Result<()> {
    let root = temp_root("first-add-identity");
    init_checkout(&root, false)?;
    fs::write(
        root.join("tracked.rs"),
        ["fn f() { panic", "!(\"test\"); }"].concat(),
    )?;
    let legacy = "schema_version = 1\n[workspace]\nignored = []\ngenerated = []\n";
    for (name, contents, ledger) in [
        ("allow.toml", "# project notes\n", false),
        ("allow.toml", "schema_version = 1\n", false),
        (
            "allow.toml",
            "schema_version = 1\n[workspace]\nroot = \".\"\n",
            false,
        ),
        ("settings.toml", legacy, false),
        ("allow.toml", legacy, true),
        ("readme.md", "# Getting started\n", false),
        ("run.sh", "#!/bin/sh\n# keep these instructions\n", false),
        ("ledger", "policy = \"cargo-allow\"\n", true),
    ] {
        let path = root.join(name);
        fs::write(&path, contents)?;
        writer_checks::require(
            isolated("git")
                .current_dir(&root)
                .args(["add", name])
                .status()?
                .success(),
            "stage first-add fixture",
        )?;
        let result = cargo_allow_command()
            .current_dir(&root)
            .args([
                "add",
                "--config",
                name,
                "--update",
                "--path",
                "tracked.rs",
                "--line",
                "1",
                "--owner",
                "team",
                "--reason",
                "intentional test fixture",
            ])
            .output()?;
        if ledger {
            writer_checks::require(
                result.status.success() && fs::read_to_string(&path)?.contains("[[allow]]"),
                format_args!("{name}: {result:?}"),
            )?;
        } else {
            writer_checks::require(
                result.status.code() == Some(2),
                format_args!("{name}: {result:?}"),
            )?;
            writer_checks::equal(&fs::read(&path)?, contents.as_bytes(), name)?;
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn explicit_policy_targets_cannot_replace_git_inputs_or_occupy_deleted_paths() -> std::io::Result<()>
{
    let root = temp_root("tracked-init");
    init_checkout(&root, false)?;
    for (name, bytes) in [
        ("notes", "# project notes\n"),
        ("version.toml", "schema_version = \"0.1\"\n"),
        ("foreign.toml", "policy = \"another-tool\"\n"),
        ("broken.toml", "policy = \"cargo-allow\"\n[broken\n"),
    ] {
        let path = root.join(name);
        fs::write(&path, bytes)?;
        writer_checks::require(
            isolated("git")
                .current_dir(&root)
                .args(["add", name])
                .status()?
                .success(),
            "track non-ledger fixture",
        )?;
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(["init", "--config", name, "--force"])
            .output()?;
        writer_checks::require(
            result.status.code() == Some(2) && !path.with_extension("toml.bak").exists(),
            format_args!("{name}: {result:?}"),
        )?;
        writer_checks::equal(&fs::read(&path)?, bytes.as_bytes(), name)?;
    }
    let input = root.join("tracked.rs");
    let backup = input.with_extension("toml.bak");
    for deleted in [false, true] {
        if deleted {
            fs::remove_file(&input)?;
        }
        for profile in [false, true] {
            let mut command = cargo_allow_command();
            command.current_dir(&root).args([
                "init",
                "--root",
                ".",
                "--config",
                "tracked.rs",
                "--force",
            ]);
            if profile {
                command.args(["--profile", "spec-system"]);
            }
            let result = command.output()?;
            writer_checks::require(
                !result.status.success()
                    && !backup.exists()
                    && !root.join("docs/templates/pr-body.md").exists(),
                format_args!("profile={profile} deleted={deleted}: {result:?}"),
            )?;
            if deleted {
                writer_checks::require(!input.exists(), "recreated a tracked source")?;
            } else {
                writer_checks::equal(&fs::read(&input)?, b"fn tracked() {}", "tracked source")?;
            }
        }
    }
    for profile in [false, true] {
        let name = if profile {
            "custom.profile"
        } else {
            "ledger.toml"
        };
        let path = root.join(name);
        let init = |force: bool| {
            let mut command = cargo_allow_command();
            command
                .current_dir(&root)
                .args(["init", "--root", ".", "--config", name]);
            if profile {
                command.args(["--profile", "spec-system"]);
            }
            if force {
                command.arg("--force");
            }
            command.output()
        };
        writer_checks::require(init(false)?.status.success(), "create valid custom policy")?;
        writer_checks::require(
            isolated("git")
                .current_dir(&root)
                .args(["add", name])
                .status()?
                .success(),
            "track custom policy",
        )?;
        let before = fs::read(&path)?;
        let result = init(true)?;
        writer_checks::require(result.status.success(), format_args!("{result:?}"))?;
        writer_checks::equal(
            &fs::read(path.with_extension("toml.bak"))?,
            &before,
            "policy backup",
        )?;
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn standalone_provider_contract_can_refresh_outside_git() -> std::io::Result<()> {
    let root = temp_root("provider-export");
    let path = root.join("contract.json");
    fs::write(&path, "previous")?;
    let result = cargo_allow_command()
        .current_dir(&root)
        .args([
            "capabilities",
            "--provider-contract",
            "--format",
            "json",
            "--output",
        ])
        .arg(&path)
        .output()?;
    writer_checks::require(result.status.success(), format_args!("{result:?}"))?;
    let contract: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    writer_checks::equal(
        &contract
            .get("provider_id")
            .and_then(serde_json::Value::as_str),
        &Some("proof.cargo-allow.v1"),
        "provider refresh",
    )?;
    remove_temp_root(root);
    Ok(())
}

#[test]
fn first_proposal_cannot_use_the_future_backup_as_its_summary() -> std::io::Result<()> {
    let root = temp_root("proposal-backup");
    init_checkout(&root, false)?;
    fs::write(root.join("candidate.toml"), "original")?;
    let result = cargo_allow_command()
        .current_dir(&root)
        .args([
            "propose",
            "--write",
            "candidate.toml",
            "--force",
            "--summary-output",
            "candidate.toml.bak",
        ])
        .output()?;
    writer_checks::require(
        result.status.code() == Some(2)
            && String::from_utf8_lossy(&result.stderr).contains("--summary-output"),
        format_args!("{result:?}"),
    )?;
    writer_checks::equal(
        &fs::read(root.join("candidate.toml"))?,
        &b"original",
        "original candidate",
    )?;
    writer_checks::require(
        !root.join("candidate.toml.bak").try_exists()?,
        "backup unexpectedly created",
    )?;
    remove_temp_root(root);
    Ok(())
}

#[test]
fn exports_reserve_the_destination_checkout_even_from_outside_git()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("destination-checkout");
    let caller = root.join("caller");
    let nested = caller.join("nested");
    let sibling = root.join("sibling");
    for repo in [&caller, &nested, &sibling] {
        write_minimal_policy(repo);
        fs::write(repo.join("source.rs"), "fn keep() {}")?;
        for args in [["init", "-q"].as_slice(), &["add", "--", "source.rs"]] {
            let status = isolated("git").current_dir(repo).args(args).status()?;
            writer_checks::require(status.success(), "could not prepare checkout")?;
        }
    }
    for (wd, dest, command) in [
        (&root, &sibling, "reference"),
        (&caller, &sibling, "audit"),
        (&caller, &nested, "check"),
        (&caller, &nested, "vocabulary"),
    ] {
        for name in ["source.rs", "policy/allow.toml"] {
            let path = dest.join(name);
            let old = fs::read(&path)?;
            let result = cargo_allow_command()
                .current_dir(wd)
                .args([command, "--output"])
                .arg(&path)
                .output()?;
            writer_checks::require(
                !result.status.success(),
                format_args!("{command} accepted {name}: {result:?}"),
            )?;
            writer_checks::equal(&fs::read(&path)?, &old, name)?;
        }
    }
    let new_report = sibling.join("target/reference.md");
    let result = cargo_allow_command()
        .current_dir(&root)
        .args(["reference", "--output"])
        .arg(&new_report)
        .output()?;
    writer_checks::require(
        result.status.success() && new_report.is_file(),
        format_args!("fresh report failed: {result:?}"),
    )?;
    remove_temp_root(root);
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn case_aliases_of_new_reports_are_refused_before_writes() -> Result<(), Box<dyn std::error::Error>>
{
    let root = temp_root("case-alias");
    write_minimal_policy(&root);
    for name in ["OUT/report", "out/REPORT", "out/Report/nested"] {
        let output = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--output", "out/report", "--receipt", name])
            .output()?;
        writer_checks::require(
            !output.status.success() && !root.join("out").exists() && !root.join("OUT").exists(),
            format_args!("case alias left partial output: {output:?}"),
        )?;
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
        writer_checks::require(
            !result.status.success(),
            format_args!("{name:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read(&policy)?,
            &before,
            format_args!("contents at {policy:?}"),
        )?;
        writer_checks::require(
            !root.join("untouched.json").exists(),
            "unexpected untouched.json in root checkout",
        )?;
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
        writer_checks::require(
            !output.status.success(),
            format_args!("{args:?}: {output:?}"),
        )?;
        writer_checks::equal(
            &fs::read(root.join("source.rs"))?,
            &b"fn f() {}",
            "contents of source.rs",
        )?;
        writer_checks::equal(
            &fs::read(root.join("policy/allow.toml"))?,
            &policy,
            "contents of policy/allow.toml",
        )?;
        writer_checks::equal(
            &fs::read(root.join("target/keep"))?,
            &b"unrelated",
            "contents of target/keep",
        )?;
        writer_checks::require(
            !root.join("receipt.json").exists() && !root.join("target/report.md").exists(),
            format_args!("{args:?}: {output:?}"),
        )?;
    }
    // A prior real report must still be cleared after a failed evaluation.
    for format in ["json", "human", "markdown", "html", "sarif"] {
        let report = root.join("target/prior");
        let saved = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--mode", "audit", "--format", format, "--output"])
            .arg(&report)
            .output()?;
        writer_checks::require(
            saved.status.success() && report.is_file(),
            format_args!("{format}: {saved:?}"),
        )?;
        let failed = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--config", "missing.toml", "--output"])
            .arg(&report)
            .output()?;
        writer_checks::require(
            !failed.status.success() && !report.exists(),
            format_args!("{format}: {failed:?}"),
        )?;
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn untracked_federation_and_bootstrap_files_are_reserved() -> Result<(), Box<dyn std::error::Error>>
{
    let root = temp_root("untracked-ledgers");
    let mut git = isolated("git");
    git.current_dir(&root).args(["init", "-q"]);
    writer_checks::require(git.status()?.success(), "failed to prepare the test index")?;
    let init = cargo_allow_command()
        .current_dir(&root)
        .args(["init", "--profile", "spec-system"])
        .output()?;
    writer_checks::require(init.status.success(), format_args!("{init:?}"))?;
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
            writer_checks::require(
                !result.status.success(),
                format_args!("{args:?}: {result:?}"),
            )?;
            writer_checks::equal(&fs::read(root.join(name))?, &saved, "contents of name")?;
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
        writer_checks::require(
            !result.status.success(),
            format_args!("{args:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read(root.join("mirror.toml"))?,
            &b"policy = \"cargo-allow\"\n",
            "contents of mirror.toml",
        )?;
        writer_checks::require(
            !root.join("mirror.toml.bak").exists(),
            "unexpected mirror.toml.bak in root checkout",
        )?;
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
    writer_checks::require(
        !result.status.success() && !root.join("report.json").exists(),
        format_args!("{result:?}"),
    )?;
    remove_temp_root(root);
    Ok(())
}

#[test]
fn reports_and_candidate_replacements_preserve_custom_recovery_files()
-> Result<(), Box<dyn std::error::Error>> {
    let root = temp_root("custom-backup");
    writer_checks::require(
        isolated("git")
            .current_dir(&root)
            .args(["init", "-q"])
            .status()?
            .success(),
        "failed to initialize the Git fixture",
    )?;
    fs::write(root.join("custom.toml"), "before")?;
    let first = cargo_allow_command()
        .current_dir(&root)
        .args(["init", "--config", "custom.toml", "--force"])
        .output()?;
    writer_checks::require(first.status.success(), format_args!("{first:?}"))?;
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
        writer_checks::require(
            !result.status.success(),
            format_args!("{args:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read(root.join("custom.toml"))?,
            &before,
            "contents of custom.toml",
        )?;
        writer_checks::equal(
            &fs::read(root.join("custom.toml.bak"))?,
            &b"before",
            "contents of custom.toml.bak",
        )?;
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
            writer_checks::require(
                !result.status.success(),
                format_args!("{op} {flag}: {result:?}"),
            )?;
            writer_checks::require(
                String::from_utf8_lossy(&result.stderr).contains(flag),
                format_args!("{result:?}"),
            )?;
            writer_checks::equal(
                &fs::read(root.join("candidate.toml"))?,
                &b"held candidate",
                "contents of candidate.toml",
            )?;
            writer_checks::require(
                !root.join("candidate.toml.bak").exists(),
                "unexpected candidate.toml.bak in root checkout",
            )?;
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
        writer_checks::require(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains("Git metadata"),
            format_args!("{args:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read(root.join("sub/.git/config"))?,
            &b"before",
            "contents of sub/.git/config",
        )?;
        writer_checks::require(
            !root.join("sub/.git/config.toml.bak").exists(),
            "unexpected sub/.git/config.toml.bak in root checkout",
        )?;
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
    writer_checks::equal(
        &fs::metadata(&executable)?.len(),
        &size,
        "copied executable length",
    )?;
    let mut command = isolated(&executable);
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
    writer_checks::require(
        !output.status.success()
            && String::from_utf8_lossy(&output.stderr).contains("running executable"),
        format_args!("{output:?}"),
    )?;
    writer_checks::equal(
        &fs::metadata(&executable)?.len(),
        &size,
        "copied executable length",
    )?;
    writer_checks::require(
        isolated(&executable)
            .current_dir(&root)
            .arg("--version")
            .output()?
            .status
            .success(),
        "copied executable failed its version probe",
    )?;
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
        writer_checks::require(
            isolated("git")
                .current_dir(&root)
                .args(args)
                .status()?
                .success(),
            "could not prepare the Git fixture",
        )?;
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
        writer_checks::require(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains("custom.toml.bak"),
            format_args!("{args:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read_to_string(root.join("custom.toml"))?,
            &policy,
            "contents of custom.toml",
        )?;
        writer_checks::equal(
            &fs::read(root.join("custom.toml.bak"))?,
            &b"prior backup",
            "contents of custom.toml.bak",
        )?;
        writer_checks::require(
            root.join("alias.toml").is_symlink(),
            "command replaced the symlink at alias.toml",
        )?;
        writer_checks::require(
            !root.join("alias.toml.bak").exists(),
            "unexpected alias.toml.bak in root checkout",
        )?;
    }
    fs::remove_file(root.join("policy/allow.toml"))?;
    symlink("../custom.toml", root.join("policy/allow.toml"))?;
    for flag in ["--output", "--receipt", "--command-summary-output"] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(["check", "--mode", "audit", flag, "custom.toml.bak"])
            .output()?;
        writer_checks::require(!result.status.success(), format_args!("{flag}: {result:?}"))?;
        writer_checks::equal(
            &fs::read(root.join("custom.toml.bak"))?,
            &b"prior backup",
            "contents of custom.toml.bak",
        )?;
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
    writer_checks::require(
        isolated("git")
            .current_dir(&root)
            .args(["init", "-q"])
            .status()?
            .success(),
        "failed to initialize the Git fixture",
    )?;
    writer_checks::require(
        isolated("git")
            .current_dir(&root)
            .args(["add", "src/lib.rs"])
            .status()?
            .success(),
        "failed to stage fixture files",
    )?;
    writer_checks::require(
        cargo_allow_command()
            .current_dir(&root)
            .arg("init")
            .status()?
            .success(),
        "could not initialize fixture policy",
    )?;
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
                writer_checks::require(
                    !output.status.success(),
                    format_args!("{args:?} {flag} {path}: {output:?}"),
                )?;
                writer_checks::require(
                    String::from_utf8_lossy(&output.stderr).contains(flag),
                    format_args!("{output:?}"),
                )?;
                writer_checks::equal(
                    &fs::read(&ledger)?,
                    &original,
                    format_args!("contents at {ledger:?}"),
                )?;
                writer_checks::equal(
                    &fs::read(&candidate)?,
                    &b"prior candidate",
                    format_args!("contents at {candidate:?}"),
                )?;
                writer_checks::equal(
                    &fs::read(root.join("target/file"))?,
                    &b"blocker",
                    "contents of target/file",
                )?;
                writer_checks::require(
                    !ledger.with_extension("toml.bak").exists(),
                    "unexpected backup of ledger",
                )?;
                writer_checks::require(
                    !candidate.with_extension("toml.bak").exists(),
                    "unexpected backup of candidate",
                )?;
            }
        }
        // Ensure this is an otherwise usable mutation, not an unrelated
        // validation refusal. Reset just the disposable candidate between cases.
        let valid = cargo_allow_command()
            .current_dir(&root)
            .args(&args)
            .args(["--summary-output", "target/summary.json"])
            .output()?;
        writer_checks::require(valid.status.success(), format_args!("{args:?}: {valid:?}"))?;
        writer_checks::require(
            root.join("target/summary.json").is_file(),
            "expected the command summary in target/",
        )?;
        fs::remove_file(root.join("target/summary.json"))?;
        if args.contains(&"--update") {
            writer_checks::require(
                fs::read(&ledger)? != original,
                "successful write did not update the ledger",
            )?;
        } else {
            let backup = candidate.with_extension("toml.bak");
            writer_checks::equal(
                &fs::read(&backup)?,
                &b"prior candidate",
                format_args!("contents at {backup:?}"),
            )?;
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
        writer_checks::require(!failed.status.success(), format_args!("{failed:?}"))?;
        writer_checks::require(
            String::from_utf8_lossy(&failed.stderr).contains("missing.toml"),
            format_args!("{failed:?}"),
        )?;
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
            writer_checks::require(
                report.status.success(),
                format_args!("{command} {format}: {report:?}"),
            )?;
            let bytes = fs::read(&output)?;
            fail()?;
            if command == "check" {
                writer_checks::require(
                    !output.exists(),
                    format_args!("stale {format} check survived"),
                )?;
            } else {
                writer_checks::equal(
                    &fs::read(&output)?,
                    &bytes,
                    format_args!("lost the {format} audit"),
                )?;
            }
            if matches!(format, "json" | "sarif") {
                let embedded = format!("{{\"example\": {}}}", String::from_utf8(bytes)?);
                fs::write(&output, &embedded)?;
                fail()?;
                writer_checks::equal(
                    &fs::read_to_string(&output)?,
                    &embedded,
                    format_args!("contents at {output:?}"),
                )?;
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
        writer_checks::equal(
            &fs::read_to_string(&output)?,
            &unrelated,
            format_args!("contents at {output:?}"),
        )?;
    }
    remove_temp_root(root);
    Ok(())
}
