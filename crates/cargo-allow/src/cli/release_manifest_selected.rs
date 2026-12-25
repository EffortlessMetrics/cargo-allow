//! Filesystem adapter for the immutable prepublication selection.
use super::*;
use allow_report::{
    FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID, RELEASE_AUTHORIZATION_SELECTION,
    RELEASE_OPERATION_ASSET_SELECTION,
};

/// Ordinary inputs use the source reader's limit. Only the selected GNU
/// archive needs the larger transfer budget. A file extension is not enough.
pub(super) fn read_input(path: &Path) -> Result<Vec<u8>, allow_core::CappedReadError> {
    let archive = RELEASE_OPERATION_ASSET_SELECTION
        .iter()
        .any(|(role, name)| {
            *role == "linux-archive"
                && path.file_name().and_then(|value| value.to_str()) == Some(*name)
        });
    if archive {
        allow_core::read_file_capped_with_limit(path, crate::cli::MAX_LINUX_ARCHIVE_BYTES)
    } else {
        allow_core::read_file_capped(path)
    }
}

/// Replay derives the actual source from the envelope. Compare any
/// operator-supplied expectations before replacing them with those values.
pub(super) fn identity_mismatch(
    args: &ReleaseManifestArgs,
    envelope: &ReleaseManifestEnvelopeV2,
) -> Option<&'static str> {
    let payload = &envelope.payload;
    let tag = payload.tag_or_authorization.as_str();
    let checks = [
        ("version", args.version.as_deref(), tag.strip_prefix('v')),
        ("tag", args.tag.as_deref(), Some(tag)),
        (
            "repository",
            args.repository.as_deref(),
            Some(payload.repository.as_str()),
        ),
        (
            "commit",
            args.commit.as_deref(),
            Some(payload.commit.as_str()),
        ),
        ("tree", args.tree.as_deref(), Some(payload.tree.as_str())),
    ];
    for (flag, expected, recorded) in checks {
        if expected.is_some() && expected != recorded {
            return Some(flag);
        }
    }
    if args.workflow_run_id.is_some() && args.workflow_run_id != envelope.workflow_run_id {
        return Some("workflow-run-id");
    }
    if args.workflow_attempt.is_some() && args.workflow_attempt != envelope.workflow_attempt {
        return Some("workflow-attempt");
    }
    None
}

pub(super) fn selected(envelope: &ReleaseManifestEnvelopeV2) -> bool {
    envelope
        .payload
        .consumed_evidence
        .first()
        .is_some_and(|entry| entry.schema_id == FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID)
}

/// The preflight input and packages/ belong to the same evidence tree as
/// the five Linux assets. Only canonical selection names become input paths.
pub(super) fn paths(output: &Path, registry: &Path) -> CargoAllowResult<Vec<PathBuf>> {
    let dir = output
        .parent()
        .ok_or_else(|| refusal("missing output directory"))?;
    let packages = registry
        .parent()
        .ok_or_else(|| refusal("missing preflight directory"))?
        .join("packages");
    if output.file_name().and_then(|name| name.to_str()) != Some("release-manifest-v2.json") {
        return Err(refusal(
            "the selected manifest must be named release-manifest-v2.json",
        ));
    }
    let archives = RELEASE_AUTHORIZATION_SELECTION
        .iter()
        .filter(|(_, _, _, shared)| !shared)
        .map(|(_, name, version, _)| packages.join(format!("{name}-{version}.crate")));
    let assets = RELEASE_OPERATION_ASSET_SELECTION
        .iter()
        .filter(|(role, _)| role.starts_with("linux-"))
        .map(|(_, name)| dir.join(name));
    Ok(std::iter::once(registry.to_owned())
        .chain(archives)
        .chain(assets)
        .collect())
}

pub(super) fn project(
    args: &ReleaseManifestArgs,
    files: &[ReceiptFile],
) -> CargoAllowResult<ReleaseManifestEnvelopeV2> {
    let inputs: Vec<_> = files
        .iter()
        .map(|file| (file.reference.as_str(), file.bytes.as_slice()))
        .collect();
    let envelope = allow_report::project_prepublication_manifest_v2(
        &inputs,
        args.workflow_run_id.unwrap_or_default(),
        args.workflow_attempt.unwrap_or_default(),
    )
    .map_err(refusal)?;
    let payload = &envelope.payload;
    let version = args.version.as_deref().unwrap_or_default();
    let identity = allow_report::ReleaseIdentityV1::parse(
        version,
        args.tag.as_deref().unwrap_or_default(),
        false,
    )
    .map_err(refusal)?;
    if identity.tag() != payload.tag_or_authorization
        || args.repository.as_deref() != Some(&payload.repository)
        || args.commit.as_deref() != Some(&payload.commit)
        || args.tree.as_deref() != Some(&payload.tree)
        || args.authorization_digest.is_some()
        || args.require_published_topology
        || args.expected_topology_receipt_sha256.is_some()
    {
        return Err(refusal(
            "release-manifest: selected source or prepublication posture is inconsistent",
        ));
    }
    Ok(envelope)
}
