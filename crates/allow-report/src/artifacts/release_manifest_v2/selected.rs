//! One pure derivation for both preparation and retained-byte replay. The
//! candidate cannot depend on a later authorization or publication receipt.
use super::*;
use crate::artifacts::{
    FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID, FinalRegistryPreflightInputV1,
    FinalRegistryPreflightResultV1, FinalRegistryVersionStateV1, PackageCandidatePayloadV2,
    RELEASE_AUTHORIZATION_SELECTION, RELEASE_OPERATION_ASSET_SELECTION, ReleaseIdentityV1,
    evaluate_final_registry_preflight_v1, final_registry_bindings_v1,
};

const ARCHIVE_SCHEMA: &str = "cargo.crate";
const BINARY_ARCHIVE: &str = "cargo-allow.release-binary-archive";
const CHECKSUM: &str = "sha256sum";
const AUTHOR: &str = "scripts/final-registry-observation.py";
const WORKFLOW: &str = ".github/workflows/release.yml";

struct ReceiptFile<'a> {
    reference: &'a str,
    digest: String,
    bytes: &'a [u8],
}

fn require(valid: bool, reason: &str) -> Result<(), String> {
    if valid {
        Ok(())
    } else {
        Err(format!("release-manifest: {reason}"))
    }
}

fn reference(
    file: &ReceiptFile<'_>,
    schema: &str,
    producer: &str,
    result: &str,
) -> ConsumedEvidenceV1 {
    ConsumedEvidenceV1 {
        schema_id: schema.to_owned(),
        path: file.reference.to_owned(),
        sha256: file.digest.clone(),
        producer: producer.to_owned(),
        result_class: result.to_owned(),
    }
}

