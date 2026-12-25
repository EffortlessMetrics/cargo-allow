//! One synthetic, byte-consistent release shared by replay and final-tag tests.
//! Build the manifest through the production projection and retain its exact
//! sources. Intercepted observations and example archives have no authority.
use allow_core::sha256_v1_bytes;
use allow_report::*;
use std::collections::BTreeMap;
use std::io;

pub(super) const NOW: u64 = 1_786_000_200;
pub(super) const REPOSITORY: &str = "EffortlessMetrics/cargo-allow";
pub(super) const COMMIT: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
pub(super) const TREE: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
pub(super) const VERSION: &str = "0.2.0";
pub(super) const TAG: &str = "v0.2.0";
const CUSTODY_ID: &str = "candidate-custody-0.2.0-final";
const RECEIPT_ARTIFACT_ID: &str = "final-freeze-receipt";
const MANIFEST_ARTIFACT_ID: &str = "release-manifest-v2";
const INCIDENT_HANDOFF_ID: &str = "incident-handoff";
pub(super) const REPLAYED_AT: &str = "2026-08-06T07:10:00Z";

pub(super) fn digest(seed: u64) -> String {
    format!("sha256:v1:{seed:064x}")
}

fn upload_names() -> impl Iterator<Item = &'static str> {
    RELEASE_AUTHORIZATION_SELECTION
        .into_iter()
        .filter_map(|(_, name, _, shared)| (!shared).then_some(name))
}

pub(super) fn archive_bytes(name: &str) -> Vec<u8> {
    format!("exact-archive-bytes:{name}:{VERSION}").into_bytes()
}

pub(super) fn archive_digest(name: &str) -> String {
    sha256_v1_bytes(&archive_bytes(name))
}

fn package_rows() -> Vec<FinalEvidencePackageSubjectV1> {
    RELEASE_AUTHORIZATION_SELECTION
        .into_iter()
        .map(
            |(logical, name, version, shared)| FinalEvidencePackageSubjectV1 {
                logical_id: logical.to_owned(),
                package_name: name.to_owned(),
                version: version.to_owned(),
                role: if shared {
                    FinalEvidencePackageRoleV1::ExistingSharedPrerequisite
                } else {
                    FinalEvidencePackageRoleV1::UploadCandidate
                },
                expected_digest: archive_digest(name),
                observed_digest: Some(archive_digest(name)),
            },
        )
        .collect()
}

pub(super) fn release_identity() -> FinalEvidenceReleaseIdentityV1 {
    FinalEvidenceReleaseIdentityV1 {
        version: VERSION.to_string(),
        tag: TAG.to_string(),
        github_prerelease: false,
    }
}

fn binding() -> FinalEvidenceSubjectBindingV1 {
    FinalEvidenceSubjectBindingV1 {
        repository: REPOSITORY.to_string(),
        commit: Some(COMMIT.to_string()),
        tree: Some(TREE.to_string()),
        cargo_lock_digest: Some(digest(1)),
        topology_digest: Some(digest(2)),
        release_identity: Some(release_identity()),
        package_rows: Vec::new(),
    }
}

fn node(
    evidence_id: &str,
    class: FinalEvidenceNodeClassV1,
    origin: FinalEvidenceOriginV1,
    authority: FinalEvidenceAuthorityScopeV1,
    required: bool,
) -> FinalEvidenceNodeV1 {
    FinalEvidenceNodeV1 {
        schema_id: "cargo-allow.final-evidence-node.v1".to_string(),
        schema_version: 1,
        evidence_id: evidence_id.to_string(),
        class,
        origin,
        authority_scope: authority,
        required,
        producer: FinalEvidenceProducerV1 {
            producer_id: format!("producer:{evidence_id}"),
            tool: "cargo-allow".to_string(),
            generation: 1,
            identity_digest: digest(9_000),
            workflow_path: Some(".github/workflows/release.yml".to_string()),
            workflow_run_id: Some(101),
            workflow_attempt: Some(1),
            job: Some("303".to_string()),
        },
        producer_expectation: None,
        subject: binding(),
        semantic_digest: digest(3_000),
        expected_semantic_digest: Some(digest(3_000)),
        artifact_digest: Some(digest(4_000)),
        expected_artifact_digest: Some(digest(4_000)),
        result: FinalEvidenceNodeResultV1::Complete,
        currentness: FinalEvidenceCurrentnessV1::Current,
        invalidation_dimensions: vec![FinalEvidenceInvalidationDimensionV1::Source],
        rerun_owner: Some(format!("owner:{evidence_id}")),
        limitations: Vec::new(),
        claim_boundary: format!("Exact bounded evidence for {evidence_id}."),
    }
}

