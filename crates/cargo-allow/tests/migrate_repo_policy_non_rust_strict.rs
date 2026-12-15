//! #4817 end-to-end negative control.
//!
//! The compat read path tolerates unmapped non-Rust entry fields, but
//! `migrate --repo-policy` is a write path: it expands current findings and
//! must still refuse an entry whose field the canonical shape would drop.

#[path = "support/writer_checks.rs"]
mod writer_checks;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct TempRoot(PathBuf);

impl TempRoot {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let root = std::env::temp_dir().join(format!("{label}-{}-{stamp}", std::process::id()));
        fs::create_dir(&root)?;
        Ok(Self(root))
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn isolated(program: &str) -> Command {
    let mut cmd = Command::new(program);
    for key in [
        "GIT_DIR",
        "GIT_COMMON_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "CARGO_ALLOW_ROOT",
    ] {
        cmd.env_remove(key);
    }
    cmd
}

fn git_init(root: &Path) {
    let git_invocations: [&[&str]; 5] = [
        &["init", "-q"],
        &["config", "user.email", "cargo-allow@example.invalid"],
        &["config", "user.name", "cargo-allow test"],
        &["add", "."],
        &["commit", "-m", "migrate strictness fixture"],
    ];
    for git_args in git_invocations {
        let output = isolated("git")
            .args(git_args)
            .current_dir(root)
            .output()
            .unwrap_or_else(|err| std::panic::panic_any(format!("git {git_args:?}: {err}")));
        assert!(
            output.status.success(),
            "git {git_args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

fn non_rust_policy_with_language() -> &'static str {
    r#"schema_version = 1
policy = "non-rust-allowlist"
owner = "EffortlessMetrics"
status = "advisory"

[[allow]]
id = "shiplog-language"
path = "README.md"
language = "markdown"
owner = "shiplog"
reason = "Language field from the legacy schema."
"#
}

#[test]
fn migrate_repo_policy_refuses_unmapped_non_rust_field_and_writes_nothing()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempRoot::new("migrate-repo-policy-strict-non-rust")?;
    let root = fixture.0.as_path();
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    fs::write(root.join("README.md"), "# readme\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write readme: {err}")));
    fs::write(
        root.join("policy/non-rust-allowlist.toml"),
        non_rust_policy_with_language(),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write legacy policy: {err}")));
    git_init(root);

    let out = root.join("policy/candidate.toml");
    let output = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(root)
        .args(["migrate", "--repo-policy", "policy", "--out"])
        .arg(&out)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run repo-policy migrate: {err}")));
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        !output.status.success(),
        "directory migration must refuse an unmapped non-Rust field: {stderr}"
    );
    assert!(
        stderr.contains("unsupported field `language`"),
        "the refusal must name the offending field: {stderr}"
    );
    assert!(
        !out.exists(),
        "a refused migration must not write an output policy"
    );

    Ok(())
}

