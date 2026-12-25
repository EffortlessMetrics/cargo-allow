//! Typed ReleaseManifestV2 producer and validator for the release workflow
//! (#2497).
//!
//! This command is the manifest's semantic authority: it reads the exact
//! topology publication receipt (plus optional binary receipts), reconciles
//! every published package row through the typed publication adapter
//! (#3761), assembles the governed ReleaseManifestEnvelopeV2, and re-validates
//! the exact written bytes with `validate_release_manifest_v2`. The emitted
//! typed result receipt is the only progression evidence: the workflow gates
//! attestation and release creation on it. Shell orchestration stages files
//! and invokes this command; it never decides version, equality, or result.

#[path = "release_manifest_selected.rs"]
mod selected;

use crate::report_outputs::Destination;
use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_report::{
    ConsumedEvidenceV1, PackageRowClassV1, PublicationStateV1, ReconciledPackagePublicationV1,
    ReleaseManifestAuthenticationV2, ReleaseManifestEnvelopeV2, ReleaseManifestOperationV2,
    ReleaseManifestPackageRowV2, ReleaseManifestPayloadV2, ReleaseManifestPublicationPostureV2,
    ReleaseManifestResultV2, ReleaseManifestSupportPostureV2, ReleaseVersionV1,
    validate_release_manifest_v2,
};
use clap::Parser;
use effortless_repo_edit::SingleTargetApplyMode;
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const RESULT_RECEIPT_SCHEMA: &str = "cargo-allow.release-manifest-result.v1";
const TOPOLOGY_RECEIPT_SCHEMA: &str = "cargo-allow.topology-publish-receipt.v1";
const BINARY_PACKAGE_RECEIPT_SCHEMA: &str = "cargo-allow.release-binary-package.v1";
const BINARY_INSTALL_RECEIPT_SCHEMA: &str = "cargo-allow.release-binary-install.v1";
const MANIFEST_WORKFLOW_PATH: &str = ".github/workflows/release.yml";
const CLAIM_BOUNDARY: &str = "topology-derived package identity and release evidence only; this manifest does not authorize publication or claim source, runtime, platform, or support completeness";
const LIMITATIONS: [&str; 2] = [
    "candidate rows come from the exact topology publisher receipt",
    "binary evidence is limited to the referenced receipt and verified target",
];

/// Produce or validate the typed ReleaseManifestV2 release evidence (#2497).
#[derive(Debug, Clone, Parser)]
#[command(disable_version_flag = true)]
pub(crate) struct ReleaseManifestArgs {
    /// Product version, for example 0.2.0. Shared prerequisites keep their own versions.
    #[arg(long)]
    version: Option<String>,
    /// GitHub repository full name.
    #[arg(long)]
    repository: Option<String>,
    /// Selected release tag, for example v0.2.0. A snapshot can precede tag creation.
    #[arg(long)]
    tag: Option<String>,
    /// Exact candidate commit identity.
    #[arg(long)]
    commit: Option<String>,
    /// Exact candidate tree identity.
    #[arg(long)]
    tree: Option<String>,
    /// Authentication class for generation. Use crates_io_api_token, never a credential.
    #[arg(long)]
    auth_source: Option<String>,
    /// Check a published topology receipt against the compiled authorization digest.
    #[arg(long)]
    authorization_digest: Option<String>,
    /// Run that prepared the manifest. During verification, require this run.
    #[arg(long)]
    workflow_run_id: Option<u64>,
    /// Attempt that prepared the snapshot. During verification, require this attempt.
    #[arg(long)]
    workflow_attempt: Option<u32>,
    /// Prepare the snapshot from preflight JSON and its sibling packages/
    /// beneath the output directory. Keep the five Linux files beside --output.
    #[arg(long, requires_all = ["workflow_run_id", "workflow_attempt"],
        conflicts_with_all = ["manifest", "topology_receipt", "binary_package_receipt",
          "binary_install_receipt", "authorization_digest", "require_published_topology",
          "expected_topology_receipt_sha256", "platforms", "rust_toolchain", "runner"])]
    registry_observation: Option<PathBuf>,
    /// Space-separated platforms for topology generation.
    #[arg(long, default_value = "linux")]
    platforms: String,
    /// Toolchain used for the release binary evidence.
    #[arg(long, default_value = "stable")]
    rust_toolchain: String,
    /// Runner used for the release binary evidence.
    #[arg(long, default_value = "ubuntu-latest")]
    runner: String,
    /// Verified binary package receipt (requires the install receipt too).
    #[arg(long)]
    binary_package_receipt: Option<PathBuf>,
    /// Clean-install binary receipt (requires the package receipt too).
    #[arg(long)]
    binary_install_receipt: Option<PathBuf>,
    /// Exact topology publisher receipt.
    #[arg(
        long,
        default_value = "target/cargo-allow/topology-publish.receipt.json"
    )]
    topology_receipt: PathBuf,
    /// Require the published-topology law (public release entry).
    #[arg(long)]
    require_published_topology: bool,
    /// Expected digest of the downloaded topology receipt bytes.
    #[arg(long)]
    expected_topology_receipt_sha256: Option<String>,
    /// Verify an existing manifest and its original files. Any supplied version,
    /// repository, tag, commit, tree, run or attempt must match the manifest.
    #[arg(long, conflicts_with_all = ["output", "topology_receipt", "binary_package_receipt",
          "binary_install_receipt", "auth_source", "platforms", "rust_toolchain", "runner"])]
    manifest: Option<PathBuf>,
    /// Choose a fresh manifest and .sha256 path. A matching pair is checked
    /// in place. To verify an existing manifest use --manifest.
    #[arg(long, default_value = "target/cargo-allow/release-manifest-v2.json")]
    output: PathBuf,
    /// Required typed result for progression; a different result fails closed.
    #[arg(long)]
    require_result: Option<String>,
    /// Typed result receipt output path.
    #[arg(
        long,
        default_value = "target/cargo-allow/release-manifest-v2.result.json"
    )]
    result_out: PathBuf,
    /// GitHub Actions output file that receives a `result=<name>` line.
    #[arg(long)]
    github_output: Option<PathBuf>,
}

/// The typed progression receipt: schema identity, the exact manifest bytes
/// it names, the required phase result, and the validator's typed outcome.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ReleaseManifestResultReceiptV1<'a> {
    schema: &'a str,
    mode: &'a str,
    manifest_path: String,
    manifest_sha256: Option<String>,
    required_result: Option<String>,
    result: String,
    gaps: Vec<String>,
}

/// One topology receipt row after the candidate identity law held.
struct CandidateRow {
    logical_id: String,
    name: String,
    version: String,
    order: u32,
    local_checksum: String,
    registry_checksum: Option<String>,
    state: String,
}

