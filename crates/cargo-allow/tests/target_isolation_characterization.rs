//! Characterize shared `CARGO_TARGET_DIR` executable staleness across Git worktrees (#4224).
//!
//! This is a controlled reproduction fixture for #4180 — it records what Cargo
//! builds and what a shared-target executable actually runs when two worktrees
//! serialize through one target directory, including the older-source-mtime case.

#![cfg(not(miri))]

#[path = "support/isolated_command.rs"]
mod isolated_command;
#[path = "support/writer_checks.rs"]
mod writer_checks;

use allow_core::sha256_v1_bytes;
use isolated_command::isolated;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const ARTIFACT_SCHEMA: &str = "cargo-allow.target-isolation-characterization.v1";
const BIN_NAME: &str = "fixture_identity_bin";

#[test]
fn characterize_shared_target_worktree_executable_identity()
-> Result<(), Box<dyn std::error::Error>> {
    if require_command("git").is_err() || require_command("cargo").is_err() {
        eprintln!("target_isolation_characterization: git or cargo unavailable; not run");
        return Err("git or cargo unavailable (not run)".into());
    }

    let mut scratch = ScratchGuard::new()?;
    let artifact_path = scratch.root.join("target-isolation-characterization.json");

    let repo = scratch.root.join("repo");
    let worktree_b = scratch.worktree_b.clone();
    let shared_target_ba = scratch.root.join("shared-target-b-then-a");
    let shared_target_ab = scratch.root.join("shared-target-a-then-b");
    let reference_target_a = scratch.root.join("reference-target-a");
    let reference_target_b = scratch.root.join("reference-target-b");
    let cargo_home = scratch.root.join("cargo-home");
    fs::create_dir_all(&cargo_home)?;

    init_fixture_repository(&repo)?;
    git_worktree_add(&repo, &worktree_b)?;
    scratch.mark_worktree_registered();

    write_worktree_sources(&repo, "FIXTURE_LABEL_A")?;
    write_worktree_sources(&worktree_b, "FIXTURE_LABEL_B")?;

    let ref_a = reference_build(
        &repo,
        &reference_target_a,
        &cargo_home,
        "reference_build_a",
        "FIXTURE_LABEL_A",
    )?;
    let ref_b = reference_build(
        &worktree_b,
        &reference_target_b,
        &cargo_home,
        "reference_build_b",
        "FIXTURE_LABEL_B",
    )?;

    writer_checks::equal(
        &ref_a.json.get("stdout_on_run").and_then(Value::as_str),
        &Some("FIXTURE_LABEL_A"),
        "reference A stdout must print its worktree label",
    )
    .map_err(|err| -> Box<dyn std::error::Error> { err.into() })?;
    writer_checks::equal(
        &ref_b.json.get("stdout_on_run").and_then(Value::as_str),
        &Some("FIXTURE_LABEL_B"),
        "reference B stdout must print its worktree label",
    )
    .map_err(|err| -> Box<dyn std::error::Error> { err.into() })?;
    writer_checks::require(
        ref_a.executable_digest != ref_b.executable_digest
            || ref_a.json.get("stdout_on_run") != ref_b.json.get("stdout_on_run"),
        "reference A and B must be distinguishable by digest or stdout",
    )
    .map_err(|err| -> Box<dyn std::error::Error> { err.into() })?;

    let mut invocations = Vec::new();
    invocations.push(ref_a.json.clone());
    invocations.push(ref_b.json.clone());

    let scenario_b_then_a = run_switch_scenario(
        ScenarioRequest {
            id: "build_b_then_a_with_older_a_source",
            first_workdir: worktree_b.clone(),
            first_label: "FIXTURE_LABEL_B",
            second_workdir: repo.clone(),
            second_label: "FIXTURE_LABEL_A",
            shared_target: shared_target_ba,
            reference: ref_a,
        },
        &cargo_home,
        &mut invocations,
    )?;

    let scenario_a_then_b = run_switch_scenario(
        ScenarioRequest {
            id: "build_a_then_b_with_older_b_source",
            first_workdir: repo.clone(),
            first_label: "FIXTURE_LABEL_A",
            second_workdir: worktree_b.clone(),
            second_label: "FIXTURE_LABEL_B",
            shared_target: shared_target_ab,
            reference: ref_b,
        },
        &cargo_home,
        &mut invocations,
    )?;

    let artifact = json!({
        "schema": ARTIFACT_SCHEMA,
        "platform": platform_label(),
        "platform_family": if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "unix-macos" } else { "unix" },
        "toolchain": toolchain_label(),
        "profile": "dev",
        "invocations": invocations,
        "scenarios": [scenario_b_then_a, scenario_a_then_b],
    });

    let pretty = serde_json::to_string_pretty(&artifact)?;
    fs::write(&artifact_path, &pretty)?;

    let durable = durable_artifact_path();
    if let Some(parent) = durable.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&durable, &pretty)?;

    println!("target_isolation_characterization artifact:\n{pretty}");
    eprintln!(
        "target_isolation_characterization durable copy: {}",
        durable.display()
    );

    assert_stanza(&artifact, "schema", ARTIFACT_SCHEMA);
    writer_checks::equal(
        &artifact
            .get("invocations")
            .and_then(Value::as_array)
            .map(Vec::len),
        &Some(invocations.len()),
        "artifact invocation count",
    )
    .map_err(|err| -> Box<dyn std::error::Error> { err.into() })?;

    for scenario in artifact
        .get("scenarios")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        for key in [
            "id",
            "staleness_observed",
            "executable_digest_matches_reference",
            "stdout_matches_expected_label",
            "shared_executable_path",
        ] {
            writer_checks::require(
                scenario.get(key).is_some(),
                format!("scenario missing `{key}`: {scenario}"),
            )
            .map_err(|err| -> Box<dyn std::error::Error> { err.into() })?;
        }
    }

    Ok(())
}

