//! Keep disposable Git fixtures independent of a caller's repository selection.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

pub use crate::isolated_command::{isolate_repository, isolated};

pub(crate) struct Canary(PathBuf);

impl Canary {
    pub(crate) const ATTEMPTS: usize = 128;

    pub(crate) fn new() -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        Self::reserve(&std::env::temp_dir(), &NEXT)
    }

    pub(crate) fn reserve(parent: &Path, sequence: &AtomicUsize) -> io::Result<Self> {
        for _ in 0..Self::ATTEMPTS {
            let id = sequence.fetch_add(1, Ordering::Relaxed);
            let root = parent.join(format!(
                "cargo-allow-git-environment-canary-{}-{id}",
                std::process::id()
            ));
            // Only a successful exclusive create gives Drop ownership of this path.
            match fs::create_dir(&root) {
                Ok(()) => return Ok(Self(root)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "exhausted Git canary directory candidates",
        ))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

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
    let canary = Canary::new().map_err(|error| error.to_string())?;
    let root = canary.path();
    fs::create_dir(root.join("src")).map_err(|error| error.to_string())?;
    for path in ["src/subject.rs", "src/lib.rs"] {
        fs::write(root.join(path), b"// external index canary\n")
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
            .arg(root)
            .args(&args);
        let output = command.output().map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "canary git {args:?}: {}",
                String::from_utf8_lossy(&output.stderr),
            ));
        }
    }
    let git_dir = root.join(".git");
    let index = git_dir.join("index");
    // An invalid boolean makes inherited commit settings fail deterministically
    // without invoking a contributor's signing tool.
    let global = root.join("global.gitconfig");
    let config = b"[commit]\n    gpgSign = invalid-fixture-value\n";
    fs::write(&global, config).map_err(|error| error.to_string())?;
    let snapshot = || -> Result<_, String> {
        // HEAD is normally symbolic. A commit can move its branch without
        // changing the HEAD file or the final contents of the index.
        let git = |args: &[&str]| -> Result<_, String> {
            let output = isolated("git")
                .current_dir(root)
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
            read(root.join("src/lib.rs"))?,
            read(root.join("src/subject.rs"))?,
            root.join("policy")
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
                    .env("GIT_WORK_TREE", root)
                    .env("GIT_COMMON_DIR", &git_dir)
                    .env("GIT_CONFIG", git_dir.join("config"))
                    .env("GIT_CONFIG_GLOBAL", &global)
                    .env("GIT_OBJECT_DIRECTORY", git_dir.join("objects"))
                    .env("GIT_ALTERNATE_OBJECT_DIRECTORIES", git_dir.join("objects"))
                    .env("CARGO_ALLOW_ROOT", root)
                    .env("CARGO_ALLOW_CONFIG", root.join("foreign.toml"))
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
