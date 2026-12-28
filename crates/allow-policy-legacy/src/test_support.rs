use super::*;
use allow_core::Lifecycle;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) use crate::test_findings::*;
pub(super) use crate::test_fixture_text::*;

pub(super) fn assert_current_baseline_window(lifecycle: &Lifecycle) {
    let created = lifecycle
        .created
        .as_deref()
        .and_then(SimpleDate::parse)
        .unwrap_or_else(|| std::panic::panic_any("baseline should have valid created date"));
    let expires = lifecycle
        .expires
        .as_deref()
        .and_then(SimpleDate::parse)
        .unwrap_or_else(|| std::panic::panic_any("baseline should have valid expires date"));
    let today = SimpleDate::today_utc_approx();

    assert!(
        today.add_days(-1) <= created && created <= today.add_days(1),
        "baseline created date should track the current UTC day"
    );
    assert_eq!(created.days_until(expires), BASELINE_DEBT_DEFAULT_DAYS);
}

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

pub(super) fn policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("non-rust-allowlist.toml");
    fs::write(&path, policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn non_rust_policy_with_entry(entry: &str) -> FixturePath {
    let path = fixture_dir().file("non-rust-allowlist.toml");
    let text = format!(
        r#"schema_version = 1
policy = "non-rust-allowlist"
owner = "EffortlessMetrics"
status = "advisory"

[[allow]]
{entry}
"#
    );
    fs::write(&path, text)
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn generated_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("generated-allowlist.toml");
    fs::write(&path, generated_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn no_panic_baseline_fixture_path() -> FixturePath {
    let path = fixture_dir().file("no-panic-baseline.toml");
    fs::write(&path, no_panic_baseline_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn no_panic_allowlist_fixture_path() -> FixturePath {
    let path = fixture_dir().file("no-panic-allowlist.toml");
    fs::write(&path, no_panic_allowlist_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn clippy_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("clippy-exceptions.toml");
    fs::write(&path, clippy_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn unsafe_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("unsafe-allowlist.toml");
    fs::write(&path, unsafe_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn executable_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("executable-allowlist.toml");
    fs::write(&path, executable_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn workflow_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("workflow-allowlist.toml");
    fs::write(&path, workflow_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn dependency_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("dependency-surface-allowlist.toml");
    fs::write(&path, dependency_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn process_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("process-allowlist.toml");
    fs::write(&path, process_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn malformed_process_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("process-allowlist.toml");
    fs::write(
        &path,
        r#"schema_version = 1
policy = "process-allowlist"
owner = "EffortlessMetrics"
status = "advisory"

[[allow]]
id = "proc-missing"
binary = "cargo"
argv_shape = ["install", "cargo-deny", "--locked"]
owner = "release/ci"
reason = "Intentionally incomplete fixture."
created = "2026-05-09"
"#,
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn network_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("network-allowlist.toml");
    fs::write(&path, network_policy_fixture_text())
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn malformed_network_policy_fixture_path() -> FixturePath {
    let path = fixture_dir().file("network-allowlist.toml");
    fs::write(
        &path,
        r#"schema_version = 1
policy = "network-allowlist"
owner = "EffortlessMetrics"
status = "advisory"

[[allow]]
id = "net-missing"
destination = "crates.io"
lane = "build"
owner = "release"
reason = "Intentionally incomplete fixture."
created = "2026-05-09"
"#,
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("fixture write: {err}")));
    path
}

pub(super) fn generated_fixture_root() -> FixturePath {
    let dir = fixture_dir();
    fs::write(
            dir.join(".gitattributes"),
            "# generated files\npolicy/no-panic-baseline.toml text linguist-generated=true\nREADME.md text\n",
        )
        .unwrap_or_else(|err| std::panic::panic_any(format!("gitattributes write: {err}")));
    dir
}

pub(super) fn workflow_fixture_root() -> FixturePath {
    let dir = fixture_dir();
    let workflows = dir.join(".github").join("workflows");
    fs::create_dir_all(&workflows)
        .unwrap_or_else(|err| std::panic::panic_any(format!("workflow dir: {err}")));
    fs::write(
            workflows.join("ci.yml"),
            "name: ci\njobs:\n  test:\n    steps:\n      - uses: actions/checkout@v6.0.2\n      - uses: Swatinem/rust-cache@v2 # cache\n      # - uses: ignored/comment@v1\n",
        )
        .unwrap_or_else(|err| std::panic::panic_any(format!("workflow write: {err}")));
    dir
}

/// A fixture can expose its directory or one file inside it. Keep the
/// directory alive for as long as the returned path is in use.
pub(super) struct FixturePath {
    root: PathBuf,
    file: Option<PathBuf>,
}

impl FixturePath {
    pub(super) fn file(mut self, name: &str) -> Self {
        self.file = Some(self.root.join(name));
        self
    }
}

impl std::ops::Deref for FixturePath {
    type Target = std::path::Path;

    fn deref(&self) -> &Self::Target {
        self.file.as_deref().unwrap_or(&self.root)
    }
}

impl AsRef<std::path::Path> for FixturePath {
    fn as_ref(&self) -> &std::path::Path {
        self
    }
}

impl Drop for FixturePath {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn reserve(parent: &std::path::Path, sequence: &AtomicUsize) -> std::io::Result<FixturePath> {
    for _ in 0..128 {
        let id = sequence.fetch_add(1, Ordering::Relaxed);
        let root = parent.join(format!(
            "cargo-allow-policy-legacy-{}-{id}",
            std::process::id()
        ));
        match fs::create_dir(&root) {
            Ok(()) => return Ok(FixturePath { root, file: None }),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no free legacy fixture directory",
    ))
}

pub(super) fn fixture_dir() -> FixturePath {
    reserve(&std::env::temp_dir(), &NEXT_FIXTURE)
        .unwrap_or_else(|err| std::panic::panic_any(format!("fixture dir: {err}")))
}

#[test]
fn cleanup_only_removes_the_reserved_legacy_directory() -> std::io::Result<()> {
    let parent = fixture_dir();
    let occupied = parent.join(format!(
        "cargo-allow-policy-legacy-{}-0",
        std::process::id()
    ));
    fs::create_dir(&occupied)?;
    let sentinel = occupied.join("keep");
    fs::write(&sentinel, b"existing")?;
    let owned = {
        let child = reserve(&parent, &AtomicUsize::new(0))?.file("fixture.toml");
        fs::write(&child, b"temporary")?;
        child.root.clone()
    };
    if owned.try_exists()? || fs::read(sentinel)? != b"existing" {
        return Err(std::io::Error::other("legacy fixture ownership mismatch"));
    }
    Ok(())
}
