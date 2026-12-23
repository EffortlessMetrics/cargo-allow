#[path = "support/isolated_command.rs"]
mod isolated_command;
#[path = "support/writer_checks.rs"]
mod writer_checks;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[test]
fn concurrent_adds_reload_policy_under_the_mutation_lock() -> Result<(), Box<dyn std::error::Error>>
{
    let root = tracked_fixture()?;
    let first = add_command(&root, "src/a.rs").arg("--update").spawn()?;
    let second = add_command(&root, "src/b.rs").arg("--update").spawn()?;
    let results = [first.wait_with_output()?, second.wait_with_output()?];
    for output in results {
        writer_checks::require(output.status.success(), format_args!("{output:?}"))?;
    }
    let policy = fs::read_to_string(root.path().join("policy/allow.toml"))?;
    for name in ["src/a.rs", "src/b.rs"] {
        writer_checks::require(
            policy.contains(&format!("glob = \"{name}\"")),
            format_args!("{policy}"),
        )?;
    }
    Ok(())
}

#[test]
fn concurrent_forced_writes_preserve_the_original_recovery_copy()
-> Result<(), Box<dyn std::error::Error>> {
    let root = tracked_fixture()?;
    let path = root.path().join("policy/allow.toml");
    let force = |name| {
        add_command(&root, name)
            .arg("--write")
            .arg(&path)
            .arg("--force")
            .spawn()
    };
    let first = force("src/a.rs")?;
    let second = force("src/b.rs")?;
    let results = [first.wait_with_output()?, second.wait_with_output()?];
    let policy = fs::read_to_string(&path)?;
    writer_checks::equal(
        &fs::read_to_string(path.with_extension("toml.bak"))?,
        &base_policy(),
        "recovery copy",
    )?;
    writer_checks::equal(
        &results.iter().filter(|r| r.status.success()).count(),
        &1,
        format_args!("{results:?}"),
    )?;
    for (name, result) in ["src/a.rs", "src/b.rs"].into_iter().zip(results) {
        writer_checks::equal(
            &policy.contains(&format!("glob = \"{name}\"")),
            &result.status.success(),
            "policy.contains(&format!(\"glob = \\\"{name}\\\"\"))",
        )?;
        if !result.status.success() {
            let message = String::from_utf8(result.stderr)?;
            writer_checks::equal(&result.status.code(), &Some(2), format_args!("{message}"))?;
            writer_checks::require(
                message.contains("backup") && message.contains("already exists"),
                format_args!("{message}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn distinct_candidates_cannot_claim_the_same_backup() -> Result<(), Box<dyn std::error::Error>> {
    check_backup_names("out.toml")?;
    check_backup_names("Out.toml")
}

fn check_backup_names(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let root = tracked_fixture()?;
    // Leave enough input to exercise concurrent line-ending detection.
    let a = (root.path().join(name), "# alpha\n".repeat(65_536));
    let b = (root.path().join("out.cfg"), "# bravo\n".repeat(65_536));
    for (path, data) in [&a, &b] {
        fs::write(path, data)?;
    }
    let shared = root.path().join("out.toml").try_exists()?;
    let force = |path: &Path| {
        add_command(&root, "src/a.rs")
            .arg("--write")
            .arg(path)
            .arg("--force")
            .spawn()
    };
    let first = force(&a.0)?;
    let second = force(&b.0)?;
    let first = first.wait_with_output()?;
    let second = second.wait_with_output()?;
    if !shared {
        if !first.status.success() || !second.status.success() {
            return Err("independent backups should both succeed".into());
        }
        for (path, data) in [a, b] {
            if fs::read_to_string(path.with_extension("toml.bak"))? != data {
                return Err("an independent recovery copy changed".into());
            }
        }
        return Ok(());
    }
    let ((winner, original), (other, untouched), rejected) =
        match (first.status.code(), second.status.code()) {
            (Some(0), Some(2)) => (a, b, second),
            (Some(2), Some(0)) => (b, a, first),
            statuses => return Err(format!("unexpected candidate results {statuses:?}").into()),
        };
    let message = String::from_utf8_lossy(&rejected.stderr);
    if !message.contains("backup") || !message.contains("already exists") {
        return Err(format!("unexpected refusal: {message}").into());
    }
    if fs::read_to_string(winner.with_extension("toml.bak"))? != original
        || fs::read_to_string(other)? != untouched
        || !fs::read_to_string(winner)?.contains("glob = \"src/a.rs\"")
    {
        return Err("candidate replacement or recovery bytes did not match the winner".into());
    }
    Ok(())
}

#[test]
fn identical_labels_reserve_disjoint_roots() -> Result<(), Box<dyn std::error::Error>> {
    let first = TempRoot::new("duplicate")?;
    let second = TempRoot::new("duplicate")?;
    writer_checks::require(
        first.path() != second.path(),
        "concurrent fixtures shared a directory",
    )?;
    drop(second);
    writer_checks::require(
        first.path().is_dir(),
        "releasing the second fixture removed the first",
    )?;
    Ok(())
}

fn tracked_fixture() -> Result<TempRoot, Box<dyn std::error::Error>> {
    let root = TempRoot::new("concurrent-add")?;
    fs::create_dir_all(root.path().join("src"))?;
    fs::create_dir_all(root.path().join("policy"))?;
    fs::write(
        root.path().join("src/a.rs"),
        "pub fn a() -> u32 { let value: Option<u32> = None; value.unwrap() }\n",
    )?;
    fs::write(
        root.path().join("src/b.rs"),
        "pub fn b() -> u32 { let value: Option<u32> = None; value.unwrap() }\n",
    )?;
    fs::write(root.path().join("policy/allow.toml"), base_policy())?;
    let git_init = isolated_command::isolated("git")
        .arg("init")
        .arg("--quiet")
        .current_dir(root.path())
        .status()?;
    if !git_init.success() {
        return Err("git init failed".into());
    }
    let git_add = isolated_command::isolated("git")
        .args(["add", "src", "policy/allow.toml"])
        .current_dir(root.path())
        .status()?;
    if !git_add.success() {
        return Err("git add failed".into());
    }

    Ok(root)
}

fn add_command(root: &TempRoot, glob: &str) -> Command {
    let mut command = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"));
    command
        .arg("add")
        .arg("--root")
        .arg(root.path())
        .arg("--config")
        .arg("policy/allow.toml")
        .arg("--kind")
        .arg("panic")
        .arg("--family")
        .arg("unwrap")
        .arg("--callee")
        .arg("unwrap")
        .arg("--glob")
        .arg(glob)
        .arg("--owner")
        .arg("concurrency-test")
        .arg("--reason")
        .arg("concurrent mutation regression")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn base_policy() -> &'static str {
    r#"schema_version = "0.1"
policy = "cargo-allow"
owner = "core"
status = "active"

[workspace]
root = "."
inventory = "git-tracked"
default_mode = "no-new"
ignored = ["policy/**"]
generated = ["target/**"]

[requirements]
owner_required = true
reason_required = true
classification_required = true
evidence_required = false
expires_or_review_after_required = true
allow_bare_allow_attributes = false
lint_policy_id_required = false
stale_entries_fail = false

[[allow]]
id = "allow-policy"
kind = "non_rust_file"
family = "configuration"
glob = "policy/*.toml"
owner = "core"
classification = "fixture"
reason = "policy files"
created = "2026-01-01"
review_after = "2026-12-01"

[allow.selector]
ast_kind = "tracked_file"
target_fingerprint = "toml"
glob = "policy/*.toml"
"#
}

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> std::io::Result<Self> {
        // Concurrent tests can share a clock tick. Only remove a root we created.
        let parent = std::env::temp_dir();
        for slot in 0..128 {
            let path = parent.join(format!("cargo-allow-{label}-{}-{slot}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "no free concurrent mutation fixture directory",
        ))
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}