/// Binary receipt evidence retained per the #3761 evidence-reference law.
struct BinaryEvidence {
    package: ConsumedEvidenceV1,
    install: ConsumedEvidenceV1,
    attestation_verified: bool,
}

struct LoadedReceipt {
    digest: String,
    document: Value,
}

fn refusal(message: impl std::fmt::Display) -> CargoAllowError {
    CargoAllowError::with_kind(CargoAllowErrorKind::InvalidConfig, message.to_string())
}

fn artifact_failure(message: impl std::fmt::Display) -> CargoAllowError {
    CargoAllowError::with_kind(CargoAllowErrorKind::Artifact, message.to_string())
}

fn canonical_sha256(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("sha256:{hex}")
}

fn result_name(result: &ReleaseManifestResultV2) -> CargoAllowResult<String> {
    serde_json::to_value(result)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "release-manifest: typed result does not render a name",
            )
        })
}

fn parse_required_result(value: &str) -> CargoAllowResult<ReleaseManifestResultV2> {
    serde_json::from_value::<ReleaseManifestResultV2>(Value::String(value.to_string())).map_err(
        |_| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                format!(
                    "release-manifest: unknown required result {value:?}; use a typed ReleaseManifestResultV2 snake_case name"
                ),
            )
        },
    )
}

fn load_receipt(file: &ReceiptFile, schema: &str) -> CargoAllowResult<LoadedReceipt> {
    let path = Path::new(&file.reference);
    let digest = file.digest.clone();
    let bytes = &file.bytes;
    let document: Value = allow_report::decode_release_evidence(bytes).map_err(|error| {
        refusal(format!(
            "release-manifest: invalid receipt {}: {error}",
            path.display()
        ))
    })?;
    if !document.is_object() {
        return Err(refusal(format!(
            "release-manifest: invalid receipt {}: JSON payload is not an object",
            path.display()
        )));
    }
    let observed_schema = document
        .get("schema_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if observed_schema != schema {
        return Err(refusal(format!(
            "release-manifest: unsupported receipt schema in {}",
            path.display()
        )));
    }
    let schema_version = document
        .get("schema_version")
        .and_then(Value::as_u64)
        .unwrap_or_default();
    if schema_version != 1 {
        return Err(refusal(format!(
            "release-manifest: unsupported receipt schema in {}",
            path.display()
        )));
    }
    Ok(LoadedReceipt { digest, document })
}

fn str_field<'a>(document: &'a Value, field: &str) -> Option<&'a str> {
    document.get(field).and_then(Value::as_str)
}

fn valid_prefixed_digest(value: &str) -> bool {
    let digest = value.strip_prefix("sha256:").unwrap_or_default();
    value.starts_with("sha256:")
        && digest.len() == 64
        && digest
            .chars()
            .all(|character| character.is_ascii_hexdigit())
}

fn valid_unprefixed_digest(value: &str) -> bool {
    value.len() == 64 && value.chars().all(|character| character.is_ascii_hexdigit())
}

fn parse_publication_state(value: &str) -> CargoAllowResult<PublicationStateV1> {
    match value {
        "missing" => Ok(PublicationStateV1::Missing),
        "published_verified" => Ok(PublicationStateV1::PublishedVerified),
        "verified_existing" => Ok(PublicationStateV1::VerifiedExisting),
        "provider_unavailable" => Ok(PublicationStateV1::ProviderUnavailable),
        other => Err(refusal(format!(
            "release-manifest: unknown publication state {other:?}; expected missing, published_verified, verified_existing, or provider_unavailable"
        ))),
    }
}

fn classification_name(classification: allow_report::PublicationClassificationV1) -> String {
    serde_json::to_value(classification)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
        .unwrap_or_else(|| "unclassified".to_string())
}

fn generated_at_utc(now: SystemTime) -> CargoAllowResult<String> {
    let elapsed = now.duration_since(UNIX_EPOCH).map_err(|_| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InstrumentFailure,
            "release-manifest: clock precedes the Unix epoch",
        )
    })?;
    ReleaseManifestEnvelopeV2::timestamp_utc(elapsed.as_secs())
        .map_err(|error| CargoAllowError::with_kind(CargoAllowErrorKind::InstrumentFailure, error))
}

/// Snapshots travel with the seven assets, including at the default path.
/// Only historical topology manifests in target/cargo-allow refer to files
/// relative to the checkout. Never look in a second root on a miss.
fn evidence_root(manifest: &Path, snapshot: bool) -> CargoAllowResult<PathBuf> {
    let absolute = std::path::absolute(manifest).map_err(refusal)?;
    let parent = absolute
        .parent()
        .ok_or_else(|| refusal("release-manifest: expected a manifest file"))?;
    if !snapshot && parent.ends_with("target/cargo-allow") {
        return parent
            .ancestors()
            .nth(2)
            .map(Path::to_path_buf)
            .ok_or_else(|| refusal("release-manifest: missing workspace root"));
    }
    Ok(parent.to_path_buf())
}

fn artifact_reference(root: &Path, path: &Path) -> CargoAllowResult<String> {
    let absolute = std::path::absolute(path).map_err(refusal)?;
    let relative = absolute.strip_prefix(root).map_err(|_| {
        refusal(format!(
            "release-manifest: receipt {} is outside the manifest root {}",
            path.display(),
            root.display()
        ))
    })?;
    let name = relative
        .to_str()
        .ok_or_else(|| refusal("release-manifest: non-UTF-8 receipt path"))?;
    Ok(name.replace(std::path::MAIN_SEPARATOR, "/"))
}

/// Keep the exact bytes and their digest together. The semantic reader must
/// consume the same snapshot that was checked against the retained digest.
struct ReceiptFile {
    reference: String,
    bytes: Vec<u8>,
    digest: String,
}

type EvidenceGap = (ReleaseManifestResultV2, String);

fn portable_reference(reference: &str) -> bool {
    !reference.contains(['\\', ':'])
        && !reference.chars().any(char::is_control)
        && reference
            .split('/')
            .all(|part| !matches!(part, "" | "." | ".."))
}

