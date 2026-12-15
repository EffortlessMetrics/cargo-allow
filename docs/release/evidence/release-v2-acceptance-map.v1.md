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
| basis commit | `0afc13b63a5d199693162856d1335399f13b9fb4` |
| basis tree | `f9840fd84d455b6228348748da2e463b2328e2b4` |
| issue | #3735 |
| ledger row | R22 |
| issue snapshot (UTC) | 2026-12-14T16:46:54Z |
| source issues | #2495, #2496, #2497, #2472, #2499 |
| schema | cargo-allow.release-v2-acceptance-map.v1 generation 1 |

## Closed vocabularies

- disposition: `SatisfiedByV2CurrentMain`, `SatisfiedByCurrentOwner`, `MissingTypedEvidenceAdapter`, `MissingWorkflowCompleteGate`, `MissingAttestationVerification`, `MissingActualDraftReconciliation`, `NeedsAuthorizedIntegrationProof`, `SupersededV1Premise`, `NotSelectedForRC`, `BlockedByUpstreamEvidence`
- rc_blocker_class: `BlockerBeforeCandidate`, `BlockerBeforeTag`, `RequiresAuthorizedIntegrationProof`, `PostPublicationObservation`, `NotABlocker`

## Staleness law

This map is bound to binding.basis_commit and binding.basis_tree. It becomes
stale when a mapped current authority moves materially, including
ReleaseManifestV2 schema or result vocabulary, release evidence producer
schema or generation, release.yml semantic producer or consumer path,
attestation verification authority, expected asset-set authority, or the
#3726 actual-draft/ReleaseCloseoutReceiptV1 contract. Rows bind by path,
symbol, schema, and contract identity; line numbers are navigation only.

## Claim boundary