fn edge(from: &str, to: &str, kind: FinalEvidenceEdgeKindV1) -> FinalEvidenceEdgeV1 {
    FinalEvidenceEdgeV1 {
        schema_id: "cargo-allow.final-evidence-edge.v1".to_string(),
        schema_version: 1,
        from: from.to_string(),
        to: to.to_string(),
        kind,
        claim_boundary: format!("{from} supplies the selected {kind:?} relationship to {to}."),
    }
}

fn evidence_graph(rehearsal_digest: &str) -> FinalEvidenceGraphV1 {
    let mut nodes = vec![
        node(
            "package-archive",
            FinalEvidenceNodeClassV1::PackageArchive,
            FinalEvidenceOriginV1::CandidateBytes,
            FinalEvidenceAuthorityScopeV1::FinalExact,
            true,
        ),
        node(
            "installed-journey",
            FinalEvidenceNodeClassV1::InstalledJourney,
            FinalEvidenceOriginV1::WorkflowArtifact,
            FinalEvidenceAuthorityScopeV1::FinalExact,
            true,
        ),
        node(
            "support-selection",
            FinalEvidenceNodeClassV1::SupportSelection,
            FinalEvidenceOriginV1::SourceAuthority,
            FinalEvidenceAuthorityScopeV1::FinalExact,
            true,
        ),
        node(
            "manifest-result",
            FinalEvidenceNodeClassV1::ManifestResult,
            FinalEvidenceOriginV1::WorkflowArtifact,
            FinalEvidenceAuthorityScopeV1::FinalExact,
            true,
        ),
        node(
            "asset-result",
            FinalEvidenceNodeClassV1::AssetResult,
            FinalEvidenceOriginV1::WorkflowArtifact,
            FinalEvidenceAuthorityScopeV1::FinalExact,
            true,
        ),
        node(
            "registry-observation",
            FinalEvidenceNodeClassV1::RegistryObservation,
            FinalEvidenceOriginV1::ProviderObservation,
            FinalEvidenceAuthorityScopeV1::FinalExact,
            true,
        ),
        node(
            INCIDENT_HANDOFF_ID,
            FinalEvidenceNodeClassV1::IncidentHandoff,
            FinalEvidenceOriginV1::HistoricalObservation,
            FinalEvidenceAuthorityScopeV1::HistoricalIncident,
            false,
        ),
    ];
    let mut rehearsal = node(
        "release-rehearsal",
        FinalEvidenceNodeClassV1::ReleaseRehearsal,
        FinalEvidenceOriginV1::WorkflowArtifact,
        FinalEvidenceAuthorityScopeV1::FinalExact,
        true,
    );
    rehearsal.semantic_digest = rehearsal_digest.to_string();
    rehearsal.expected_semantic_digest = Some(rehearsal_digest.to_string());
    rehearsal.artifact_digest = None;
    rehearsal.expected_artifact_digest = None;
    nodes.push(rehearsal);
    let required = nodes
        .iter()
        .filter(|node| node.required)
        .map(|node| node.evidence_id.clone())
        .collect();
    FinalEvidenceGraphV1 {
        schema_id: "cargo-allow.final-evidence-graph.v1".to_string(),
        schema_version: 1,
        mode: FinalEvidenceGraphModeV1::Production,
        repository: REPOSITORY.to_string(),
        selected_subject: FinalEvidenceSelectedSubjectV1 {
            repository: REPOSITORY.to_string(),
            commit: COMMIT.to_string(),
            tree: TREE.to_string(),
            cargo_lock_digest: digest(1),
            topology_digest: digest(2),
            release_identity: release_identity(),
            expected_upload_rows: 10,
            expected_shared_rows: 3,
            package_rows: package_rows(),
        },
        required_node_ids: required,
        nodes,
        edges: vec![
            edge(
                "registry-observation",
                "asset-result",
                FinalEvidenceEdgeKindV1::ProducedFrom,
            ),
            edge(
                "package-archive",
                "asset-result",
                FinalEvidenceEdgeKindV1::ProducedFrom,
            ),
            edge(
                "package-archive",
                "release-rehearsal",
                FinalEvidenceEdgeKindV1::ProducedFrom,
            ),
            edge(
                "release-rehearsal",
                "manifest-result",
                FinalEvidenceEdgeKindV1::RequiresCurrent,
            ),
            edge(
                "package-archive",
                "installed-journey",
                FinalEvidenceEdgeKindV1::ProducedFrom,
            ),
            edge(
                "support-selection",
                "installed-journey",
                FinalEvidenceEdgeKindV1::Projects,
            ),
            edge(
                "manifest-result",
                "installed-journey",
                FinalEvidenceEdgeKindV1::ConsumedBy,
            ),
        ],
        limitations: Vec::new(),
        claim_boundary: "Exact final-release evidence fixture.".to_string(),
    }
}