fn read_receipt(root: &Path, reference: &str) -> Result<ReceiptFile, EvidenceGap> {
    use ReleaseManifestResultV2::{MalformedArtifact, MissingArtifact};
    let invalid = || {
        (
            MalformedArtifact,
            format!("invalid receipt path {reference:?}"),
        )
    };
    if !portable_reference(reference) {
        return Err(invalid());
    }
    let unavailable = |error: std::io::Error| {
        (
            MissingArtifact,
            format!("invalid receipt {reference}: {error}"),
        )
    };
    let mut path = root.to_path_buf();
    let mut parts = reference.split('/').peekable();
    while let Some(part) = parts.next() {
        path.push(part);
        let meta = path.symlink_metadata().map_err(unavailable)?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                return Err(invalid());
            }
        }
        if !(if parts.peek().is_some() {
            meta.is_dir()
        } else {
            meta.is_file()
        }) {
            return Err(invalid());
        }
    }
    let bytes = selected::read_input(&path).map_err(|error| match error {
        allow_core::CappedReadError::Io(source) => unavailable(source),
        other => (
            MalformedArtifact,
            format!("invalid receipt {reference}: {other}"),
        ),
    })?;
    Ok(ReceiptFile {
        reference: reference.to_owned(),
        digest: canonical_sha256(&bytes),
        bytes,
    })
}

fn generation_inputs(args: &ReleaseManifestArgs) -> CargoAllowResult<Vec<ReceiptFile>> {
    let root = evidence_root(&args.output, args.registry_observation.is_some())?;
    let paths = if let Some(registry) = &args.registry_observation {
        selected::paths(&args.output, registry)?
    } else {
        std::iter::once(&args.topology_receipt)
            .chain(args.binary_package_receipt.iter())
            .chain(args.binary_install_receipt.iter())
            .cloned()
            .collect()
    };
    paths
        .iter()
        .map(|path| {
            let reference = artifact_reference(&root, path)?;
            read_receipt(&root, &reference)
                .map_err(|(_, reason)| refusal(format!("release-manifest: {reason}")))
        })
        .collect()
}

/// The full topology receipt law: schema, digest binding, release identity,
/// publication posture, and the irreversible-row marker contract.
fn load_topology_evidence(
    args: &ReleaseManifestArgs,
    file: &ReceiptFile,
) -> CargoAllowResult<LoadedReceipt> {
    let topology = load_receipt(file, TOPOLOGY_RECEIPT_SCHEMA)?;
    let require_published = args.require_published_topology;
    let expected_digest = args
        .expected_topology_receipt_sha256
        .as_deref()
        .unwrap_or_default();
    if require_published && expected_digest.is_empty() {
        return Err(refusal(
            "release-manifest: public release requires the downloaded topology receipt digest",
        ));
    }
    if args.expected_topology_receipt_sha256.is_some() && expected_digest != topology.digest {
        return Err(refusal(
            "release-manifest: topology receipt digest differs from the downloaded evidence",
        ));
    }
    let commit = args.commit.as_deref().unwrap_or_default();
    let tree = args.tree.as_deref().unwrap_or_default();
    if str_field(&topology.document, "commit") != Some(commit)
        || str_field(&topology.document, "tree") != Some(tree)
    {
        return Err(refusal(
            "release-manifest: topology receipt identity disagrees with release",
        ));
    }
    if str_field(&topology.document, "mode") != Some("cargo-allow")
        || topology.document.get("complete").and_then(Value::as_bool) != Some(true)
    {
        return Err(refusal(
            "release-manifest: topology receipt is not a complete cargo-allow candidate",
        ));
    }
    let raw_rows = topology
        .document
        .get("rows")
        .and_then(Value::as_array)
        .ok_or_else(|| refusal("release-manifest: topology receipt has no package rows"))?;
    if raw_rows.is_empty() {
        return Err(refusal(
            "release-manifest: topology receipt has no package rows",
        ));
    }
    let publish = topology
        .document
        .get("publish")
        .and_then(Value::as_bool)
        .ok_or_else(|| {
            refusal("release-manifest: topology receipt publish field must be a Boolean")
        })?;
    if require_published && !publish {
        return Err(refusal(
            "release-manifest: public release requires published topology evidence",
        ));
    }
    if publish {
        if topology.document.get("complete").and_then(Value::as_bool) != Some(true) {
            return Err(refusal(
                "release-manifest: published topology receipt is not complete",
            ));
        }
        if str_field(&topology.document, "incident_state") != Some("none") {
            return Err(refusal(
                "release-manifest: published topology receipt records an incident",
            ));
        }
        require_irreversible_row_marker(&topology.document, raw_rows)?;
    }
    let topology_sha = str_field(&topology.document, "topology_sha256").unwrap_or_default();
    let lock_sha = str_field(&topology.document, "cargo_lock_sha256").unwrap_or_default();
    if !valid_unprefixed_digest(topology_sha) {
        return Err(refusal("release-manifest: malformed topology digest"));
    }
    if !valid_unprefixed_digest(lock_sha) {
        return Err(refusal("release-manifest: malformed Cargo.lock digest"));
    }
    if require_published || args.authorization_digest.is_some() {
        let authorization = args.authorization_digest.as_deref().unwrap_or_default();
        if !publish
            || !valid_prefixed_digest(authorization)
            || str_field(&topology.document, "authorization") != Some(authorization)
        {
            return Err(refusal(
                "release-manifest: publication authorization differs from the release gate",
            ));
        }
    }
    Ok(topology)
}

/// The published-marker contract: a null marker means every row already
/// existed exactly; a present marker must be a positive row order.
fn require_irreversible_row_marker(document: &Value, raw_rows: &[Value]) -> CargoAllowResult<()> {
    let Some(marker) = document.get("first_irreversible_row") else {
        return Err(refusal(
            "release-manifest: published topology receipt lacks an irreversible-row marker",
        ));
    };
    if marker.is_null() {
        let all_verified_existing = raw_rows
            .iter()
            .all(|row| str_field(row, "state") == Some("verified_existing"));
        if !all_verified_existing {
            return Err(refusal(
                "release-manifest: newly published rows require an irreversible-row marker",
            ));
        }
        return Ok(());
    }
    let order = marker.as_u64().filter(|_| !marker.is_boolean());
    if !matches!(order, Some(order) if order > 0) {
        return Err(refusal(
            "release-manifest: published topology receipt has an invalid irreversible-row marker",
        ));
    }
    Ok(())
}