struct ScratchGuard {
    root: PathBuf,
    worktree_b: PathBuf,
    repo: PathBuf,
    worktree_registered: bool,
}

impl ScratchGuard {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let root = scratch_root()?;
        Ok(Self {
            repo: root.join("repo"),
            worktree_b: root.join("worktree-b"),
            worktree_registered: false,
            root,
        })
    }

    fn mark_worktree_registered(&mut self) {
        self.worktree_registered = true;
    }
}

impl Drop for ScratchGuard {
    fn drop(&mut self) {
        if self.worktree_registered {
            let _ = git_worktree_remove(&self.repo, &self.worktree_b);
        }
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn durable_artifact_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/cargo-allow/target-isolation-characterization.json")
}

struct ScenarioRequest {
    id: &'static str,
    first_workdir: PathBuf,
    first_label: &'static str,
    second_workdir: PathBuf,
    second_label: &'static str,
    shared_target: PathBuf,
    reference: InvocationRecord,
}

fn run_switch_scenario(
    request: ScenarioRequest,
    cargo_home: &Path,
    invocations: &mut Vec<Value>,
) -> Result<Value, Box<dyn std::error::Error>> {
    fs::create_dir_all(&request.shared_target)?;

    let older = SystemTime::now()
        .checked_sub(Duration::from_secs(7200))
        .ok_or("older timestamp underflow")?;
    let newer = SystemTime::now();

    set_source_mtime(&request.second_workdir, older)?;
    set_source_mtime(&request.first_workdir, newer)?;

    let touch_order = vec![
        touch_record(&request.second_workdir, "older_before_first_build")?,
        touch_record(&request.first_workdir, "newer_before_first_build")?,
    ];

    let first_build = cargo_build_record(
        &request.first_workdir,
        &request.shared_target,
        cargo_home,
        format!("{}:first_build", request.id),
        request.first_label,
        Some(touch_order.clone()),
    )?;
    invocations.push(first_build.clone());

    set_source_mtime(&request.second_workdir, older)?;
    let touch_before_second = touch_record(&request.second_workdir, "older_before_second_build")?;
    let touch_order_second = [touch_order, vec![touch_before_second.clone()]].concat();

    let second_build = cargo_build_record(
        &request.second_workdir,
        &request.shared_target,
        cargo_home,
        format!("{}:second_build", request.id),
        request.second_label,
        Some(touch_order_second),
    )?;
    invocations.push(second_build.clone());

    let exe = shared_executable_path(&request.shared_target)?;
    let executable_digest = digest_file(&exe)?;
    let stdout_on_run = run_binary_capture(&exe)?;

    let stdout_matches_expected_label = stdout_on_run.trim() == request.second_label;
    let executable_digest_matches_reference =
        executable_digest == request.reference.executable_digest;

    let staleness_observed = !stdout_matches_expected_label || !executable_digest_matches_reference;

    Ok(json!({
        "id": request.id,
        "shared_executable_path": exe.to_string_lossy(),
        "touch_order": second_build
            .get("touch_order")
            .cloned()
            .unwrap_or(Value::Null),
        "expected_label": request.second_label,
        "stdout_on_run": stdout_on_run.trim(),
        "executable_digest": executable_digest,
        "reference_executable_digest": request.reference.executable_digest,
        "stdout_matches_expected_label": stdout_matches_expected_label,
        "executable_digest_matches_reference": executable_digest_matches_reference,
        "staleness_observed": staleness_observed,
        "first_build": first_build,
        "second_build": second_build,
    }))
}

#[derive(Clone)]
struct InvocationRecord {
    json: Value,
    executable_digest: String,
}

fn reference_build(
    workdir: &Path,
    target_dir: &Path,
    cargo_home: &Path,
    phase: &str,
    expected_label: &str,
) -> Result<InvocationRecord, Box<dyn std::error::Error>> {
    fs::create_dir_all(target_dir)?;
    let record = cargo_build_record(
        workdir,
        target_dir,
        cargo_home,
        phase.to_string(),
        expected_label,
        None,
    )?;
    let stdout = record
        .get("stdout_on_run")
        .and_then(Value::as_str)
        .ok_or("reference build missing stdout_on_run")?;
    writer_checks::equal(
        &Some(stdout),
        &Some(expected_label),
        format!("{phase} stdout must match expected label"),
    )
    .map_err(|err| -> Box<dyn std::error::Error> { err.into() })?;
    let digest = record
        .get("executable_digest")
        .and_then(Value::as_str)
        .ok_or("reference build missing executable_digest")?
        .to_string();
    Ok(InvocationRecord {
        json: record.clone(),
        executable_digest: digest,
    })
}

fn cargo_build_record(
    workdir: &Path,
    target_dir: &Path,
    cargo_home: &Path,
    phase: String,
    expected_label: &str,
    touch_order: Option<Vec<Value>>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let build_command = vec![
        "cargo".to_string(),
        "build".to_string(),
        "--quiet".to_string(),
        "--bin".to_string(),
        BIN_NAME.to_string(),
    ];
    let output = cargo_command(workdir, target_dir, cargo_home)
        .args(["build", "--quiet", "--bin", BIN_NAME])
        .output()?;
    require_success(&output, "cargo build")?;

    let exe = shared_executable_path(target_dir)?;
    let executable_digest = digest_file(&exe)?;
    let stdout_on_run = run_binary_capture(&exe)?;
    let source_tree = source_tree_record(workdir)?;

    Ok(json!({
        "phase": phase,
        "build_command": build_command,
        "workdir": workdir.to_string_lossy(),
        "expected_label": expected_label,
        "source_tree": source_tree,
        "toolchain_profile": "dev",
        "cargo_target_dir": target_dir.to_string_lossy(),
        "touch_order": touch_order,
        "executable_path": exe.to_string_lossy(),
        "executable_digest": executable_digest,
        "stdout_on_run": stdout_on_run.trim(),
        "cargo_build_succeeded": output.status.success(),
    }))
}

fn source_tree_record(workdir: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    let main_rs = workdir.join("src/main.rs");
    let mut files = BTreeMap::new();
    files.insert("src/main.rs".to_string(), digest_file(&main_rs)?);
    Ok(json!({
        "source_identity_note": "Per-worktree label is carried in uncommitted src/main.rs; source_file_digests discriminate selected source bytes.",
        "source_file_digests": files,
    }))
}

fn shared_executable_path(target_dir: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let mut path = target_dir.join("debug").join(BIN_NAME);
    if cfg!(windows) {
        path.set_extension("exe");
    }
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!("shared executable missing: {}", path.display()).into())
    }
}