fn project_binary(
    candidate: &PackageCandidatePayloadV2,
    assets: &[ReceiptFile<'_>],
    evidence: &mut Vec<ConsumedEvidenceV1>,
) -> Result<(), String> {
    use serde_json::{Value, json};
    let [archive, archive_sum, executable_sum, package, install] = assets else {
        return Err("release-manifest: expected five Linux assets".to_owned());
    };
    let name = archive
        .reference
        .rsplit('/')
        .next()
        .ok_or("missing archive name")?;
    let package_json: Value =
        crate::decode_release_evidence(package.bytes).map_err(|error| error.to_string())?;
    let install_json: Value =
        crate::decode_release_evidence(install.bytes).map_err(|error| error.to_string())?;
    let executable = package_json
        .get("executable_sha256")
        .and_then(Value::as_str)
        .ok_or("missing executable digest")?;
    let archive_hex = archive.digest.trim_start_matches("sha256:");
    let executable_hex = executable.trim_start_matches("sha256:");
    require(
        !archive.bytes.is_empty()
            && is_sha256_digest(executable)
            && archive_sum.bytes == format!("{archive_hex}  {name}\n").as_bytes()
            && executable_sum.bytes == format!("{executable_hex}  cargo-allow\n").as_bytes(),
        "Linux archive or checksum files differ from the package receipt",
    )?;
    let package_schema = "cargo-allow.release-binary-package.v1";
    let install_schema = "cargo-allow.release-binary-install.v1";
    let mut common = serde_json::Map::from_iter([
        ("schema_version".to_owned(), json!(1)),
        ("version".to_owned(), json!(candidate.root_package_version)),
        (
            "tag".to_owned(),
            json!(format!("v{}", candidate.root_package_version)),
        ),
        ("commit".to_owned(), json!(candidate.repository_commit)),
        ("tree".to_owned(), json!(candidate.repository_tree)),
        ("executable_name".to_owned(), json!("cargo-allow")),
        (
            "target_triple".to_owned(),
            json!("x86_64-unknown-linux-gnu"),
        ),
        ("archive_name".to_owned(), json!(name)),
        ("archive_sha256".to_owned(), json!(archive.digest)),
        ("executable_sha256".to_owned(), json!(executable)),
    ]);
    let mut packaging = common.clone();
    packaging.extend([
        ("schema_id".to_owned(),json!(package_schema)),
        ("result".to_owned(),json!("packaged")),
        ("archive_format".to_owned(),json!("tar.gz")),
        ("claim_boundary".to_owned(),json!("Bytes were built and packaged for one exact Linux target; attestation, clean-install proof, and publication are not claimed.")),
    ]);
    common.extend([
        ("schema_id".to_owned(),json!(install_schema)),
        ("result".to_owned(),json!("pass")),
        ("attestation_verified".to_owned(),json!(false)),
        ("clean_install_commands".to_owned(),json!([
            "cargo-allow --version", "cargo-allow doctor", "cargo-allow audit",
            "cargo-allow init --root .", "cargo-allow check --mode no-new", "cargo-allow --help"
        ])),
        ("claim_boundary".to_owned(),json!("The archive checksum, envelope, executable version, and clean-repository command surface passed; GitHub attestation and publication are not claimed.")),
    ]);
    require(
        package_json == Value::Object(packaging),
        "expected the original binary package receipt",
    )?;
    require(
        install_json == Value::Object(common),
        "expected a successful pre-attestation install receipt",
    )?;
    let producer = "scripts/package-release-binary.sh";
    evidence.extend([
        reference(archive, BINARY_ARCHIVE, producer, "exact"),
        reference(archive_sum, CHECKSUM, producer, "exact"),
        reference(executable_sum, CHECKSUM, producer, "exact"),
        reference(package, package_schema, producer, "verified"),
        reference(
            install,
            install_schema,
            "scripts/verify-release-binary.sh",
            "attestation_unverified",
        ),
    ]);
    Ok(())
}

/// Derive the selected stable snapshot from the typed preflight input, the
/// ten actual uploads (in release order) and the five pre-existing Linux
/// assets (in operation order). Evidence references must be bundle-relative.
/// This performs no file, provider, authorization or publication operation.
/// The caller independently verifies the producer and current registry state.
pub fn project_prepublication_manifest_v2(
    inputs: &[(&str, &[u8])],
    run_id: u64,
    attempt: u32,
) -> Result<ReleaseManifestEnvelopeV2, String> {
    let mut distinct = std::collections::BTreeSet::new();
    require(run_id > 0 && attempt > 0, "missing preparation coordinates")?;
    require(
        inputs.len() == 16
            && inputs.iter().all(|(path, _)| {
                !path.contains(['\\', ':'])
                    && !path.chars().any(char::is_control)
                    && path.split('/').all(|part| !matches!(part, "" | "." | ".."))
                    && distinct.insert(*path)
            }),
        "expected sixteen unique bundle-relative inputs",
    )?;
    let files: Vec<_> = inputs
        .iter()
        .map(|&(reference, bytes)| ReceiptFile {
            reference,
            bytes,
            digest: allow_core::sha256_v1_bytes(bytes).replacen("sha256:v1:", "sha256:", 1),
        })
        .collect();
    let (registry, rest) = files.split_first().ok_or("missing preflight input")?;
    let (archives, assets) = rest.split_at(10);
    let directory = |name: &str| {
        name.rsplit_once('/')
            .map(|(dir, _)| format!("{dir}/"))
            .unwrap_or_default()
    };
    let preflight_dir = directory(registry.reference);
    let asset_dir = directory(assets.first().ok_or("missing assets")?.reference);
    let packages = RELEASE_AUTHORIZATION_SELECTION
        .iter()
        .filter(|(_, _, _, shared)| !shared)
        .map(|(_, name, version, _)| format!("{preflight_dir}packages/{name}-{version}.crate"));
    let linux = RELEASE_OPERATION_ASSET_SELECTION
        .iter()
        .filter(|(role, _)| role.starts_with("linux-"))
        .map(|(_, name)| format!("{asset_dir}{name}"));
    require(
        rest.iter()
            .map(|file| file.reference)
            .eq(packages.chain(linux)),
        "unexpected package or asset name/order",
    )?;
    let input: FinalRegistryPreflightInputV1 =
        crate::decode_release_evidence(registry.bytes).map_err(|error| error.to_string())?;
    let candidate = &input.candidate;
    let identity = ReleaseIdentityV1::parse(&candidate.root_package_version, "v0.2.0", false)
        .map_err(|error| error.to_string())?;
    let repository = "EffortlessMetrics/cargo-allow";
    let evaluated = evaluate_final_registry_preflight_v1(&input);
    require(
        matches!(
            evaluated.result,
            FinalRegistryPreflightResultV1::Complete
                | FinalRegistryPreflightResultV1::CompleteWithResidualAuthorityRisk
        ) && evaluated.upload_rows.len() == archives.len()
            && evaluated.shared_prerequisites.len() == 3
            && evaluated
                .upload_rows
                .iter()
                .all(|row| row.version_state == FinalRegistryVersionStateV1::Missing)
            && evaluated
                .shared_prerequisites
                .iter()
                .all(|row| row.version_state == FinalRegistryVersionStateV1::AlreadyPublishedExact),
        "expected ten absent versions and three exactly matching shared prerequisites",
    )?;
    let (candidate_digest, _) = final_registry_bindings_v1(candidate, &input.shared_authorities)
        .map_err(|error| error.to_string())?;
    let mut evidence = vec![reference(
        registry,
        FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID,
        AUTHOR,
        if evaluated.result == FinalRegistryPreflightResultV1::Complete {
            "prepublication"
        } else {
            "residual_authority_risk"
        },
    )];
    for (archive, row) in archives.iter().zip(&evaluated.upload_rows) {
        let expected = &row.expected;
        let source = candidate
            .rows
            .iter()
            .find(|r| r.logical_id == expected.logical_id)
            .ok_or_else(|| "release-manifest: missing candidate row".to_string())?;
        require(
            !archive.bytes.is_empty()
                && source.crate_size_bytes == Some(archive.bytes.len() as u64)
                && archive.digest == expected.expected_checksum,
            &format!("size or checksum differs for {}", expected.package_name),
        )?;
        evidence.push(reference(archive, ARCHIVE_SCHEMA, "cargo package", "exact"));
    }
    project_binary(candidate, assets, &mut evidence)?;
    let mut rows: Vec<_> = evaluated
        .upload_rows
        .iter()
        .chain(&evaluated.shared_prerequisites)
        .map(|row| {
            let expected = &row.expected;
            ReleaseManifestPackageRowV2 {
                logical_id: expected.logical_id.clone(),
                package_name: expected.package_name.clone(),
                package_version: expected.package_version.clone(),
                release_order: expected.release_order,
                crate_digest: Some(expected.expected_checksum.clone()),
                registry_checksum: (row.version_state
                    == FinalRegistryVersionStateV1::AlreadyPublishedExact)
                    .then(|| expected.expected_checksum.clone()),
            }
        })
        .collect();
    rows.sort_by_key(|row| row.release_order);
    let references = evidence.iter().map(|entry| entry.path.clone()).collect();
    Ok(ReleaseManifestEnvelopeV2 {
        payload: ReleaseManifestPayloadV2 {
            schema_id: RELEASE_MANIFEST_V2_SCHEMA_ID.to_owned(),
            schema_version: RELEASE_MANIFEST_V2_SCHEMA_VERSION,
            operation: ReleaseManifestOperationV2::CargoAllowRelease,
            repository: repository.to_owned(),
            tag_or_authorization: identity.tag().to_owned(),
            commit: candidate.repository_commit.clone(),
            tree: candidate.repository_tree.clone(),
            cargo_lock_digest: Some(candidate.cargo_lock_digest.clone()),
            architecture_digest: candidate.topology_digest.clone(),
            candidate_digest: Some(candidate_digest),
            package_rows: rows,
            authentication: ReleaseManifestAuthenticationV2::CratesIoApiToken,
            publication_posture: ReleaseManifestPublicationPostureV2::Unpublished,
            support_posture: ReleaseManifestSupportPostureV2::Experimental,
            limitations: vec![
                "The final uploads are absent. The three prerequisite checksums use their retained registry authorities.".to_owned(),
                "Binary evidence covers the prepared Linux archive. Attestation and public installation require separate observations.".to_owned(),
            ],
            claim_boundary: "Prepublication snapshot only. Current provider evidence, authorization, publication and public closeout are verified separately.".to_owned(),
            consumed_evidence: evidence,
        },
        // The preflight input fixes the snapshot time, even across replays.
        generated_at: ReleaseManifestEnvelopeV2::timestamp_utc(input.evaluated_at_unix_seconds)?,
        workflow_path: WORKFLOW.to_owned(),
        workflow_run_id: Some(run_id),
        workflow_attempt: Some(attempt),
        event: None,
        github_ref: None,
        artifact_references: references,
        authorization_reference: None,
        instrument_diagnostics: Vec::new(),
    })
}
