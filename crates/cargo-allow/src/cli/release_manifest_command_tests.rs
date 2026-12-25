//! Negative-control and typed-completion tests for the release-manifest
//! command (#2497). Tests live in a dedicated, finding-free `_tests.rs`
//! module and report through `Result` instead of panicking macros, so no
//! policy receipts are required for test-only assertion paths.

use super::*;
use serde_json::json;

const COMMIT: &str = "fixture-commit";
const TREE: &str = "fixture-tree";
const VERSION: &str = "0.2.0";

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Only remove a directory whose exclusive creation succeeded. A stale
/// fixture with the same process ID may belong to an earlier invocation.
struct ManifestFixture(PathBuf);

impl std::ops::Deref for ManifestFixture {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for ManifestFixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn reserve_fixture(parent: &Path, name: &str) -> std::io::Result<ManifestFixture> {
    for attempt in 0..128 {
        let dir = parent.join(format!(
            "cargo-allow-release-manifest-{}-{name}-{attempt}",
            std::process::id()
        ));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(ManifestFixture(dir)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::AlreadyExists,
        "no free manifest fixture directory",
    ))
}

fn fixture_dir(name: &str) -> std::io::Result<ManifestFixture> {
    reserve_fixture(&std::env::temp_dir(), name)
}

#[test]
fn manifest_fixture_preserves_occupied_directories() -> TestResult {
    let parent = fixture_dir("ownership")?;
    let occupied = parent.join(format!(
        "cargo-allow-release-manifest-{}-case-0",
        std::process::id()
    ));
    std::fs::create_dir(&occupied)?;
    let sentinel = occupied.join("keep");
    std::fs::write(&sentinel, b"existing")?;
    let owned = {
        let child = reserve_fixture(&parent, "case")?;
        std::fs::write(child.join("temp"), b"temporary")?;
        child.to_path_buf()
    };
    if owned.try_exists()? || std::fs::read(sentinel)? != b"existing" {
        return Err("manifest fixture ownership mismatch".into());
    }
    Ok(())
}

fn digest(character: char) -> String {
    format!("sha256:{}", character.to_string().repeat(64))
}

fn rows_fixture() -> Vec<Value> {
    vec![
        json!({
            "logical_id": "allow-core",
            "name": "allow-core",
            "version": VERSION,
            "release_order": 10,
            "local_checksum": digest('a'),
            "registry_checksum": digest('a'),
            "state": "published_verified",
        }),
        json!({
            "logical_id": "cargo-allow",
            "name": "cargo-allow",
            "version": VERSION,
            "release_order": 20,
            "local_checksum": digest('b'),
            "registry_checksum": digest('b'),
            "state": "published_verified",
        }),
    ]
}

fn write_receipt(path: &Path, document: &Value) -> TestResult {
    let rendered =
        serde_json::to_vec_pretty(document).map_err(|error| format!("render: {error}"))?;
    Ok(std::fs::write(path, rendered)
        .map_err(|error| format!("write {}: {error}", path.display()))?)
}

fn receipt_bytes(path: &Path) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    std::fs::read(path).map_err(|error| format!("read {}: {error}", path.display()).into())
}

/// Set or replace one top-level field of a receipt document without
/// panicking indexing.
fn set_field(document: &mut Value, key: &str, value: Value) -> TestResult {
    document
        .as_object_mut()
        .ok_or("receipt fixture is not an object")?
        .insert(key.to_string(), value);
    Ok(())
}

/// Mutate one row of the receipt fixture by row index without panicking
/// indexing.
fn mutate_row(document: &mut Value, index: usize, key: &str, value: Value) -> TestResult {
    let row = document
        .get_mut("rows")
        .and_then(Value::as_array_mut)
        .and_then(|rows| rows.get_mut(index))
        .ok_or("fixture row is missing")?;
    row.as_object_mut()
        .ok_or("fixture row is not an object")?
        .insert(key.to_string(), value);
    Ok(())
}

/// Convert every packaged row to the unpublished candidate posture.
fn candidate_posture(document: &mut Value) -> TestResult {
    set_field(document, "publish", json!(false))?;
    set_field(document, "first_irreversible_row", Value::Null)?;
    let rows = document
        .get_mut("rows")
        .and_then(Value::as_array_mut)
        .ok_or("fixture rows are missing")?;
    for row in rows.iter_mut() {
        let object = row.as_object_mut().ok_or("fixture row is not an object")?;
        object.insert("state".to_string(), json!("packaged"));
        object.insert("registry_checksum".to_string(), Value::Null);
    }
    Ok(())
}

fn str_field_of<'a>(
    document: &'a Value,
    path: &[&str],
) -> Result<&'a str, Box<dyn std::error::Error>> {
    let mut current = document;
    for key in path {
        current = current
            .get(key)
            .ok_or_else(|| format!("manifest field {key:?} is missing"))?;
    }
    current
        .as_str()
        .ok_or_else(|| format!("manifest field {:?} is not a string", path.join(".")).into())
}

fn array_len_of(document: &Value, path: &[&str]) -> Result<usize, Box<dyn std::error::Error>> {
    let mut current = document;
    for key in path {
        current = current
            .get(key)
            .ok_or_else(|| format!("manifest field {key:?} is missing"))?;
    }
    current
        .as_array()
        .map(|entries| entries.len())
        .ok_or_else(|| format!("manifest field {:?} is not an array", path.join(".")).into())
}

/// Run the command expecting refusal; returns the typed error.
fn expect_refusal(
    outcome: CargoAllowResult<()>,
    label: &str,
) -> Result<CargoAllowError, Box<dyn std::error::Error>> {
    match outcome {
        Ok(()) => Err(format!("{label}: unexpectedly succeeded").into()),
        Err(error) => Ok(error),
    }
}

fn published_receipt_document() -> Value {
    json!({
        "schema_id": TOPOLOGY_RECEIPT_SCHEMA,
        "schema_version": 1,
        "mode": "cargo-allow",
        "publish": true,
        "authorization": "issue:3760",
        "topology_id": "fixture-topology",
        "topology_sha256": "b".repeat(64),
        "cargo_lock_sha256": "c".repeat(64),
        "commit": COMMIT,
        "tree": TREE,
        "rows": rows_fixture(),
        "complete": true,
        "incident_state": "none",
        "first_irreversible_row": 20,
    })
}

fn generate_args(dir: &Path, receipt: &Path) -> ReleaseManifestArgs {
    ReleaseManifestArgs {
        version: Some(VERSION.to_string()),
        repository: Some("EffortlessMetrics/cargo-allow".to_string()),
        tag: Some("v0.2.0".to_string()),
        commit: Some(COMMIT.to_string()),
        tree: Some(TREE.to_string()),
        auth_source: Some("crates_io_api_token".to_string()),
        authorization_digest: None,
        workflow_run_id: Some(4427),
        registry_observation: None,
        workflow_attempt: None,
        platforms: "linux".to_string(),
        rust_toolchain: "stable".to_string(),
        runner: "ubuntu-latest".to_string(),
        binary_package_receipt: None,
        binary_install_receipt: None,
        topology_receipt: receipt.to_path_buf(),
        require_published_topology: false,
        expected_topology_receipt_sha256: None,
        manifest: None,
        output: dir.join("release-manifest-v2.json"),
        require_result: None,
        result_out: dir.join("release-manifest-v2.result.json"),
        github_output: None,
    }
}

fn binary_receipt_document(schema: &str, attestation_verified: bool) -> Value {
    json!({
        "schema_id": schema,
        "schema_version": 1,
        "version": VERSION,
        "tag": "v0.2.0",
        "commit": COMMIT,
        "tree": TREE,
        "target_triple": "x86_64-unknown-linux-gnu",
        "archive_name": format!("cargo-allow-v{VERSION}-x86_64-unknown-linux-gnu.tar.gz"),
        "archive_format": "tar.gz",
        "executable_name": "cargo-allow",
        "archive_sha256": digest('d'),
        "executable_sha256": digest('e'),
        "attestation_verified": attestation_verified,
    })
}

