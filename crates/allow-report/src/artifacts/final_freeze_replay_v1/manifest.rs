//! Reconstruct the final prepublication envelope from custody, without
//! consulting the worktree, package builder or a registry.
use super::*;
use crate::artifacts::{
    RELEASE_AUTHORIZATION_SELECTION, RELEASE_OPERATION_ASSET_SELECTION, ReleaseManifestEnvelopeV2,
    ReleaseManifestResultV2, project_prepublication_manifest_v2, validate_release_manifest_v2,
};

fn member<'a>(
    inputs: &'a CargoAllowFinalFreezeReplayInputsV1,
    id: &str,
    role: &str,
) -> Result<(&'a str, &'a [u8]), String> {
    let mut bytes = inputs
        .retained_artifacts
        .iter()
        .filter(|file| file.artifact_id == id);
    let mut custody = inputs
        .custody
        .items
        .iter()
        .filter(|item| item.artifact_id == id);
    let file = bytes
        .next()
        .ok_or_else(|| format!("missing original {id}"))?;
    let item = custody
        .next()
        .ok_or_else(|| format!("missing custody record for {id}"))?;
    let [path] = item.files.as_slice() else {
        return Err(format!("expected one path for {id}"));
    };
    if file.role != role || item.role != role || bytes.next().is_some() || custody.next().is_some()
    {
        return Err(format!("wrong or duplicate retained role for {id}"));
    }
    Ok((&path.path, &file.bytes.bytes))
}

fn require_node<'a>(
    inputs: &'a CargoAllowFinalFreezeReplayInputsV1,
    id: &str,
    class: FinalEvidenceNodeClassV1,
    digest: &str,
) -> Result<&'a crate::artifacts::FinalEvidenceNodeV1, String> {
    let graph = &inputs.evidence_graph;
    let mut matches = graph.nodes.iter().filter(|node| node.evidence_id == id);
    let node = matches
        .next()
        .ok_or_else(|| format!("missing {id} in the evidence graph"))?;
    if matches.next().is_some()
        || !node.required
        || !graph
            .required_node_ids
            .iter()
            .any(|required| required == id)
        || node.class != class
        || node.authority_scope != FinalEvidenceAuthorityScopeV1::FinalExact
        || !same_sha256(&node.semantic_digest, digest)
        || !node
            .artifact_digest
            .as_deref()
            .is_some_and(|actual| same_sha256(actual, digest))
        || !node
            .expected_artifact_digest
            .as_deref()
            .is_some_and(|expected| same_sha256(expected, digest))
    {
        return Err(format!("the {id} node is detached from the original bytes"));
    }
    Ok(node)
}

/// Report missing custody members by logical ID. A failed reconstruction
/// must preserve the distinction between absent and contradictory bytes.
pub(super) fn replay(
    inputs: &CargoAllowFinalFreezeReplayInputsV1,
    digests: &BTreeMap<String, String>,
    rows: &mut Vec<FinalFreezeReplayRowV1>,
) {
    let uploads = RELEASE_AUTHORIZATION_SELECTION
        .iter()
        .filter_map(|(_, name, _, shared)| (!shared).then_some(*name));
    let assets = RELEASE_OPERATION_ASSET_SELECTION
        .iter()
        .filter_map(|(id, _)| (*id != "release-manifest").then_some(*id));
    let expected = std::iter::once("evidence:registry-observation")
        .chain(uploads)
        .chain(assets);
    let mut missing = false;
    for id in expected {
        if !digests.contains_key(id)
            || !inputs
                .custody
                .items
                .iter()
                .any(|item| item.artifact_id == id)
        {
            missing = true;
            if !rows.iter().any(|row| {
                row.kind == FinalFreezeReplayRowKindV1::MissingArtifact
                    && row.subject.as_deref() == Some(id)
            }) {
                push_row(
                    rows,
                    FinalFreezeReplayRowKindV1::MissingArtifact,
                    Some(id.to_owned()),
                    "the selected prepublication snapshot lacks an original member",
                );
            }
        }
    }
    if !missing && let Err(reason) = validate(inputs) {
        push_row(
            rows,
            FinalFreezeReplayRowKindV1::Mismatch,
            Some(
                inputs
                    .freeze_receipt
                    .prepublication_manifest
                    .artifact_id
                    .clone(),
            ),
            &reason,
        );
    }
}

