//! #4817 end-to-end negative control.
//!
//! The compat read path tolerates unmapped non-Rust entry fields, but
//! `migrate --repo-policy` is a write path: it expands current findings and
//! must still refuse an entry whose field the canonical shape would drop.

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
    let incoming = r#"policy = "cargo-allow"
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
"#;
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
        assert!(!refused.status.success(), "{refused:?}");
        assert_eq!(fs::read(&policy)?, old.as_bytes());
        assert_eq!(fs::read_to_string(&input)?, conflict);
        assert!(!root.join("summary.json").exists());
    }
    fs::write(&input, incoming)?;
    let applied = run()?;
    assert!(applied.status.success(), "{applied:?}");
    let updated = fs::read_to_string(&policy)?;
    assert!(updated.starts_with(&old));
    assert!(!updated.replace("\r\n", "").contains('\n'));
    assert_eq!(allow_policy::parse_policy(&updated)?.allow.len(), 2);
    let summary: serde_json::Value = serde_json::from_slice(&fs::read(root.join("summary.json"))?)?;
    assert_eq!(
        summary.pointer("/mutation_receipt/changed_allow_ids"),
        Some(&serde_json::json!(["new-entry"]))
    );
    assert_eq!(fs::read_to_string(&input)?, incoming);
    assert!(!policy.with_extension("toml.bak").exists());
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
        assert_eq!(result.status.code(), Some(2), "{args:?}: {result:?}");
        assert_eq!(fs::read_to_string(&source)?, "policy = \"cargo-allow\"\n");
        assert_eq!(
            fs::read_to_string(&legacy)?,
            non_rust_policy_with_language()
        );
        assert_eq!(fs::read(&output)?, b"old candidate");
        assert!(!backup.exists());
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
    assert!(replaced.status.success(), "{replaced:?}");
    assert_eq!(fs::read(&backup)?, b"old candidate");
    let first = fs::read(&output)?;
    let blocked = force()?;
    assert!(!blocked.status.success());
    assert_eq!(fs::read(&backup)?, b"old candidate");
    assert_eq!(fs::read(&output)?, first);
    Ok(())
}
