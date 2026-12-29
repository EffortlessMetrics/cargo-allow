# ReleaseV2AcceptanceMapV1 - V1-to-V2 release evidence mapping

Checked mapping of historical V1-era release evidence and provenance
requirements (#2495/#2496/#2497/#2472/#2499) onto the current
ReleaseManifestV2 authority and bounded owners. This projection is generated
from docs/release/evidence/release-v2-acceptance-map.v1.json; the
release_v2_acceptance_map checker regenerates it and fails on divergence. It
is audit and spec reconciliation, not release authorization.

## Binding

| Field | Value |
| --- | --- |
| repository | EffortlessMetrics/cargo-allow |
| basis commit | `ede5aa41d6fadebe66f521a0567fce8e72bdbef5` |
| basis tree | `456af4a560350aefae1d99f1c7d0b2e01fdd6f45` |
| issue | #3735 |
| ledger row | R22 |
| issue snapshot (UTC) | 2026-12-26T17:37:41Z |
| source issues | #2495, #2496, #2497, #2472, #2499 |
| schema | cargo-allow.release-v2-acceptance-map.v1 generation 1 |

Selected `cargo-allow.release-manifest.v2` (generation 2) requires `unpublished` and `incomplete_pre_publication` for 10 upload rows, 3 shared prerequisites and 7 reviewed assets.

The clean final operation uses `crates_io_api_token` for 10 uploads at `0.2.0`. Existing shared versions are `{"effortless-repo-edit":"0.1.1","effortless-repo-protocol":"0.1.0","effortless-repo-snapshot":"0.1.0"}`. Replay requires 1 preflight input, 10 package archives and 5 Linux files.

`scripts/final-registry-observation.py` must produce a merged `FinalRegistryPreflightInputV1` for `cargo-allow.final-registry-preflight.v1` generation 1. Its 13 observations must show 10 missing upload versions and 3 exact shared matches. Public reads leave owner permission `permission_not_proven` and publication authority `not_proven`. The evaluation receipt cannot replace this input.

## Closed vocabularies

- disposition: `SatisfiedByV2CurrentMain`, `SatisfiedByCurrentOwner`, `MissingTypedEvidenceAdapter`, `MissingWorkflowCompleteGate`, `MissingAttestationVerification`, `MissingActualDraftReconciliation`, `NeedsAuthorizedIntegrationProof`, `SupersededV1Premise`, `NotSelectedForRC`, `BlockedByUpstreamEvidence`
- rc_blocker_class: `BlockerBeforeCandidate`, `BlockerBeforeTag`, `RequiresAuthorizedIntegrationProof`, `PostPublicationObservation`, `NotABlocker`
- proof_scope: `Structural validation`, `Selected package contract`, `V2 replacement with trust obligations retained`, `Local replay of retained inputs`, `Local fixture or source evidence only`, `Historical workflow contract only`, `Registry feasibility under supplied observations`, `Byte integrity only`, `Implementation or evidence still required`, `Authorized integration evidence required`, `Provider reconciliation still required`, `Outside the selected support claim`

## Staleness law

A changed role, declaration, producer, schema or consumer makes the reviewed
mapping stale. Reassess the affected obligations and the LF-normalized
authority digests against binding.basis_commit and binding.basis_tree. The
source locator and historical premise are context only. They cannot change a
requirement, grant credit or identify an owner.

## Claim boundary

A checked translation from historical V1-era release evidence and provenance
requirements (#2495/#2496/#2497/#2472/#2499) onto the current
ReleaseManifestV2 architecture and bounded implementation owners. It is
audit and spec reconciliation only: it performs no publication, registry
mutation, tag creation, or GitHub Release mutation and does not authorize
any release operation. It does not itself satisfy the mapped release gates,
prove integration-only evidence, or certify any real release subject. #3726
is the sole final actual-draft and ReleaseCloseoutReceiptV1 implementation
owner. The selected 0.2.0 snapshot remains Unpublished and
IncompletePrePublication. Only the separate historical topology path expects
a Complete published manifest. Replay the unchanged seven files with the
original preflight and ten package archives. Record later observations
separately.

## Disposition counts

- `SatisfiedByV2CurrentMain`: 7
- `SatisfiedByCurrentOwner`: 6
- `MissingTypedEvidenceAdapter`: 4
- `MissingWorkflowCompleteGate`: 2
- `MissingAttestationVerification`: 1
- `MissingActualDraftReconciliation`: 1
- `NeedsAuthorizedIntegrationProof`: 1
- `SupersededV1Premise`: 1
- `NotSelectedForRC`: 1
- `BlockedByUpstreamEvidence`: 2

## RC blocker class counts

- `BlockerBeforeCandidate`: 4
- `BlockerBeforeTag`: 6
- `RequiresAuthorizedIntegrationProof`: 4
- `PostPublicationObservation`: 0
- `NotABlocker`: 12

## Source issue counts

- #2495: 6
- #2496: 9
- #2497: 4
- #2472: 3
- #2499: 4

## Rows (26)

### R22-01 - #2495 - SatisfiedByV2CurrentMain

- evidence subject: `contract`
- proof scope: `Structural validation`
- source locator (context only): Semantic payload / Envelope / Determinism
- historical premise (context only): ReleaseManifestV1 mixed semantic release identity with volatile generation metadata and lacked a stable canonical digest boundary.
- requirement summary: Canonical semantic payload and envelope separation with deterministic payload digest.
- current requirement: Separate canonical semantic payload from volatile envelope metadata; equal semantic inputs render byte-identical payload bytes and digest.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::ReleaseManifestPayloadV2, ReleaseManifestEnvelopeV2, render_release_manifest_v2_payload_bytes
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze. The separate historical topology path runs in .github/workflows/release.yml
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`, `crates/cargo-allow/tests/release_manifest_golden.rs`, `docs/schemas/release-manifest-v2.schema.json`, `.github/workflows/release.yml`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: V2 payload bytes exclude envelope generation metadata and tests pin canonical payload rendering; this is contract and fixture evidence, not publication proof.

### R22-02 - #2495 - SatisfiedByCurrentOwner

- evidence subject: `selected`
- proof scope: `Selected package contract`
- source locator (context only): Canonical crate-order authority
- historical premise (context only): Crate order was duplicated between fixtures, shell generator, docs, and workflow, with a past order disagreement around allow-policy-legacy and allow-report.
- requirement summary: Selected package membership, version and dependency order.
- current requirement: Use the V2 selection in dependency order. Ten 0.2.0 uploads use crates_io_api_token for the clean final operation. Keep protocol and snapshot at 0.1.0 and edit at 0.1.1 as existing prerequisites. Reject missing, duplicate, reordered or foreign inputs.
- current authority/producer: crates/allow-report/src/artifacts/release_authorization_v1.rs::RELEASE_AUTHORIZATION_SELECTION; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_prepublication_manifest_v2; policy/product-package-topology-v2.toml; scripts/release-topology-publisher.py::load_rows, validate_rows; crates/allow-report/src/artifacts/release_manifest_v2.rs::validate_package_rows; crates/cargo-allow/src/cli/release_manifest_command.rs::candidate_row; scripts/final-registry-observation.py::load_denominator
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze. The separate historical topology path runs in .github/workflows/release.yml
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `policy/product-package-topology-v2.toml`, `scripts/release-topology-publisher.py`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_manifest_golden.rs`, `crates/allow-report/src/artifacts/release_authorization_v1.rs`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`, `.github/workflows/release.yml`, `scripts/final-registry-observation.py`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The selected projector uses the typed selection and registry preflight to derive 13 ordered rows. The historical golden checks relative order for ten uploads only. Its numeric fixture orders do not define topology.

### R22-03 - #2495 - SatisfiedByV2CurrentMain

- evidence subject: `contract`
- proof scope: `Structural validation`
- source locator (context only): Result model
- historical premise (context only): V1 did not encode a validation result and mixed completion states through caller-supplied strings.
- requirement summary: Closed validation-derived result vocabulary with distinct Complete, IncompletePrePublication, and ReleaseIncident classes.
- current requirement: Closed ReleaseManifestResultV2 vocabulary derives Complete, PartialPublication, ReleaseIncident, and non-clean failure classes from validation; incident, prepublication, and Complete stay distinct.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::ReleaseManifestResultV2, ReleaseManifestV2Validation, validate_release_manifest_v2
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze. The separate historical topology path runs in .github/workflows/release.yml
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`, `.github/workflows/release.yml`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The validator derives IncompletePrePublication for gap-free unpublished inputs and Complete for gap-free published inputs. Partial publication and incidents stay non-clean. CLI replay can additionally report IdentityConflict or ChecksumConflict. This does not claim a reachable branch for every enum variant.

### R22-04 - #2495 - SatisfiedByV2CurrentMain

- evidence subject: `selected`
- proof scope: `Structural validation`
- source locator (context only): Completion law: IncompletePrePublication / negative control 'pre-publication evidence presented as Complete'
- historical premise (context only): Candidate-only V1 payloads could not distinguish prepublication incomplete evidence from final Complete.
- requirement summary: Prepublication candidate envelopes classify as IncompletePrePublication and never Complete.
- current requirement: A gap-free Unpublished envelope derives IncompletePrePublication, never Complete. Structural validation alone cannot prove retained inputs or final publication.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::validate_release_manifest_v2; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_prepublication_manifest_v2; crates/cargo-allow/src/cli/release_manifest_command.rs::validate_manifest_bytes; crates/cargo-allow/src/cli/release_freeze_registry_tests.rs::prepared_manifest_replays_selected_archives_and_pre_attestation_install
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`, `crates/cargo-allow/src/cli/release_freeze_registry_tests.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: validate_release_manifest_v2 derives the structural result without opening files. The selected CLI separately replays evidence and rejects a request for Complete. Neither result establishes upload or authorization.

### R22-05 - #2495 - SupersededV1Premise

- evidence subject: `contract`
- proof scope: `V2 replacement with trust obligations retained`
- source locator (context only): Existing scaffold compatibility / V1 premise
- historical premise (context only): ReleaseManifestV1 scaffold assumed hard-coded publish order, mandatory OIDC authentication, and V1 schema/output shape.
- requirement summary: Retired V1 scaffold is not a parallel authority or silently Complete; trust law lives in V2.
- current requirement: Retain the V2 identity, order, result and evidence checks when retiring V1. No V1 schema or scaffold can validate a current release.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::ReleaseManifestEnvelopeV2, RELEASE_MANIFEST_V2_SCHEMA_ID, RELEASE_MANIFEST_V2_SCHEMA_VERSION; docs/schemas/release-manifest-v2.schema.json; docs/schemas/README.md
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze. The separate historical topology path runs in .github/workflows/release.yml
- disposition: `SupersededV1Premise`
- rc blocker class: `NotABlocker`
- evidence paths: `docs/schemas/README.md`, `docs/schemas/release-manifest-v2.schema.json`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `docs/release/0.2.0-rc.1.md`, `.github/workflows/release.yml`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: Retire the V1 manifest, schema and filenames only. ReleaseManifestV2 preserves identity, package order, validation results and evidence verification. The V2 manifest, checksum and result receipt replace the V1 outputs.
- claim boundary: The supersession covers only V1 representation. The trust requirements survive. Closing any historical issue still requires a link to its replacement row.

### R22-06 - #2496 - SatisfiedByV2CurrentMain

- evidence subject: `contract`
- proof scope: `Structural validation`
- source locator (context only): Evidence reference contract
- historical premise (context only): V1 manifest embedded environment strings and file existence rather than bounded typed evidence references.
- requirement summary: Bounded evidence references retain schema, path, digest, producer, and result class.
- current requirement: Each consumed receipt retains schema ID, relative path, canonical SHA-256, producer, and non-empty result class without unbounded logs or credentials.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::ConsumedEvidenceV1, validate_release_manifest_v2; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::AUTHOR, reference; crates/cargo-allow/src/cli/release_manifest_command.rs::build_envelope; scripts/final-registry-observation.py::observe_row, merge_candidate_input; crates/allow-report/src/artifacts/final_registry_preflight_v1.rs::FinalRegistryPreflightInputV1
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze. The separate historical topology path runs in .github/workflows/release.yml
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/schemas/release-manifest-v2.schema.json`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`, `.github/workflows/release.yml`, `scripts/final-registry-observation.py`, `crates/allow-report/src/artifacts/final_registry_preflight_v1.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The observer supplies the merged preflight input. The selected projector records that input, ten package archives and five Linux files. The historical producer records topology and up to two binary receipts. Structural validation cannot establish byte identity.

### R22-07 - #2496 - SatisfiedByV2CurrentMain

- evidence subject: `contract`
- proof scope: `Local replay of retained inputs`
- source locator (context only): Bounded parser / digest mismatch / stale input negative controls
- historical premise (context only): V1 accepted workflow strings or file existence and could not detect stale, changed, or contradictory receipt bytes.
- requirement summary: Recompute and compare consumed evidence digest, schema, producer, and subject identity; fail closed on stale or tampered evidence.
- current requirement: Check the seven immutable files (manifest, checksum and five Linux files) against the original registry preflight input and ten candidate archives. Reconstruct the envelope from all 16 inputs and compare every supplied identity coordinate.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::replay_receipts, validate_manifest_bytes; crates/cargo-allow/src/cli/release_manifest_selected.rs::identity_mismatch, paths, selected, project, read_input; crates/cargo-allow/src/cli.rs::MAX_LINUX_ARCHIVE_BYTES; crates/allow-report/src/artifacts/release_operation_authority_v1.rs::RELEASE_OPERATION_ASSET_SELECTION; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_prepublication_manifest_v2; crates/cargo-allow/src/cli/release_manifest_command_tests.rs::validation_checks_each_explicit_identity_before_replaying_the_bundle; scripts/final-registry-observation.py::merge_candidate_input; crates/allow-report/src/artifacts/final_registry_preflight_v1.rs::FinalRegistryPreflightInputV1; docs/schemas/release-manifest-v2.schema.json
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze. The separate historical topology path runs in .github/workflows/release.yml
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`, `crates/cargo-allow/src/cli/release_manifest_selected.rs`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`, `crates/cargo-allow/src/cli/release_manifest_command_tests.rs`, `.github/workflows/release.yml`, `scripts/final-registry-observation.py`, `crates/allow-report/src/artifacts/final_registry_preflight_v1.rs`, `docs/schemas/release-manifest-v2.schema.json`, `crates/cargo-allow/src/cli.rs`, `crates/allow-report/src/artifacts/release_operation_authority_v1.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: Seven files alone cannot reproduce the selected snapshot. Readback checks canonical bytes, sidecar, ordered paths, digests, schema and producer. Without explicit expected identity the CLI establishes internal consistency only. Provider freshness and custody need separate proof.

### R22-08 - #2496 - MissingTypedEvidenceAdapter

- evidence subject: `selected`
- proof scope: `Implementation or evidence still required`
- source locator (context only): Consume candidate/freeze/qualification identity and ExactCandidatePackageSetV1 receipts
- historical premise (context only): V1 manifest needed to consume actual candidate and freeze receipts instead of environment identity.
- requirement summary: Bind the exact candidate archives, isolated graph and installed journey to the same subject.
- current requirement: Verify candidate, package set, isolated install and journey receipts against the frozen identity. Keep later observations separate from the snapshot.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_prepublication_manifest_v2; crates/allow-report/src/artifacts/package_candidate_v2.rs::PackageCandidatePayloadV2, validate_package_candidate_v2; crates/allow-report/src/artifacts/isolated_install_receipt_v2.rs::IsolatedInstallPayloadV2; crates/allow-report/src/artifacts/exact_candidate_receipt_v2.rs::ExactCandidatePayloadV2; crates/cargo-allow/src/cli/release_manifest_command.rs::project_manifest
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze. The workflow also checks source-candidate-smoke-aggregate in .github/workflows/release.yml
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/package_candidate_v2.rs`, `crates/allow-report/src/artifacts/isolated_install_receipt_v2.rs`, `crates/allow-report/src/artifacts/exact_candidate_receipt_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/release/evidence/next-release-qualification.json`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`, `.github/workflows/release.yml`
- missing implementation owner: #3761
- integration proof owner: #2501 (final freeze receipt consumption)
- supersession reason: -
- claim boundary: The selected producer checks ten exact archives against the candidate and binds the candidate digest. The isolated graph and installed journey from #2924/#2925/#2926 remain separate proof. A Linux binary receipt cannot substitute for them.

### R22-09 - #2496 - SatisfiedByV2CurrentMain

- evidence subject: `topology`
- proof scope: `Historical workflow contract only`
- source locator (context only): RC publication / reconciliation law / incident completion law
- historical premise (context only): V1 manifest allowed optional checksums and free-form auth/platform strings and had no incident or partial-publication distinction.
- requirement summary: Published rows reconcile exact registry checksum and archive bytes; partial/incident posture fails closed and preserves lineage.
- current requirement: Published manifest rows reconcile exact registry checksum equality and packaged .crate bytes, reject partial or incident publication, and preserve incident lineage across later green evidence.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::load_topology_evidence, manifest_row_from_candidate; crates/allow-report/src/artifacts/reconciled_package_publication_v1.rs::ReconciledPackagePublicationV1, manifest_rows_from_reconciled; crates/allow-report/src/artifacts/release_manifest_v2.rs::validate_release_manifest_v2
- current workflow consumer: Historical topology path in .github/workflows/release.yml / Verify publish receipt agrees with the publish outputs and Generate release manifest
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/allow-report/src/artifacts/reconciled_package_publication_v1.rs`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`, `crates/cargo-allow/tests/release_manifest_golden.rs`, `.github/workflows/release.yml`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The historical published topology path checks ten reconciled candidate rows against receipt checksums and classifies partial publication and incidents. The selected preflight requires ten absent versions. Real uploads, subsequent registry reads and recovery history require separate evidence under R22-13 and R22-25.

### R22-10 - #2496 - SatisfiedByCurrentOwner

- evidence subject: `selected`
- proof scope: `Registry feasibility under supplied observations`
- source locator (context only): Namespace/shared registry evidence
- historical premise (context only): V1 manifest carried duplicated crate, order, and copy assumptions across shared and cargo-allow rows.
- requirement summary: Reconcile three existing prerequisites separately from the ten pending uploads.
- current requirement: Require a V1 preflight input with 13 observations. All ten upload versions must be missing. The three existing versions must match their retained checksums exactly.
- current authority/producer: crates/allow-report/src/artifacts/final_registry_preflight_v1/evaluate.rs::evaluate_final_registry_preflight_v1; crates/allow-report/src/artifacts/final_registry_preflight_v1.rs::FinalRegistryPreflightInputV1, FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID, FINAL_REGISTRY_PREFLIGHT_SCHEMA_VERSION; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::AUTHOR, project_prepublication_manifest_v2; scripts/release-topology-publisher.py::verify_locked_prerequisites; scripts/exact-candidate-index-checksum.py::checksum_refused; scripts/final-registry-observation.py::load_denominator, observe_row, merge_candidate_input, main; policy/product-package-topology-v2.toml; docs/schemas/cargo-allow.final-registry-preflight.v1.schema.json; docs/release/final-registry-observation-v1.md
- current workflow consumer: scripts/final-registry-observation.py --candidate-input --input-out, then cargo-allow release-manifest --registry-observation and --manifest
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `scripts/release-topology-publisher.py`, `scripts/exact-candidate-index-checksum.py`, `crates/allow-report/src/artifacts/crates_io_first_publication_bootstrap_receipt_v1.rs`, `.github/workflows/release.yml`, `crates/allow-report/src/artifacts/final_registry_preflight_v1/evaluate.rs`, `crates/allow-report/src/artifacts/final_registry_preflight_v1.rs`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`, `scripts/final-registry-observation.py`, `policy/product-package-topology-v2.toml`, `docs/schemas/cargo-allow.final-registry-preflight.v1.schema.json`, `docs/release/final-registry-observation-v1.md`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The adapter refuses the current topology before network access because repo-edit 0.1.1 lacks a retained checksum. A synthetic published topology exercises the local path only. Public observation leaves owner permission and publication authority unproven. The manifest consumes the merged input, not the evaluation receipt.

### R22-11 - #2496 - MissingTypedEvidenceAdapter

- evidence subject: `authorization`
- proof scope: `Implementation or evidence still required`
- source locator (context only): crates.io auth identity/result and authorization evidence
- historical premise (context only): V1 assumed mandatory OIDC or free-form auth strings and did not bind exact authorization evidence.
- requirement summary: Bind post-freeze authorization and authentication to the exact selected subject.
- current requirement: Verify authorization, authentication and upload evidence separately against the unchanged snapshot. Neither a token class nor a reference proves authority.
- current authority/producer: crates/allow-report/src/artifacts/release_authorization_v1/evaluate.rs::compile_release_authorization_v1; crates/cargo-allow/src/cli/release_manifest_command.rs::build_envelope; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_prepublication_manifest_v2
- current workflow consumer: .github/workflows/release.yml authorize / Validate release authorization before token access; github-release / Generate release manifest
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/allow-report/src/artifacts/crates_io_trusted_publishing_receipt_v1.rs`, `crates/allow-report/src/artifacts/release_authorization_v1.rs`, `.github/workflows/release.yml`, `crates/allow-report/src/artifacts/release_authorization_v1/evaluate.rs`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`
- missing implementation owner: #3760
- integration proof owner: -
- supersession reason: -
- claim boundary: The selected manifest deliberately has no authorization reference. The historical topology path compares an authorization digest and synthesizes a reference. #3760 owns the separate final decision. Its connection to actual operations remains required.

### R22-12 - #2496 - MissingTypedEvidenceAdapter

- evidence subject: `selected`
- proof scope: `Implementation or evidence still required`
- source locator (context only): Platform/toolchain/capability/install matrix evidence and current PLATFORMS hard-code
- historical premise (context only): V1 claimed platform and toolchain matrix from free-form strings; the intermediate workflow set PLATFORMS: linux while the selected proof denominator is Linux plus Windows.
- requirement summary: Platform, toolchain, smoke, and install evidence match the selected proof denominator and are typed manifest evidence.
- current requirement: Bind the selected support matrix, smoke and installation evidence to the same subject. Preserve later registry observations separately.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_binary; crates/cargo-allow/src/cli/release_manifest_command.rs::load_binary_evidence; crates/allow-report/src/artifacts/release_manifest_v2.rs::ReleaseManifestPayloadV2; scripts/release-source-candidate-smoke-gate.py::run_aggregate, run_verify; crates/allow-report/src/artifacts/crates_io_registry_install_journey_receipt_v1.rs::CratesIoRegistryInstallJourneyReceiptV1, validate_crates_io_registry_install_journey_receipt_v1
- current workflow consumer: .github/workflows/release.yml source-candidate-smoke and source-candidate-smoke-aggregate; publish / Refuse publication without a current cross-platform smoke aggregate; install-smoke; github-release / Generate release manifest (PLATFORMS: 'linux')
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `scripts/release-source-candidate-smoke-gate.py`, `crates/allow-report/src/artifacts/crates_io_registry_install_journey_receipt_v1.rs`, `.github/workflows/release.yml`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`
- missing implementation owner: #3761
- integration proof owner: #2502 (authorized tag publication on selected Linux/Windows denominator)
- supersession reason: -
- claim boundary: Selected Linux inputs include a successful pre-attestation install receipt with attestation_verified=false. The historical tag workflow uses a later receipt and PLATFORMS=linux. Neither proves the required Linux and Windows source smoke matrix or a registry install.

### R22-13 - #2496 - BlockedByUpstreamEvidence

- evidence subject: `recovery`
- proof scope: `Implementation or evidence still required`
- source locator (context only): Incident/recovery history
- historical premise (context only): V1 had no ReleaseIncident or partial-publication disposition and a later rerun could look clean.
- requirement summary: Incident and partial-publication history is preserved and recovery binds to the original incident and candidate.
- current requirement: Post-publication partial or failure history is preserved and recovery is bound to the original incident and candidate rather than a clean rerun.
- current authority/producer: crates/allow-report/src/artifacts/publication_recovery_v1.rs::decide_unknown_upload_recovery_v1; crates/allow-report/src/artifacts/rc_publication_incident_v1.rs::RcPublicationIncidentV1; docs/release/incident-recovery.md
- current workflow consumer: .github/workflows/release.yml publish / Download original publication incident receipt (recovery); github-release / Generate release manifest
- disposition: `BlockedByUpstreamEvidence`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/publication_recovery_v1.rs`, `crates/allow-report/src/artifacts/rc_publication_incident_v1.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`, `docs/release/incident-recovery.md`, `.github/workflows/release.yml`
- missing implementation owner: #2509
- integration proof owner: #2502
- supersession reason: -
- claim boundary: Typed incident and recovery records and the manifest incident classification exist. Complete per-crate recovery needs a visibility and checksum plan, explicit missing-crate selection and typed recovery evidence. Preserve original incident records separately from the reviewed snapshot.

### R22-14 - #2496 - BlockedByUpstreamEvidence

- evidence subject: `selected`
- proof scope: `Local fixture or source evidence only`
- source locator (context only): Release-experience evidence
- historical premise (context only): V1 manifest had no installed-experience receipt input.
- requirement summary: Verify the installed experience and adoption evidence for the selected candidate.
- current requirement: Require typed experience evidence for the frozen subject. Keep a candidate walkthrough distinct from external adoption.
- current authority/producer: crates/allow-report/src/artifacts/release_experience_v1/evaluate.rs::evaluate_release_experience_v1; docs/release/release-experience-v1.md; docs/support-matrix.toml; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_prepublication_manifest_v2; scripts/installed-core-walkthrough.py::observe; .github/workflows/ci.yml; crates/allow-report/src/artifacts/release_experience_v1.rs::RELEASE_EXPERIENCE_SCHEMA_ID, RELEASE_EXPERIENCE_SCHEMA_VERSION; docs/schemas/cargo-allow.release-experience.v1.schema.json
- current workflow consumer: The package-smoke job in .github/workflows/ci.yml and the #3151 installed-experience evaluation.
- disposition: `BlockedByUpstreamEvidence`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/release_experience_v1.rs`, `docs/release/release-experience-v1.md`, `docs/support-matrix.toml`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/release/evidence/next-release-qualification.json`, `crates/allow-report/src/artifacts/release_experience_v1/evaluate.rs`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`, `scripts/installed-core-walkthrough.py`, `.github/workflows/ci.yml`, `docs/schemas/cargo-allow.release-experience.v1.schema.json`
- missing implementation owner: #3151
- integration proof owner: #2466
- supersession reason: -
- claim boundary: The installed walkthrough covers a candidate and retains six original files. It cannot establish a completed external pilot or exhaustive installed examples. The support matrix still records the clean-repository pilot as not_proven.

### R22-15 - #2497 - SatisfiedByCurrentOwner

- evidence subject: `topology`
- proof scope: `Historical workflow contract only`
- source locator (context only): Replace shell manifest assembly with one typed authority
- historical premise (context only): The release workflow called scripts/generate-release-manifest.sh which hand-assembled JSON from environment strings.
- requirement summary: Release workflow invokes one typed manifest authority and shell wrapper is non-semantic orchestration only.
- current requirement: The release workflow invokes one typed manifest authority; the shell wrapper performs only argument translation; a source-controlled workflow contract fails if the shell generator returns to authority.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::cmd_release_manifest; scripts/generate-release-manifest.sh; crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_manifest_is_typed_and_complete_gated
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `scripts/generate-release-manifest.sh`, `crates/cargo-allow/tests/release_workflow_contract.rs`, `docs/release/0.2.0.md`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The workflow invokes cargo run release-manifest directly and the contract test rejects generate-release-manifest.sh in release.yml; the wrapper remains local convenience only. This proves workflow cutover, not a real publication.

### R22-16 - #2497 - SatisfiedByCurrentOwner

- evidence subject: `topology`
- proof scope: `Historical workflow contract only`
- source locator (context only): Complete-only gate before attestation and non-clean diagnostics
- historical premise (context only): The workflow could attest or create a release from a shell-assembled or incomplete manifest.
- requirement summary: Keep the existing published-topology Complete gate separate from freeze.
- current requirement: Require Complete before attesting or publishing a historical topology manifest. Retain failure diagnostics without granting success.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::validate_manifest_bytes, emit_result_receipt; crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_manifest_is_typed_and_complete_gated
- current workflow consumer: Historical topology path in .github/workflows/release.yml / Generate release manifest, Require the typed Complete manifest before attestation, attach and publish
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_workflow_contract.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The workflow contract checks typed generation, revalidation and result gates for the historical path. That path rebuilds assets and cannot ship the seven selected files. R22-23 and R22-24 cover the required migration.

### R22-17 - #2497 - SatisfiedByCurrentOwner

- evidence subject: `topology`
- proof scope: `Historical workflow contract only`
- source locator (context only): Exact artifact/run selection and required-job failure behavior
- historical premise (context only): Workflow selected mutable latest artifacts and could bypass required-job failure; a candidate preview could reach publish.
- requirement summary: Exact named and run-bound artifacts plus required-job failure aggregation; preview cannot publish.
- current requirement: Exact named and run-bound artifacts are downloaded and identity/digest checked; missing, skipped, cancelled, or timed-out required rows fail aggregate; candidate preview cannot publish; tag/version mismatch fails closed.
- current authority/producer: scripts/release-source-candidate-smoke-gate.py::run_aggregate, run_verify; crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_gates_publication_on_source_candidate_smoke, test_release_workflow_authorize_gate_precedes_token_access; scripts/release-version-preflight.sh::validate_typed_release_identity
- current workflow consumer: .github/workflows/release.yml source-candidate-smoke-aggregate (if: !cancelled()); publish / Refuse publication without a current cross-platform smoke aggregate; github-release / Verify publish receipt agrees with the publish outputs
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `RequiresAuthorizedIntegrationProof`
- evidence paths: `.github/workflows/release.yml`, `scripts/release-source-candidate-smoke-gate.py`, `scripts/release-version-preflight.sh`, `crates/cargo-allow/tests/release_workflow_contract.rs`
- missing implementation owner: -
- integration proof owner: #2502
- supersession reason: -
- claim boundary: The workflow uses explicit needs and a !cancelled() aggregate gate plus exact run/commit/tree/version identity checks; ordinary workflow_dispatch rehearsal does not upload. Real hosted run proof remains integration evidence under #2502.

### R22-18 - #2497 - MissingTypedEvidenceAdapter

- evidence subject: `identity`
- proof scope: `Implementation or evidence still required`
- source locator (context only): Typed release identity / channel / prerelease propagation (current-main #3724 row)
- historical premise (context only): V1 mixed release identity into manifest generation; the intermediate workflow derived version, tag, channel, and prerelease across jobs and hard-coded prerelease:false.
- requirement summary: All release jobs consume one typed ReleaseIdentityV1 projection without shell re-parsing or independent manifest identity args.
- current requirement: All release jobs consume one typed ReleaseIdentityV1 projection and propagate version, tag, channel, github_prerelease, and selected paths without shell re-parsing or independent manifest arguments.
- current authority/producer: crates/allow-report/src/artifacts/release_identity_v1.rs::ReleaseIdentityV1, parse; scripts/release_identity_projection.py::load_projection, emit; crates/cargo-allow/src/cli/release_manifest_command.rs::ReleaseManifestArgs, replay_receipts; crates/cargo-allow/src/cli/release_manifest_selected.rs::identity_mismatch, project; crates/cargo-allow/src/cli/release_manifest_command_tests.rs::validation_checks_each_explicit_identity_before_replaying_the_bundle; scripts/release-version-preflight.sh::validate_typed_release_identity
- current workflow consumer: .github/workflows/release.yml preflight / Resolve exact release context; github-release / Generate release manifest
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/allow-report/src/artifacts/release_identity_v1.rs`, `scripts/release_identity_projection.py`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/release/0.2.0.md`, `crates/cargo-allow/src/cli/release_manifest_selected.rs`, `crates/cargo-allow/src/cli/release_manifest_command_tests.rs`, `scripts/release-version-preflight.sh`
- missing implementation owner: #3724
- integration proof owner: -
- supersession reason: -
- claim boundary: The reader compares each supplied version, tag, repository, commit, tree, run and attempt to the retained subject. Omitted coordinates establish no expected identity. The workflow still passes separate shell arguments and lacks an end-to-end ReleaseIdentityV1 adapter.

### R22-19 - #2495 - SatisfiedByV2CurrentMain

- evidence subject: `selected`
- proof scope: `Local replay of retained inputs`
- source locator (context only): Prepublication manifest exact-byte binding consumed by final freeze (current-main closure seam)
- historical premise (context only): V1 manifest had no typed binding to freeze or custody replay and no prepublication result role.
- requirement summary: Freeze and replay the exact prepublication subject.
- current requirement: Reconstruct the manifest and checksum from 16 original inputs. Compare source, package roles and digests, workflow run and attempt. Derive IncompletePrePublication independently of saved status. The freeze reader allows one nonempty linux-archive up to 12 MiB only for role ReleaseAsset and the exact selected GNU archive path. Other members allow 2 MiB each and 8 MiB combined. Count the archive in the 64-member limit and keep each provider ZIP within 16 MiB.
- current authority/producer: crates/cargo-allow/src/cli/release_freeze_command.rs::manifest_binding; crates/cargo-allow/src/cli/release_manifest_command.rs::replay_selected; crates/allow-report/src/artifacts/final_freeze_replay_v1.rs::replay_manifest_binding; crates/allow-report/src/artifacts/final_freeze_replay_v1/manifest.rs::replay, validate; docs/release/final-freeze-qualification-v1.md; crates/cargo-allow/src/cli/release_manifest_selected.rs::identity_mismatch, paths, read_input; crates/cargo-allow/src/cli.rs::MAX_LINUX_ARCHIVE_BYTES; crates/allow-report/src/artifacts/release_operation_authority_v1.rs::RELEASE_OPERATION_ASSET_SELECTION; crates/cargo-allow/src/cli/release_freeze_qualification.rs::is_linux_archive, ordinary_bytes, read_input, member, validate, MAX_MEMBER_BYTES, MAX_ORDINARY_BYTES; scripts/qualify-release-freeze.py::artifact, _run_staged; scripts/release_operation_store.py::read_artifact_members, ordinary_bytes, _inventory, _unzip, _read_artifact, read_artifact; scripts/release-final-tag.py::_selected; crates/cargo-allow/src/cli/release_final_tag_bridge.rs::derive_inputs; scripts/final-registry-observation.py::merge_candidate_input
- current workflow consumer: Generate with cargo-allow release-manifest --registry-observation, verify with --manifest, then compose and replay the freeze
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `RequiresAuthorizedIntegrationProof`
- evidence paths: `crates/cargo-allow/src/cli/release_freeze_command.rs`, `crates/allow-report/src/artifacts/final_freeze_replay_v1.rs`, `crates/cargo-allow/src/cli/release_final_tag_bridge.rs`, `docs/release/final-freeze-qualification-v1.md`, `scripts/qualify-release-freeze.py`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/allow-report/src/artifacts/final_freeze_replay_v1/manifest.rs`, `crates/cargo-allow/src/cli/release_manifest_selected.rs`, `scripts/final-registry-observation.py`, `crates/cargo-allow/src/cli.rs`, `crates/allow-report/src/artifacts/release_operation_authority_v1.rs`, `crates/cargo-allow/src/cli/release_freeze_qualification.rs`, `scripts/release_operation_store.py`, `scripts/release-final-tag.py`
- missing implementation owner: -
- integration proof owner: #2501
- supersession reason: -
- claim boundary: The #3761 decision fixes seven immutable assets. Composition binds the selected bytes and replay checks required custody and graph nodes. Local Exact manifest binding alone cannot qualify a freeze. #2501 still requires authenticated retention and independent provider readback. Freeze readback grants no final-tag transport credit. The generic reader still limits each file to 2 MiB, including the complete freeze-inputs.json required by the final-tag driver.

### R22-20 - #2472 - MissingWorkflowCompleteGate

- evidence subject: `workflow`
- proof scope: `Implementation or evidence still required`
- source locator (context only): Immutable action contract / source-controlled floating-action check
- historical premise (context only): The release workflow used tag-pinned actions and lacked a source-controlled inventory or check rejecting new floating references.
- requirement summary: Release-critical actions are immutably pinned and a source-controlled check rejects new floating release-path references.
- current requirement: Every release-critical third-party action is pinned to an immutable commit SHA with a version comment and a source-controlled check rejects newly introduced floating release-path actions.
- current authority/producer: crates/allow-report/src/artifacts/workflow_security_lane_v1.rs::evaluate_workflow_security_run; crates/cargo-allow/tests/action_contract.rs::require_uses_digest_pin, action_contract_pins_every_uses_to_an_immutable_digest_with_version_comment; crates/cargo-allow/tests/release_workflow_contract.rs; .github/workflows/release.yml; scripts/check-workflow-security.sh; .github/workflows/ci.yml
- current workflow consumer: .github/workflows/release.yml all jobs (uses: refs SHA-pinned); .github/workflows/ci.yml workflow-security lane (advisory)
- disposition: `MissingWorkflowCompleteGate`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/allow-report/src/artifacts/workflow_security_lane_v1.rs`, `crates/cargo-allow/tests/action_contract.rs`, `crates/cargo-allow/tests/release_workflow_contract.rs`, `docs/release/evidence/next-release-qualification.json`, `scripts/check-workflow-security.sh`, `.github/workflows/ci.yml`
- missing implementation owner: #2472
- integration proof owner: -
- supersession reason: -
- claim boundary: The active release.yml pins actions by SHA. Most comments specify versions, while the Rust action points to the toolchain selection below. The workflow-security lane is advisory and action_contract checks action.yml. A general rule rejecting floating release references remains open.

### R22-21 - #2472 - MissingAttestationVerification

- evidence subject: `provenance`
- proof scope: `Local fixture or source evidence only`
- source locator (context only): In-workflow consumer-style attestation verification / identity constraints / negative controls
- historical premise (context only): The workflow attested the manifest but did not run consumer-style verification, and wrong repository, workflow, ref, tag, or run and modified bytes were not checked negatives.
- requirement summary: Every attested subject is consumer-verified inside the workflow with exact identity and negative controls.
- current requirement: Every attested subject including the manifest is consumer-verified inside the workflow against exact repository, authorized workflow, ref/tag/commit/tree/run/attempt, and subject digest; modified, wrong-identity, or replayed bundles fail closed.
- current authority/producer: crates/cargo-allow/tests/release_attestation_contract.rs::AttestationVerificationV1, is_valid_for; .github/workflows/release.yml
- current workflow consumer: .github/workflows/release.yml github-release / Attest release manifest; Verify manifest checksum after attestation; Verify tagged Linux executable attestation
- disposition: `MissingAttestationVerification`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/tests/release_attestation_contract.rs`, `docs/release/README.md`, `docs/release/evidence/next-release-qualification.json`
- missing implementation owner: #2472
- integration proof owner: #2502
- supersession reason: -
- claim boundary: The historical workflow checks the Linux archive against a repository constraint and checks the manifest checksum. A fixture or checksum cannot establish producer provenance or verify an actual attestation. The selected bytes need independent attestation evidence.

### R22-22 - #2472 - SatisfiedByCurrentOwner

- evidence subject: `topology`
- proof scope: `Byte integrity only`
- source locator (context only): Exact checksum verification of manifest and archive sidecars
- historical premise (context only): Manifest bytes and digest sidecars could disagree or assets could be attached without checksum proof.
- requirement summary: Manifest, archive, and executable checksum material is independently verified before public visibility.
- current requirement: Manifest, archive, and executable checksum material is independently verified before public visibility and mismatches fail closed.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::write_manifest_and_sidecar; scripts/verify-release-binary.sh::digest, checksum, validate_paths; scripts/package-release-binary.sh; .github/workflows/release.yml; crates/allow-report/src/artifacts/release_manifest_v2/selected.rs::project_binary
- current workflow consumer: Historical topology path in .github/workflows/release.yml / Verify tagged Linux executable archive and Verify manifest checksum after attestation
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `RequiresAuthorizedIntegrationProof`
- evidence paths: `.github/workflows/release.yml`, `scripts/verify-release-binary.sh`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_attestation_contract.rs`, `scripts/package-release-binary.sh`, `crates/allow-report/src/artifacts/release_manifest_v2/selected.rs`
- missing implementation owner: -
- integration proof owner: #2502
- supersession reason: -
- claim boundary: Checksums verify byte integrity only. The historical workflow checks the manifest sidecar and verifies Linux archive and executable digests. Producer provenance, attestation and actual draft readback require separate evidence under #3726 and #2502.

### R22-23 - #2499 - MissingActualDraftReconciliation

- evidence subject: `closeout`
- proof scope: `Provider reconciliation still required`
- source locator (context only): Expected asset-set derivation, actual GitHub draft reconciliation, ReleaseCloseoutReceiptV1 (#3726 sole owner)
- historical premise (context only): The workflow attached files to a draft and set draft:false without querying or reconciling actual provider assets or emitting a production closeout receipt.
- requirement summary: Expected assets derive from typed authority; actual draft assets are read back and reconciled before public finalization with a production closeout receipt.
- current requirement: Reconcile the actual draft against all seven reviewed files by name, size, digest and provenance. Any missing, extra, duplicate, replaced, foreign or uncertain asset requires a non-Complete ReleaseCloseoutReceiptV1 and blocks finalization. Only successful reconciliation permits Complete.
- current authority/producer: crates/allow-report/src/artifacts/release_operation_authority_v1.rs::RELEASE_OPERATION_ASSET_SELECTION; crates/allow-report/src/artifacts/github_release_journal_v1.rs::GitHubReleaseExpectedAssetV1, append_github_release_journal_event_v1; crates/cargo-allow/tests/release_closeout_contract.rs::ReleaseCloseoutReceiptV1, reconcile; docs/release/github-release-transaction-v1.md
- current workflow consumer: .github/workflows/release.yml github-release / Create GitHub Release (draft until manifest attached); Attach release manifest to GitHub Release; Publish release after manifest attached
- disposition: `MissingActualDraftReconciliation`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `crates/allow-report/src/artifacts/release_operation_authority_v1.rs`, `crates/allow-report/src/artifacts/github_release_journal_v1.rs`, `crates/cargo-allow/tests/release_closeout_contract.rs`, `.github/workflows/release.yml`, `docs/release/github-release-transaction-v1.md`
- missing implementation owner: #3726
- integration proof owner: #2502
- supersession reason: -
- claim boundary: #3726 alone owns actual draft reconciliation and ReleaseCloseoutReceiptV1. Asset selection, journal and test-local models cannot establish provider readback or a successful production closeout.

### R22-24 - #2499 - MissingWorkflowCompleteGate

- evidence subject: `closeout`
- proof scope: `Provider reconciliation still required`
- source locator (context only): Public visibility gate / workflow static test ordering
- historical premise (context only): A release could become public before attachment and verification completed, and static tests did not pin the ordering.
- requirement summary: Require verified public closeout without rewriting the prepublication snapshot.
- current requirement: Require the unchanged seven assets, verified upload, registry, authorization and attestation records and Complete closeout before public visibility. Enforce the ordering in the workflow.
- current authority/producer: crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_manifest_is_typed_and_complete_gated; crates/cargo-allow/tests/release_closeout_contract.rs::ReleaseCloseoutReceiptV1, reconcile; .github/workflows/release.yml; docs/release/github-release-transaction-v1.md
- current workflow consumer: .github/workflows/release.yml github-release / Create GitHub Release (draft until manifest attached); Attach release manifest to GitHub Release; Publish release after manifest attached
- disposition: `MissingWorkflowCompleteGate`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/tests/release_workflow_contract.rs`, `crates/cargo-allow/tests/release_closeout_contract.rs`, `docs/release/github-release-transaction-v1.md`, `docs/release/0.2.0.md`
- missing implementation owner: #3726
- integration proof owner: #2502
- supersession reason: -
- claim boundary: The historical Complete manifest gate regenerates files. It cannot finalize the selected snapshot. Public completion belongs to separate records and #3726 readback. Never promote IncompletePrePublication or replace the reviewed manifest.

### R22-25 - #2499 - NeedsAuthorizedIntegrationProof

- evidence subject: `integration`
- proof scope: `Authorized integration evidence required`
- source locator (context only): Authoritative integration proof / non-goals
- historical premise (context only): Issue acceptance requires authoritative integration proof from an exact authorized tag run.
- requirement summary: The authorized tag-triggered workflow run proves the final attestation, closeout, and public-release path.
- current requirement: Require an authorized tag-triggered run bound to the exact release subject. Verify its attestation, draft reconciliation and public-release records.
- current authority/producer: docs/release/README.md; docs/release/evidence/next-release-qualification.json; .github/workflows/release.yml
- current workflow consumer: .github/workflows/release.yml tag push v* -> preflight, authorize, source-candidate-smoke, publish, install-smoke, github-release
- disposition: `NeedsAuthorizedIntegrationProof`
- rc blocker class: `RequiresAuthorizedIntegrationProof`
- evidence paths: `.github/workflows/release.yml`, `docs/release/README.md`, `docs/release/evidence/next-release-qualification.json`, `docs/release/0.2.0.md`
- missing implementation owner: -
- integration proof owner: #2502
- supersession reason: -
- claim boundary: Only an authorized integration run for the exact subject can supply this proof. Local tests, fixtures, historical runs and source inspection cannot establish it.

### R22-26 - #2499 - NotSelectedForRC

- evidence subject: `support`
- proof scope: `Outside the selected support claim`
- source locator (context only): Complete-asset law / selected current release assets (selected platform limitation)
- historical premise (context only): V1-era acceptance described complete asset sets broadly across binary and archive platforms.
- requirement summary: Only selected current release assets are claimed; non-selected archive and platform channels stay explicitly not included.
- current requirement: Only selected current release assets are claimed; non-selected archive, platform, and install channels stay explicitly not included and attached convenience assets carry no support claim.
- current authority/producer: docs/support-matrix.toml; docs/release/evidence/next-release-qualification.json
- current workflow consumer: .github/workflows/release.yml github-release / Attach release manifest to GitHub Release (attaches Linux x86_64 archive, checksum, and receipts as convenience assets)
- disposition: `NotSelectedForRC`
- rc blocker class: `NotABlocker`
- evidence paths: `docs/support-matrix.toml`, `docs/release/README.md`, `.github/workflows/release.yml`, `docs/release/evidence/next-release-qualification.json`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: Linux and Windows are the selected platforms. The Linux archive is a required member of the seven reviewed files. Its inclusion does not select the prebuilt installation channel or extend support to macOS.