/// The candidate identity law every row must satisfy regardless of posture.
fn candidate_row(
    raw: &Value,
    version: &str,
    seen_names: &mut Vec<String>,
    seen_logical_ids: &mut Vec<String>,
    seen_orders: &mut Vec<u64>,
) -> CargoAllowResult<CandidateRow> {
    let logical_id = str_field(raw, "logical_id").unwrap_or_default();
    let name = str_field(raw, "name").unwrap_or_default();
    let row_version = str_field(raw, "version").unwrap_or_default();
    let order = raw.get("release_order").and_then(Value::as_u64);
    let local_checksum = str_field(raw, "local_checksum").unwrap_or_default();
    if logical_id.is_empty()
        || name.is_empty()
        || row_version.is_empty()
        || order.is_none()
        || local_checksum.is_empty()
    {
        return Err(refusal(
            "release-manifest: topology receipt row is incomplete",
        ));
    }
    if ReleaseVersionV1::parse(row_version).is_err() {
        return Err(refusal(format!(
            "release-manifest: package version {row_version} for {name} is not a validated typed release identity"
        )));
    }
    if row_version != version {
        return Err(refusal(format!(
            "release-manifest: package version {row_version} for {name} is not the selected release identity {version}"
        )));
    }
    let order = order.unwrap_or_default();
    if order == 0
        || seen_names.iter().any(|seen| seen == name)
        || seen_logical_ids.iter().any(|seen| seen == logical_id)
        || seen_orders.contains(&order)
    {
        return Err(refusal(
            "release-manifest: topology receipt contains duplicate package identity",
        ));
    }
    seen_names.push(name.to_string());
    seen_logical_ids.push(logical_id.to_string());
    seen_orders.push(order);
    if !valid_prefixed_digest(local_checksum) {
        return Err(refusal(format!(
            "release-manifest: malformed crate digest for {name}"
        )));
    }
    Ok(CandidateRow {
        logical_id: logical_id.to_string(),
        name: name.to_string(),
        version: row_version.to_string(),
        order: u32::try_from(order).map_err(|_| {
            refusal(format!(
                "release-manifest: release order {order} for {name} exceeds the manifest order range"
            ))
        })?,
        local_checksum: local_checksum.to_string(),
        registry_checksum: raw
            .get("registry_checksum")
            .and_then(Value::as_str)
            .map(str::to_string),
        state: str_field(raw, "state").unwrap_or_default().to_string(),
    })
}

/// The published-row law: registry evidence, exact equality, packaged archive
/// bytes on the public entry, and the typed reconciliation classification.
fn manifest_row_from_candidate(
    args: &ReleaseManifestArgs,
    row: &CandidateRow,
) -> CargoAllowResult<ReleaseManifestPackageRowV2> {
    let state = parse_publication_state(&row.state)?;
    if !matches!(
        state,
        PublicationStateV1::PublishedVerified | PublicationStateV1::VerifiedExisting
    ) {
        return Err(refusal(format!(
            "release-manifest: published topology row {} is not registry-verified",
            row.name
        )));
    }
    let registry_checksum = row
        .registry_checksum
        .as_deref()
        .filter(|value| valid_prefixed_digest(value))
        .ok_or_else(|| {
            refusal(format!(
                "release-manifest: registry checksum missing or malformed for published row {}",
                row.name
            ))
        })?;
    if registry_checksum != row.local_checksum {
        return Err(refusal(format!(
            "release-manifest: registry checksum disagrees with the candidate package for {} ({})",
            row.name, row.state
        )));
    }
    if args.require_published_topology {
        // The publisher pins package_target_dir() to this checkout's target;
        // ambient Cargo settings cannot select different evidence bytes.
        let package_directory = std::fs::canonicalize("target/package").map_err(|error| {
            refusal(format!(
                "release-manifest: package archive unavailable for {}: {error}",
                row.name
            ))
        })?;
        let crate_relative =
            PathBuf::from(format!("target/package/{}-{}.crate", row.name, row.version));
        let crate_file = crate_relative.canonicalize().map_err(|error| {
            refusal(format!(
                "release-manifest: package archive unavailable for {}: {error}",
                row.name
            ))
        })?;
        if crate_file.parent() != Some(package_directory.as_path()) {
            return Err(refusal(
                "release-manifest: invalid package archive identity",
            ));
        }
        let crate_bytes = allow_core::read_file_capped(&crate_file).map_err(|error| {
            refusal(format!(
                "release-manifest: package archive unavailable for {}: {error}",
                row.name
            ))
        })?;
        if canonical_sha256(&crate_bytes) != registry_checksum {
            return Err(refusal(format!(
                "release-manifest: package archive differs from publication for {}",
                row.name
            )));
        }
    }
    let publication = ReconciledPackagePublicationV1 {
        logical_id: row.logical_id.clone(),
        package_name: row.name.clone(),
        package_version: row.version.clone(),
        release_order: row.order,
        row_class: PackageRowClassV1::CargoAllowCandidate,
        state,
        expected_checksum: row.local_checksum.clone(),
        observed_registry_checksum: Some(registry_checksum.to_string()),
    };
    let classification = publication.classify();
    if !publication.is_manifest_ready() {
        return Err(refusal(format!(
            "release-manifest: row {} classified {}; only complete_exact publications may enter the manifest",
            row.name,
            classification_name(classification)
        )));
    }
    publication.manifest_row().map_err(refusal)
}

/// The unpublished-candidate row law: checksum form only, no publication
/// evidence is claimed.
fn candidate_manifest_row(row: &CandidateRow) -> CargoAllowResult<ReleaseManifestPackageRowV2> {
    let registry_checksum = match row.registry_checksum.as_deref() {
        Some(value) => {
            if !valid_prefixed_digest(value) {
                return Err(refusal(format!(
                    "release-manifest: malformed registry checksum for {}",
                    row.name
                )));
            }
            Some(value.to_string())
        }
        None => None,
    };
    Ok(ReleaseManifestPackageRowV2 {
        logical_id: row.logical_id.clone(),
        package_name: row.name.clone(),
        package_version: row.version.clone(),
        release_order: row.order,
        crate_digest: Some(row.local_checksum.clone()),
        registry_checksum,
    })
}

