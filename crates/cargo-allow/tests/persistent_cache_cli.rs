#[path = "support/command_root.rs"]
mod command_root;
#[path = "support/fixture_dir.rs"]
mod fixture_dir;
#[path = "support/isolated_command.rs"]
mod isolated_command;

use serde_json::Value;
use std::fs;
use std::path::Path;

fn git(root: &Path, args: &[&str]) -> Result<(), String> {
    // A background maintenance process could outlive the fixture's Git
    // command and keep its files open during inspection or cleanup.
    let output = isolated_command::isolated("git")
        .args(["-c", "maintenance.auto=false"])
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {args:?} failed with {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

fn semantic_receipt(mut receipt: Value) -> Value {
    if let Value::Object(fields) = &mut receipt {
        for key in ["run_id", "started_at"] {
            fields.remove(key);
        }
    }
    receipt
}

fn has_inventory_row(value: &Value, section: &str, field: &str, expected: &str) -> bool {
    value
        .get("source_inventory")
        .and_then(|inventory| inventory.get(section))
        .and_then(Value::as_array)
        .is_some_and(|rows| {
            rows.iter()
                .any(|row| row.get(field).and_then(Value::as_str) == Some(expected))
        })
}

fn has_inventory_count(value: &Value, field: &str, expected: u64) -> bool {
    value
        .get("source_inventory")
        .and_then(|inventory| inventory.get(field))
        .and_then(Value::as_u64)
        == Some(expected)
}

fn has_scanned_source_file(value: &Value, expected: u64) -> bool {
    value
        .get("inventory")
        .and_then(|inventory| inventory.get("files_scanned"))
        .and_then(Value::as_u64)
        == Some(expected)
}

fn has_expected_finding(value: &Value) -> bool {
    value
        .get("findings")
        .and_then(Value::as_array)
        .is_some_and(|findings| {
            findings.iter().any(|finding| {
                finding.get("kind").and_then(Value::as_str) == Some("panic")
                    && finding.get("family").and_then(Value::as_str) == Some("unwrap")
                    && finding.get("path").and_then(Value::as_str) == Some("src/lib.rs")
            })
        })
}

fn cache_fixture() -> Result<fixture_dir::FixtureDir, String> {
    let root = command_root::create("scan-cache").map_err(|error| error.to_string())?;
    let cleanup = fixture_dir::FixtureDir(root);
    fs::create_dir(cleanup.0.join("src")).map_err(|error| error.to_string())?;
    fs::create_dir(cleanup.0.join("policy")).map_err(|error| error.to_string())?;
    fs::write(
        cleanup.0.join("src/lib.rs"),
        "fn known_finding(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .map_err(|error| error.to_string())?;
    fs::write(
        cleanup.0.join("policy/allow.toml"),
        "schema_version = 1\n\n[workspace]\nignored = []\ngenerated = []\n",
    )
    .map_err(|error| error.to_string())?;
    git(&cleanup.0, &["init"])?;
    git(
        &cleanup.0,
        &["config", "user.email", "cargo-allow@example.invalid"],
    )?;
    git(&cleanup.0, &["config", "user.name", "cargo-allow test"])?;
    git(&cleanup.0, &["add", "--all"])?;
    git(&cleanup.0, &["commit", "-m", "cache off fixture"])?;
    Ok(cleanup)
}

#[test]
fn cache_fixtures_can_start_in_the_same_clock_tick() -> std::io::Result<()> {
    let now = std::time::SystemTime::now();
    let first = fixture_dir::FixtureDir(command_root::create_at("scan-cache", now)?);
    let second = fixture_dir::FixtureDir(command_root::create_at("scan-cache", now)?);
    if first.0 == second.0 || !first.0.is_dir() || !second.0.is_dir() {
        return Err(std::io::Error::other("cache fixtures need separate roots"));
    }
    Ok(())
}

#[test]
fn a_cache_filename_does_not_grant_permission_to_replace_a_selected_policy() -> Result<(), String> {
    use std::time::{Duration, SystemTime};

    for name in [
        "scan-cache.v2.bin",
        "scan-cache.v2.lock",
        "scan-cache.v2.bin.tmp-44-10",
    ] {
        let cleanup = cache_fixture()?;
        let root = &cleanup.0;
        let dir = allow_rust::ScanCacheStore::default_dir(root);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let policy = dir.join(name);
        let bytes = fs::read(root.join("policy/allow.toml")).map_err(|e| e.to_string())?;
        fs::write(&policy, &bytes).map_err(|e| e.to_string())?;
        // Exercise stale-temp cleanup as well as final-store replacement.
        let old = SystemTime::now()
            .checked_sub(Duration::from_secs(7200))
            .ok_or("timestamp underflow")?;
        fs::File::options()
            .write(true)
            .open(&policy)
            .and_then(|f| f.set_modified(old))
            .map_err(|e| e.to_string())?;
        for _ in 0..2 {
            let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
                .current_dir(root)
                .args(["check", "--config"])
                .arg(&policy)
                .args(["--kind", "panic", "--format", "json"])
                .output()
                .map_err(|e| e.to_string())?;
            let report = serde_json::from_slice(&output.stdout).map_err(|e| e.to_string())?;
            if output.status.code() != Some(1)
                || !has_expected_finding(&report)
                || fs::read(&policy).map_err(|e| e.to_string())? != bytes
                || !String::from_utf8_lossy(&output.stderr).contains("unrecognized_cache_file")
            {
                return Err(format!(
                    "a scan must leave the selected policy {name} intact and report its finding"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn a_separate_git_directory_must_not_become_a_scan_cache() -> Result<(), String> {
    let cleanup = cache_fixture()?;
    let root = &cleanup.0;
    let cache = allow_rust::ScanCacheStore::default_dir(root);
    fs::create_dir_all(root.join("target/cargo-allow")).map_err(|error| error.to_string())?;
    git(
        root,
        &["init", "--separate-git-dir=target/cargo-allow/cache"],
    )?;
    if !cache.join("HEAD").is_file() || !root.join(".git").is_file() {
        return Err("fixture must use a gitfile pointing into the cache".into());
    }
    expect_scan_without_creating_cache_files(root)
}

#[test]
fn a_nested_scan_must_respect_the_outer_index() -> Result<(), String> {
    let cleanup = cache_fixture()?;
    let outer = &cleanup.0;
    let inner = outer.join("nested");
    let cache = allow_rust::ScanCacheStore::default_dir(&inner);
    fs::create_dir_all(&cache).map_err(|error| error.to_string())?;
    let store = cache.join("scan-cache.v2.bin");
    fs::write(&store, b"owned by the outer checkout").map_err(|error| error.to_string())?;
    git(
        outer,
        &[
            "add",
            "-f",
            "--",
            "nested/target/cargo-allow/cache/scan-cache.v2.bin",
        ],
    )?;
    fs::remove_file(&store).map_err(|error| error.to_string())?;
    for path in ["src/lib.rs", "policy/allow.toml"] {
        let dest = inner.join(path);
        fs::create_dir_all(dest.parent().ok_or("missing fixture parent")?)
            .map_err(|error| error.to_string())?;
        fs::copy(outer.join(path), dest).map_err(|error| error.to_string())?;
    }
    git(&inner, &["init"])?;
    git(&inner, &["add", "--", "src", "policy"])?;
    expect_scan_without_creating_cache_files(&inner)
}

fn expect_scan_without_creating_cache_files(root: &Path) -> Result<(), String> {
    let cache = allow_rust::ScanCacheStore::default_dir(root);
    let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(root)
        .args([
            "check",
            "--config",
            "policy/allow.toml",
            "--kind",
            "panic",
            "--format",
            "json",
        ])
        .output()
        .map_err(|error| error.to_string())?;
    let report = serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
    if output.status.code() != Some(1) || !has_expected_finding(&report) {
        return Err("the in-memory scan must still detect the exception".into());
    }
    if cache.join("scan-cache.v2.bin").exists()
        || cache.join("scan-cache.v2.lock").exists()
        || !String::from_utf8_lossy(&output.stderr).contains("scanning Rust in memory")
    {
        return Err("Git owns this location, so scanning must not create a store or lock".into());
    }
    Ok(())
}

#[test]
fn tracked_scan_cache_is_neither_replaced_nor_restored() -> Result<(), String> {
    let cleanup = cache_fixture()?;
    let root = &cleanup.0;
    let dir = allow_rust::ScanCacheStore::default_dir(root);
    let file = dir.join("scan-cache.v2.bin");
    let lock = dir.join("scan-cache.v2.lock");
    let sentinel = b"tracked fixture";
    fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
    fs::write(&file, sentinel).map_err(|error| error.to_string())?;
    git(
        root,
        &[
            "add",
            "-f",
            "--",
            "target/cargo-allow/cache/scan-cache.v2.bin",
        ],
    )?;

    let run = |alternate: bool| -> Result<(), String> {
        let mut cli = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"));
        cli.current_dir(root)
            .args([
                "check",
                "--config",
                "policy/allow.toml",
                "--kind",
                "panic",
                "--format",
                "json",
            ])
            .arg("--root")
            .arg(root);
        if alternate {
            // The selected index has only HEAD's source and policy. The
            // checkout's own index also owns the staged cache fixture.
            let index = root.join(".git/other-index");
            let status = isolated_command::isolated("git")
                .current_dir(root)
                .env("GIT_INDEX_FILE", &index)
                .args(["read-tree", "HEAD"])
                .status()
                .map_err(|error| error.to_string())?;
            if !status.success() {
                return Err("failed to prepare alternate index".into());
            }
            cli.env("GIT_INDEX_FILE", index);
        }
        let out = cli.output().map_err(|error| error.to_string())?;
        let report: Value = serde_json::from_slice(&out.stdout).map_err(|error| {
            format!(
                "check did not return JSON: {error}: {}",
                String::from_utf8_lossy(&out.stderr)
            )
        })?;
        if out.status.code() != Some(1) || !has_expected_finding(&report) {
            return Err("bypassing the cache must preserve the enforcing finding".into());
        }
        if !String::from_utf8_lossy(&out.stderr).contains("scanning Rust in memory") {
            return Err("expected the reason for bypassing the persistent cache on stderr".into());
        }
        Ok(())
    };
    for alternate in [false, true] {
        run(alternate)?;
        if fs::read(&file).map_err(|error| error.to_string())? != sentinel || lock.exists() {
            return Err(format!(
                "changed a tracked cache directory (alternate={alternate})"
            ));
        }
    }
    git(root, &["commit", "-m", "track a cache fixture"])?;
    fs::remove_file(&file).map_err(|error| error.to_string())?;
    run(false)?;
    if file.exists() || lock.exists() {
        return Err("a scan must not recreate a tracked file deleted from the working tree".into());
    }
    Ok(())
}

fn check_with_receipt(
    root: &Path,
    mode: &str,
    receipt: &Path,
    options: &[&str],
    exit_code: i32,
) -> Result<(Value, Value), String> {
    let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(root.parent().ok_or("missing fixture parent")?)
        .args(["check", "--root"])
        .arg(root)
        .args([
            "--config",
            "policy/allow.toml",
            "--mode",
            "no-new",
            "--persistent-cache",
            mode,
            "--format",
            "json",
            "--receipt",
        ])
        .arg(receipt)
        .args(options)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.code() != Some(exit_code) {
        return Err(format!(
            "expected exit {exit_code} with cache {mode}, got {}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let stdout = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
    let report =
        serde_json::from_str(&stdout).map_err(|error| format!("report JSON: {error}: {stdout}"))?;
    let receipt_bytes = fs::read(receipt).map_err(|error| format!("receipt: {error}"))?;
    let receipt =
        serde_json::from_slice(&receipt_bytes).map_err(|error| format!("receipt JSON: {error}"))?;
    Ok((report, semantic_receipt(receipt)))
}

fn allow_unwrap(root: &Path, limit: u32, evidence: &str) -> Result<(), String> {
    let policy = format!(
        r#"schema_version = 1
[workspace]
ignored = []
generated = []

[[allow]]
id = "allow-unwrap-fixture"
kind = "panic"
family = "unwrap"
glob = "src/*.rs"
owner = "platform"
classification = "test"
reason = "Exercise policy and evidence changes against the same source."
occurrence_limit = {limit}
review_after = "2099-01-01"
evidence = ["{evidence}"]

[allow.selector]
ast_kind = "method_call"
glob = "src/*.rs"
callee = "unwrap"
"#
    );
    fs::write(root.join("policy/allow.toml"), policy).map_err(|e| e.to_string())
}

fn compare_cache_modes(root: &Path, stage: &str, exit: i32) -> Result<Value, String> {
    let run = |mode: &str| {
        check_with_receipt(
            root,
            mode,
            &root.join(format!("{mode}.json")),
            &["--kind", "panic"],
            exit,
        )
        .map_err(|error| format!("{stage}: {error}"))
    };
    let on = run("on")?;
    let store = allow_rust::ScanCacheStore::default_dir(root).join("scan-cache.v2.bin");
    if !store.is_file() {
        return Err(format!("{stage}: no scan cache"));
    }
    if on != run("off")? {
        return Err(format!(
            "{stage}: reports or semantic receipts differ across cache modes"
        ));
    }
    Ok(on.0)
}

#[test]
fn skipped_rust_keeps_its_reason_across_cache_modes() -> Result<(), Box<dyn std::error::Error>> {
    let cleanup = cache_fixture()?;
    let root = &cleanup.0;
    let path = root.join("src/lib.rs");
    let original = fs::read(&path)?;
    let run = |args: &[&str], expected| -> Result<(Value, String), String> {
        let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(root)
            .args(args)
            .args([
                "--config",
                "policy/allow.toml",
                "--kind",
                "panic",
                "--format",
                "json",
            ])
            .output()
            .map_err(|err| err.to_string())?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        if output.status.code() != Some(expected) {
            return Err(format!(
                "{args:?}: expected exit {expected}, got {}: {stderr}",
                output.status
            ));
        }
        let report = serde_json::from_slice(&output.stdout)
            .map_err(|err| format!("{args:?}: {err}: {stderr}"))?;
        Ok((report, stderr.into_owned()))
    };

    // Start with reusable facts. A read failure must never resurrect them.
    if !has_expected_finding(&compare_cache_modes(root, "before skip", 1)?) {
        return Err("missing initial finding".into());
    }
    let oversize = allow_core::SOURCE_FILE_READ_MAX_BYTES + 1;
    for (len, detail) in [(1, "UTF-8".to_string()), (oversize, oversize.to_string())] {
        fs::write(&path, [0xff])?;
        fs::File::options().write(true).open(&path)?.set_len(len)?;
        let (explanation, _) = run(&["why", "--path", "src/lib.rs", "--line", "1"], 0)?;
        let reason = explanation
            .pointer("/target/reason")
            .and_then(Value::as_str)
            .ok_or("why omitted the skip reason")?;
        if explanation
            .pointer("/target/status")
            .and_then(Value::as_str)
            != Some("skipped")
            || !reason.contains(&detail)
        {
            return Err(format!("unexpected skip explanation: {explanation}").into());
        }
        for mode in ["on", "off"] {
            let (report, warning) = run(
                &["check", "--mode", "no-new", "--persistent-cache", mode],
                1,
            )?;
            if !warning.contains(reason)
                || report
                    .pointer("/rust_scanner/files_skipped")
                    .and_then(Value::as_u64)
                    != Some(1)
                || has_expected_finding(&report)
            {
                return Err(format!("cache {mode}, expected {reason}: {warning}\n{report}").into());
            }
        }
    }
    fs::write(path, original)?;
    if !has_expected_finding(&compare_cache_modes(root, "after repair", 1)?) {
        return Err("repaired source must be scanned again".into());
    }
    Ok(())
}

#[test]
fn warm_facts_use_the_current_occurrence_limit() -> Result<(), String> {
    let cleanup = cache_fixture()?;
    let root = &cleanup.0;
    fs::write(
        root.join("src/lib.rs"),
        "fn f(x: Option<u8>, y: Option<u8>) -> u8 { x.unwrap() + y.unwrap() }\n",
    )
    .map_err(|e| e.to_string())?;
    // Only policy changes between invocations. Tighten and then restore the
    // cap to catch both stale approvals and stale failures.
    for (limit, exit, last) in [(2, 0, "matched"), (1, 1, "new"), (2, 0, "matched")] {
        allow_unwrap(
            root,
            limit,
            "test:warm_facts_use_the_current_occurrence_limit",
        )?;
        let report = compare_cache_modes(root, &format!("occurrence_limit = {limit}"), exit)?;
        let outcomes = report
            .get("outcomes")
            .and_then(Value::as_array)
            .ok_or("missing outcomes")?;
        let statuses: Vec<_> = outcomes
            .iter()
            .filter_map(|row| row.get("status").and_then(Value::as_str))
            .collect();
        if statuses != ["matched", last] {
            return Err(format!(
                "unexpected statuses at limit {limit}: {statuses:?}"
            ));
        }
    }
    Ok(())
}

#[test]
fn warm_facts_recheck_local_evidence_when_only_the_inventory_changes() -> Result<(), String> {
    let cleanup = cache_fixture()?;
    let root = &cleanup.0;
    allow_unwrap(root, 1, "doc:docs/evidence.md")?;
    fs::create_dir(root.join("docs")).map_err(|e| e.to_string())?;
    let doc = root.join("docs/evidence.md");
    let check = |stage: &str, exit: i32| -> Result<(), String> {
        let report = compare_cache_modes(root, stage, exit)?;
        let status = report.pointer("/outcomes/0/status").and_then(Value::as_str);
        let broken = report
            .pointer("/evidence_repair_queues/0/signal")
            .and_then(Value::as_str);
        if status != Some("matched") || broken != (exit == 1).then_some("broken_evidence_links") {
            return Err(format!(
                "{stage}: expected a matched finding, got {status:?} and {broken:?}"
            ));
        }
        Ok(())
    };
    check("absent", 1)?;
    fs::write(doc, "Why this use is safe.").map_err(|e| e.to_string())?;
    check("outside tracked inventory", 1)?;
    git(root, &["add", "docs/evidence.md"])?;
    check("tracked evidence", 0)?;
    git(root, &["rm", "--cached", "docs/evidence.md"])?;
    check("removed from index", 1)?;
    git(root, &["add", "docs/evidence.md"])?;
    check("restored to index", 0)
}

#[test]
fn warm_facts_follow_renamed_and_untracked_sources() -> Result<(), String> {
    let cleanup = cache_fixture()?;
    let root = &cleanup.0;
    let check = |path: Option<&str>| -> Result<(), String> {
        let report =
            compare_cache_modes(root, path.unwrap_or("untracked"), i32::from(path.is_some()))?;
        let rows = report
            .get("findings")
            .and_then(Value::as_array)
            .ok_or("no findings array")?;
        let actual = rows
            .first()
            .and_then(|row| row.get("path"))
            .and_then(Value::as_str);
        if rows.len() != usize::from(path.is_some()) || actual != path {
            return Err(format!("expected {path:?}, got {rows:?}"));
        }
        Ok(())
    };
    check(Some("src/lib.rs"))?;
    git(root, &["mv", "src/lib.rs", "src/renamed.rs"])?;
    check(Some("src/renamed.rs"))?;
    git(root, &["rm", "--cached", "src/renamed.rs"])?;
    check(None)?;
    git(root, &["add", "src/renamed.rs"])?;
    check(Some("src/renamed.rs"))
}

#[test]
fn check_persistent_cache_off_reports_finding_without_cache_io() -> Result<(), String> {
    let cleanup = cache_fixture()?;
    let run = |mode: &str, receipt: &Path| check_with_receipt(&cleanup.0, mode, receipt, &[], 1);
    let on_receipt = cleanup.0.join("receipt-on.json");
    let off_receipt = cleanup.0.join("receipt-off.json");
    let (on_report, on_receipt_json) = run("on", &on_receipt)?;
    let on_identity = has_expected_finding(&on_report);
    let on_kind = has_inventory_row(&on_report, "by_kind", "kind", "panic");
    let on_family = has_inventory_row(&on_receipt_json, "by_family", "family", "unwrap");
    let on_count = has_inventory_count(&on_report, "findings", 2);
    let on_files = has_scanned_source_file(&on_report, 2);
    if !(on_identity && on_kind && on_family && on_count && on_files) {
        return Err(format!(
            "persistent-cache on identity mismatch: identity={on_identity} kind={on_kind} family={on_family} count={on_count} files={on_files}"
        ));
    }
    let dir = allow_rust::ScanCacheStore::default_dir(&cleanup.0);
    if !dir.join("scan-cache.v2.bin").is_file() {
        return Err("persistent-cache on did not write a store".to_string());
    }
    // Each invocation starts a fresh process. Compare all ordered findings,
    // policy results and coverage, dropping only run and clock identifiers.
    for scenario in ["warm", "removed"] {
        if scenario == "removed" {
            fs::remove_dir_all(&dir).map_err(|error| format!("remove cache: {error}"))?;
        }
        let (report, receipt) = run("on", &cleanup.0.join(format!("receipt-{scenario}.json")))?;
        if report != on_report || receipt != on_receipt_json {
            return Err(format!(
                "cold and {scenario} reports or semantic receipts differ"
            ));
        }
    }
    fs::remove_dir_all(&dir).map_err(|error| format!("remove enabled cache: {error}"))?;
    let (off_report, off_receipt_json) = run("off", &off_receipt)?;
    if !has_expected_finding(&off_report)
        || !has_inventory_row(&off_report, "by_kind", "kind", "panic")
        || !has_inventory_row(&off_receipt_json, "by_family", "family", "unwrap")
        || !has_inventory_count(&off_report, "findings", 2)
        || !has_scanned_source_file(&off_report, 2)
    {
        return Err(
            "persistent-cache off omitted the expected panic inventory identity".to_string(),
        );
    }
    if on_report != off_report {
        return Err("persistent-cache on/off reports differ".to_string());
    }
    if on_receipt_json != off_receipt_json {
        return Err("persistent-cache on/off semantic receipts differ".to_string());
    }
    if allow_rust::ScanCacheStore::default_dir(&cleanup.0).exists() {
        return Err("persistent-cache off created a cache root".to_string());
    }
    for args in [
        vec!["check", "--staged", "--persistent-cache", "off"],
        vec![
            "check",
            "--profile",
            "spec-system",
            "--persistent-cache",
            "off",
        ],
    ] {
        let unsupported = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
            .args(args)
            .output()
            .map_err(|error| error.to_string())?;
        if unsupported.status.success() {
            return Err(
                "persistent-cache off unexpectedly parsed on an unsupported check path".to_string(),
            );
        }
        let diagnostic = format!(
            "{}{}",
            String::from_utf8_lossy(&unsupported.stdout),
            String::from_utf8_lossy(&unsupported.stderr)
        );
        if !diagnostic.contains("supported only for source-tree checks") {
            return Err(format!(
                "unsupported cache path had unexpected diagnostic: {diagnostic}"
            ));
        }
    }
    Ok(())
}