#[test]
fn published_manifest_generates_and_revalidates_complete() -> TestResult {
    let dir = fixture_dir("published-complete")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.require_result = Some("complete".to_string());
    let github_output = dir.join("github-output.txt");
    args.github_output = Some(github_output.clone());
    cmd_release_manifest(&args)?;

    let manifest_bytes = receipt_bytes(&args.output)?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|error| format!("manifest: {error}"))?;
    if str_field_of(&manifest, &["payload", "schema_id"])? != "cargo-allow.release-manifest.v2" {
        return Err("manifest must carry the V2 schema id".into());
    }
    if str_field_of(&manifest, &["payload", "publication_posture"])? != "published" {
        return Err("published receipt must produce the published posture".into());
    }
    if str_field_of(&manifest, &["authorization_reference"])? != "workflow/4427/crates-io" {
        return Err("the envelope must record the workflow authorization reference".into());
    }
    if str_field_of(&manifest, &["github_ref"])? != "v0.2.0" {
        return Err("the envelope must record the observed tag".into());
    }
    let rows = manifest
        .get("payload")
        .and_then(|payload| payload.get("package_rows"))
        .and_then(Value::as_array)
        .ok_or("package rows are missing")?;
    let first = rows
        .first()
        .and_then(|row| row.get("registry_checksum"))
        .and_then(Value::as_str)
        .ok_or("the first row must carry its registry checksum")?;
    if first != digest('a') {
        return Err(format!("the first row digest drifted: {first}").into());
    }
    let result_bytes = receipt_bytes(&args.result_out)?;
    let result: Value =
        serde_json::from_slice(&result_bytes).map_err(|error| format!("receipt: {error}"))?;
    if result.get("schema").and_then(Value::as_str) != Some(RESULT_RECEIPT_SCHEMA) {
        return Err("the result receipt must carry its schema identity".into());
    }
    if result.get("result").and_then(Value::as_str) != Some("complete") {
        return Err(format!(
            "published evidence must reach complete, got {:?}",
            result.get("result")
        )
        .into());
    }
    if result.get("required_result").and_then(Value::as_str) != Some("complete") {
        return Err("the result receipt must record the required result".into());
    }
    let recorded_digest = result
        .get("manifest_sha256")
        .and_then(Value::as_str)
        .ok_or("the result receipt must bind the manifest digest")?;
    if recorded_digest != canonical_sha256(&manifest_bytes) {
        return Err("the recorded manifest digest differs from the written bytes".into());
    }
    let emitted = std::fs::read_to_string(&github_output)
        .map_err(|error| format!("github output: {error}"))?;
    if emitted != "result=complete\n" {
        return Err(format!("github output drifted: {emitted:?}").into());
    }
    let sidecar = std::fs::read_to_string(args.output.with_extension("sha256"))
        .map_err(|error| format!("sidecar: {error}"))?;
    let expected_hex = canonical_sha256(&manifest_bytes)
        .strip_prefix("sha256:")
        .unwrap_or_default()
        .to_string();
    let basename = args
        .output
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    if sidecar != format!("{expected_hex}  {basename}\n") {
        return Err("the checksum sidecar drifted from the manifest bytes".into());
    }

    // Validate mode re-reads the exact bytes and reaches the same result.
    let mut validate_args = generate_args(&dir, &receipt);
    validate_args.manifest = Some(args.output.clone());
    validate_args.require_result = Some("complete".to_string());
    cmd_release_manifest(&validate_args)?;
    Ok(())
}

#[test]
fn row_version_not_the_selected_identity_is_refused_without_manifest() -> TestResult {
    let dir = fixture_dir("version-mismatch")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    mutate_row(&mut document, 1, "version", json!("0.1.11"))?;
    write_receipt(&receipt, &document)?;
    let args = generate_args(&dir, &receipt);
    let error = expect_refusal(cmd_release_manifest(&args), "version mismatch")?;
    if !error
        .to_string()
        .contains("is not the selected release identity")
    {
        return Err(format!("refusal must name the selected identity: {error}").into());
    }
    if args.output.exists() {
        return Err("a refused run must not write the manifest".into());
    }
    Ok(())
}

#[test]
fn published_incident_refuses() -> TestResult {
    let dir = fixture_dir("incident")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    set_field(&mut document, "incident_state", json!("partial"))?;
    write_receipt(&receipt, &document)?;
    let args = generate_args(&dir, &receipt);
    let error = expect_refusal(cmd_release_manifest(&args), "incident")?;
    if !error.to_string().contains("records an incident") {
        return Err(format!("refusal must name the incident: {error}").into());
    }
    if args.output.exists() {
        return Err("a refused run must not write the manifest".into());
    }
    Ok(())
}

#[test]
fn published_checksum_disagreement_refuses() -> TestResult {
    let dir = fixture_dir("checksum-disagreement")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    mutate_row(&mut document, 0, "registry_checksum", json!(digest('0')))?;
    write_receipt(&receipt, &document)?;
    let args = generate_args(&dir, &receipt);
    let error = expect_refusal(cmd_release_manifest(&args), "disagreement")?;
    if !error
        .to_string()
        .contains("registry checksum disagrees with the candidate package")
    {
        return Err(format!("refusal must name the disagreement: {error}").into());
    }
    if args.output.exists() {
        return Err("a refused run must not write the manifest".into());
    }
    Ok(())
}

#[test]
fn require_published_demands_published_topology() -> TestResult {
    let dir = fixture_dir("require-published")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    candidate_posture(&mut document)?;
    write_receipt(&receipt, &document)?;
    let mut args = generate_args(&dir, &receipt);
    args.require_published_topology = true;
    args.expected_topology_receipt_sha256 = Some(canonical_sha256(&receipt_bytes(&receipt)?));
    let error = expect_refusal(cmd_release_manifest(&args), "unpublished entry")?;
    if !error
        .to_string()
        .contains("public release requires published topology evidence")
    {
        return Err(format!("refusal must name the posture law: {error}").into());
    }
    Ok(())
}

#[test]
fn unknown_published_row_state_refuses() -> TestResult {
    let dir = fixture_dir("unknown-state")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    mutate_row(
        &mut document,
        0,
        "state",
        json!("uploaded_waiting_for_registry"),
    )?;
    write_receipt(&receipt, &document)?;
    let args = generate_args(&dir, &receipt);
    let error = expect_refusal(cmd_release_manifest(&args), "unknown state")?;
    if !error.to_string().contains("unknown publication state") {
        return Err(format!("refusal must name the state law: {error}").into());
    }
    Ok(())
}

#[test]
fn duplicate_package_identity_refuses() -> TestResult {
    let dir = fixture_dir("duplicate")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    mutate_row(&mut document, 0, "release_order", json!(20))?;
    write_receipt(&receipt, &document)?;
    let args = generate_args(&dir, &receipt);
    let error = expect_refusal(cmd_release_manifest(&args), "duplicate")?;
    if !error.to_string().contains("duplicate package identity") {
        return Err(format!("refusal must name the dedupe law: {error}").into());
    }
    Ok(())
}

#[test]
fn phase_requirement_fails_closed_and_records_diagnostics() -> TestResult {
    let dir = fixture_dir("phase-fail-closed")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let package_receipt = dir.join("release-binary.receipt.json");
    let install_receipt = dir.join("release-binary-install.receipt.json");
    write_receipt(
        &package_receipt,
        &binary_receipt_document(BINARY_PACKAGE_RECEIPT_SCHEMA, false),
    )?;
    write_receipt(
        &install_receipt,
        &binary_receipt_document(BINARY_INSTALL_RECEIPT_SCHEMA, false),
    )?;
    let mut args = generate_args(&dir, &receipt);
    args.binary_package_receipt = Some(package_receipt);
    args.binary_install_receipt = Some(install_receipt);
    args.require_result = Some("complete".to_string());
    let error = expect_refusal(cmd_release_manifest(&args), "unverified attestation")?;
    if error.kind() != CargoAllowErrorKind::PolicyViolation {
        return Err(format!("the phase gate must fail as policy: {error}").into());
    }
    let result_bytes = receipt_bytes(&args.result_out)
        .map_err(|error| format!("failed reconciliation must be recorded: {error}"))?;
    let result: Value =
        serde_json::from_slice(&result_bytes).map_err(|error| format!("receipt: {error}"))?;
    if result.get("result").and_then(Value::as_str) != Some("instrument_failure") {
        return Err("the diagnostics must record the typed instrument failure".into());
    }
    if !args.output.exists() {
        return Err("diagnostics must retain the manifest".into());
    }
    Ok(())
}

#[test]
fn unpublished_candidate_records_instrument_failure_without_phase_failure() -> TestResult {
    let dir = fixture_dir("unpublished-candidate")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    candidate_posture(&mut document)?;
    write_receipt(&receipt, &document)?;
    let package_receipt = dir.join("release-binary.receipt.json");
    let install_receipt = dir.join("release-binary-install.receipt.json");
    write_receipt(
        &package_receipt,
        &binary_receipt_document(BINARY_PACKAGE_RECEIPT_SCHEMA, false),
    )?;
    write_receipt(
        &install_receipt,
        &binary_receipt_document(BINARY_INSTALL_RECEIPT_SCHEMA, false),
    )?;
    let mut args = generate_args(&dir, &receipt);
    args.binary_package_receipt = Some(package_receipt);
    args.binary_install_receipt = Some(install_receipt);
    cmd_release_manifest(&args)
        .map_err(|error| format!("candidate manifests must generate: {error}"))?;
    let manifest_bytes = receipt_bytes(&args.output)?;
    let manifest: Value =
        serde_json::from_slice(&manifest_bytes).map_err(|error| format!("manifest: {error}"))?;
    if str_field_of(&manifest, &["payload", "publication_posture"])? != "unpublished" {
        return Err("the candidate receipt must produce the unpublished posture".into());
    }
    let diagnostics = array_len_of(&manifest, &["instrument_diagnostics"])?;
    if diagnostics != 1 {
        return Err(format!("expected one instrument diagnostic, got {diagnostics}").into());
    }
    let result_bytes = receipt_bytes(&args.result_out)?;
    let result: Value =
        serde_json::from_slice(&result_bytes).map_err(|error| format!("receipt: {error}"))?;
    if result.get("result").and_then(Value::as_str) != Some("instrument_failure") {
        return Err("the candidate manifest must record its instrument failure".into());
    }
    Ok(())
}

