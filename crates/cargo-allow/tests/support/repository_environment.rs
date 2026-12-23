//! Keep disposable Git fixtures independent of a caller's repository selection.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub use crate::isolated_command::{isolate_repository, isolated};

struct Canary(PathBuf);

impl Drop for Canary {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Run an exact test in a child. A stale name must fail, even though libtest
/// exits successfully when the filter selects zero tests.
pub fn run_fixture_test(
    test_name: &str,
    configure: impl FnOnce(&mut Command),
) -> Result<(), String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut command = Command::new(executable);
    isolate_repository(&mut command);
    command.args(["--exact", test_name, "--color", "never"]);
    configure(&mut command);
    let output = command.output().map_err(|error| error.to_string())?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    // With one worker, Git can print between the libtest name and "ok".
    // Require both the requested name and a passing result. An ignored test
    // also exits successfully and prints its name.
    let label = format!("test {test_name} ... ");
    let named = stdout.lines().any(|line| line.starts_with(&label));
    let passed = stdout
        .lines()
        .any(|line| line.starts_with("test result: ok. 1 passed;"));
    if !output.status.success() || !named || !passed {
        return Err(format!(
            "fixture {test_name} did not pass: {stdout}\n{}",
            String::from_utf8_lossy(&output.stderr),
        ));
    }
    Ok(())
}

/// Re-run an actual fixture test with hostile variables on that child only.
/// The index-only case reproduces `git -C` staging into a foreign index; the
/// full case also redirects the repository, worktree, object store and policy.
pub fn require_isolated_fixture_test(test_name: &str) -> Result<(), String> {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "cargo-allow-git-environment-canary-{}-{unique}",
        std::process::id(),
    ));
    fs::create_dir(&root).map_err(|error| error.to_string())?;
    let canary = Canary(root);
    fs::create_dir(canary.0.join("src")).map_err(|error| error.to_string())?;
    for path in ["src/subject.rs", "src/lib.rs"] {
        fs::write(canary.0.join(path), b"// external index canary\n")
            .map_err(|error| error.to_string())?;
    }
    for args in [
        vec!["init", "-q"],
        vec!["config", "user.name", "cargo-allow canary"],
        vec!["config", "user.email", "canary@example.invalid"],
        vec!["add", "src"],
        vec!["-c", "commit.gpgsign=false", "commit", "-q", "-m", "canary"],
    ] {
        let mut command = isolated("git");
        command
            .args(["-c", "maintenance.auto=false", "-C"])
            .arg(&canary.0)
            .args(&args);
        let output = command.output().map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "canary git {args:?}: {}",
                String::from_utf8_lossy(&output.stderr),
            ));
        }
    }
    let git_dir = canary.0.join(".git");
    let index = git_dir.join("index");
    // An invalid boolean makes inherited commit settings fail deterministically
    // without invoking a contributor's signing tool.
    let global = canary.0.join("global.gitconfig");
    let config = b"[commit]\n    gpgSign = invalid-fixture-value\n";
    fs::write(&global, config).map_err(|error| error.to_string())?;
    let snapshot = || -> Result<_, String> {
        // HEAD is normally symbolic. A commit can move its branch without
        // changing the HEAD file or the final contents of the index.
        let git = |args: &[&str]| -> Result<_, String> {
            let output = isolated("git")
                .current_dir(&canary.0)
                .args(args)
                .output()
                .map_err(|error| error.to_string())?;
            if !output.status.success() {
                return Err(format!(
                    "cannot inspect the canary repository with git {args:?}"
                ));
            }
            Ok(output.stdout)
        };
        let read = |path| fs::read(path).map_err(|error| error.to_string());
        Ok((
            read(index.clone())?,
            read(git_dir.join("HEAD"))?,
            git(&["rev-parse", "--verify", "HEAD"])?,
            git(&[
                "cat-file",
                "--batch-all-objects",
                "--batch-check=%(objectname)",
            ])?,
            read(git_dir.join("config"))?,
            read(global.clone())?,
            read(canary.0.join("src/lib.rs"))?,
            read(canary.0.join("src/subject.rs"))?,
            canary
                .0
                .join("policy")
                .try_exists()
                .map_err(|error| error.to_string())?,
            git_dir
                .join("hooks/pre-commit")
                .try_exists()
                .map_err(|error| error.to_string())?,
        ))
    };
    let before = snapshot()?;
    for index_only in [true, false] {
        let result = run_fixture_test(test_name, |command| {
            command.env("GIT_INDEX_FILE", &index);
            if !index_only {
                command
                    .env("GIT_DIR", &git_dir)
                    .env("GIT_WORK_TREE", &canary.0)
                    .env("GIT_COMMON_DIR", &git_dir)
                    .env("GIT_CONFIG", git_dir.join("config"))
                    .env("GIT_CONFIG_GLOBAL", &global)
                    .env("GIT_OBJECT_DIRECTORY", git_dir.join("objects"))
                    .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", git_dir.join("objects"))
                    .env("CARGO_ALLOW_ROOT", &canary.0)
                    .env("CARGO_ALLOW_CONFIG", canary.0.join("foreign.toml"))
                    .env("CARGO_ALLOW_MODE", "foreign-invalid-mode")
                    .env("CARGO_ALLOW_QUIET", "1");
            }
        });
        if snapshot()? != before {
            return Err(format!(
                "fixture {test_name} changed the external canary (index_only={index_only})"
            ));
        }
        result.map_err(|error| format!("index_only={index_only}: {error}"))?;
    }
    Ok(())
}