#[test]
fn migrate_preserves_original_policy_entries_and_refuses_conflicts()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempRoot::new("migrate-append")?;
    let root = &fixture.0;
    let policy = root.join("policy/allow.toml");
    let input = root.join("incoming.toml");
    fs::create_dir(root.join("policy"))?;
    let incoming = migration_input();
    let old =
        format!("# critical comment\n{}", incoming.replace("new", "old")).replace('\n', "\r\n");
    fs::write(&policy, &old)?;
    fs::write(&input, incoming)?;
    fs::write(root.join("new.md"), "evidence")?;
    fs::write(root.join("old.md"), "evidence")?;
    git_init(root);
    let run = || {
        isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(root)
            .args([
                "migrate",
                "--from",
                "incoming.toml",
                "--update",
                "--summary-format",
                "json",
                "--summary-output",
                "summary.json",
                "--command-summary-output",
                "command.json",
            ])
            .output()
    };

    for conflict in [
        incoming.replace("new-entry", "old-entry"),
        incoming.replace("active", "advisory"),
        incoming.replace("doc:new.md", "doc:missing.md"),
    ] {
        fs::write(&input, &conflict)?;
        let refused = run()?;
        writer_checks::require(!refused.status.success(), format_args!("{refused:?}"))?;
        writer_checks::equal(
            &fs::read(&policy)?,
            &old.as_bytes(),
            format_args!("contents at {:?}", &policy),
        )?;
        writer_checks::equal(
            &fs::read_to_string(&input)?,
            &conflict,
            format_args!("contents at {:?}", &input),
        )?;
        writer_checks::require(
            !root.join("summary.json").exists(),
            "unexpected summary.json in root checkout",
        )?;
    }
    fs::write(&input, incoming)?;
    let applied = run()?;
    writer_checks::require(applied.status.success(), format_args!("{applied:?}"))?;
    let updated = fs::read_to_string(&policy)?;
    writer_checks::require(
        updated.starts_with(&old),
        "migration modified unrelated policy bytes",
    )?;
    writer_checks::require(
        !updated.replace("\r\n", "").contains('\n'),
        "migration introduced bare LF in a CRLF policy",
    )?;
    writer_checks::equal(
        &allow_policy::parse_policy(&updated)?.allow.len(),
        &2,
        "allow_policy::parse_policy(&updated)?.allow.len()",
    )?;
    let summary: serde_json::Value = serde_json::from_slice(&fs::read(root.join("summary.json"))?)?;
    writer_checks::equal(
        &summary.pointer("/mutation_receipt/changed_allow_ids"),
        &Some(&serde_json::json!(["new-entry"])),
        "summary /mutation_receipt/changed_allow_ids",
    )?;
    writer_checks::equal(
        &fs::read_to_string(&input)?,
        &incoming,
        format_args!("contents at {:?}", &input),
    )?;
    writer_checks::require(
        !policy.with_extension("toml.bak").exists(),
        "unexpected backup of policy",
    )?;
    Ok(())
}

#[test]
fn migrate_refuses_input_and_backup_collisions_before_mutation()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = TempRoot::new("migrate-backup")?;
    let root = &fixture.0;
    fs::create_dir(root.join("policy"))?;
    let source = root.join("input.toml");
    let output = root.join("candidate.toml");
    let backup = output.with_extension("toml.bak");
    let legacy = root.join("policy/non-rust-allowlist.toml");
    fs::write(&source, "policy = \"cargo-allow\"\n")?;
    fs::write(&legacy, non_rust_policy_with_language())?;
    fs::write(&output, "old candidate")?;
    for args in [
        vec!["--from", "input.toml", "--out", "./input.toml", "--force"],
        vec!["--from", "input.toml", "--out", "./input.toml", "--update"],
        vec![
            "--from",
            "input.toml",
            "--out",
            "candidate.toml",
            "--force",
            "--summary-output",
            "candidate.toml.bak",
        ],
        vec![
            "--repo-policy",
            "policy",
            "--out",
            "candidate.toml",
            "--force",
            "--command-summary-output",
            "policy/non-rust-allowlist.toml",
        ],
    ] {
        let result = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(root)
            .arg("migrate")
            .args(&args)
            .output()?;
        writer_checks::equal(
            &result.status.code(),
            &Some(2),
            format_args!("{args:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read_to_string(&source)?,
            &"policy = \"cargo-allow\"\n",
            format_args!("contents at {:?}", &source),
        )?;
        writer_checks::equal(
            &fs::read_to_string(&legacy)?,
            &non_rust_policy_with_language(),
            format_args!("contents at {:?}", &legacy),
        )?;
        writer_checks::equal(
            &fs::read(&output)?,
            &b"old candidate",
            format_args!("contents at {:?}", &output),
        )?;
        writer_checks::require(!backup.exists(), "refused migration created a backup")?;
    }
    let force = || {
        isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(root)
            .args([
                "migrate",
                "--from",
                "input.toml",
                "--out",
                "candidate.toml",
                "--force",
            ])
            .output()
    };
    let replaced = force()?;
    writer_checks::require(replaced.status.success(), format_args!("{replaced:?}"))?;
    writer_checks::equal(
        &fs::read(&backup)?,
        &b"old candidate",
        format_args!("contents at {:?}", &backup),
    )?;
    let first = fs::read(&output)?;
    let blocked = force()?;
    writer_checks::require(
        !blocked.status.success(),
        format_args!("expected failure from {blocked:?}"),
    )?;
    writer_checks::equal(
        &fs::read(&backup)?,
        &b"old candidate",
        format_args!("contents at {:?}", &backup),
    )?;
    writer_checks::equal(
        &fs::read(&output)?,
        &first,
        format_args!("contents at {:?}", &output),
    )?;
    Ok(())
}