#[test]
fn validate_mode_records_typed_diagnostics_for_incomplete_payloads() -> TestResult {
    let dir = fixture_dir("validate-incomplete")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let args = generate_args(&dir, &receipt);
    cmd_release_manifest(&args)?;
    let mut tampered: Value = serde_json::from_slice(&receipt_bytes(&args.output)?)
        .map_err(|error| format!("manifest: {error}"))?;
    set_field(
        tampered
            .get_mut("payload")
            .ok_or("manifest payload is missing")?,
        "publication_posture",
        json!("incident"),
    )?;
    let tampered_path = dir.join("tampered-manifest.json");
    write_receipt(&tampered_path, &tampered)?;
    let mut validate_args = generate_args(&dir, &receipt);
    validate_args.manifest = Some(tampered_path);
    validate_args.require_result = Some("complete".to_string());
    validate_args.result_out = dir.join("tampered-result.json");
    let error = expect_refusal(cmd_release_manifest(&validate_args), "incomplete payload")?;
    if error.kind() != CargoAllowErrorKind::PolicyViolation {
        return Err(format!("incomplete payloads must fail as policy: {error}").into());
    }
    let result_bytes = receipt_bytes(&validate_args.result_out)
        .map_err(|error| format!("diagnostics must be recorded: {error}"))?;
    let result: Value =
        serde_json::from_slice(&result_bytes).map_err(|error| format!("receipt: {error}"))?;
    if result.get("result").and_then(Value::as_str) != Some("release_incident") {
        return Err("the tampered manifest must classify as a release incident".into());
    }
    let gaps = array_len_of(&result, &["gaps"])?;
    if gaps == 0 {
        return Err("the release incident must name its gaps".into());
    }
    Ok(())
}

#[test]
fn topology_digest_binding_is_enforced() -> TestResult {
    let dir = fixture_dir("digest-binding")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.expected_topology_receipt_sha256 = Some("sha256:nope".to_string());
    let error = expect_refusal(cmd_release_manifest(&args), "digest mismatch")?;
    if !error
        .to_string()
        .contains("differs from the downloaded evidence")
    {
        return Err(format!("refusal must name the digest binding: {error}").into());
    }
    Ok(())
}

#[test]
fn generated_at_utc_formats_the_typed_timestamp() -> TestResult {
    for (seconds, expected) in [
        (0_u64, "1970-01-01T00:00:00Z"),
        (86_400, "1970-01-02T00:00:00Z"),
        (1_764_604_800, "2025-12-01T16:00:00Z"),
        (86_399, "1970-01-01T23:59:59Z"),
    ] {
        let instant = UNIX_EPOCH
            .checked_add(std::time::Duration::from_secs(seconds))
            .ok_or("fixture timestamp is unsupported")?;
        let rendered = generated_at_utc(instant)?;
        if rendered != expected {
            return Err(
                format!("at {seconds} seconds: expected {expected}, got {rendered}").into(),
            );
        }
    }
    Ok(())
}

/// Assert one refusal message names its law without panicking macros.
fn expect_message(error: &CargoAllowError, needle: &str, label: &str) -> TestResult {
    if !error.to_string().contains(needle) {
        return Err(format!("{label}: refusal must name {needle:?}, got {error}").into());
    }
    Ok(())
}

/// Remove one top-level field of a receipt fixture without panicking indexing.
fn remove_field(document: &mut Value, key: &str) -> TestResult {
    if document
        .as_object_mut()
        .ok_or("receipt fixture is not an object")?
        .remove(key)
        .is_none()
    {
        return Err(format!("fixture field {key:?} is absent").into());
    }
    Ok(())
}

/// Run the command against one mutated copy of the published receipt fixture
/// and return the typed refusal.
fn topology_refusal_with<F>(
    name: &str,
    mutate: F,
) -> Result<CargoAllowError, Box<dyn std::error::Error>>
where
    F: FnOnce(&mut Value) -> TestResult,
{
    let dir = fixture_dir(name)?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    mutate(&mut document)?;
    write_receipt(&receipt, &document)?;
    let args = generate_args(&dir, &receipt);
    expect_refusal(cmd_release_manifest(&args), name)
}

/// Run the command with a mutated binary receipt pair and return the typed
/// refusal.
fn binary_case_with<F, G>(
    name: &str,
    mutate_documents: F,
    mutate_args: G,
) -> Result<CargoAllowError, Box<dyn std::error::Error>>
where
    F: FnOnce(&mut Value, &mut Value) -> TestResult,
    G: FnOnce(&mut ReleaseManifestArgs),
{
    let dir = fixture_dir(name)?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut package = binary_receipt_document(BINARY_PACKAGE_RECEIPT_SCHEMA, false);
    let mut install = binary_receipt_document(BINARY_INSTALL_RECEIPT_SCHEMA, false);
    mutate_documents(&mut package, &mut install)?;
    let package_path = dir.join("release-binary.receipt.json");
    let install_path = dir.join("release-binary-install.receipt.json");
    write_receipt(&package_path, &package)?;
    write_receipt(&install_path, &install)?;
    let mut args = generate_args(&dir, &receipt);
    args.binary_package_receipt = Some(package_path);
    args.binary_install_receipt = Some(install_path);
    mutate_args(&mut args);
    expect_refusal(cmd_release_manifest(&args), name)
}

// ---------------------------------------------------------------------------
// Receipt loading laws (load_receipt).
// ---------------------------------------------------------------------------

#[test]
fn missing_receipt_file_refuses() -> TestResult {
    let dir = fixture_dir("receipt-missing")?;
    let args = generate_args(&dir, &dir.join("absent-topology-publish.receipt.json"));
    let error = expect_refusal(cmd_release_manifest(&args), "missing receipt")?;
    expect_message(&error, "invalid receipt", "missing receipt")
}

#[test]
fn malformed_json_receipt_refuses() -> TestResult {
    let dir = fixture_dir("receipt-malformed-json")?;
    let receipt = dir.join("topology-publish.receipt.json");
    std::fs::write(&receipt, b"not json at all")
        .map_err(|error| format!("write {}: {error}", receipt.display()))?;
    let args = generate_args(&dir, &receipt);
    let error = expect_refusal(cmd_release_manifest(&args), "malformed receipt")?;
    expect_message(&error, "invalid receipt", "malformed receipt")
}

#[test]
fn non_object_receipt_refuses() -> TestResult {
    let dir = fixture_dir("receipt-array")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &json!(["not", "an", "object"]))?;
    let args = generate_args(&dir, &receipt);
    let error = expect_refusal(cmd_release_manifest(&args), "array receipt")?;
    expect_message(&error, "JSON payload is not an object", "array receipt")
}

#[test]
fn unsupported_receipt_schema_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-schema-id", |document| {
        set_field(
            document,
            "schema_id",
            json!("cargo-allow.some-other-receipt.v1"),
        )
    })?;
    expect_message(&error, "unsupported receipt schema", "schema drift")
}

#[test]
fn unsupported_receipt_schema_version_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-schema-version", |document| {
        set_field(document, "schema_version", json!(2))
    })?;
    expect_message(&error, "unsupported receipt schema", "schema version drift")
}

// ---------------------------------------------------------------------------
// Topology evidence laws (load_topology_evidence).
// ---------------------------------------------------------------------------

#[test]
fn require_published_demands_expected_digest() -> TestResult {
    let dir = fixture_dir("require-published-digest")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.require_published_topology = true;
    let error = expect_refusal(cmd_release_manifest(&args), "missing digest")?;
    expect_message(
        &error,
        "requires the downloaded topology receipt digest",
        "missing digest",
    )
}

#[test]
fn topology_identity_disagreement_refuses() -> TestResult {
    let dir = fixture_dir("identity-drift")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.commit = Some("drifted-commit".to_string());
    let error = expect_refusal(cmd_release_manifest(&args), "identity drift")?;
    expect_message(&error, "identity disagrees with release", "identity drift")
}

#[test]
fn incomplete_candidate_receipt_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-incomplete", |document| {
        set_field(document, "complete", json!(false))
    })?;
    expect_message(
        &error,
        "not a complete cargo-allow candidate",
        "incomplete receipt",
    )
}

#[test]
fn non_cargo_allow_receipt_mode_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-mode-drift", |document| {
        set_field(document, "mode", json!("other-tool"))
    })?;
    expect_message(&error, "not a complete cargo-allow candidate", "mode drift")
}