fn run_binary_capture(exe: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let output = Command::new(exe).output()?;
    require_success(&output, "fixture binary run")?;
    Ok(String::from_utf8(output.stdout)?)
}

fn digest_file(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    let bytes = fs::read(path)?;
    Ok(sha256_v1_bytes(&bytes))
}

fn cargo_command(workdir: &Path, target_dir: &Path, cargo_home: &Path) -> Command {
    let mut command = isolated("cargo");
    command
        .current_dir(workdir)
        .env("CARGO_HOME", cargo_home)
        .env("CARGO_TARGET_DIR", target_dir)
        .env("CARGO_NET_OFFLINE", "1");
    command
}

fn init_fixture_repository(repo: &Path) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(repo)?;
    git(repo, &["-c", "init.defaultBranch=main", "init"])?;
    write_worktree_sources(repo, "FIXTURE_LABEL_A")?;
    git(repo, &["add", "."])?;
    git(
        repo,
        &[
            "-c",
            "user.email=fixture@example.com",
            "-c",
            "user.name=fixture",
            "commit",
            "-m",
            "fixture seed",
        ],
    )?;
    Ok(())
}

fn write_worktree_sources(workdir: &Path, label: &str) -> Result<(), Box<dyn std::error::Error>> {
    fs::create_dir_all(workdir.join("src"))?;
    fs::write(
        workdir.join("Cargo.toml"),
        r#"[package]
name = "fixture_identity_bin"
version = "0.1.0"
edition = "2021"

[[bin]]
name = "fixture_identity_bin"
path = "src/main.rs"
"#,
    )?;
    fs::write(
        workdir.join("src/main.rs"),
        format!("fn main() {{\n    println!(\"{label}\");\n}}\n"),
    )?;
    Ok(())
}