/// Binary receipt law: both receipts agree with each other and with the
/// release identity; attestation state drives the envelope diagnostics.
fn load_binary_evidence(
    args: &ReleaseManifestArgs,
    files: &[ReceiptFile],
) -> CargoAllowResult<Option<BinaryEvidence>> {
    let [package_file, install_file] = files else {
        if files.is_empty() {
            return Ok(None);
        }
        return Err(refusal("release-manifest: expected paired binary evidence"));
    };
    let package = load_receipt(package_file, BINARY_PACKAGE_RECEIPT_SCHEMA)?;
    let install = load_receipt(install_file, BINARY_INSTALL_RECEIPT_SCHEMA)?;
    let fields = [
        "version",
        "target_triple",
        "archive_name",
        "archive_sha256",
        "executable_sha256",
        "tag",
        "commit",
        "tree",
    ];
    for field in fields {
        let package_value = package.document.get(field);
        let install_value = install.document.get(field);
        if package_value.is_none() || install_value.is_none() {
            return Err(refusal(
                "release-manifest: binary receipt is missing a required field",
            ));
        }
        if package_value != install_value {
            return Err(refusal(format!(
                "release-manifest: binary receipt disagreement in {field}"
            )));
        }
    }
    let version = args.version.as_deref().unwrap_or_default();
    let tag = args.tag.as_deref().unwrap_or_default();
    let commit = args.commit.as_deref().unwrap_or_default();
    let tree = args.tree.as_deref().unwrap_or_default();
    if str_field(&package.document, "version") != Some(version) {
        return Err(refusal(
            "release-manifest: binary receipt version disagrees with manifest",
        ));
    }
    for (field, expected) in [("tag", tag), ("commit", commit), ("tree", tree)] {
        if str_field(&package.document, field) != Some(expected) {
            return Err(refusal(format!(
                "release-manifest: binary receipt {field} disagrees with manifest identity"
            )));
        }
    }
    if str_field(&package.document, "target_triple") != Some("x86_64-unknown-linux-gnu") {
        return Err(refusal("release-manifest: unsupported binary target"));
    }
    if !args
        .platforms
        .split_whitespace()
        .any(|platform| platform == "linux")
    {
        return Err(refusal(
            "release-manifest: Linux binary asset requires linux in PLATFORMS",
        ));
    }
    let expected_archive = format!("cargo-allow-v{version}-x86_64-unknown-linux-gnu.tar.gz");
    if str_field(&package.document, "archive_name") != Some(expected_archive.as_str()) {
        return Err(refusal(
            "release-manifest: binary archive name is not the stable Linux name",
        ));
    }
    if str_field(&package.document, "archive_format") != Some("tar.gz") {
        return Err(refusal(
            "release-manifest: Linux binary archive format must be tar.gz",
        ));
    }
    if str_field(&package.document, "executable_name") != Some("cargo-allow") {
        return Err(refusal(
            "release-manifest: binary executable name must be cargo-allow",
        ));
    }
    if args.rust_toolchain.is_empty() || args.runner.is_empty() {
        return Err(refusal(
            "release-manifest: binary toolchain and runner are required",
        ));
    }
    for field in ["archive_sha256", "executable_sha256"] {
        let value = str_field(&package.document, field).unwrap_or_default();
        if !valid_prefixed_digest(value) {
            return Err(refusal(format!(
                "release-manifest: malformed binary digest {field}"
            )));
        }
    }
    let attestation_verified = install
        .document
        .get("attestation_verified")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(Some(BinaryEvidence {
        package: ConsumedEvidenceV1 {
            schema_id: BINARY_PACKAGE_RECEIPT_SCHEMA.to_string(),
            path: package_file.reference.clone(),
            sha256: package.digest,
            producer: "scripts/package-release-binary.sh".to_string(),
            result_class: "verified".to_string(),
        },
        install: ConsumedEvidenceV1 {
            schema_id: BINARY_INSTALL_RECEIPT_SCHEMA.to_string(),
            path: install_file.reference.clone(),
            sha256: install.digest,
            producer: "scripts/verify-release-binary.sh".to_string(),
            result_class: if attestation_verified {
                "verified".to_string()
            } else {
                "attestation_unverified".to_string()
            },
        },
        attestation_verified,
    }))
}

fn build_envelope(
    args: &ReleaseManifestArgs,
    topology: &LoadedReceipt,
    topology_reference: &str,
    rows: Vec<ReleaseManifestPackageRowV2>,
    binary: Option<BinaryEvidence>,
    generated_at: String,
) -> CargoAllowResult<ReleaseManifestEnvelopeV2> {
    let publish = topology
        .document
        .get("publish")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut consumed_evidence = vec![ConsumedEvidenceV1 {
        schema_id: TOPOLOGY_RECEIPT_SCHEMA.to_string(),
        path: topology_reference.to_string(),
        sha256: topology.digest.clone(),
        producer: "scripts/release-topology-publisher.py".to_string(),
        result_class: if topology.document.get("complete").and_then(Value::as_bool) == Some(true) {
            "complete".to_string()
        } else {
            "incomplete".to_string()
        },
    }];
    let mut instrument_diagnostics = Vec::new();
    let mut artifact_references = vec![topology_reference.to_string()];
    if let Some(binary) = binary {
        artifact_references.push(binary.package.path.clone());
        artifact_references.push(binary.install.path.clone());
        consumed_evidence.push(binary.package);
        consumed_evidence.push(binary.install);
        if !binary.attestation_verified {
            instrument_diagnostics.push("binary attestation is not verified".to_string());
        }
    }
    let authorization_reference = match args.workflow_run_id {
        Some(run_id) => format!("workflow/{run_id}/crates-io"),
        None => "workflow/crates-io".to_string(),
    };
    Ok(ReleaseManifestEnvelopeV2 {
        payload: ReleaseManifestPayloadV2 {
            schema_id: allow_report::RELEASE_MANIFEST_V2_SCHEMA_ID.to_string(),
            schema_version: allow_report::RELEASE_MANIFEST_V2_SCHEMA_VERSION,
            operation: ReleaseManifestOperationV2::CargoAllowRelease,
            repository: args.repository.clone().unwrap_or_default(),
            tag_or_authorization: args.tag.clone().unwrap_or_default(),
            commit: args.commit.clone().unwrap_or_default(),
            tree: args.tree.clone().unwrap_or_default(),
            cargo_lock_digest: Some(format!(
                "sha256:{}",
                str_field(&topology.document, "cargo_lock_sha256").unwrap_or_default()
            )),
            architecture_digest: Some(format!(
                "sha256:{}",
                str_field(&topology.document, "topology_sha256").unwrap_or_default()
            )),
            candidate_digest: Some(topology.digest.clone()),
            package_rows: rows,
            authentication: ReleaseManifestAuthenticationV2::CratesIoApiToken,
            publication_posture: if publish {
                ReleaseManifestPublicationPostureV2::Published
            } else {
                ReleaseManifestPublicationPostureV2::Unpublished
            },
            support_posture: ReleaseManifestSupportPostureV2::Experimental,
            limitations: LIMITATIONS.iter().map(|line| line.to_string()).collect(),
            claim_boundary: CLAIM_BOUNDARY.to_string(),
            consumed_evidence,
        },
        generated_at,
        workflow_path: MANIFEST_WORKFLOW_PATH.to_string(),
        workflow_run_id: args.workflow_run_id,
        workflow_attempt: None,
        event: Some("release".to_string()),
        github_ref: args.tag.clone(),
        artifact_references,
        authorization_reference: publish.then_some(authorization_reference),
        instrument_diagnostics,
    })
}

fn render_envelope_bytes(envelope: &ReleaseManifestEnvelopeV2) -> CargoAllowResult<Vec<u8>> {
    let mut bytes = serde_json::to_vec_pretty(envelope).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("release-manifest: cannot render manifest envelope: {error}"),
        )
    })?;
    bytes.push(b'\n');
    Ok(bytes)
}