#[test]
fn topology_rejects_duplicate_keys_and_empty_digest_expectations() -> TestResult {
    let dir = fixture_dir("ambiguous-topology")?;
    let topology = dir.join("topology.json");
    let mut args = generate_args(&dir, &topology);
    let original = serde_json::to_string(&published_receipt_document())?;
    for earlier in [
        r#""complete":false"#,
        r#""publ\u0069sh":false"#,
        r#""other":[{"x":1,"x":2}]"#,
    ] {
        std::fs::write(
            &topology,
            original.replacen('{', &format!("{{{earlier},"), 1),
        )?;
        let error = expect_refusal(cmd_release_manifest(&args), "duplicate topology field")?;
        if !error.to_string().contains("duplicate JSON object key") {
            return Err(format!("unexpected topology refusal: {error}").into());
        }
    }
    std::fs::write(&topology, original)?;
    args.expected_topology_receipt_sha256 = Some(String::new());
    let error = expect_refusal(
        cmd_release_manifest(&args),
        "empty expected topology digest",
    )?;
    if !error.to_string().contains("topology receipt digest")
        || args.output.exists()
        || args.output.with_extension("sha256").exists()
        || args.result_out.exists()
    {
        return Err(format!("empty digest did not stop before output: {error}").into());
    }
    Ok(())
}

#[test]
fn receipt_without_rows_refuses() -> TestResult {
    let error =
        topology_refusal_with("receipt-no-rows", |document| remove_field(document, "rows"))?;
    expect_message(&error, "has no package rows", "absent rows")
}

#[test]
fn empty_rows_receipt_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-empty-rows", |document| {
        set_field(document, "rows", json!([]))
    })?;
    expect_message(&error, "has no package rows", "empty rows")
}

#[test]
fn non_boolean_publish_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-publish-string", |document| {
        set_field(document, "publish", json!("yes"))
    })?;
    expect_message(&error, "publish field must be a Boolean", "string publish")
}

#[test]
fn published_receipt_without_marker_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-marker-absent", |document| {
        remove_field(document, "first_irreversible_row")
    })?;
    expect_message(&error, "lacks an irreversible-row marker", "absent marker")
}

#[test]
fn null_marker_with_published_rows_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-null-marker", |document| {
        set_field(document, "first_irreversible_row", Value::Null)
    })?;
    expect_message(
        &error,
        "newly published rows require an irreversible-row marker",
        "null marker",
    )
}

#[test]
fn invalid_irreversible_marker_refuses() -> TestResult {
    let boolean = topology_refusal_with("receipt-marker-boolean", |document| {
        set_field(document, "first_irreversible_row", json!(true))
    })?;
    expect_message(
        &boolean,
        "invalid irreversible-row marker",
        "boolean marker",
    )?;
    let zero = topology_refusal_with("receipt-marker-zero", |document| {
        set_field(document, "first_irreversible_row", json!(0))
    })?;
    expect_message(&zero, "invalid irreversible-row marker", "zero marker")
}

#[test]
fn malformed_topology_digest_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-topology-digest", |document| {
        set_field(document, "topology_sha256", json!("nope"))
    })?;
    expect_message(&error, "malformed topology digest", "topology digest")
}

#[test]
fn malformed_lock_digest_refuses() -> TestResult {
    let error = topology_refusal_with("receipt-lock-digest", |document| {
        set_field(document, "cargo_lock_sha256", json!("nope"))
    })?;
    expect_message(&error, "malformed Cargo.lock digest", "lock digest")
}

#[test]
fn publication_authorization_gate_refuses() -> TestResult {
    let dir = fixture_dir("authorization-gate")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.require_published_topology = true;
    args.expected_topology_receipt_sha256 = Some(canonical_sha256(&receipt_bytes(&receipt)?));
    // The release gate compiles a one-use sha256 digest; the issue-form
    // authorization on the fixture receipt must refuse through the same arm.
    args.authorization_digest = Some("issue:3760".to_string());
    let error = expect_refusal(cmd_release_manifest(&args), "authorization gate")?;
    expect_message(
        &error,
        "publication authorization differs from the release gate",
        "authorization gate",
    )
}

#[test]
fn require_published_demands_package_archive_evidence() -> TestResult {
    // The publisher deliberately reads target/package under its own working
    // directory. Never depend on (or touch) a developer's packaged crates.
    const CHILD: &str = "CARGO_ALLOW_TEST_MANIFEST_ARCHIVE";
    let Some(case) = std::env::var_os(CHILD) else {
        let work = fixture_dir("archive-checkout")?;
        let test = "cli::release_manifest_command::tests::require_published_demands_package_archive_evidence";
        let package = work.join("target/package");
        std::fs::create_dir_all(&package)?;
        for case in ["absent", "different"] {
            if case == "different" {
                std::fs::write(package.join("allow-core-0.2.0.crate"), b"other build")?;
            }
            let child = std::process::Command::new(std::env::current_exe()?)
                .args(["--exact", test, "--nocapture", "--color", "never"])
                .current_dir(&*work)
                .env(CHILD, case)
                .output()?;
            let stdout = String::from_utf8_lossy(&child.stdout);
            if !child.status.success() || !stdout.contains(&format!("test {test} ... ok")) {
                return Err(format!(
                    "{case} archive produced {stdout}{}",
                    String::from_utf8_lossy(&child.stderr)
                )
                .into());
            }
        }
        return Ok(());
    };
    let dir = fixture_dir("require-published-archive")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    set_field(&mut document, "authorization", json!(digest('f')))?;
    write_receipt(&receipt, &document)?;
    let mut args = generate_args(&dir, &receipt);
    args.require_published_topology = true;
    args.expected_topology_receipt_sha256 = Some(canonical_sha256(&receipt_bytes(&receipt)?));
    args.authorization_digest = Some(digest('f'));
    let error = expect_refusal(cmd_release_manifest(&args), "archive evidence")?;
    let expected = match case.to_str() {
        Some("absent") => "package archive unavailable",
        Some("different") => "package archive differs",
        _ => return Err("unexpected archive test case".into()),
    };
    expect_message(&error, expected, "archive evidence")
}

// ---------------------------------------------------------------------------
// Candidate row laws (candidate_row).
// ---------------------------------------------------------------------------

#[test]
fn incomplete_row_refuses() -> TestResult {
    let error = topology_refusal_with("row-incomplete", |document| {
        mutate_row(document, 0, "local_checksum", Value::Null)
    })?;
    expect_message(
        &error,
        "topology receipt row is incomplete",
        "incomplete row",
    )
}

#[test]
fn unparseable_row_version_refuses() -> TestResult {
    let error = topology_refusal_with("row-version-unparseable", |document| {
        mutate_row(document, 0, "version", json!("not-a-version"))
    })?;
    expect_message(
        &error,
        "is not a validated typed release identity",
        "unparseable version",
    )
}

#[test]
fn malformed_local_checksum_refuses() -> TestResult {
    let error = topology_refusal_with("row-local-digest", |document| {
        mutate_row(document, 0, "local_checksum", json!("sha256:zz"))
    })?;
    expect_message(
        &error,
        "malformed crate digest for allow-core",
        "local digest",
    )
}

#[test]
fn oversized_release_order_refuses() -> TestResult {
    let error = topology_refusal_with("row-order-oversized", |document| {
        mutate_row(document, 0, "release_order", json!(5_000_000_000_u64))
    })?;
    expect_message(
        &error,
        "exceeds the manifest order range",
        "oversized order",
    )
}

#[test]
fn zero_release_order_refuses() -> TestResult {
    let error = topology_refusal_with("row-order-zero", |document| {
        mutate_row(document, 0, "release_order", json!(0))
    })?;
    expect_message(&error, "duplicate package identity", "zero order")
}

// ---------------------------------------------------------------------------
// Published and candidate row laws (manifest_row_from_candidate and
// candidate_manifest_row).
// ---------------------------------------------------------------------------

#[test]
fn missing_state_row_refuses() -> TestResult {
    let error = topology_refusal_with("row-state-missing", |document| {
        mutate_row(document, 0, "state", json!("missing"))
    })?;
    expect_message(&error, "is not registry-verified", "missing state")
}

#[test]
fn provider_unavailable_state_row_refuses() -> TestResult {
    let error = topology_refusal_with("row-state-provider", |document| {
        mutate_row(document, 0, "state", json!("provider_unavailable"))
    })?;
    expect_message(&error, "is not registry-verified", "provider state")
}

#[test]
fn published_row_without_registry_checksum_refuses() -> TestResult {
    let error = topology_refusal_with("row-registry-null", |document| {
        mutate_row(document, 0, "registry_checksum", Value::Null)
    })?;
    expect_message(
        &error,
        "registry checksum missing or malformed for published row",
        "null registry digest",
    )
}

#[test]
fn malformed_candidate_registry_checksum_refuses() -> TestResult {
    let error = topology_refusal_with("row-registry-candidate", |document| {
        set_field(document, "publish", json!(false))?;
        set_field(document, "first_irreversible_row", Value::Null)?;
        mutate_row(document, 0, "state", json!("packaged"))?;
        mutate_row(document, 1, "state", json!("packaged"))?;
        mutate_row(document, 1, "registry_checksum", Value::Null)?;
        mutate_row(document, 0, "registry_checksum", json!("sha256:zz"))
    })?;
    expect_message(
        &error,
        "malformed registry checksum for allow-core",
        "candidate digest",
    )
}

// ---------------------------------------------------------------------------
// Binary evidence laws (load_binary_evidence).
// ---------------------------------------------------------------------------

#[test]
fn binary_receipt_missing_field_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-field-missing",
        |package, _| remove_field(package, "archive_name"),
        |_| {},
    )?;
    expect_message(
        &error,
        "binary receipt is missing a required field",
        "missing field",
    )
}