#[test]
fn directory_import_uses_the_inferred_tree_once() -> Result<(), Box<dyn std::error::Error>> {
    let caller = TempRoot::new("nested-policy-root")?;
    let selected = caller.0.join("incoming");
    fs::create_dir_all(selected.join("policy"))?;
    fs::create_dir(selected.join("docs"))?;
    fs::write(selected.join("docs/guide.md"), "# readme\n")?;
    fs::write(
        selected.join("policy/non-rust-allowlist.toml"),
        non_rust_policy_with_language()
            .replace("README.md", "docs/guide.md")
            .replace("language = \"markdown\"", "review_after = \"2027-02-01\""),
    )?;
    git_init(&selected);
    let result = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(&caller.0)
        .args([
            "migrate",
            "--repo-policy",
            "incoming/policy",
            "--update",
            "--summary-format",
            "json",
            "--summary-output",
            "incoming/target/summary.json",
        ])
        .output()?;
    writer_checks::require(result.status.success(), format_args!("{result:?}"))?;
    writer_checks::require(
        fs::read_to_string(selected.join("policy/allow.toml"))?.contains("shiplog-language"),
        "the selected policy is missing the migrated language entry",
    )?;
    writer_checks::require(
        !caller.0.join("policy/allow.toml").exists(),
        "unexpected policy/allow.toml in caller checkout",
    )?;
    let summary: serde_json::Value =
        serde_json::from_slice(&fs::read(selected.join("target/summary.json"))?)?;
    writer_checks::equal(
        &summary
            .pointer("/inventory/root")
            .and_then(serde_json::Value::as_str),
        &Some(allow_report::source_tree_path_text(&selected.canonicalize()?).as_str()),
        "summary /inventory/root",
    )?;
    Ok(())
}