fn freeze_receipt(
    manifest: &[u8],
    graph: &FinalEvidenceGraphV1,
) -> Result<CargoAllowFinalFreezeReceiptV1, io::Error> {
    let recorded_graph_digest = match allow_report::final_evidence_graph_digest(graph) {
        Ok(value) => value,
        Err(error) => return Err(io::Error::other(error)),
    };
    Ok(CargoAllowFinalFreezeReceiptV1::new(
        FinalFreezeReceiptInitV1 {
            freeze_id: "freeze-0.2.0-final".to_string(),
            frozen_custody_id: CUSTODY_ID.to_string(),
            frozen_at_utc: "2026-08-06T07:09:00Z".to_string(),
            release_identity: release_identity(),
            repository: REPOSITORY.to_string(),
            commit: COMMIT.to_string(),
            tree: TREE.to_string(),
            cargo_lock_digest: digest(1),
            topology_digest: digest(2),
            expected_upload_rows: 10,
            expected_shared_rows: 3,
            package_rows: package_rows(),
            prepublication_manifest: FinalFreezeManifestBindingV1 {
                result: FinalFreezeManifestResultV1::Exact,
                artifact_id: MANIFEST_ARTIFACT_ID.to_string(),
                payload_sha256: sha256_v1_bytes(manifest),
            },
            rc1_excluded: true,
            rc1_version: Some("0.2.0-rc.1".to_string()),
            incident_handoff_id: Some(INCIDENT_HANDOFF_ID.to_string()),
            recorded_graph_digest,
            remaining_irreversible_operations: vec![
                "push tag v0.2.0".to_string(),
                "upload 10 package rows to crates.io".to_string(),
                "publish the GitHub release".to_string(),
            ],
        },
    ))
}

pub(super) fn custody_item(
    role: &str,
    artifact_id: &str,
    path: &str,
    payload: &[u8],
) -> RetainedCustodyItemV1 {
    let sha256 = sha256_v1_bytes(payload);
    RetainedCustodyItemV1 {
        role: role.to_string(),
        artifact_id: artifact_id.to_string(),
        files: vec![CustodyFileV1 {
            path: path.to_string(),
            size_bytes: payload.len() as u64,
            sha256: sha256.clone(),
        }],
        storage_locator: format!("https://fixture.invalid/custody/{artifact_id}"),
        retention_expiry_utc: "2027-01-01T00:00:00Z".to_string(),
        readback_verified: true,
        readback_sha256: Some(sha256),
        confidentiality_class: ConfidentialityClassV1::Public,
    }
}

fn retained_artifact(role: &str, artifact_id: &str, payload: Vec<u8>) -> RetainedExactArtifactV1 {
    RetainedExactArtifactV1 {
        role: role.to_string(),
        artifact_id: artifact_id.to_string(),
        declared_sha256: sha256_v1_bytes(&payload),
        bytes: RetainedArtifactBytesV1::new(payload),
    }
}

fn transfer_envelope(
    role: &str,
    artifact_id: &str,
    path: &str,
    payload: &[u8],
) -> CargoAllowReleaseArtifactTransferV1 {
    CargoAllowReleaseArtifactTransferV1::new(ArtifactTransferInitV1 {
        transfer_id: format!("transfer:{artifact_id}"),
        role: role.to_string(),
        stable_artifact_id: artifact_id.to_string(),
        producer: ProducerIdentityV1 {
            repository: REPOSITORY.to_string(),
            workflow_path: ".github/workflows/release.yml".to_string(),
            git_ref: format!("refs/tags/{TAG}"),
            run_id: 101,
            run_attempt: 1,
            job_id: format!("job:{artifact_id}"),
            commit_sha: COMMIT.to_string(),
            tree_sha: TREE.to_string(),
            release_version: VERSION.to_string(),
            tool_name: "cargo-allow".to_string(),
            schema_id: "cargo-allow.release-artifact-transfer.v1".to_string(),
            producer_generation: 1,
        },
        provider_id: "github-actions".to_string(),
        provider_artifact_name: artifact_id.to_string(),
        files: vec![ArtifactTransferFileV1 {
            path: path.to_owned(),
            size_bytes: payload.len() as u64,
            sha256: sha256_v1_bytes(payload),
        }],
        semantic_payload_digest: None,
        trust_class: TrustClassV1::TagWorkflow,
        untrusted_input_posture: UntrustedInputPostureV1::StrictByteMatch,
        created_at_utc: "2026-08-06T07:09:00Z".to_string(),
    })
}