A checked translation from historical V1-era release evidence and provenance
requirements (#2495/#2496/#2497/#2472/#2499) onto the current
ReleaseManifestV2 architecture and bounded implementation owners. It is
audit and spec reconciliation only: it performs no publication, registry
mutation, tag creation, or GitHub Release mutation and does not authorize
any release operation. It does not itself satisfy the mapped release gates,
prove integration-only evidence, or certify any real release subject. #3726
is the sole final actual-draft and ReleaseCloseoutReceiptV1 implementation
owner.

## Disposition counts

- `SatisfiedByV2CurrentMain`: 4
- `SatisfiedByCurrentOwner`: 6
- `MissingTypedEvidenceAdapter`: 6
- `MissingWorkflowCompleteGate`: 2
- `MissingAttestationVerification`: 1
- `MissingActualDraftReconciliation`: 1
- `NeedsAuthorizedIntegrationProof`: 1
- `SupersededV1Premise`: 1
- `NotSelectedForRC`: 1
- `BlockedByUpstreamEvidence`: 3

## RC blocker class counts

- `BlockerBeforeCandidate`: 7
- `BlockerBeforeTag`: 6
- `RequiresAuthorizedIntegrationProof`: 3
- `PostPublicationObservation`: 0
- `NotABlocker`: 10

## Source issue counts

- #2495: 6
- #2496: 9
- #2497: 4
- #2472: 3
- #2499: 4

## Rows (26)

### R22-01 - #2495 - SatisfiedByV2CurrentMain

- source locator: Semantic payload / Envelope / Determinism
- requirement summary: Canonical semantic payload and envelope separation with deterministic payload digest.
- historical premise: ReleaseManifestV1 mixed semantic release identity with volatile generation metadata and lacked a stable canonical digest boundary.
- current requirement: Separate canonical semantic payload from volatile envelope metadata; equal semantic inputs render byte-identical payload bytes and digest.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::ReleaseManifestPayloadV2, ReleaseManifestEnvelopeV2, render_release_manifest_v2_payload_bytes
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest -> cargo-allow release-manifest
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`, `crates/cargo-allow/tests/release_manifest_golden.rs`, `docs/schemas/release-manifest-v2.schema.json`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: V2 payload bytes exclude envelope generation metadata and tests pin canonical payload rendering; this is contract and fixture evidence, not publication proof.

### R22-02 - #2495 - SatisfiedByCurrentOwner

- source locator: Canonical crate-order authority
- requirement summary: One selected ten-crate order and membership authority with checked copies.
- historical premise: Crate order was duplicated between fixtures, shell generator, docs, and workflow, with a past order disagreement around allow-policy-legacy and allow-report.
- current requirement: One topology authority governs selected ten-row release membership, dependency order, duplicates, and version equality; shell and YAML copies cannot silently drift.
- current authority/producer: policy/product-package-topology-v2.toml; scripts/release-topology-publisher.py; crates/allow-report/src/artifacts/release_manifest_v2.rs::validate_package_rows; crates/cargo-allow/src/cli/release_manifest_command.rs::candidate_row
- current workflow consumer: .github/workflows/release.yml github-release / Package crates for manifest checksums; Generate release manifest
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `policy/product-package-topology-v2.toml`, `scripts/release-topology-publisher.py`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_manifest_golden.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The topology publisher and manifest validators reject duplicate, out-of-order, or version-mismatched rows, and the golden pins the relative ten-row membership/sequence (its numeric release_order fixture values are not the topology authority's numeric values); shared 0.1.0 prerequisites remain separately reconciled.

### R22-03 - #2495 - SatisfiedByV2CurrentMain

- source locator: Result model
- requirement summary: Closed validation-derived result vocabulary with distinct Complete, IncompletePrePublication, and ReleaseIncident classes.
- historical premise: V1 did not encode a validation result and mixed completion states through caller-supplied strings.
- current requirement: Closed ReleaseManifestResultV2 vocabulary derives Complete, PartialPublication, ReleaseIncident, and non-clean failure classes from validation; incident, prepublication, and Complete stay distinct.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::ReleaseManifestResultV2, ReleaseManifestV2Validation, validate_release_manifest_v2
- current workflow consumer: .github/workflows/release.yml github-release / Require the typed Complete manifest before attestation
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The vocabulary exists and core non-clean precedence classes are validation-derived in tests; not every declared enum variant (for example StaleInput or IdentityConflict) has a derived validation path on this head, and the prepublication derivation gap is tracked in R22-04.

### R22-04 - #2495 - MissingTypedEvidenceAdapter

- source locator: Completion law: IncompletePrePublication / negative control 'pre-publication evidence presented as Complete'
- requirement summary: Prepublication candidate envelopes classify as IncompletePrePublication and never Complete.
- historical premise: Candidate-only V1 payloads could not distinguish prepublication incomplete evidence from final Complete.
- current requirement: A prepublication candidate envelope validates as IncompletePrePublication, never Complete, and cannot supply final release evidence.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::validate_release_manifest_v2; crates/cargo-allow/src/cli/release_manifest_command.rs::cmd_generate, validate_manifest_bytes
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest --require-result complete; Require the typed Complete manifest before attestation
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`
- missing implementation owner: #3761 (ReleaseManifestV2 typed-evidence admission; historical #2496)
- integration proof owner: -
- supersession reason: -
- claim boundary: IncompletePrePublication is declared and stored-distinct in tests, but validate_release_manifest_v2 has no derivation path returning it; the public entry refuses unpublished topology through --require-published-topology, while the validator alone does not force a gap-free unpublished envelope non-Complete.

### R22-05 - #2495 - SupersededV1Premise

- source locator: Existing scaffold compatibility / V1 premise
- requirement summary: Retired V1 scaffold is not a parallel authority or silently Complete; trust law lives in V2.
- historical premise: ReleaseManifestV1 scaffold assumed hard-coded publish order, mandatory OIDC authentication, and V1 schema/output shape.
- current requirement: Retired V1 scaffold must not remain a parallel authority or silently validate Complete; the underlying identity, order, result, and evidence trust requirements live in ReleaseManifestV2.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs; docs/schemas/release-manifest-v2.schema.json; docs/schemas/README.md (ReleaseManifestV1 retired)
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest emits release-manifest-v2.json, release-manifest-v2.sha256, and release-manifest-v2.result.json
- disposition: `SupersededV1Premise`
- rc blocker class: `NotABlocker`
- evidence paths: `docs/schemas/README.md`, `docs/schemas/release-manifest-v2.schema.json`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `docs/release/0.2.0-rc.1.md`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: ReleaseManifestV1 and its schema were retired with no V1 manifest ever attached; the workflow emits only ReleaseManifestV2, the V2 schema/result vocabulary preserves the semantic identity, order, result, and evidence law, and token-backed authentication matches the shipped mechanism. Superseded V1 output filenames (release-manifest-v1.*, release-manifest-validation-v1.json, summary.md) are replaced by release-manifest-v2.json, release-manifest-v2.sha256, and release-manifest-v2.result.json.
- claim boundary: Supersession preserves the underlying trust requirements by naming the V2 replacement authority and evidence; per #3735 supersession law a historical issue closes only after linking this row, and this map does not itself close issues.

### R22-06 - #2496 - SatisfiedByV2CurrentMain

- source locator: Evidence reference contract
- requirement summary: Bounded evidence references retain schema, path, digest, producer, and result class.
- historical premise: V1 manifest embedded environment strings and file existence rather than bounded typed evidence references.
- current requirement: Each consumed receipt retains schema ID, relative path, canonical SHA-256, producer, and non-empty result class without unbounded logs or credentials.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::ConsumedEvidenceV1, validate_release_manifest_v2; crates/cargo-allow/src/cli/release_manifest_command.rs::build_envelope
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/schemas/release-manifest-v2.schema.json`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The bounded reference shape and retention fields are validated for topology and optional binary receipts; checking whether every referenced digest and producer matches retained bytes is separately missing in R22-07.

### R22-07 - #2496 - MissingTypedEvidenceAdapter

- source locator: Bounded parser / digest mismatch / stale input negative controls
- requirement summary: Recompute and compare consumed evidence digest, schema, producer, and subject identity; fail closed on stale or tampered evidence.
- historical premise: V1 accepted workflow strings or file existence and could not detect stale, changed, or contradictory receipt bytes.
- current requirement: Consumed evidence is opened through a bounded parser, schema, digest, producer, and subject identity are recomputed and compared, and stale, tampered, or missing evidence fails closed rather than merely matching digest shape.
- current authority/producer: crates/allow-report/src/artifacts/release_manifest_v2.rs::validate_release_manifest_v2; crates/cargo-allow/src/cli/release_manifest_command.rs::validate_manifest_bytes
- current workflow consumer: .github/workflows/release.yml github-release / Require the typed Complete manifest before attestation
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_manifest_evidence_v2.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`
- missing implementation owner: #3761
- integration proof owner: -
- supersession reason: -
- claim boundary: The validator currently checks consumed_evidence digest shape and non-empty schema, producer, and result_class only; it does not open the path, recompute the digest, compare producer or subject identity, or derive stale input. Generation mode hashes its topology and binary inputs while loading them, but retained-manifest revalidation does not. This is recorded as a #3761 steward finding.

### R22-08 - #2496 - MissingTypedEvidenceAdapter

- source locator: Consume candidate/freeze/qualification identity and ExactCandidatePackageSetV1 receipts
- requirement summary: Candidate, package-set, isolated-install, and exact-candidate journey receipts feed manifest evidence.
- historical premise: V1 manifest needed to consume actual candidate and freeze receipts instead of environment identity.
- current requirement: Typed candidate preparation, package-set, isolated-install, and exact-candidate journey receipts are consumed by the manifest evidence adapter and bound by schema, digest, and subject.
- current authority/producer: crates/allow-report/src/artifacts/package_candidate_v2.rs, isolated_install_receipt_v2.rs, exact_candidate_receipt_v2.rs; no adapter in crates/cargo-allow/src/cli/release_manifest_command.rs::load_topology_evidence
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest; source-candidate-smoke-aggregate stays workflow-side
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/package_candidate_v2.rs`, `crates/allow-report/src/artifacts/isolated_install_receipt_v2.rs`, `crates/allow-report/src/artifacts/exact_candidate_receipt_v2.rs`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/release/evidence/next-release-qualification.json`
- missing implementation owner: #3761
- integration proof owner: #2501 (final freeze receipt consumption)
- supersession reason: -
- claim boundary: Exact-candidate #2924/#2925/#2926 producer contracts exist as current authorities, but ReleaseManifestV2 consumes only topology and optional binary receipts; no candidate or freeze evidence adapter is wired yet.

### R22-09 - #2496 - SatisfiedByV2CurrentMain

- source locator: RC publication / reconciliation law / incident completion law
- requirement summary: Published rows reconcile exact registry checksum and archive bytes; partial/incident posture fails closed and preserves lineage.
- historical premise: V1 manifest allowed optional checksums and free-form auth/platform strings and had no incident or partial-publication distinction.
- current requirement: Published manifest rows reconcile exact registry checksum equality and packaged .crate bytes, reject partial or incident publication, and preserve incident lineage across later green evidence.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::load_topology_evidence, manifest_row_from_candidate; crates/allow-report/src/artifacts/reconciled_package_publication_v1.rs; crates/allow-report/src/artifacts/release_manifest_v2.rs::validate_release_manifest_v2
- current workflow consumer: .github/workflows/release.yml github-release / Verify publish receipt agrees with the publish outputs; Package crates for manifest checksums; Generate release manifest
- disposition: `SatisfiedByV2CurrentMain`
- rc blocker class: `NotABlocker`
- evidence paths: `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/allow-report/src/artifacts/reconciled_package_publication_v1.rs`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`, `crates/cargo-allow/tests/release_manifest_golden.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The current tag path reconciles ten cargo-allow rows through typed publication classifications, verifies registry checksum equals candidate archive bytes, fails closed on partial or incident posture, and tests append-only incident lineage; observing an actual public registry remains integration evidence.

### R22-10 - #2496 - SatisfiedByCurrentOwner

- source locator: Namespace/shared registry evidence
- requirement summary: Shared prerequisite checksum authority stays bound in preflight and separate from the ten-row cargo-allow manifest.
- historical premise: V1 manifest carried duplicated crate, order, and copy assumptions across shared and cargo-allow rows.
- current requirement: Shared 0.1.0 prerequisite checksum authority is bound to retained namespace registry checksums in preflight and does not duplicate or weaken the ten-row cargo-allow manifest.
- current authority/producer: scripts/release-topology-publisher.py (mode cargo-allow --registry-preflight); scripts/exact-candidate-index-checksum.py; crates/allow-report/src/artifacts/crates_io_first_publication_bootstrap_receipt_v1.rs
- current workflow consumer: .github/workflows/release.yml publish / Prove shared registry preflight before upload; github-release / Generate release manifest
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `scripts/release-topology-publisher.py`, `scripts/exact-candidate-index-checksum.py`, `crates/allow-report/src/artifacts/crates_io_first_publication_bootstrap_receipt_v1.rs`, `.github/workflows/release.yml`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: Shared prerequisite expected checksums and preflight belong to #3744/#3755 and the publish gate; the manifest carries the ten cargo-allow candidate rows. Real ten-row registry observation remains post-publication evidence.

### R22-11 - #2496 - MissingTypedEvidenceAdapter

- source locator: crates.io auth identity/result and authorization evidence
- requirement summary: Typed auth and exact authorization evidence bind the manifest rather than shell auth strings or authorization_reference.
- historical premise: V1 assumed mandatory OIDC or free-form auth strings and did not bind exact authorization evidence.
- current requirement: Manifest consumes typed auth identity and result plus exact authorization binding; authorization digest equality is not by itself proof of exact authorization and authorization_reference is not release evidence.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs (auth_source accepts only crates_io_api_token; authorization_reference synthesized); crates/allow-report/src/artifacts/crates_io_trusted_publishing_receipt_v1.rs; crates/allow-report/src/artifacts/release_authorization_v1.rs::compile_release_authorization_v1
- current workflow consumer: .github/workflows/release.yml authorize / Validate release authorization before token access; github-release / Generate release manifest
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/allow-report/src/artifacts/crates_io_trusted_publishing_receipt_v1.rs`, `crates/allow-report/src/artifacts/release_authorization_v1.rs`, `.github/workflows/release.yml`
- missing implementation owner: #3761 (manifest typed auth adapter; #3760 owns authorization authority)
- integration proof owner: -
- supersession reason: -
- claim boundary: The workflow compiles one authorization decision before token access and propagates its digest; the manifest command only checks digest equality with the topology receipt authorization field and synthesizes workflow/<run>/crates-io as authorization_reference. Typed trusted-publishing and authorization receipts are not consumed as manifest evidence.

### R22-12 - #2496 - MissingTypedEvidenceAdapter

- source locator: Platform/toolchain/capability/install matrix evidence and current PLATFORMS hard-code
- requirement summary: Platform, toolchain, smoke, and install evidence match the selected proof denominator and are typed manifest evidence.
- historical premise: V1 claimed platform and toolchain matrix from free-form strings; the intermediate workflow set PLATFORMS: linux while the selected proof denominator is Linux plus Windows.
- current requirement: Claimed platform, toolchain, runner, source-candidate, and registry-install smoke evidence match the selected support and proof denominator and are typed manifest evidence, not a shell constant or workflow-side gate only.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs (--platforms/--rust-toolchain/--runner only gate Linux binary receipt; payload has no matrix field); crates/allow-report/src/artifacts/release_manifest_v2.rs; scripts/release-source-candidate-smoke-gate.py; crates/allow-report/src/artifacts/crates_io_registry_install_journey_receipt_v1.rs
- current workflow consumer: .github/workflows/release.yml source-candidate-smoke and source-candidate-smoke-aggregate; publish / Refuse publication without a current cross-platform smoke aggregate; install-smoke; github-release / Generate release manifest (PLATFORMS: 'linux')
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/allow-report/src/artifacts/release_manifest_v2.rs`, `scripts/release-source-candidate-smoke-gate.py`, `crates/allow-report/src/artifacts/crates_io_registry_install_journey_receipt_v1.rs`, `.github/workflows/release.yml`
- missing implementation owner: #3761
- integration proof owner: #2502 (authorized tag publication on selected Linux/Windows denominator)
- supersession reason: -
- claim boundary: Workflow-side Linux/Windows smoke aggregate blocks publication and the Linux archive is convenience-only; the manifest still receives shell-derived PLATFORMS: linux, does not encode the platform/toolchain matrix, and does not consume smoke or install-journey receipts as typed evidence. The hard-coded field is a stale support-evidence omission, not proof of the #3737 selection.

### R22-13 - #2496 - BlockedByUpstreamEvidence

- source locator: Incident/recovery history
- requirement summary: Incident and partial-publication history is preserved and recovery binds to the original incident and candidate.
- historical premise: V1 had no ReleaseIncident or partial-publication disposition and a later rerun could look clean.
- current requirement: Post-publication partial or failure history is preserved and recovery is bound to the original incident and candidate rather than a clean rerun.
- current authority/producer: crates/allow-report/src/artifacts/publication_recovery_v1.rs; crates/allow-report/src/artifacts/rc_publication_incident_v1.rs; docs/release/incident-recovery.md (publish_recovery path not yet safe)
- current workflow consumer: .github/workflows/release.yml publish / Download original publication incident receipt (recovery); github-release / Generate release manifest
- disposition: `BlockedByUpstreamEvidence`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/publication_recovery_v1.rs`, `crates/allow-report/src/artifacts/rc_publication_incident_v1.rs`, `crates/cargo-allow/tests/release_manifest_incidents.rs`, `docs/release/incident-recovery.md`
- missing implementation owner: #2509
- integration proof owner: #2502
- supersession reason: -
- claim boundary: Typed recovery and incident models plus manifest incident classification are landed, but the runbook states the publish_recovery workflow path lacks a complete per-crate visibility/checksum plan, explicit missing-crate selection, and typed recovery receipt; no manifest recovery-evidence adapter consumes an incident recovery receipt.

### R22-14 - #2496 - BlockedByUpstreamEvidence

- source locator: Release-experience evidence
- requirement summary: Complete installed-experience receipt for the frozen candidate is consumed as typed release evidence.
- historical premise: V1 manifest had no installed-experience receipt input.
- current requirement: The selected installed-experience receipt is Complete for the frozen candidate and is consumed as typed manifest or release evidence.
- current authority/producer: crates/allow-report/src/artifacts/release_experience_v1.rs::evaluate_release_experience_v1; docs/release/release-experience-v1.md; docs/support-matrix.toml (pilot clean-repository not_proven)
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest (no experience receipt input)
- disposition: `BlockedByUpstreamEvidence`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/allow-report/src/artifacts/release_experience_v1.rs`, `docs/release/release-experience-v1.md`, `docs/support-matrix.toml`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/release/evidence/next-release-qualification.json`
- missing implementation owner: #3761 (manifest consumption; experience receipt upstream #3151)
- integration proof owner: #3151 / #3150 / #2466
- supersession reason: -
- claim boundary: The typed evaluator requires a completed clean pilot for Complete and the final-selection support matrix records clean-repository pilot not_proven; the manifest does not consume ReleaseExperienceReceiptV1. Both the upstream live pilot evidence and the manifest adapter are absent.

### R22-15 - #2497 - SatisfiedByCurrentOwner

- source locator: Replace shell manifest assembly with one typed authority
- requirement summary: Release workflow invokes one typed manifest authority and shell wrapper is non-semantic orchestration only.
- historical premise: The release workflow called scripts/generate-release-manifest.sh which hand-assembled JSON from environment strings.
- current requirement: The release workflow invokes one typed manifest authority; the shell wrapper performs only argument translation; a source-controlled workflow contract fails if the shell generator returns to authority.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::cmd_release_manifest; scripts/generate-release-manifest.sh (thin wrapper only); crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_manifest_is_typed_and_complete_gated
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `scripts/generate-release-manifest.sh`, `crates/cargo-allow/tests/release_workflow_contract.rs`, `docs/release/0.2.0.md`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The workflow invokes cargo run release-manifest directly and the contract test rejects generate-release-manifest.sh in release.yml; the wrapper remains local convenience only. This proves workflow cutover, not a real publication.

### R22-16 - #2497 - SatisfiedByCurrentOwner

- source locator: Complete-only gate before attestation and non-clean diagnostics
- requirement summary: Only validated Complete manifest bytes proceed to attestation and release; diagnostics are retained without passing the clean gate.
- historical premise: The workflow could attest or create a release from a shell-assembled or incomplete manifest.
- current requirement: Only a validated Complete manifest proceeds; exact manifest bytes are revalidated immediately before attestation; attachment and public visibility steps are gated on the typed Complete result; failed diagnostics are retained without passing the clean gate.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::validate_manifest_bytes, emit_result_receipt; crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_manifest_is_typed_and_complete_gated
- current workflow consumer: .github/workflows/release.yml github-release / Generate release manifest --require-result complete; Retain typed manifest evidence; Require the typed Complete manifest before attestation; Attest release manifest; Create GitHub Release; Attach release manifest; Publish release after manifest attached
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `NotABlocker`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_workflow_contract.rs`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The contract test pins typed generation, pre-attestation byte revalidation, and result==complete gates on attestation, release creation, attachment, and publish; the diagnostics upload uses always() only for artifact retention and cannot reach the clean gate.

### R22-17 - #2497 - SatisfiedByCurrentOwner

- source locator: Exact artifact/run selection and required-job failure behavior
- requirement summary: Exact named and run-bound artifacts plus required-job failure aggregation; preview cannot publish.
- historical premise: Workflow selected mutable latest artifacts and could bypass required-job failure; a candidate preview could reach publish.
- current requirement: Exact named and run-bound artifacts are downloaded and identity/digest checked; missing, skipped, cancelled, or timed-out required rows fail aggregate; candidate preview cannot publish; tag/version mismatch fails closed.
- current authority/producer: scripts/release-source-candidate-smoke-gate.py::aggregate, verify; crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_gates_publication_on_source_candidate_smoke, test_release_workflow_authorize_gate_precedes_token_access; scripts/release-version-preflight.sh
- current workflow consumer: .github/workflows/release.yml source-candidate-smoke-aggregate (if: !cancelled()); publish / Refuse publication without a current cross-platform smoke aggregate; github-release / Verify publish receipt agrees with the publish outputs
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `RequiresAuthorizedIntegrationProof`
- evidence paths: `.github/workflows/release.yml`, `scripts/release-source-candidate-smoke-gate.py`, `scripts/release-version-preflight.sh`, `crates/cargo-allow/tests/release_workflow_contract.rs`
- missing implementation owner: -
- integration proof owner: #2502
- supersession reason: -
- claim boundary: The workflow uses explicit needs and a !cancelled() aggregate gate plus exact run/commit/tree/version identity checks; ordinary workflow_dispatch rehearsal does not upload. Real hosted run proof remains integration evidence under #2502.

### R22-18 - #2497 - MissingTypedEvidenceAdapter

- source locator: Typed release identity / channel / prerelease propagation (current-main #3724 row)
- requirement summary: All release jobs consume one typed ReleaseIdentityV1 projection without shell re-parsing or independent manifest identity args.
- historical premise: V1 mixed release identity into manifest generation; the intermediate workflow derived version, tag, channel, and prerelease across jobs and hard-coded prerelease:false.
- current requirement: All release jobs consume one typed ReleaseIdentityV1 projection and propagate version, tag, channel, github_prerelease, and selected paths without shell re-parsing or independent manifest arguments.
- current authority/producer: crates/allow-report/src/artifacts/release_identity_v1.rs::ReleaseIdentityV1; scripts/release_identity_projection.py; crates/cargo-allow/src/cli/release_manifest_command.rs::ReleaseManifestArgs (separate version/repository/tag/commit/tree args)
- current workflow consumer: .github/workflows/release.yml preflight / Resolve exact release context; github-release / Generate release manifest
- disposition: `MissingTypedEvidenceAdapter`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/allow-report/src/artifacts/release_identity_v1.rs`, `scripts/release_identity_projection.py`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `docs/release/0.2.0.md`
- missing implementation owner: #3724
- integration proof owner: -
- supersession reason: -
- claim boundary: Preflight validates a typed identity projection and exposes github_prerelease, which draft and publish steps now consume instead of a hard-coded false; shell still reads projection JSON fields and the manifest command takes independent shell arguments rather than the typed projection as a consumed receipt.

### R22-19 - #2495 - BlockedByUpstreamEvidence

- source locator: Prepublication manifest exact-byte binding consumed by final freeze (current-main closure seam)
- requirement summary: Final freeze and replay consume exact retained prepublication manifest bytes and result through a ratified manifest/envelope role decision.
- historical premise: V1 manifest had no typed binding to freeze or custody replay and no prepublication result role.
- current requirement: Final freeze and replay consume the exact retained prepublication manifest bytes and result through a ratified frozen-manifest and publication-envelope role decision.
- current authority/producer: crates/cargo-allow/src/cli/release_freeze_command.rs::manifest_binding; crates/allow-report/src/artifacts/final_freeze_replay_v1.rs::replay_manifest_binding; crates/cargo-allow/src/cli/release_final_tag_bridge.rs; docs/release/final-freeze-qualification-v1.md
- current workflow consumer: scripts/qualify-release-freeze.py prepare/qualify; crates/cargo-allow release-freeze evidence role release-manifest; .github/workflows/release.yml github-release / Generate release manifest
- disposition: `BlockedByUpstreamEvidence`
- rc blocker class: `BlockerBeforeCandidate`
- evidence paths: `crates/cargo-allow/src/cli/release_freeze_command.rs`, `crates/allow-report/src/artifacts/final_freeze_replay_v1.rs`, `crates/cargo-allow/src/cli/release_final_tag_bridge.rs`, `docs/release/final-freeze-qualification-v1.md`, `scripts/qualify-release-freeze.py`
- missing implementation owner: #3761
- integration proof owner: #2501
- supersession reason: -
- claim boundary: The freeze binding records Exact only from input presence and checks exact manifest digest during replay; the frozen-manifest/publication-envelope role decision and actual valid frozen manifest producer remain unratified and open under #3761/#2501. No placeholder digest or replacement authority is assumed.

### R22-20 - #2472 - MissingWorkflowCompleteGate

- source locator: Immutable action contract / source-controlled floating-action check
- requirement summary: Release-critical actions are immutably pinned and a source-controlled check rejects new floating release-path references.
- historical premise: The release workflow used tag-pinned actions and lacked a source-controlled inventory or check rejecting new floating references.
- current requirement: Every release-critical third-party action is pinned to an immutable commit SHA with a version comment and a source-controlled check rejects newly introduced floating release-path actions.
- current authority/producer: crates/allow-report/src/artifacts/workflow_security_lane_v1.rs (unpinned-uses advisory rule); crates/cargo-allow/tests/action_contract.rs (action.yml pin check); crates/cargo-allow/tests/release_workflow_contract.rs (no release.yml pin-law check)
- current workflow consumer: .github/workflows/release.yml all jobs (uses: refs SHA-pinned); .github/workflows/ci.yml workflow-security lane (advisory)
- disposition: `MissingWorkflowCompleteGate`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/allow-report/src/artifacts/workflow_security_lane_v1.rs`, `crates/cargo-allow/tests/action_contract.rs`, `crates/cargo-allow/tests/release_workflow_contract.rs`, `docs/release/evidence/next-release-qualification.json`
- missing implementation owner: #2472
- integration proof owner: -
- supersession reason: -
- claim boundary: Current release.yml actions are SHA-pinned with version comments, but no checked source test enforces pin law for release.yml or release-authorized.yml; the workflow-security zizmor lane is advisory and exception-reduced, and action_contract covers action.yml only. A checked release-surface inventory remains open.

### R22-21 - #2472 - MissingAttestationVerification

- source locator: In-workflow consumer-style attestation verification / identity constraints / negative controls
- requirement summary: Every attested subject is consumer-verified inside the workflow with exact identity and negative controls.
- historical premise: The workflow attested the manifest but did not run consumer-style verification, and wrong repository, workflow, ref, tag, or run and modified bytes were not checked negatives.
- current requirement: Every attested subject including the manifest is consumer-verified inside the workflow against exact repository, authorized workflow, ref/tag/commit/tree/run/attempt, and subject digest; modified, wrong-identity, or replayed bundles fail closed.
- current authority/producer: crates/cargo-allow/tests/release_attestation_contract.rs::AttestationVerificationV1 (test-local model only); .github/workflows/release.yml Verify tagged Linux executable attestation (archive only, --repo constraint)
- current workflow consumer: .github/workflows/release.yml github-release / Attest release manifest; Verify manifest checksum after attestation; Verify tagged Linux executable attestation
- disposition: `MissingAttestationVerification`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/tests/release_attestation_contract.rs`, `docs/release/README.md`, `docs/release/evidence/next-release-qualification.json`
- missing implementation owner: #2472
- integration proof owner: #2502
- supersession reason: -
- claim boundary: Archive attestation is verified with gh attestation verify --repo; the manifest is attested then only checksum-checked, no consumer-style manifest attestation verification exists, and the contract test is a local fixture whose is_valid_for checks digest and repository but not workflow_ref, tag, or run. No wrong-identity or replay workflow negative controls are landed.

### R22-22 - #2472 - SatisfiedByCurrentOwner

- source locator: Exact checksum verification of manifest and archive sidecars
- requirement summary: Manifest, archive, and executable checksum material is independently verified before public visibility.
- historical premise: Manifest bytes and digest sidecars could disagree or assets could be attached without checksum proof.
- current requirement: Manifest, archive, and executable checksum material is independently verified before public visibility and mismatches fail closed.
- current authority/producer: crates/cargo-allow/src/cli/release_manifest_command.rs::write_manifest_and_sidecar; scripts/verify-release-binary.sh; scripts/package-release-binary.sh; .github/workflows/release.yml
- current workflow consumer: .github/workflows/release.yml github-release / Verify tagged Linux executable archive; Verify tagged Linux executable attestation; Verify manifest checksum after attestation
- disposition: `SatisfiedByCurrentOwner`
- rc blocker class: `RequiresAuthorizedIntegrationProof`
- evidence paths: `.github/workflows/release.yml`, `scripts/verify-release-binary.sh`, `crates/cargo-allow/src/cli/release_manifest_command.rs`, `crates/cargo-allow/tests/release_attestation_contract.rs`
- missing implementation owner: -
- integration proof owner: #2502
- supersession reason: -
- claim boundary: The source workflow writes manifest and sha256, runs sha256sum -c after attestation before draft publication, and verifies archive and executable sidecars via verify-release-binary.sh. Real attached-asset checksum readback after upload remains #3726 and authorized integration evidence under #2502.

### R22-23 - #2499 - MissingActualDraftReconciliation

- source locator: Expected asset-set derivation, actual GitHub draft reconciliation, ReleaseCloseoutReceiptV1 (#3726 sole owner)
- requirement summary: Expected assets derive from typed authority; actual draft assets are read back and reconciled before public finalization with a production closeout receipt.
- historical premise: The workflow attached files to a draft and set draft:false without querying or reconciling actual provider assets or emitting a production closeout receipt.
- current requirement: Expected assets derive from typed manifest, support, and operation authority; actual GitHub draft assets are enumerated and read back with names, sizes, digests, and attestations; missing, extra, duplicate, replaced, wrong-provenance, or uncertain cases block public finalization and emit a production ReleaseCloseoutReceiptV1=Complete.
- current authority/producer: crates/allow-report/src/artifacts/release_operation_authority_v1.rs::RELEASE_OPERATION_ASSET_SELECTION; crates/allow-report/src/artifacts/github_release_journal_v1.rs::GitHubReleaseExpectedAssetV1, append_github_release_journal_event_v1; crates/cargo-allow/tests/release_closeout_contract.rs::ReleaseCloseoutReceiptV1 (test-local only)
- current workflow consumer: .github/workflows/release.yml github-release / Create GitHub Release (draft until manifest attached); Attach release manifest to GitHub Release; Publish release after manifest attached
- disposition: `MissingActualDraftReconciliation`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `crates/allow-report/src/artifacts/release_operation_authority_v1.rs`, `crates/allow-report/src/artifacts/github_release_journal_v1.rs`, `crates/cargo-allow/tests/release_closeout_contract.rs`, `.github/workflows/release.yml`, `docs/release/github-release-transaction-v1.md`
- missing implementation owner: #3726
- integration proof owner: #2502
- supersession reason: -
- claim boundary: #3726 is the sole final actual-draft and ReleaseCloseoutReceiptV1 owner. Typed operation asset denominator, journal, checkpoint, and test-local closeout models are landed, but no production observer or reconciler, workflow consumer, or production closeout receipt type or command exists; actual provider readback remains integration evidence.

### R22-24 - #2499 - MissingWorkflowCompleteGate

- source locator: Public visibility gate / workflow static test ordering
- requirement summary: Public visibility requires typed Complete manifest and verified exact asset set with closeout completeness before publish.
- historical premise: A release could become public before attachment and verification completed, and static tests did not pin the ordering.
- current requirement: Public visibility requires a typed Complete manifest plus verified exact asset set and typed Complete closeout; attachment and finalization cannot proceed after failed verification; static tests pin gate and ordering.
- current authority/producer: crates/cargo-allow/tests/release_workflow_contract.rs::test_release_workflow_manifest_is_typed_and_complete_gated (manifest gate only); crates/cargo-allow/tests/release_closeout_contract.rs (test-local model)
- current workflow consumer: .github/workflows/release.yml github-release / Create GitHub Release (draft until manifest attached); Attach release manifest to GitHub Release; Publish release after manifest attached
- disposition: `MissingWorkflowCompleteGate`
- rc blocker class: `BlockerBeforeTag`
- evidence paths: `.github/workflows/release.yml`, `crates/cargo-allow/tests/release_workflow_contract.rs`, `crates/cargo-allow/tests/release_closeout_contract.rs`, `docs/release/github-release-transaction-v1.md`, `docs/release/0.2.0.md`
- missing implementation owner: #3726
- integration proof owner: #2502
- supersession reason: -
- claim boundary: Create, attach, and publish steps are gated on typed manifest Complete and draft-before-attach ordering exists, but the publish step checks only manifest result==complete and does not require consumer attestation verification or typed ReleaseCloseoutReceiptV1 and actual asset set; static tests do not yet pin that full ordering.

### R22-25 - #2499 - NeedsAuthorizedIntegrationProof

- source locator: Authoritative integration proof / non-goals
- requirement summary: The authorized tag-triggered workflow run proves the final attestation, closeout, and public-release path.
- historical premise: Issue acceptance requires authoritative integration proof from an exact authorized tag run.
- current requirement: The final attestation, closeout, and public-release path is proven on the exact authorized tag-triggered workflow run; the implementation itself does not publish.
- current authority/producer: docs/release/README.md (authorization-gated tag pushes); docs/release/evidence/next-release-qualification.json (R22, R32, R43)
- current workflow consumer: .github/workflows/release.yml tag push v* -> preflight, authorize, source-candidate-smoke, publish, install-smoke, github-release
- disposition: `NeedsAuthorizedIntegrationProof`
- rc blocker class: `RequiresAuthorizedIntegrationProof`
- evidence paths: `.github/workflows/release.yml`, `docs/release/README.md`, `docs/release/evidence/next-release-qualification.json`, `docs/release/0.2.0.md`
- missing implementation owner: -
- integration proof owner: #2501 / #2502
- supersession reason: -
- claim boundary: No final 0.2.0 tag, publication, or authorized integration run has occurred; source checks and fixtures cannot substitute for that exact-run evidence, and this map performs no release action.

### R22-26 - #2499 - NotSelectedForRC

- source locator: Complete-asset law / selected current release assets (selected platform limitation)
- requirement summary: Only selected current release assets are claimed; non-selected archive and platform channels stay explicitly not included.
- historical premise: V1-era acceptance described complete asset sets broadly across binary and archive platforms.
- current requirement: Only selected current release assets are claimed; non-selected archive, platform, and install channels stay explicitly not included and attached convenience assets carry no support claim.
- current authority/producer: docs/support-matrix.toml [final_selection] rows (prebuilt-binary-archive not_included; selected platforms Linux and Windows); docs/release/evidence/next-release-qualification.json (R35 SupportedLimitation)
- current workflow consumer: .github/workflows/release.yml github-release / Attach release manifest to GitHub Release (attaches Linux x86_64 archive, checksum, and receipts as convenience assets)
- disposition: `NotSelectedForRC`
- rc blocker class: `NotABlocker`
- evidence paths: `docs/support-matrix.toml`, `docs/release/README.md`, `.github/workflows/release.yml`, `docs/release/evidence/next-release-qualification.json`
- missing implementation owner: -
- integration proof owner: -
- supersession reason: -
- claim boundary: The selected final release claims no prebuilt archive installation channel or macOS platform; Linux x86_64 archive attachment is convenience-only. This narrows claims and does not mark the archive support channel satisfied.