fn set_source_mtime(workdir: &Path, when: SystemTime) -> Result<(), Box<dyn std::error::Error>> {
    let path = workdir.join("src/main.rs");
    let file = fs::OpenOptions::new().write(true).open(&path)?;
    file.set_modified(when)?;
    Ok(())
}

fn touch_record(workdir: &Path, stage: &str) -> Result<Value, Box<dyn std::error::Error>> {
    let main = workdir.join("src/main.rs");
    let modified = fs::metadata(&main)?.modified()?;
    Ok(json!({
        "stage": stage,
        "path": main.to_string_lossy(),
        "mtime_unix_secs": system_time_secs(modified),
    }))
}

fn system_time_secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn git_worktree_add(repo: &Path, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let status = isolated("git")
        .arg("-C")
        .arg(repo)
        .arg("worktree")
        .arg("add")
        .arg("-b")
        .arg("fixture-b")
        .arg(path)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("git worktree add failed with {status}").into())
    }
}

fn git_worktree_remove(repo: &Path, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let status = isolated("git")
        .arg("-C")
        .arg(repo)
        .arg("worktree")
        .arg("remove")
        .arg("--force")
        .arg(path)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("git worktree remove failed with {status}").into())
    }
}

fn git(repo: &Path, args: &[&str]) -> Result<(), Box<dyn std::error::Error>> {
    let status = isolated("git").arg("-C").arg(repo).args(args).status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("git {:?} failed with {status}", args).into())
    }
}

fn require_success(output: &Output, what: &str) -> Result<(), Box<dyn std::error::Error>> {
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{what} failed: status={} stderr=`{}` stdout=`{}`",
            output.status,
            String::from_utf8_lossy(&output.stderr),
            String::from_utf8_lossy(&output.stdout)
        )
        .into())
    }
}

fn require_command(name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let status = Command::new(name).arg("--version").status();
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("{name} returned {status}").into()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            Err(format!("{name} unavailable").into())
        }
        Err(err) => Err(err.into()),
    }
}

fn scratch_root() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let root = std::env::temp_dir().join(format!(
        "cargo-allow-target-isolation-{}-{}",
        std::process::id(),
        scratch_counter()
    ));
    fs::create_dir_all(&root)?;
    Ok(root)
}

fn scratch_counter() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    COUNTER.fetch_add(1, Ordering::Relaxed)
}

fn platform_label() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "linux") {
        "linux"
    } else {
        "other"
    }
}

fn toolchain_label() -> &'static str {
    // Host rustc is not queried at runtime: cargo-allow product sources must not
    // spawn compiler tooling (see `source_tree_invariant`). The integration test
    // binary was built by whatever host toolchain `cargo test` selected; record the
    // workspace MSRV floor and rely on CI job metadata for exact host semver.
    const LABEL: &str = concat!(
        "compile-time capture; workspace-msrv=",
        env!("CARGO_PKG_RUST_VERSION"),
        "; host rustc not executed"
    );
    LABEL
}

fn assert_stanza(value: &Value, key: &str, expected: &str) {
    writer_checks::equal(
        &value.get(key).and_then(Value::as_str),
        &Some(expected),
        format!("artifact key `{key}` must match fixture schema id"),
    )
    .unwrap_or_else(|err| std::panic::panic_any(err));
}