pub(super) fn canonical(value: &str) -> String {
    value.replacen("sha256:v1:", "sha256:", 1)
}

pub(super) fn plain_digest(seed: u32) -> String {
    format!("sha256:{seed:064x}")
}

pub(super) fn preflight_fixture() -> Result<FinalRegistryPreflightInputV1, io::Error> {
    let rows: Vec<_> = RELEASE_AUTHORIZATION_SELECTION
        .into_iter()
        .zip([10, 20, 30, 40, 50, 60, 70, 75, 80, 85, 90, 95, 100])
        .map(
            |((logical, package, version, shared), release_order)| PackageCandidateRowV2 {
                logical_id: logical.to_string(),
                cargo_package_name: package.to_owned(),
                cargo_package_version: version.to_string(),
                rust_library_name: logical.replace('-', "_"),
                workspace_source_path: format!("crates/{logical}"),
                product_family: if shared {
                    PackageCandidateFamilyV2::Shared01
                } else {
                    PackageCandidateFamilyV2::CargoAllow02
                },
                publication_state: "UnpublishedInternal".to_string(),
                publish: true,
                support_tier: "supported".to_string(),
                release_order,
                selected_features: Vec::new(),
                expected_manifest_identity: format!("{package}:{version}"),
                expected_dependency_rows: Vec::new(),
                required_assets: Vec::new(),
                crate_digest: Some(canonical(&archive_digest(package))),
                crate_size_bytes: Some(archive_bytes(package).len() as u64),
            },
        )
        .collect();
    let shared_authorities: Vec<_> = rows
        .iter()
        .filter(|row| row.product_family == PackageCandidateFamilyV2::Shared01)
        .map(|row| FinalRegistrySharedAuthorityV1 {
            package_name: row.cargo_package_name.clone(),
            package_version: row.cargo_package_version.clone(),
            expected_checksum: canonical(&archive_digest(&row.cargo_package_name)),
            authority_digest: plain_digest(700),
        })
        .collect();
    let candidate = PackageCandidatePayloadV2 {
        schema_id: "cargo-allow.package-candidate.v2".to_string(),
        schema_version: 2,
        topology_id: "CARGO-ALLOW-PKG-TOPOLOGY-V2-0001".to_string(),
        topology_digest: Some(plain_digest(2)),
        repository_commit: COMMIT.to_string(),
        repository_tree: TREE.to_string(),
        cargo_lock_digest: plain_digest(1),
        candidate_product_id: "cargo-allow-0.2".to_string(),
        root_logical_id: "cargo-allow".to_string(),
        root_package_name: "cargo-allow".to_string(),
        root_package_version: "0.2.0".to_string(),
        target_class: "fixture".to_string(),
        feature_set_id: "default".to_string(),
        rows,
        known_exclusions: Vec::new(),
        limitations: vec!["fixture observations only".to_string()],
        claim_boundary: "no registry contact".to_string(),
    };
    let (candidate_digest, denominator_digest) =
        final_registry_bindings_v1(&candidate, &shared_authorities).map_err(io::Error::other)?;
    let context = FinalRegistryContextV1 {
        candidate_digest,
        denominator_digest,
        workflow_digest: plain_digest(4),
        principal: "fixture-principal".to_string(),
        environment: "fixture-environment".to_string(),
        owner_team_digest: plain_digest(5),
        release_controls_digest: plain_digest(6),
        provider_state_digest: plain_digest(7),
    };
    let provenance = FinalRegistryProvenanceV1 {
        origin: FinalRegistryObservationOriginV1::ExternalProvider,
        provider: "intercepted-provider-fixture".to_string(),
        source: "https://fixture.invalid/preflight".to_string(),
        evidence_digest: plain_digest(8),
        observed_at_unix_seconds: NOW - 10,
    };
    let observations = candidate
        .rows
        .iter()
        .map(|row| FinalRegistryObservationV1 {
            package_name: row.cargo_package_name.clone(),
            package_version: row.cargo_package_version.clone(),
            version: if row.product_family == PackageCandidateFamilyV2::Shared01 {
                FinalRegistryVersionResponseV1::Found {
                    checksum: canonical(&archive_digest(&row.cargo_package_name)),
                    yanked: false,
                }
            } else {
                FinalRegistryVersionResponseV1::Missing {}
            },
            version_provenance: Some(provenance.clone()),
            owner: FinalRegistryOwnerStateV1::OwnedByExpectedPrincipal,
            owner_provenance: Some(provenance.clone()),
            publish_authority: FinalRegistryPublishAuthorityV1::NotProven,
            authority_provenance: Some(provenance.clone()),
        })
        .collect();
    Ok(FinalRegistryPreflightInputV1 {
        schema_id: FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID.to_string(),
        schema_version: 1,
        candidate,
        shared_authorities,
        observed_context: context.clone(),
        current_context: context,
        evaluated_at_unix_seconds: NOW,
        maximum_age_seconds: 3600,
        observations,
    })
}