#[test]
fn binary_receipt_field_disagreement_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-field-drift",
        |_, install| set_field(install, "commit", json!("other-commit")),
        |_| {},
    )?;
    expect_message(
        &error,
        "binary receipt disagreement in commit",
        "field drift",
    )
}

#[test]
fn binary_receipt_version_disagreement_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-version-drift",
        |package, install| {
            set_field(package, "version", json!("0.1.11"))?;
            set_field(install, "version", json!("0.1.11"))
        },
        |_| {},
    )?;
    expect_message(
        &error,
        "binary receipt version disagrees with manifest",
        "version drift",
    )
}

#[test]
fn binary_receipt_identity_disagreement_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-tag-drift",
        |package, install| {
            set_field(package, "tag", json!("v0.1.11"))?;
            set_field(install, "tag", json!("v0.1.11"))
        },
        |_| {},
    )?;
    expect_message(
        &error,
        "binary receipt tag disagrees with manifest identity",
        "tag drift",
    )
}

#[test]
fn unsupported_binary_target_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-target",
        |package, install| {
            set_field(package, "target_triple", json!("aarch64-unknown-linux-gnu"))?;
            set_field(install, "target_triple", json!("aarch64-unknown-linux-gnu"))
        },
        |_| {},
    )?;
    expect_message(&error, "unsupported binary target", "target drift")
}

#[test]
fn binary_requires_linux_platform_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-platform",
        |_, _| Ok(()),
        |args| {
            args.platforms = "macos".to_string();
        },
    )?;
    expect_message(
        &error,
        "Linux binary asset requires linux in PLATFORMS",
        "platform drift",
    )
}

#[test]
fn binary_archive_name_law_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-archive-name",
        |package, install| {
            set_field(package, "archive_name", json!("wrong.tar.gz"))?;
            set_field(install, "archive_name", json!("wrong.tar.gz"))
        },
        |_| {},
    )?;
    expect_message(
        &error,
        "binary archive name is not the stable Linux name",
        "archive name",
    )
}

#[test]
fn binary_archive_format_law_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-archive-format",
        |package, install| {
            set_field(package, "archive_format", json!("zip"))?;
            set_field(install, "archive_format", json!("zip"))
        },
        |_| {},
    )?;
    expect_message(
        &error,
        "Linux binary archive format must be tar.gz",
        "archive format",
    )
}

#[test]
fn binary_executable_name_law_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-executable-name",
        |package, install| {
            set_field(package, "executable_name", json!("cargo-allowx"))?;
            set_field(install, "executable_name", json!("cargo-allowx"))
        },
        |_| {},
    )?;
    expect_message(
        &error,
        "binary executable name must be cargo-allow",
        "executable name",
    )
}

#[test]
fn binary_requires_toolchain_and_runner_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-toolchain",
        |_, _| Ok(()),
        |args| {
            args.rust_toolchain = String::new();
        },
    )?;
    expect_message(
        &error,
        "binary toolchain and runner are required",
        "toolchain drift",
    )
}

#[test]
fn malformed_binary_digest_refuses() -> TestResult {
    let error = binary_case_with(
        "binary-digest",
        |package, install| {
            set_field(package, "executable_sha256", json!("sha256:zz"))?;
            set_field(install, "executable_sha256", json!("sha256:zz"))
        },
        |_| {},
    )?;
    expect_message(
        &error,
        "malformed binary digest executable_sha256",
        "binary digest",
    )
}