fn validate(inputs: &CargoAllowFinalFreezeReplayInputsV1) -> Result<(), String> {
    let receipt = &inputs.freeze_receipt;
    if receipt.prepublication_manifest.artifact_id != "release-manifest-v2" {
        return Err("the prepublication manifest has a foreign logical identity".to_owned());
    }
    let (path, bytes) = member(inputs, "release-manifest-v2", "ReleaseManifest")?;
    let (sidecar_name, sidecar) = member(inputs, "release-manifest-checksum", "ReleaseAsset")?;
    let digest = allow_core::sha256_v1_bytes(bytes);
    let hex = digest.trim_start_matches("sha256:v1:");
    if path != "release-manifest-v2.json"
        || sidecar_name != "release-manifest-v2.sha256"
        || sidecar != format!("{hex}  release-manifest-v2.json\n").as_bytes()
    {
        return Err("the original manifest name or exact checksum sidecar differs".to_owned());
    }
    let asset = require_node(
        inputs,
        "asset-result",
        FinalEvidenceNodeClassV1::AssetResult,
        &digest,
    )?;
    let envelope: ReleaseManifestEnvelopeV2 = crate::decode_release_evidence(bytes)
        .map_err(|error| format!("invalid selected envelope: {error}"))?;
    if asset.producer.workflow_path.as_ref() != Some(&envelope.workflow_path)
        || asset.producer.workflow_run_id != envelope.workflow_run_id
        || asset.producer.workflow_attempt != envelope.workflow_attempt
    {
        return Err(
            "manifest producer does not match the checked workflow run and attempt".to_owned(),
        );
    }
    let registry = member(
        inputs,
        "evidence:registry-observation",
        "Evidence:registry-observation",
    )?;
    require_node(
        inputs,
        "registry-observation",
        FinalEvidenceNodeClassV1::RegistryObservation,
        &allow_core::sha256_v1_bytes(registry.1),
    )?;
    let mut originals = vec![registry];
    for (_, name, _, shared) in RELEASE_AUTHORIZATION_SELECTION {
        if !shared {
            originals.push(member(inputs, name, PACKAGE_ARCHIVE_ROLE)?);
        }
    }
    for (id, _) in RELEASE_OPERATION_ASSET_SELECTION {
        if id.starts_with("linux-") {
            originals.push(member(inputs, id, "ReleaseAsset")?);
        }
    }
    let projected = project_prepublication_manifest_v2(
        &originals,
        envelope.workflow_run_id.ok_or("missing preparation run")?,
        envelope
            .workflow_attempt
            .ok_or("missing preparation attempt")?,
    )?;
    let mut expected = serde_json::to_vec_pretty(&projected).map_err(|error| error.to_string())?;
    expected.push(b'\n');
    if expected != bytes
        || validate_release_manifest_v2(&projected).result
            != ReleaseManifestResultV2::IncompletePrePublication
    {
        return Err("originals do not reproduce the exact prepublication snapshot".to_owned());
    }
    let payload = &projected.payload;
    if payload.repository != receipt.repository
        || payload.commit != receipt.commit
        || payload.tree != receipt.tree
        || payload.tag_or_authorization != receipt.release_identity.tag
        || !payload
            .cargo_lock_digest
            .as_deref()
            .is_some_and(|digest| same_sha256(digest, &receipt.cargo_lock_digest))
        || !payload
            .architecture_digest
            .as_deref()
            .is_some_and(|digest| same_sha256(digest, &receipt.topology_digest))
        || payload.package_rows.len() != receipt.package_rows.len()
        || !payload.package_rows.iter().all(|row| {
            receipt.package_rows.iter().any(|package| {
                package.package_name == row.package_name
                    && package.version == row.package_version
                    && (package.role == FinalEvidencePackageRoleV1::ExistingSharedPrerequisite)
                        == row.registry_checksum.is_some()
                    && row
                        .crate_digest
                        .as_deref()
                        .is_some_and(|digest| same_sha256(digest, &package.expected_digest))
            })
        })
    {
        return Err(
            "the selected manifest is detached from the frozen source or packages".to_owned(),
        );
    }
    Ok(())
}