struct SnapshotMember {
    id: &'static str,
    role: &'static str,
    path: String,
    bytes: Vec<u8>,
}

fn snapshot_members(preflight: &FinalRegistryPreflightInputV1) -> io::Result<Vec<SnapshotMember>> {
    use serde_json::json;
    let mut members = vec![SnapshotMember {
        id: "evidence:registry-observation",
        role: "Evidence:registry-observation",
        path: "preflight-inputs.json".to_owned(),
        bytes: serde_json::to_vec(preflight).map_err(io::Error::other)?,
    }];
    members.extend(upload_names().map(|name| SnapshotMember {
        id: name,
        role: "PackageArchive",
        path: format!("packages/{name}-{VERSION}.crate"),
        bytes: archive_bytes(name),
    }));
    let archive = b"prepared archive fixture";
    let archive_name = "cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz";
    let archive_sha = canonical(&sha256_v1_bytes(archive));
    let exe_sha = plain_digest(700);
    let package = json!({
        "schema_id":"cargo-allow.release-binary-package.v1","schema_version":1,"result":"packaged",
        "version":VERSION,"tag":TAG,"commit":COMMIT,"tree":TREE,"archive_format":"tar.gz",
        "target_triple":"x86_64-unknown-linux-gnu","executable_name":"cargo-allow",
        "archive_name":archive_name,"archive_sha256":archive_sha,"executable_sha256":exe_sha,
        "claim_boundary":"Bytes were built and packaged for one exact Linux target; attestation, clean-install proof, and publication are not claimed."
    });
    let install = json!({
        "schema_id":"cargo-allow.release-binary-install.v1","schema_version":1,"result":"pass",
        "version":VERSION,"tag":TAG,"commit":COMMIT,"tree":TREE,
        "target_triple":"x86_64-unknown-linux-gnu","executable_name":"cargo-allow",
        "archive_name":archive_name,"archive_sha256":archive_sha,"executable_sha256":exe_sha,
        "attestation_verified":false,
        "clean_install_commands":["cargo-allow --version","cargo-allow doctor","cargo-allow audit","cargo-allow init --root .","cargo-allow check --mode no-new","cargo-allow --help"],
        "claim_boundary":"The archive checksum, envelope, executable version, and clean-repository command surface passed; GitHub attestation and publication are not claimed."
    });
    for (id, path) in RELEASE_OPERATION_ASSET_SELECTION {
        let bytes = match id {
            "linux-archive" => archive.to_vec(),
            "linux-archive-checksum" => format!(
                "{}  {archive_name}\n",
                archive_sha.trim_start_matches("sha256:")
            )
            .into_bytes(),
            "linux-executable-checksum" => {
                format!("{}  cargo-allow\n", exe_sha.trim_start_matches("sha256:")).into_bytes()
            }
            "linux-package-receipt" => package.to_string().into_bytes(),
            "linux-install-receipt" => install.to_string().into_bytes(),
            _ => continue,
        };
        members.push(SnapshotMember {
            id,
            role: "ReleaseAsset",
            path: path.to_owned(),
            bytes,
        });
    }
    Ok(members)
}