#[test]
fn verified_attestation_binary_completes_without_diagnostics() -> TestResult {
    let dir = fixture_dir("binary-attested")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let package_path = dir.join("release-binary.receipt.json");
    let install_path = dir.join("release-binary-install.receipt.json");
    write_receipt(
        &package_path,
        &binary_receipt_document(BINARY_PACKAGE_RECEIPT_SCHEMA, true),
    )?;
    write_receipt(
        &install_path,
        &binary_receipt_document(BINARY_INSTALL_RECEIPT_SCHEMA, true),
    )?;
    let mut args = generate_args(&dir, &receipt);
    args.binary_package_receipt = Some(package_path);
    args.binary_install_receipt = Some(install_path);
    args.require_result = Some("complete".to_string());
    cmd_release_manifest(&args)
        .map_err(|error| format!("attested binary evidence must complete: {error}"))?;
    let manifest: Value = serde_json::from_slice(&receipt_bytes(&args.output)?)
        .map_err(|error| format!("manifest: {error}"))?;
    let diagnostics = array_len_of(&manifest, &["instrument_diagnostics"])?;
    if diagnostics != 0 {
        return Err(format!(
            "verified attestation must stay silent, got {diagnostics} diagnostics"
        )
        .into());
    }
    let evidence = manifest
        .get("payload")
        .and_then(|payload| payload.get("consumed_evidence"))
        .and_then(Value::as_array)
        .ok_or("consumed evidence is missing")?;
    let install_verified = evidence.iter().any(|row| {
        row.get("schema_id").and_then(Value::as_str) == Some(BINARY_INSTALL_RECEIPT_SCHEMA)
            && row.get("result_class").and_then(Value::as_str) == Some("verified")
    });
    if !install_verified {
        return Err("the verified install receipt must be retained as verified evidence".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Generate input and required-result laws (require_generate_inputs,
// parse_required_result, build_envelope).
// ---------------------------------------------------------------------------

#[test]
fn missing_generate_input_refuses() -> TestResult {
    let dir = fixture_dir("input-version")?;
    let mut args = generate_args(&dir, &dir.join("unused-topology-publish.receipt.json"));
    args.version = None;
    let error = expect_refusal(cmd_release_manifest(&args), "missing version")?;
    expect_message(
        &error,
        "--version is required in generate mode",
        "missing version",
    )
}

#[test]
fn binary_receipts_require_each_other_refuses() -> TestResult {
    let dir = fixture_dir("input-binary-pair")?;
    let mut args = generate_args(&dir, &dir.join("unused-topology-publish.receipt.json"));
    args.binary_package_receipt = Some(dir.join("only-package.receipt.json"));
    let error = expect_refusal(cmd_release_manifest(&args), "lone package receipt")?;
    expect_message(
        &error,
        "binary package and install receipts must be supplied together",
        "binary pair",
    )
}

#[test]
fn unsupported_auth_source_refuses() -> TestResult {
    let dir = fixture_dir("input-auth-source")?;
    let mut args = generate_args(&dir, &dir.join("unused-topology-publish.receipt.json"));
    args.auth_source = Some("github_token".to_string());
    let error = expect_refusal(cmd_release_manifest(&args), "auth source")?;
    expect_message(
        &error,
        "only crates_io_api_token is supported",
        "auth source",
    )
}

#[test]
fn unknown_required_result_refuses() -> TestResult {
    let dir = fixture_dir("input-required-result")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.manifest = Some(receipt);
    args.require_result = Some("not-a-typed-result".to_string());
    args.result_out = dir.join("unused-result.json");
    let error = expect_refusal(cmd_release_manifest(&args), "required result")?;
    expect_message(&error, "unknown required result", "required result")?;
    if args.result_out.exists() {
        return Err("an unknown required result must fail before any receipt is written".into());
    }
    Ok(())
}

#[test]
fn workflow_run_id_is_optional_in_the_authorization_reference() -> TestResult {
    let dir = fixture_dir("workflow-reference-optional")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.workflow_run_id = None;
    cmd_release_manifest(&args)
        .map_err(|error| format!("a run without a workflow id must generate: {error}"))?;
    let manifest: Value = serde_json::from_slice(&receipt_bytes(&args.output)?)
        .map_err(|error| format!("manifest: {error}"))?;
    if str_field_of(&manifest, &["authorization_reference"])? != "workflow/crates-io" {
        return Err("a run without a workflow id must use the generic reference".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Validate-mode refusal laws (cmd_validate).
// ---------------------------------------------------------------------------

#[test]
fn manifest_reads_are_bounded_and_only_the_selected_gnu_archive_uses_the_larger_limit() -> TestResult
{
    let dir = fixture_dir("bounded-inputs")?;
    let mut args = generate_args(&dir, &dir.join("unused-topology-publish.receipt.json"));
    let path = dir.join("other.tar.gz");
    let above_limit = allow_core::SOURCE_FILE_READ_MAX_BYTES + 1;
    std::fs::File::create(&path)?.set_len(above_limit)?;
    args.manifest = Some(path.clone());
    let error = expect_refusal(cmd_release_manifest(&args), "oversized manifest")?;
    expect_message(&error, "exceeds", "oversized manifest")?;
    if args.result_out.try_exists()? || read_receipt(&dir, "other.tar.gz").is_ok() {
        return Err("an oversized ordinary input was accepted".into());
    }
    let selected = "cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz";
    let archive = dir.join(selected);
    std::fs::rename(path, &archive)?;
    let file = read_receipt(&dir, selected).map_err(|(_, message)| message)?;
    if file.bytes.len() as u64 != above_limit {
        return Err("the selected Linux archive was truncated".into());
    }
    std::fs::File::create(&archive)?.set_len(12 * 1024 * 1024 + 1)?;
    if !matches!(
        read_receipt(&dir, selected),
        Err((ReleaseManifestResultV2::MalformedArtifact, _))
    ) {
        return Err("a Linux archive outside the transfer budget was accepted".into());
    }
    Ok(())
}

#[test]
fn validate_mode_missing_manifest_refuses() -> TestResult {
    let dir = fixture_dir("validate-missing")?;
    let mut args = generate_args(&dir, &dir.join("unused-topology-publish.receipt.json"));
    args.manifest = Some(dir.join("absent-manifest.json"));
    let error = expect_refusal(cmd_release_manifest(&args), "missing manifest")?;
    expect_message(&error, "cannot read manifest", "missing manifest")
}

#[test]
fn validate_mode_unparseable_manifest_refuses_without_diagnostics() -> TestResult {
    let dir = fixture_dir("validate-garbage")?;
    let manifest_path = dir.join("garbage-manifest.json");
    std::fs::write(&manifest_path, b"not a manifest at all")
        .map_err(|error| format!("write {}: {error}", manifest_path.display()))?;
    let mut args = generate_args(&dir, &dir.join("unused-topology-publish.receipt.json"));
    args.manifest = Some(manifest_path);
    let error = expect_refusal(cmd_release_manifest(&args), "garbage manifest")?;
    expect_message(
        &error,
        "does not parse against the typed contract",
        "garbage manifest",
    )?;
    if args.result_out.exists() {
        return Err("an unparseable manifest must not produce a diagnostics receipt".into());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Artifact emission refusal laws (write_manifest_and_sidecar,
// emit_result_receipt).
// ---------------------------------------------------------------------------

#[test]
fn unwritable_manifest_directory_refuses() -> TestResult {
    let dir = fixture_dir("output-parent-blocked")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"not a directory")
        .map_err(|error| format!("write blocker: {error}"))?;
    let mut args = generate_args(&dir, &receipt);
    args.output = blocker.join("release-manifest-v2.json");
    let error = expect_refusal(cmd_release_manifest(&args), "blocked output")?;
    expect_message(&error, "cannot create manifest directory", "blocked output")
}

#[test]
fn unwritable_result_directory_refuses() -> TestResult {
    let dir = fixture_dir("result-parent-blocked")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let blocker = dir.join("blocker");
    std::fs::write(&blocker, b"not a directory")
        .map_err(|error| format!("write blocker: {error}"))?;
    let mut args = generate_args(&dir, &receipt);
    args.result_out = blocker.join("release-manifest-v2.result.json");
    let error = expect_refusal(cmd_release_manifest(&args), "blocked result")?;
    expect_message(
        &error,
        "cannot create result receipt directory",
        "blocked result",
    )
}

#[test]
fn unwritable_github_output_refuses() -> TestResult {
    let dir = fixture_dir("github-output-blocked")?;
    let receipt = dir.join("topology-publish.receipt.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let blocked = dir.join("blocked-github-output");
    std::fs::create_dir_all(&blocked).map_err(|error| format!("create blocker: {error}"))?;
    let mut args = generate_args(&dir, &receipt);
    args.github_output = Some(blocked);
    let error = expect_refusal(cmd_release_manifest(&args), "blocked github output")?;
    expect_message(&error, "cannot open GitHub output", "blocked github output")
}

// ---------------------------------------------------------------------------
// Timestamp and artifact-reference projection laws.
// ---------------------------------------------------------------------------

#[test]
fn generated_at_utc_rejects_a_pre_epoch_clock() -> TestResult {
    let instant = UNIX_EPOCH
        .checked_sub(std::time::Duration::from_secs(1))
        .ok_or("pre-epoch instants must be representable")?;
    let error = match generated_at_utc(instant) {
        Ok(rendered) => return Err(format!("a pre-epoch clock rendered {rendered}").into()),
        Err(error) => error,
    };
    if error.kind() != CargoAllowErrorKind::InstrumentFailure {
        return Err(format!("a pre-epoch clock must fail as an instrument: {error}").into());
    }
    expect_message(&error, "clock precedes the Unix epoch", "pre-epoch clock")
}

#[test]
fn generated_at_utc_rejects_a_clock_beyond_the_calendar() -> TestResult {
    let seconds = 3_900_000_u64 * 86_400;
    let instant = UNIX_EPOCH
        .checked_add(std::time::Duration::from_secs(seconds))
        .ok_or("far-future instants must be representable")?;
    let error = match generated_at_utc(instant) {
        Ok(rendered) => return Err(format!("a far-future clock rendered {rendered}").into()),
        Err(error) => error,
    };
    if error.kind() != CargoAllowErrorKind::InstrumentFailure {
        return Err(format!("a far-future clock must fail as an instrument: {error}").into());
    }
    expect_message(&error, "exceeds the supported calendar", "far-future clock")
}

#[test]
fn receipt_locations_follow_the_manifest_even_outside_the_checkout() -> TestResult {
    let dir = fixture_dir("release-root")?;
    let conventional = dir.join("target/cargo-allow");
    let receipt = conventional.join("receipt.json");
    let root = evidence_root(&conventional.join("release-manifest-v2.json"), false)?;
    if root != dir.0 || artifact_reference(&root, &receipt)? != "target/cargo-allow/receipt.json" {
        return Err("workspace layout changed".into());
    }
    let nested = dir.join("bundle");
    let standalone = evidence_root(&nested.join("release-manifest-v2.json"), false)?;
    if standalone != nested
        || artifact_reference(&standalone, &receipt).is_ok()
        || artifact_reference(&standalone, &nested.join("sub/receipt.json"))? != "sub/receipt.json"
    {
        return Err("standalone reference escaped its bundle".into());
    }
    Ok(())
}

#[test]
fn null_marker_with_verified_existing_rows_completes() -> TestResult {
    let dir = fixture_dir("verified-existing-null-marker")?;
    let receipt = dir.join("topology-publish.receipt.json");
    let mut document = published_receipt_document();
    set_field(&mut document, "first_irreversible_row", Value::Null)?;
    let rows = document
        .get_mut("rows")
        .and_then(Value::as_array_mut)
        .ok_or("fixture rows are missing")?;
    for row in rows.iter_mut() {
        let object = row.as_object_mut().ok_or("fixture row is not an object")?;
        object.insert("state".to_string(), json!("verified_existing"));
    }
    write_receipt(&receipt, &document)?;
    let mut args = generate_args(&dir, &receipt);
    args.require_result = Some("complete".to_string());
    cmd_release_manifest(&args)
        .map_err(|error| format!("verified-existing rows must generate: {error}"))?;
    let result_bytes = receipt_bytes(&args.result_out)?;
    let result: Value =
        serde_json::from_slice(&result_bytes).map_err(|error| format!("receipt: {error}"))?;
    if result.get("result").and_then(Value::as_str) != Some("complete") {
        return Err(format!(
            "verified-existing evidence must reach complete, got {:?}",
            result.get("result")
        )
        .into());
    }
    Ok(())
}

fn retained_manifest(
    name: &str,
) -> Result<(ManifestFixture, ReleaseManifestArgs), Box<dyn std::error::Error>> {
    let root = fixture_dir(name)?;
    let dir = root.join("bundle");
    let assets = dir.join("release-assets");
    std::fs::create_dir_all(&assets)?;
    let topology = dir.join("topology.receipt.json");
    let package = assets.join("package.receipt.json");
    let install = assets.join("install.receipt.json");
    write_receipt(&topology, &published_receipt_document())?;
    write_receipt(
        &package,
        &binary_receipt_document(BINARY_PACKAGE_RECEIPT_SCHEMA, true),
    )?;
    write_receipt(
        &install,
        &binary_receipt_document(BINARY_INSTALL_RECEIPT_SCHEMA, true),
    )?;
    let mut args = generate_args(&dir, &topology);
    args.binary_package_receipt = Some(package);
    args.binary_install_receipt = Some(install);
    args.require_result = Some("complete".to_string());
    cmd_release_manifest(&args)?;
    args.manifest = Some(args.output.clone());
    args.result_out = dir.join("replay.json");
    cmd_release_manifest(&args)?;
    Ok((root, args))
}

fn verify_refused_evidence(args: &ReleaseManifestArgs, result: &str, gaps: usize) -> TestResult {
    let refusal = expect_refusal(cmd_release_manifest(args), result)?;
    let action = refusal
        .next_step()
        .ok_or("missing evidence recovery action")?;
    let required = match result {
        "incomplete_pre_publication" => "keep the reviewed snapshot unchanged",
        "missing_artifact" => "recover the original bundle",
        "checksum_conflict" | "identity_conflict" => "conflicting bytes",
        _ => "evidence",
    };
    if !action.contains(required) {
        return Err(format!("unexpected recovery for {result}: {action}").into());
    }
    let recorded: Value = serde_json::from_slice(&receipt_bytes(&args.result_out)?)?;
    if str_field_of(&recorded, &["result"])? != result
        || array_len_of(&recorded, &["gaps"])? != gaps
        || str_field_of(&recorded, &["manifest_sha256"])?
            != canonical_sha256(&receipt_bytes(&args.output)?)
    {
        return Err(format!("invalid {result} receipt: {recorded}").into());
    }
    Ok(())
}

#[test]
fn validation_checks_each_explicit_identity_before_replaying_the_bundle() -> TestResult {
    let (_root, retained) = retained_manifest("explicit-expectations")?;
    let path = retained.output.to_str().ok_or("non-UTF-8 fixture path")?;
    let original = receipt_bytes(&retained.output)?;
    for (flag, wrong, right) in [
        ("--version", "0.2.1", Some(VERSION)),
        ("--tag", "v0.2.1", Some("v0.2.0")),
        (
            "--repository",
            "other/repo",
            Some("EffortlessMetrics/cargo-allow"),
        ),
        ("--commit", "other-commit", Some(COMMIT)),
        ("--tree", "other-tree", Some(TREE)),
        ("--workflow-run-id", "4428", Some("4427")),
        ("--workflow-attempt", "2", None),
    ] {
        let mut args = ReleaseManifestArgs::try_parse_from([
            "release-manifest",
            "--manifest",
            path,
            flag,
            wrong,
        ])?;
        args.result_out = retained.result_out.clone();
        let error = expect_refusal(cmd_release_manifest(&args), flag)?;
        expect_message(&error, flag, "identify the conflicting expectation")?;
        if !error
            .next_step()
            .is_some_and(|step| step.contains("intended candidate"))
        {
            return Err(format!("missing recovery guidance for {flag}").into());
        }
        let result: Value = serde_json::from_slice(&receipt_bytes(&args.result_out)?)?;
        if str_field_of(&result, &["result"])? != "identity_conflict" {
            return Err(format!("expected identity_conflict for {flag}").into());
        }
        if let Some(right) = right {
            let mut matched = ReleaseManifestArgs::try_parse_from([
                "release-manifest",
                "--manifest",
                path,
                flag,
                right,
            ])?;
            matched.result_out = retained.result_out.clone();
            cmd_release_manifest(&matched)?;
        }
    }
    if receipt_bytes(&retained.output)? != original {
        return Err("checking an expectation changed the manifest".into());
    }
    Ok(())
}

#[test]
fn cli_refuses_generation_options_that_would_be_ignored() -> TestResult {
    for flag in [
        "--output",
        "--topology-receipt",
        "--binary-package-receipt",
        "--binary-install-receipt",
        "--auth-source",
        "--platforms",
        "--runner",
        "--rust-toolchain",
    ] {
        let parsed = ReleaseManifestArgs::try_parse_from([
            "release-manifest",
            "--manifest",
            "file",
            flag,
            "other",
        ]);
        if !matches!(parsed, Err(error) if error.kind() == clap::error::ErrorKind::ArgumentConflict)
        {
            return Err(format!("--manifest did not reject {flag}").into());
        }
    }
    for flag in ["--platforms", "--runner", "--rust-toolchain"] {
        let parsed = ReleaseManifestArgs::try_parse_from([
            "release-manifest",
            "--registry-observation",
            "file",
            "--workflow-run-id",
            "1",
            "--workflow-attempt",
            "1",
            flag,
            "other",
        ]);
        if !matches!(parsed, Err(error) if error.kind() == clap::error::ErrorKind::ArgumentConflict)
        {
            return Err(format!("--registry-observation did not reject {flag}").into());
        }
    }
    Ok(())
}

#[test]
fn supplied_authorization_digest_is_checked_without_a_separate_switch() -> TestResult {
    let dir = fixture_dir("explicit-gate-digest")?;
    let path = dir.join("topology-publish.receipt.json");
    let mut doc = published_receipt_document();
    set_field(&mut doc, "authorization", json!(digest('b')))?;
    write_receipt(&path, &doc)?;
    let mut args = generate_args(&dir, &path);
    args.authorization_digest = Some(digest('c'));
    let error = expect_refusal(cmd_release_manifest(&args), "different digest")?;
    expect_message(&error, "authorization differs", "digest mismatch")?;
    args.authorization_digest = Some(digest('b'));
    cmd_release_manifest(&args)?;
    Ok(())
}

#[test]
fn retained_receipts_must_still_exist_and_match_every_byte() -> TestResult {
    let (_root, mut args) = retained_manifest("retained-evidence")?;
    let exact = receipt_bytes(&args.output)?;
    let envelope: ReleaseManifestEnvelopeV2 = serde_json::from_slice(&exact)?;
    let dir = args.output.parent().ok_or("no manifest directory")?;
    let receipts = [
        &args.topology_receipt,
        args.binary_package_receipt
            .as_ref()
            .ok_or("missing package")?,
        args.binary_install_receipt
            .as_ref()
            .ok_or("missing install")?,
    ];
    for (number, file) in receipts.iter().enumerate() {
        let before = receipt_bytes(file)?;
        let mut altered = before.clone();
        altered.push(b'\n');
        std::fs::write(file, altered)?;
        verify_refused_evidence(&args, "checksum_conflict", 1)?;
        std::fs::remove_file(file)?;
        verify_refused_evidence(&args, "missing_artifact", 1)?;
        std::fs::write(file, before)?;
        let retained = envelope
            .payload
            .consumed_evidence
            .get(number)
            .ok_or("missing reference")?;
        if &dir.join(&retained.path) != *file {
            return Err(format!("unresolvable reference {}", retained.path).into());
        }
        cmd_release_manifest(&args)?;
    }
    for file in receipts {
        std::fs::remove_file(file)?;
    }
    verify_refused_evidence(&args, "missing_artifact", 3)?;
    args.require_result = None;
    verify_refused_evidence(&args, "missing_artifact", 3)?;
    if receipt_bytes(&args.output)? != exact {
        return Err("validation rewrote the selected bytes".into());
    }
    Ok(())
}

#[test]
fn retained_receipts_cannot_be_removed_or_relabelled() -> TestResult {
    let (_root, args) = retained_manifest("retained-labels")?;
    let original: ReleaseManifestEnvelopeV2 =
        serde_json::from_slice(&receipt_bytes(&args.output)?)?;
    for change in [
        "missing",
        "duplicate",
        "path",
        "class",
        "schema",
        "producer",
        "posture",
        "claim",
        "row",
    ] {
        let mut altered = original.clone();
        let evidence = &mut altered.payload.consumed_evidence;
        let first = evidence.first_mut().ok_or("no topology")?;
        match change {
            "missing" => evidence.clear(),
            "duplicate" => evidence.extend_from_within(..1),
            "path" => altered.artifact_references.clear(),
            "class" => first.result_class = "unverified".to_string(),
            "schema" => first.schema_id = BINARY_INSTALL_RECEIPT_SCHEMA.to_string(),
            "producer" => first.producer = "other-producer".to_string(),
            "posture" => {
                altered.payload.publication_posture =
                    ReleaseManifestPublicationPostureV2::Unpublished
            }
            "claim" => altered.payload.claim_boundary = "guaranteed support".to_string(),
            "row" => {
                altered
                    .payload
                    .package_rows
                    .first_mut()
                    .ok_or("no row")?
                    .crate_digest = Some(digest('8'))
            }
            _ => return Err("unknown test".into()),
        }
        write_receipt(&args.output, &serde_json::to_value(altered)?)?;
        expect_refusal(cmd_release_manifest(&args), change)?;
        let result: Value = serde_json::from_slice(&receipt_bytes(&args.result_out)?)?;
        if str_field_of(&result, &["result"])? == "complete"
            || array_len_of(&result, &["gaps"])? == 0
        {
            return Err(format!("false complete after {change}").into());
        }
    }
    Ok(())
}

#[test]
fn retained_receipts_are_checked_even_if_a_substitution_is_rehashed() -> TestResult {
    let (_root, args) = retained_manifest("retained-rehashed")?;
    let mut envelope: ReleaseManifestEnvelopeV2 =
        serde_json::from_slice(&receipt_bytes(&args.output)?)?;
    let install = args
        .binary_install_receipt
        .as_ref()
        .ok_or("missing install")?;
    let mut document = binary_receipt_document(BINARY_INSTALL_RECEIPT_SCHEMA, true);
    set_field(&mut document, "commit", json!("other"))?;
    write_receipt(install, &document)?;
    envelope
        .payload
        .consumed_evidence
        .last_mut()
        .ok_or("no install")?
        .sha256 = canonical_sha256(&receipt_bytes(install)?);
    write_receipt(&args.output, &serde_json::to_value(envelope)?)?;
    verify_refused_evidence(&args, "identity_conflict", 1)
}

#[test]
fn retained_receipts_travel_with_the_bundle_and_reject_path_aliases() -> TestResult {
    let (root, mut args) = retained_manifest("retained-relocation")?;
    let before = args.output.parent().ok_or("missing directory")?;
    let moved = root.join("retained-moved");
    std::fs::rename(before, &moved)?;
    args.output = moved.join("release-manifest-v2.json");
    args.manifest = Some(args.output.clone());
    args.result_out = moved.join("result.json");
    cmd_release_manifest(&args)?;
    let original: ReleaseManifestEnvelopeV2 =
        serde_json::from_slice(&receipt_bytes(&args.output)?)?;
    for name in [
        "",
        ".",
        "../topology.receipt.json",
        "release-assets/../topology.receipt.json",
        "release-assets//package.receipt.json",
        "/topology.receipt.json",
        "D:/tmp/receipt",
        r".\topology.receipt.json",
        "release-assets",
    ] {
        let mut altered = original.clone();
        altered
            .payload
            .consumed_evidence
            .first_mut()
            .ok_or("missing row")?
            .path = name.to_string();
        write_receipt(&args.output, &serde_json::to_value(altered)?)?;
        verify_refused_evidence(&args, "malformed_artifact", 1)?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn retained_receipts_reject_symlinks_even_to_matching_bytes() -> TestResult {
    let (_root, args) = retained_manifest("retained-link")?;
    let dir = args.output.parent().ok_or("missing directory")?;
    let original = dir.join("renamed");
    std::fs::rename(&args.topology_receipt, &original)?;
    std::os::unix::fs::symlink(&original, &args.topology_receipt)?;
    verify_refused_evidence(&args, "malformed_artifact", 1)?;
    std::fs::remove_file(&args.topology_receipt)?;
    std::fs::rename(original, &args.topology_receipt)?;
    let assets = dir.join("release-assets");
    let hidden = dir.join("renamed-assets");
    std::fs::rename(&assets, &hidden)?;
    std::os::unix::fs::symlink(hidden, assets)?;
    verify_refused_evidence(&args, "malformed_artifact", 2)
}

#[test]
fn result_and_workflow_outputs_cannot_replace_a_selected_artifact() -> TestResult {
    let (_root, original) = retained_manifest("retained-outputs")?;
    for path in [
        original.output.clone(),
        original.output.with_extension("sha256"),
        original.topology_receipt.clone(),
        original
            .binary_install_receipt
            .clone()
            .ok_or("no install")?,
    ] {
        let before = receipt_bytes(&path)?;
        for generate in [true, false] {
            for workflow in [true, false] {
                let mut args = original.clone();
                if generate {
                    args.manifest = None;
                }
                if workflow {
                    args.github_output = Some(path.clone());
                } else {
                    args.result_out = path.clone();
                }
                expect_refusal(cmd_release_manifest(&args), "output alias")?;
                if receipt_bytes(&path)? != before {
                    return Err(format!("output changed {}", path.display()).into());
                }
            }
        }
    }
    Ok(())
}

#[test]
fn damaged_manifest_cannot_turn_an_omitted_input_into_a_report() -> TestResult {
    let (_root, args) = retained_manifest("omitted-input")?;
    let mut envelope: ReleaseManifestEnvelopeV2 =
        serde_json::from_slice(&receipt_bytes(&args.output)?)?;
    let omitted = envelope
        .payload
        .consumed_evidence
        .pop()
        .ok_or("missing row")?;
    let input = evidence_root(&args.output, false)?.join(omitted.path);
    let original = receipt_bytes(&input)?;
    let previous = receipt_bytes(&args.result_out)?;
    write_receipt(&args.output, &serde_json::to_value(envelope)?)?;

    for workflow in [true, false] {
        let mut replay = args.clone();
        if workflow {
            replay.github_output = Some(input.clone());
        } else {
            replay.result_out = input.clone();
        }
        expect_refusal(cmd_release_manifest(&replay), "omitted input")?;
        if receipt_bytes(&input)? != original || receipt_bytes(&args.result_out)? != previous {
            return Err("a failed output check changed retained evidence".into());
        }
    }
    Ok(())
}

#[test]
fn replay_updates_its_prior_receipt_and_preserves_other_step_outputs() -> TestResult {
    let (_root, mut args) = retained_manifest("prior-outputs")?;
    let output = args.result_out.with_extension("txt");
    args.github_output = Some(output.clone());
    let previous = "previous-value=one=two\r\nkey_2=three\n";
    std::fs::write(&output, previous)?;
    cmd_release_manifest(&args)?;
    if std::fs::read_to_string(&output)? != format!("{previous}result=complete\n") {
        return Err("an earlier workflow output changed".into());
    }
    for text in [
        "unfinished=value",
        "not a workflow output\n",
        "{\"arbitrary\":true}\n",
    ] {
        std::fs::write(&output, text)?;
        expect_refusal(cmd_release_manifest(&args), "unrelated workflow file")?;
        if receipt_bytes(&output)? != text.as_bytes() {
            return Err("a refused workflow output changed".into());
        }
    }
    args.github_output = None;
    let marker = serde_json::to_vec(&serde_json::json!({"schema": RESULT_RECEIPT_SCHEMA}))?;
    std::fs::write(&args.result_out, &marker)?;
    expect_refusal(cmd_release_manifest(&args), "unrelated receipt file")?;
    if receipt_bytes(&args.result_out)? != marker {
        return Err("a schema string alone allowed an overwrite".into());
    }
    Ok(())
}

#[test]
fn topology_generation_never_replaces_a_previous_manifest_or_checksum() -> TestResult {
    let dir = fixture_dir("protected-pair")?;
    let topology = dir.join("topology.json");
    let mut document = published_receipt_document();
    candidate_posture(&mut document)?;
    write_receipt(&topology, &document)?;
    let mut args = generate_args(&dir, &topology);
    cmd_release_manifest(&args)?;
    let original = receipt_bytes(&args.output)?;
    let checksum = args.output.with_extension("sha256");
    let sidecar = receipt_bytes(&checksum)?;
    let report = receipt_bytes(&args.result_out)?;
    args.workflow_run_id = Some(4428);
    for (index, (manifest, digest)) in [
        (Some(original.as_slice()), Some(sidecar.as_slice())),
        (None, Some(sidecar.as_slice())),
        (Some(original.as_slice()), None),
        (Some(b"other work".as_slice()), None),
        (None, Some(b"other work".as_slice())),
    ]
    .into_iter()
    .enumerate()
    {
        args.output = dir.join(format!("position-{index}.json"));
        let target_checksum = args.output.with_extension("sha256");
        let pair = [(&args.output, manifest), (&target_checksum, digest)];
        for (path, bytes) in pair {
            if let Some(bytes) = bytes {
                std::fs::write(path, bytes)?;
            }
        }
        let error = expect_refusal(cmd_release_manifest(&args), "occupied topology outputs")?;
        if !error.to_string().contains("--manifest") || receipt_bytes(&args.result_out)? != report {
            return Err(format!("expected guidance and an unchanged receipt, got {error}").into());
        }
        for (path, bytes) in pair {
            if path.try_exists()? != bytes.is_some()
                || (bytes.is_some() && Some(receipt_bytes(path)?.as_slice()) != bytes)
            {
                return Err(format!("generation changed {}", path.display()).into());
            }
        }
    }
    Ok(())
}

#[test]
fn unpublished_candidate_cannot_satisfy_public_completion() -> TestResult {
    let dir = fixture_dir("unpublished-snapshot")?;
    let topology = dir.join("topology.json");
    let mut receipt = published_receipt_document();
    candidate_posture(&mut receipt)?;
    write_receipt(&topology, &receipt)?;
    let mut args = generate_args(&dir, &topology);
    args.require_result = Some("incomplete_pre_publication".into());
    cmd_release_manifest(&args)?;
    let envelope: ReleaseManifestEnvelopeV2 =
        serde_json::from_slice(&receipt_bytes(&args.output)?)?;
    if envelope.authorization_reference.is_some() || !envelope.instrument_diagnostics.is_empty() {
        return Err(
            "an unpublished snapshot must not fabricate authorization or diagnostics".into(),
        );
    }
    args.manifest = Some(args.output.clone());
    cmd_release_manifest(&args)?;
    args.require_result = Some("complete".into());
    verify_refused_evidence(&args, "incomplete_pre_publication", 0)
}

#[test]
fn release_identity_rejects_a_different_tag_even_without_binary_receipts() -> TestResult {
    let dir = fixture_dir("identity-tag-drift")?;
    let receipt = dir.join("topology.json");
    write_receipt(&receipt, &published_receipt_document())?;
    let mut args = generate_args(&dir, &receipt);
    args.tag = Some("v0.1.11".to_string());
    let error = expect_refusal(cmd_release_manifest(&args), "selected tag drift")?;
    expect_message(&error, "does not match expected tag", "selected tag drift")?;
    if args.output.exists() {
        return Err("tag drift produced an envelope".into());
    }
    Ok(())
}

#[test]
fn retained_envelope_rejects_unknown_claims_at_every_level() -> TestResult {
    let (_root, args) = retained_manifest("retained-unknown")?;
    let original: Value = serde_json::from_slice(&receipt_bytes(&args.output)?)?;
    for location in [
        "",
        "/payload",
        "/payload/package_rows/0",
        "/payload/consumed_evidence/0",
    ] {
        let mut altered = original.clone();
        let record = altered
            .pointer_mut(location)
            .ok_or("missing fixture field")?;
        set_field(record, "unchecked_approval", json!(true))?;
        write_receipt(&args.output, &altered)?;
        let error = expect_refusal(cmd_release_manifest(&args), "extra claim")?;
        expect_message(&error, "unknown field", "closed contract")?;
    }
    Ok(())
}