#[test]
fn cross_checkout_import_binds_evidence_and_output_to_one_root()
-> Result<(), Box<dyn std::error::Error>> {
    let work = TempRoot::new("migrate-root")?;
    let caller = work.0.join("caller");
    let source = work.0.join("source");
    fs::create_dir_all(caller.join("policy"))?;
    fs::create_dir_all(source.join("policy"))?;
    let incoming = migration_input();
    let before = incoming.replace("new", "old");
    fs::write(source.join("input.toml"), incoming)?;
    fs::write(source.join("new.md"), "source-only evidence")?;
    fs::write(caller.join("old.md"), "caller evidence")?;
    fs::write(caller.join("policy/allow.toml"), &before)?;
    git_init(&source);
    git_init(&caller);
    for extra in [
        vec!["--root", "."],
        vec!["--out", "policy/allow.toml"],
        vec![
            "--summary-format",
            "json",
            "--summary-output",
            "policy/allow.toml",
        ],
    ] {
        let result = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(&caller)
            .args(["migrate", "--from", "../source/input.toml", "--update"])
            .args(&extra)
            .output()?;
        writer_checks::require(
            !result.status.success(),
            format_args!("{extra:?}: {result:?}"),
        )?;
        writer_checks::equal(
            &fs::read_to_string(caller.join("policy/allow.toml"))?,
            &before,
            "contents of policy/allow.toml",
        )?;
        writer_checks::require(
            !source.join("policy/allow.toml").exists(),
            "unexpected policy/allow.toml in source checkout",
        )?;
    }
    let result = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(&caller)
        .args([
            "migrate",
            "--from",
            "../source/input.toml",
            "--update",
            "--command-summary-output",
            "../source/target/command.json",
            "--summary-format",
            "json",
            "--summary-output",
            "../source/target/summary.json",
        ])
        .output()?;
    writer_checks::require(result.status.success(), format_args!("{result:?}"))?;
    writer_checks::equal(
        &fs::read_to_string(caller.join("policy/allow.toml"))?,
        &before,
        "contents of policy/allow.toml",
    )?;
    writer_checks::require(
        fs::read_to_string(source.join("policy/allow.toml"))?.contains("new-entry"),
        "the source checkout is missing the new entry",
    )?;
    let read_summary = |name: &str| -> Result<serde_json::Value, Box<dyn std::error::Error>> {
        Ok(serde_json::from_slice(&fs::read(
            source.join("target").join(name),
        )?)?)
    };
    let summary = read_summary("summary.json")?;
    let command = read_summary("command.json")?;
    let source_root = source.canonicalize()?;
    for (record, pointer) in [
        (&summary, "/inventory/root"),
        (&summary, "/mutation_receipt/repo_root"),
        (&command, "/primary_action/args/1"),
        (&command, "/next_proof/args/6"),
    ] {
        let emitted = record
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .ok_or(pointer)?;
        writer_checks::equal(
            &Path::new(emitted).canonicalize()?,
            &source_root,
            format_args!("{pointer}"),
        )?;
    }
    writer_checks::equal(
        &command
            .pointer("/subject/paths/0")
            .and_then(serde_json::Value::as_str),
        &Some("policy/allow.toml"),
        "command /subject/paths/0",
    )?;
    let duplicate = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(&caller)
        .args([
            "migrate",
            "--from",
            "../source/input.toml",
            "--update",
            "--command-summary-output",
            "../source/target/error.json",
        ])
        .output()?;
    writer_checks::require(
        !duplicate.status.success(),
        format_args!("expected failure from {duplicate:?}"),
    )?;
    writer_checks::require(
        String::from_utf8_lossy(&duplicate.stderr).contains("duplicate allow id"),
        format_args!("expected duplicate entry diagnostic, got {duplicate:?}"),
    )?;
    let error = read_summary("error.json")?;
    let operation = error
        .get("operation")
        .and_then(serde_json::Value::as_str)
        .ok_or("missing operation in error.json")?;
    writer_checks::equal(operation, "migrate", "failed operation")?;
    writer_checks::require(
        !caller.join("target/error.json").exists(),
        "error summary landed in the caller's checkout",
    )?;
    writer_checks::equal(
        &fs::read_to_string(caller.join("policy/allow.toml"))?,
        &before,
        "caller policy after a failed migration",
    )?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn migrate_replays_the_literal_tree_from_an_unrelated_checkout()
-> Result<(), Box<dyn std::error::Error>> {
    let work = TempRoot::new("migrate-literal")?;
    let root = work.0.join("back\\slash-cafe\u{301}");
    let other = work.0.join("back/slash-café");
    fs::create_dir(&root)?;
    fs::create_dir_all(&other)?;
    fs::write(root.join("input.toml"), migration_input())?;
    fs::write(other.join("input.toml"), "policy = \"cargo-allow\"\n")?;
    git_init(&root);
    let root = root.canonicalize()?;
    let policy = root.join("target/draft.toml");
    let summary = root.join("target/summary.json");
    let command = root.join("target/command.json");
    let result = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(&other)
        .args(["migrate", "--from"])
        .arg(root.join("input.toml"))
        .arg("--out")
        .arg(&policy)
        .args(["--summary-format", "json", "--summary-output"])
        .arg(&summary)
        .arg("--command-summary-output")
        .arg(&command)
        .output()?;
    writer_checks::require(result.status.success(), format_args!("{result:?}"))?;
    let record: serde_json::Value = serde_json::from_slice(&fs::read(summary)?)?;
    let core: serde_json::Value = serde_json::from_slice(&fs::read(command)?)?;
    let actual = root.to_str().ok_or("expected a UTF-8 fixture")?;
    for (pointer, expected) in [
        ("/inventory/root", actual),
        ("/mutation_receipt/repo_root", actual),
        (
            "/output/path",
            policy.to_str().ok_or("expected a UTF-8 candidate path")?,
        ),
    ] {
        let observed = record
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("missing string at {pointer}"))?;
        writer_checks::equal(observed, expected, pointer)?;
    }
    for pointer in [
        "/mutation_receipt/next_commands/0",
        "/closeout/next_queues/0/command",
    ] {
        let field = record
            .pointer(pointer)
            .and_then(serde_json::Value::as_str)
            .ok_or(pointer)?;
        writer_checks::require(field.contains(actual), format_args!("{pointer} = {field}"))?;
    }
    let args = core
        .pointer("/primary_action/args")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing action arguments")?;
    writer_checks::equal(
        &args.last().and_then(serde_json::Value::as_str),
        &Some(actual),
        "replay root argument",
    )?;
    let replay = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(&other)
        .args(
            args.iter()
                .map(|arg| arg.as_str().ok_or("invalid argv"))
                .collect::<Result<Vec<_>, _>>()?,
        )
        .args(["--format", "json"])
        .output()?;
    writer_checks::require(replay.status.success(), format_args!("{replay:?}"))?;
    writer_checks::require(
        String::from_utf8(replay.stdout)?.contains("new-entry"),
        "replay omitted the migrated entry",
    )?;
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn migrate_refuses_lossy_selectors_before_replacing_the_candidate()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::ffi::OsStrExt;
    let work = TempRoot::new("migrate-utf8")?;
    let bad = work.0.join(std::ffi::OsStr::from_bytes(b"wrong\xff-name"));
    let decoy = work.0.join("wrong\u{fffd}-name");
    let good = work.0.join("source");
    let alias = work.0.join("alias");
    for dir in [&bad, &decoy, &good] {
        fs::create_dir(dir)?;
        fs::write(dir.join("input.toml"), migration_input())?;
        fs::write(dir.join("draft.toml"), "policy = \"cargo-allow\"\n")?;
        git_init(dir);
    }
    std::os::unix::fs::symlink(&bad, &alias)?;
    for (source, dest, selector) in [
        (&bad, &good, "--root"),
        (&good, &bad, "--output"),
        (&good, &alias, "--output"),
    ] {
        let policy = dest.join("draft.toml");
        let result = isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(&work.0)
            .args(["migrate", "--from"])
            .arg(source.join("input.toml"))
            .args(["--force", "--out"])
            .arg(&policy)
            .args([
                "--summary-format",
                "json",
                "--summary-output",
                "summary.json",
            ])
            .output()?;
        writer_checks::equal(&result.status.code(), &Some(2), format_args!("{result:?}"))?;
        let message = String::from_utf8_lossy(&result.stderr);
        writer_checks::require(
            message.contains("UTF-8") && message.contains(selector),
            format_args!("{message}"),
        )?;
        writer_checks::require(
            !work.0.join("summary.json").exists(),
            "unexpected summary.json in work checkout",
        )?;
        writer_checks::require(
            !policy.with_extension("toml.bak").exists(),
            "unexpected backup of policy",
        )?;
        for dir in [&bad, &decoy, &good] {
            writer_checks::equal(
                &fs::read_to_string(dir.join("draft.toml"))?,
                &"policy = \"cargo-allow\"\n",
                "contents of draft.toml",
            )?;
        }
    }
    Ok(())
}

fn migration_input() -> &'static str {
    r#"policy = "cargo-allow"
owner = "review"
status = "active"

[[allow]]
id = "new-entry"
kind = "non_rust_file"
family = "documentation"
path = "new.md"
owner = "docs"
classification = "reviewed_documentation"
reason = "Documentation owned by the release team."
created = "2026-06-02"
review_after = "2026-11-01"
evidence = ["doc:new.md"]

[allow.selector]
ast_kind = "tracked_file"
symbol = "new.md"
target_fingerprint = "md"
"#
}