/// The driver stages precisely the seven files represented in custody.
/// The callback lets negative tests bind the receipt to intentionally
/// different semantics before its transfers and custody hashes are made.
pub(super) fn build_snapshot(
    preflight: &FinalRegistryPreflightInputV1,
    rehearsal_digest: &str,
    files: &mut BTreeMap<String, Vec<u8>>,
    customize_receipt: impl FnOnce(&mut CargoAllowFinalFreezeReceiptV1),
) -> io::Result<CargoAllowFinalFreezeReplayInputsV1> {
    let mut graph = evidence_graph(rehearsal_digest);
    let mut originals = snapshot_members(preflight)?;
    let projection_inputs: Vec<_> = originals
        .iter()
        .map(|file| (file.path.as_str(), file.bytes.as_slice()))
        .collect();
    let snapshot =
        project_prepublication_manifest_v2(&projection_inputs, 101, 1).map_err(io::Error::other)?;
    let mut manifest = serde_json::to_vec_pretty(&snapshot).map_err(io::Error::other)?;
    manifest.push(b'\n');
    let manifest_digest = allow_core::sha256_v1_bytes(&manifest);
    let registry_digest = allow_core::sha256_v1_bytes(
        &originals
            .first()
            .ok_or_else(|| io::Error::other("missing preflight"))?
            .bytes,
    );
    for node in &mut graph.nodes {
        let digest = match node.evidence_id.as_str() {
            "registry-observation" => &registry_digest,
            "asset-result" => &manifest_digest,
            _ => continue,
        };
        node.semantic_digest = digest.clone();
        node.expected_semantic_digest = Some(digest.clone());
        node.artifact_digest = Some(digest.clone());
        node.expected_artifact_digest = Some(digest.clone());
    }
    let mut receipt = freeze_receipt(&manifest, &graph)?;
    customize_receipt(&mut receipt);
    let receipt_payload = serde_json::to_vec(&receipt).map_err(io::Error::other)?;

    originals.extend([
        SnapshotMember {
            id: RECEIPT_ARTIFACT_ID,
            role: "FreezeReceipt",
            path: "candidate-freeze.receipt.json".to_owned(),
            bytes: receipt_payload,
        },
        SnapshotMember {
            id: MANIFEST_ARTIFACT_ID,
            role: "ReleaseManifest",
            path: "release-manifest-v2.json".to_owned(),
            bytes: manifest,
        },
        SnapshotMember {
            id: "release-manifest-checksum",
            role: "ReleaseAsset",
            path: "release-manifest-v2.sha256".to_owned(),
            bytes: format!(
                "{}  release-manifest-v2.json\n",
                manifest_digest.trim_start_matches("sha256:v1:")
            )
            .into_bytes(),
        },
    ]);
    let mut artifacts = Vec::new();
    let mut retained_transfers = Vec::new();
    let mut items = Vec::new();
    for file in originals {
        if matches!(file.role, "ReleaseManifest" | "ReleaseAsset") {
            files.insert(file.path.clone(), file.bytes.clone());
        }
        retained_transfers.push(transfer_envelope(
            file.role,
            file.id,
            &file.path,
            &file.bytes,
        ));
        items.push(custody_item(file.role, file.id, &file.path, &file.bytes));
        artifacts.push(retained_artifact(file.role, file.id, file.bytes));
    }

    Ok(CargoAllowFinalFreezeReplayInputsV1 {
        custody: CargoAllowFrozenCandidateCustodyV1::new(CandidateCustodyInitV1 {
            custody_id: CUSTODY_ID.to_string(),
            candidate_version: VERSION.to_string(),
            git_commit: COMMIT.to_string(),
            git_tree: TREE.to_string(),
            items,
            created_at_utc: "2026-08-06T07:08:30Z".to_string(),
        }),
        evidence_graph: graph,
        freeze_receipt: receipt,
        retained_transfers,
        retained_artifacts: artifacts,
        observations: vec![
            RefreshableObservationV1 {
                observation_id: "obs:source-live-control".to_string(),
                kind: RefreshableObservationKindV1::SourceLiveControl,
                observed_at_utc: "2026-08-06T07:09:50Z".to_string(),
            },
            RefreshableObservationV1 {
                observation_id: "obs:registry-feasibility".to_string(),
                kind: RefreshableObservationKindV1::RegistryFeasibility,
                observed_at_utc: "2026-08-06T07:09:50Z".to_string(),
            },
            RefreshableObservationV1 {
                observation_id: "obs:ambient-cache".to_string(),
                kind: RefreshableObservationKindV1::AmbientCache,
                observed_at_utc: "2026-08-06T07:09:50Z".to_string(),
            },
        ],
        replayed_at_utc: REPLAYED_AT.to_string(),
    })
}