/// Resolve all destinations before the first write. A diagnostic is itself an
/// output and must not replace the manifest, checksum, or an input receipt.
struct ResultOutputs {
    receipt: Destination,
    workflow: Option<(Destination, String)>,
}

/// A damaged manifest can omit an input entirely. Its evidence list alone
/// cannot tell us which existing files are safe to update with diagnostics.
fn prior_output(output: &Destination) -> CargoAllowResult<Vec<u8>> {
    let Some(digest) = output.checked_digest()? else {
        return Ok(Vec::new());
    };
    let bytes = allow_core::read_file_capped(output.target().normalized_absolute())
        .map_err(artifact_failure)?;
    if allow_core::sha256_v1_bytes(&bytes) != digest {
        return Err(artifact_failure(
            "release-manifest: output changed during inspection",
        ));
    }
    Ok(bytes)
}

fn workflow_lines(content: &str) -> bool {
    content.is_empty()
        || (content.ends_with('\n')
            && content.lines().all(|line| {
                line.is_empty()
                    || line.split_once('=').is_some_and(|(name, _)| {
                        !name.is_empty()
                            && name
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                    })
            }))
}

fn reserve_outputs(
    args: &ReleaseManifestArgs,
    path: &Path,
    envelope: &ReleaseManifestEnvelopeV2,
) -> CargoAllowResult<ResultOutputs> {
    let root = evidence_root(path, selected::selected(envelope))?;
    let cwd = crate::current_dir()?;
    let mut inputs: Vec<_> = envelope
        .payload
        .consumed_evidence
        .iter()
        .filter(|entry| portable_reference(&entry.path))
        .map(|entry| root.join(&entry.path))
        .collect();
    inputs.extend([cwd.join(path), cwd.join(path.with_extension("sha256"))]);
    let receipt = Destination::hold(
        &cwd,
        "--result-out",
        cwd.join(&args.result_out),
        false,
        &inputs,
    )?;
    let previous = prior_output(&receipt).map_err(|error| {
        artifact_failure(format!(
            "release-manifest: cannot create result receipt directory or file: {error}"
        ))
    })?;
    if !previous.is_empty()
        && !allow_report::decode_release_evidence::<ReleaseManifestResultReceiptV1<'_>>(&previous)
            .is_ok_and(|old| {
                old.schema == RESULT_RECEIPT_SCHEMA
                    && matches!(old.mode, "generate" | "validate")
                    && parse_required_result(&old.result).is_ok()
            })
    {
        return Err(refusal(
            "release-manifest: --result-out would overwrite an unrelated file. Choose a new result path.",
        ));
    }
    inputs.push(cwd.join(&args.result_out));
    let workflow = args
        .github_output
        .as_ref()
        .map(|file| {
            let output =
                Destination::hold(&cwd, "--github-output", cwd.join(file), false, &inputs)?;
            let previous = prior_output(&output).map_err(|error| {
                artifact_failure(format!(
                    "release-manifest: cannot open GitHub output: {error}"
                ))
            })?;
            let lines = String::from_utf8(previous).ok().filter(|text| workflow_lines(text))
                .ok_or_else(|| refusal(
                    "release-manifest: --github-output requires a fresh file or complete name=value lines.",
                ))?;
            Ok::<_, CargoAllowError>((output, lines))
        })
        .transpose()?;
    Ok(ResultOutputs { receipt, workflow })
}

fn write_manifest_and_sidecar(
    args: &ReleaseManifestArgs,
    bytes: &[u8],
    files: &[ReceiptFile],
) -> CargoAllowResult<String> {
    let cwd = crate::current_dir()?;
    let output = &args.output;
    let root = evidence_root(output, args.registry_observation.is_some())?;
    let mut inputs: Vec<_> = files
        .iter()
        .map(|file| root.join(&file.reference))
        .collect();
    let manifest = Destination::hold(&cwd, "--output", cwd.join(output), false, &inputs)?;
    inputs.push(cwd.join(output));
    let sidecar = Destination::hold(
        &cwd,
        "manifest checksum",
        cwd.join(output.with_extension("sha256")),
        false,
        &inputs,
    )?;
    let existing_manifest = manifest.checked_digest()?;
    let existing_sidecar = sidecar.checked_digest()?;
    let digest = canonical_sha256(bytes);
    let hex = digest.strip_prefix("sha256:").unwrap_or_default();
    let basename = output
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.contains(['\n', '\r', '\\']))
        .ok_or_else(|| refusal("release-manifest: invalid manifest filename"))?;
    let checksum = format!("{hex}  {basename}\n");
    // A retry may verify the exact pair in place. Do not replace either
    // reviewed file or fill a gap in an interrupted selection.
    if existing_manifest.is_some() || existing_sidecar.is_some() {
        if existing_manifest == Some(allow_core::sha256_v1_bytes(bytes))
            && existing_sidecar == Some(allow_core::sha256_v1_bytes(checksum.as_bytes()))
        {
            return Ok(digest);
        }
        return Err(refusal(
            "release-manifest: existing snapshot is incomplete or differs. Keep both files and use --manifest to verify an existing pair, or prepare new outputs in a fresh directory.",
        ));
    }
    // The legacy topology producer can target the same directory as a
    // reviewed snapshot. Neither producer may replace a file in the pair.
    let mode = SingleTargetApplyMode::CreateNewOnly;
    manifest.write(std::str::from_utf8(bytes).map_err(artifact_failure)?, mode)?;
    sidecar.write(&checksum, mode)?;
    Ok(digest)
}

/// Rebuild the release claims using the same readers as generation. The
/// raw file check alone would accept a replacement with a new digest.
type OriginalFiles = std::collections::BTreeMap<String, Vec<u8>>;

fn replay_receipts(
    args: &ReleaseManifestArgs,
    manifest_path: &Path,
    envelope: &ReleaseManifestEnvelopeV2,
    bytes: &[u8],
    mut retain: impl FnMut(ReceiptFile),
) -> CargoAllowResult<Vec<EvidenceGap>> {
    use ReleaseManifestResultV2::{ChecksumConflict, IdentityConflict, MalformedArtifact};
    let payload = &envelope.payload;
    let selected = selected::selected(envelope);
    let root = evidence_root(manifest_path, selected)?;
    let mut files = Vec::new();
    let mut issues = Vec::new();
    if let Some(flag) = selected::identity_mismatch(args, envelope) {
        issues.push((
            IdentityConflict,
            format!("--{flag} does not match the retained manifest"),
        ));
    }
    let mut checksum = None;
    let registry_observation = if selected {
        if render_envelope_bytes(envelope)? != bytes {
            issues.push((
                MalformedArtifact,
                "noncanonical selected manifest bytes".to_owned(),
            ));
        }
        let sidecar = artifact_reference(&root, &manifest_path.with_extension("sha256"))?;
        let digest = canonical_sha256(bytes);
        let expected = format!(
            "{}  release-manifest-v2.json\n",
            digest.trim_start_matches("sha256:")
        );
        match read_receipt(&root, &sidecar) {
            Err(gap) => issues.push(gap),
            Ok(file) if file.bytes != expected.as_bytes() => issues.push((
                ChecksumConflict,
                "the selected manifest sidecar differs from the original bytes".to_owned(),
            )),
            Ok(file) => checksum = Some(file),
        }
        let Some(registry) = payload
            .consumed_evidence
            .first()
            .filter(|row| portable_reference(&row.path))
        else {
            return Ok(vec![(
                MalformedArtifact,
                "invalid preflight path".to_owned(),
            )]);
        };
        let registry_path = root.join(&registry.path);
        let paths = selected::paths(manifest_path, &registry_path)?;
        let expected = paths
            .iter()
            .map(|path| artifact_reference(&root, path))
            .collect::<CargoAllowResult<Vec<_>>>()?;
        if !payload
            .consumed_evidence
            .iter()
            .map(|entry| &entry.path)
            .eq(&expected)
        {
            return Ok(vec![(
                MalformedArtifact,
                "missing, reordered or foreign final candidate inputs".to_owned(),
            )]);
        }
        Some(registry_path)
    } else {
        None
    };
    if !selected && !matches!(payload.consumed_evidence.len(), 1 | 3) {
        return Ok(vec![(
            MalformedArtifact,
            "expected a topology receipt and an optional pair of binary receipts".to_string(),
        )]);
    }
    for entry in &payload.consumed_evidence {
        match read_receipt(&root, &entry.path) {
            Err(gap) => issues.push(gap),
            Ok(file) if file.digest != entry.sha256 => issues.push((
                ChecksumConflict,
                format!(
                    "receipt digest differs from retained evidence for {}",
                    entry.path
                ),
            )),
            Ok(file) => files.push(file),
        }
    }
    if !issues.is_empty() {
        return Ok(issues);
    }
    let tag = &payload.tag_or_authorization;
    let replay = ReleaseManifestArgs {
        version: tag.strip_prefix('v').map(str::to_owned),
        tag: Some(tag.clone()),
        repository: Some(payload.repository.clone()),
        commit: Some(payload.commit.clone()),
        tree: Some(payload.tree.clone()),
        workflow_run_id: envelope.workflow_run_id,
        workflow_attempt: envelope.workflow_attempt,
        registry_observation,
        ..args.clone()
    };
    match project_manifest(&replay, &files, Some(&envelope.generated_at)) {
        Ok(derived) if derived == *envelope => {
            // Retain only the exact reads that reproduced this envelope. No
            // second pass over a mutable directory can supply these bytes.
            for file in files.into_iter().chain(checksum) {
                retain(file);
            }
        }
        Ok(_) => issues.push((
            IdentityConflict,
            "manifest claims differ from the retained receipts".to_string(),
        )),
        Err(error) => issues.push((IdentityConflict, error.to_string())),
    }
    Ok(issues)
}

fn validate_manifest_bytes(
    args: &ReleaseManifestArgs,
    bytes: &[u8],
    mode: &'static str,
    manifest_path: &Path,
    destinations: Option<ResultOutputs>,
) -> CargoAllowResult<()> {
    let envelope: ReleaseManifestEnvelopeV2 = allow_report::decode_release_evidence(bytes)
        .map_err(|error| {
            refusal(format!(
                "release-manifest: manifest {} does not parse against the typed contract: {error}",
                manifest_path.display()
            ))
        })?;
    let destinations = match destinations {
        Some(held) => held,
        None => reserve_outputs(args, manifest_path, &envelope)?,
    };
    let required = args
        .require_result
        .as_deref()
        .map(parse_required_result)
        .transpose()?;
    let mut validation = validate_release_manifest_v2(&envelope);
    let issues = replay_receipts(args, manifest_path, &envelope, bytes, |_| {})?;
    let invalid_evidence = !issues.is_empty();
    if let Some((result, _)) = issues.first()
        && validation.gaps.is_empty()
    {
        validation.result = result.clone();
    }
    validation
        .gaps
        .extend(issues.into_iter().map(|(_, detail)| detail));
    let receipt = ReleaseManifestResultReceiptV1 {
        schema: RESULT_RECEIPT_SCHEMA,
        mode,
        manifest_path: manifest_path.to_string_lossy().replace('\\', "/"),
        manifest_sha256: Some(canonical_sha256(bytes)),
        required_result: required.as_ref().map(result_name).transpose()?,
        result: result_name(&validation.result)?,
        gaps: validation.gaps,
    };
    // Keep one typed verdict for the process exit, retained result and Actions.
    emit_result_receipt(destinations, &receipt)?;
    if invalid_evidence || required.is_some_and(|expected| validation.result != expected) {
        let required_name = receipt
            .required_result
            .as_deref()
            .unwrap_or("valid evidence");
        let gaps = if receipt.gaps.is_empty() {
            "none".to_string()
        } else {
            receipt.gaps.join("; ")
        };
        let action = match validation.result {
            ReleaseManifestResultV2::IncompletePrePublication => {
                "keep the reviewed snapshot unchanged. Verify publication separately from the upload and provider records."
            }
            ReleaseManifestResultV2::MissingArtifact => {
                "recover the original bundle, including the checksum and the referenced evidence, before retrying."
            }
            ReleaseManifestResultV2::IdentityConflict
                if selected::identity_mismatch(args, &envelope).is_some() =>
            {
                "check the requested identity against the intended candidate. Use its original bundle and leave the reviewed files unchanged."
            }
            ReleaseManifestResultV2::IdentityConflict
            | ReleaseManifestResultV2::ChecksumConflict => {
                "compare the original bundle with the selected source and retained receipts. Stop until the conflicting bytes are reconciled."
            }
            _ => {
                "inspect the release manifest result and its gaps. Reconcile the original evidence before continuing."
            }
        };
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::PolicyViolation,
            format!(
                "release-manifest: typed result is {}; required {required_name}; gaps: {gaps}",
                receipt.result
            ),
        )
        .with_next_step(action));
    }
    Ok(())
}

fn emit_result_receipt(
    destinations: ResultOutputs,
    receipt: &ReleaseManifestResultReceiptV1<'_>,
) -> CargoAllowResult<()> {
    let rendered = serde_json::to_string_pretty(receipt).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("release-manifest: cannot render result receipt: {error}"),
        )
    })?;
    destinations.receipt.write(
        &format!("{rendered}\n"),
        SingleTargetApplyMode::AtomicReplace,
    )?;
    crate::emit_text(None, &rendered)?;
    if let Some((held, lines)) = destinations.workflow {
        held.write(
            &format!("{lines}result={}\n", receipt.result),
            SingleTargetApplyMode::AtomicReplace,
        )?;
    }
    Ok(())
}

fn require_generate_inputs(args: &ReleaseManifestArgs) -> CargoAllowResult<()> {
    if args.workflow_attempt.is_some() && args.registry_observation.is_none() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "release-manifest: --workflow-attempt requires --registry-observation or --manifest",
        ));
    }
    for (field, value) in [
        ("version", args.version.as_deref()),
        ("repository", args.repository.as_deref()),
        ("tag", args.tag.as_deref()),
        ("commit", args.commit.as_deref()),
        ("tree", args.tree.as_deref()),
        ("auth-source", args.auth_source.as_deref()),
    ] {
        if value.unwrap_or_default().trim().is_empty() {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                format!("release-manifest: --{field} is required in generate mode"),
            ));
        }
    }
    if args.binary_package_receipt.is_some() != args.binary_install_receipt.is_some() {
        return Err(refusal(
            "release-manifest: binary package and install receipts must be supplied together",
        ));
    }
    if args.auth_source.as_deref() != Some("crates_io_api_token") {
        return Err(refusal(
            "release-manifest: only crates_io_api_token is supported",
        ));
    }
    Ok(())
}

fn project_manifest(
    args: &ReleaseManifestArgs,
    files: &[ReceiptFile],
    retained_timestamp: Option<&str>,
) -> CargoAllowResult<ReleaseManifestEnvelopeV2> {
    if args.registry_observation.is_some() {
        return selected::project(args, files);
    }
    let (topology_file, binary_files) = files
        .split_first()
        .ok_or_else(|| refusal("release-manifest: missing topology receipt"))?;
    let topology = load_topology_evidence(args, topology_file)?;
    let publish = topology
        .document
        .get("publish")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let version = args.version.as_deref().unwrap_or_default();
    let raw_rows = topology
        .document
        .get("rows")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .collect::<Vec<&Value>>();
    let parsed = ReleaseVersionV1::parse(version).map_err(refusal)?;
    let identity = allow_report::ReleaseIdentityV1::parse(
        version,
        args.tag.as_deref().unwrap_or_default(),
        parsed.channel().github_prerelease(),
    )
    .map_err(refusal)?;
    let mut seen_names = Vec::new();
    let mut seen_logical_ids = Vec::new();
    let mut seen_orders = Vec::new();
    let mut rows = Vec::with_capacity(raw_rows.len());
    for raw in &raw_rows {
        let candidate = candidate_row(
            raw,
            identity.version().as_str(),
            &mut seen_names,
            &mut seen_logical_ids,
            &mut seen_orders,
        )?;
        rows.push(if publish {
            manifest_row_from_candidate(args, &candidate)?
        } else {
            candidate_manifest_row(&candidate)?
        });
    }
    rows.sort_by_key(|row| row.release_order);
    let binary = load_binary_evidence(args, binary_files)?;
    let generated_at = match retained_timestamp {
        Some(value) => value.to_owned(),
        None => generated_at_utc(SystemTime::now())?,
    };
    build_envelope(
        args,
        &topology,
        &topology_file.reference,
        rows,
        binary,
        generated_at,
    )
}

fn cmd_generate(args: &ReleaseManifestArgs) -> CargoAllowResult<()> {
    require_generate_inputs(args)?;
    if args.output.parent().is_some_and(Path::is_file) {
        return Err(artifact_failure(
            "release-manifest: cannot create manifest directory over a file",
        ));
    }
    let files = generation_inputs(args)?;
    let envelope = project_manifest(args, &files, None)?;
    let bytes = render_envelope_bytes(&envelope)?;
    let destinations = reserve_outputs(args, &args.output, &envelope)?;
    let manifest_digest = write_manifest_and_sidecar(args, &bytes, &files)?;
    // The exact bytes written are the exact bytes validated: re-read and
    // re-validate them so the emitted result names the retained evidence.
    let written = allow_core::read_file_capped(&args.output).map_err(|error| {
        artifact_failure(format!(
            "release-manifest: cannot read back manifest {}: {error}",
            args.output.display()
        ))
    })?;
    if canonical_sha256(&written) != manifest_digest {
        return Err(artifact_failure(
            "release-manifest: written manifest bytes differ from the rendered envelope",
        ));
    }
    validate_manifest_bytes(args, &written, "generate", &args.output, Some(destinations))
}

/// A prepared snapshot has a stricter contract than a diagnostic or historical
/// manifest. Replay the selected bytes and their references, without writing.
pub(super) fn replay_selected(
    path: &Path,
    bytes: &[u8],
) -> CargoAllowResult<(ReleaseManifestEnvelopeV2, OriginalFiles)> {
    let envelope: ReleaseManifestEnvelopeV2 =
        allow_report::decode_release_evidence(bytes).map_err(refusal)?;
    if !selected::selected(&envelope)
        || validate_release_manifest_v2(&envelope).result
            != ReleaseManifestResultV2::IncompletePrePublication
    {
        return Err(refusal(
            "expected the canonical selected prepublication manifest",
        ));
    }
    let args = ReleaseManifestArgs::try_parse_from(["release-manifest"]).map_err(refusal)?;
    let mut originals = OriginalFiles::new();
    let issues = replay_receipts(&args, path, &envelope, bytes, |file| {
        originals.insert(file.reference, file.bytes);
    })?;
    if let Some((_, reason)) = issues.first() {
        return Err(refusal(reason));
    }
    Ok((envelope, originals))
}

fn cmd_validate(args: &ReleaseManifestArgs) -> CargoAllowResult<()> {
    let manifest_path = args.manifest.as_deref().unwrap_or_else(|| Path::new(""));
    let bytes = allow_core::read_file_capped(manifest_path).map_err(|error| {
        refusal(format!(
            "release-manifest: cannot read manifest {}: {error}",
            manifest_path.display()
        ))
    })?;
    validate_manifest_bytes(args, &bytes, "validate", manifest_path, None)
}

pub(super) fn cmd_release_manifest(args: &ReleaseManifestArgs) -> CargoAllowResult<()> {
    if let Some(required) = &args.require_result {
        parse_required_result(required)?;
    }
    if args.manifest.is_some() {
        cmd_validate(args)
    } else {
        cmd_generate(args)
    }
}

#[cfg(test)]
#[path = "release_manifest_command_tests.rs"]
mod tests;
