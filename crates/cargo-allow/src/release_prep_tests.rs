use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use allow_policy::extraction_parity::{ParityDisposition, parse_extraction_parity_registry};
use allow_report::ReleaseVersionV1;
use intent_model::parse_package_postures_v1;

const PUBLISHED_RELEASE_VERSION: &str = "0.1.11";
// Source-candidate commit the GitHub Actions examples install (#4567): the
// 0.2 artifact-emission surface the examples teach is not in any published
// build, so they install this exact main commit until the 0.2.0 stable
// release promotes the examples onto the crates.io pin.
const EXAMPLE_SOURCE_CANDIDATE_REV: &str = "65d76b1494656904c8ce30cf518f2e5bf85a6911";
const PREVIOUS_PUBLISHED_VERSION: &str = "0.1.10";
const PUBLISHED_RELEASE_DOC: &str = "docs/release/0.1.11.md";
const PREVIOUS_RELEASE_DOC: &str = "docs/release/0.1.10.md";
const PUBLISHED_INSTALL_PIN_PHRASE: &str =
    "Public install examples now pin the published `0.1.11` release";
const CANDIDATE_RELEASE_VERSION: &str = "0.2.0";
const PACKAGE_TOPOLOGY: &str = "policy/product-package-topology-v2.toml";

const RELEASE_WORKFLOW: &str = ".github/workflows/release.yml";
const AUTHORIZED_RELEASE_WORKFLOW: &str = ".github/workflows/release-authorized.yml";
const RELEASE_AUTHORIZATION_ARTIFACT: &str = "release/authorize-v0.2.0.json";
const RELEASE_DOC: &str = "docs/release/README.md";
const CI_DOC: &str = "docs/ci.md";
const RELEASE_TOPOLOGY_PUBLISHER: &str = "scripts/release-topology-publisher.py";
const RELEASE_TOPOLOGY_CHECKSUM_TEST: &str = "scripts/test-release-topology-publisher.py";

const CANDIDATE_RELEASE_DOC: &str = "docs/release/0.2.0.md";
const CANDIDATE_RELEASE_RECORD: &str = include_str!("../../../docs/release/0.2.0.md");
const CANDIDATE_GITHUB_RELEASE_DOC: &str = "docs/release/github/v0.2.0.md";
const EXTRACTION_PARITY_POLICY: &str = "policy/extraction-parity.toml";
const CAPABILITIES_SOURCE: &str = include_str!("capabilities.rs");

#[test]
fn release_workflow_exists_and_lists_publish_order() {
    let root = workspace_root();
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);
    let release_doc = read_workspace_file(&root, RELEASE_DOC);
    let topology_publisher = read_workspace_file(&root, RELEASE_TOPOLOGY_PUBLISHER);
    let workspace_manifest = read_workspace_file(&root, "Cargo.toml");
    let workspace_version = workspace_package_version(&workspace_manifest);
    let publish_order = parse_publish_order(&read_workspace_file(
        &root,
        active_publish_order_doc(&workspace_version),
    ));
    let topology = parse_package_postures_v1(&read_workspace_file(&root, PACKAGE_TOPOLOGY))
        .unwrap_or_else(|err| std::panic::panic_any(format!("parse {PACKAGE_TOPOLOGY}: {err}")));
    let namespace_rows = topology
        .iter()
        .filter(|row| {
            row.membership.publish
                && matches!(
                    row.product_family.as_str(),
                    "shared" | "cargo-intent" | "cargo-proof"
                )
        })
        .map(|row| row.cargo_package_name.as_str())
        .collect::<BTreeSet<_>>();
    let cargo_candidate_rows = topology
        .iter()
        .filter(|row| {
            row.membership.publish
                && row.membership.candidate_inclusion
                && matches!(row.product_family.as_str(), "shared" | "cargo-allow")
        })
        .map(|row| row.cargo_package_name.as_str())
        .collect::<BTreeSet<_>>();
    let shared_candidate_rows = namespace_rows
        .intersection(&cargo_candidate_rows)
        .copied()
        .collect::<BTreeSet<_>>();
    let cargo_only_rows = cargo_candidate_rows
        .difference(&namespace_rows)
        .copied()
        .collect::<BTreeSet<_>>();

    assert!(
        workflow.contains("on:") && workflow.contains("tags:") && workflow.contains("v*"),
        "{RELEASE_WORKFLOW} should trigger on version tags"
    );
    assert!(
        workflow.contains("secrets.CARGO_REGISTRY_TOKEN")
            && workflow.contains("source=crates_io_api_token")
            && !workflow.contains("crates-io-auth-action@"),
        "{RELEASE_WORKFLOW} should use the token-backed crates.io authentication contract"
    );
    for required_path in [
        RELEASE_WORKFLOW,
        AUTHORIZED_RELEASE_WORKFLOW,
        RELEASE_AUTHORIZATION_ARTIFACT,
    ] {
        assert!(
            release_doc.contains(required_path),
            "{RELEASE_DOC} should document release authority `{required_path}`"
        );
    }
    assert!(
        workflow.contains(RELEASE_TOPOLOGY_PUBLISHER),
        "{RELEASE_WORKFLOW} should delegate publication to the topology publisher"
    );
    assert!(
        workflow.contains("--mode cargo-allow"),
        "{RELEASE_WORKFLOW} should select the cargo-allow topology family"
    );
    assert!(
        workflow.contains("TOPOLOGY_RECEIPT: target/cargo-allow/topology-publish.receipt.json")
            && workflow.contains("release-manifest-v2.json")
            && !workflow.contains("release-manifest-v1.json")
            && !workflow.contains("ReleaseManifestV1"),
        "{RELEASE_WORKFLOW} should attach the topology-derived V2 manifest only"
    );
    assert!(
        topology_publisher.contains("DEFAULT_TOPOLOGY")
            && topology_publisher.contains("load_rows")
            && topology_publisher.contains("release_order")
            && topology_publisher.contains("schema_version")
            && topology_publisher.contains("logical_id"),
        "{RELEASE_TOPOLOGY_PUBLISHER} should derive publication order from the V2 topology"
    );
    assert!(
        topology_publisher.contains("def package_workspace(selected: set[str]"),
        "publisher should derive workspace packaging from selected rows"
    );
    assert!(
        topology_publisher.contains("\"--exclude\", name"),
        "publisher should exclude non-selected workspace members before row processing"
    );
    assert!(
        topology_publisher.contains("candidate_inclusion")
            && topology_publisher.contains("mode == \"cargo-allow\""),
        "{RELEASE_TOPOLOGY_PUBLISHER} should keep namespace and cargo-allow membership distinct"
    );
    assert!(
        topology_publisher.contains("\"shared\": {\"shared\"}")
            && topology_publisher.contains("cargo-allow.shared-package-candidate.v1"),
        "shared package qualification should have a dedicated non-publishing candidate receipt"
    );
    let shared_schema = read_workspace_file(
        &root,
        "docs/schemas/shared-package-candidate.v1.schema.json",
    );
    assert!(
        shared_schema.contains("cargo-allow.shared-package-candidate.v1")
            && shared_schema.contains("effortless-[a-z0-9-]+"),
        "shared package candidate schema should constrain the four effortless package rows"
    );
    assert!(
        topology_publisher.contains("\"cargo-allow\": {\"shared\", \"cargo-allow\"}"),
        "cargo-allow release mode should include its topology-approved shared dependencies"
    );
    assert!(
        workflow.contains("--package-only")
            && !workflow.contains("--exclude effortless-rust-source-index")
            && !workflow.contains("--exclude cargo-proof"),
        "tagged manifest packaging should use the topology-selected candidate complement"
    );
    let receipt_schema =
        read_workspace_file(&root, "docs/schemas/topology-publish-receipt.schema.json");
    assert!(
        receipt_schema.contains("cargo-allow.topology-publish-receipt.v1")
            && receipt_schema.contains("logical_id")
            && receipt_schema.contains("schema_version")
            && receipt_schema.contains("^sha256:[0-9a-f]{64}$"),
        "topology publish receipt should have a machine-readable contract"
    );
    let checksum_test = read_workspace_file(&root, RELEASE_TOPOLOGY_CHECKSUM_TEST);
    assert!(
        topology_publisher.contains("def checksum_digest")
            && topology_publisher.contains("def canonical_receipt_checksum")
            && topology_publisher.contains("def receipt_row")
            && checksum_test.contains("recovered_already_published_exact")
            && checksum_test.contains("sha256:sha256:"),
        "topology receipt checksums should be canonicalized and tested across recovery"
    );

    let authorized = read_workspace_file(&root, AUTHORIZED_RELEASE_WORKFLOW);
    assert!(
        authorized.contains("--mode namespace")
            && !authorized.contains("Push exact v0.2.0 tag")
            && !authorized.contains("gh workflow run release.yml"),
        "{AUTHORIZED_RELEASE_WORKFLOW} must stop after namespace publication"
    );
    assert_eq!(
        (namespace_rows.len(), cargo_candidate_rows.len()),
        (12, 13),
        "{PACKAGE_TOPOLOGY} should preserve the distinct namespace and cargo-allow release sets"
    );
    assert_eq!(
        (shared_candidate_rows.len(), cargo_only_rows.len()),
        (3, 10),
        "the cargo-allow candidate should overlap three namespace rows and differ by ten rows"
    );
    let candidate_release_doc = read_workspace_file(&root, CANDIDATE_RELEASE_DOC);
    let prerequisite_marker = "Namespace-rail prerequisites";
    let upload_marker = "Tag-phase upload candidates (ten)";
    let prerequisite_section = candidate_release_doc
        .split_once(prerequisite_marker)
        .and_then(|(_, remainder)| remainder.split_once(upload_marker))
        .map(|(section, _)| section)
        .unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "{CANDIDATE_RELEASE_DOC} should classify namespace prerequisites before tag uploads"
            ))
        });
    let upload_section = candidate_release_doc
        .split_once(upload_marker)
        .map(|(_, section)| section)
        .unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "{CANDIDATE_RELEASE_DOC} should classify tag-phase upload candidates"
            ))
        });
    for package in &shared_candidate_rows {
        assert!(
            prerequisite_section.contains(package),
            "{CANDIDATE_RELEASE_DOC} should classify {package} as a namespace prerequisite"
        );
    }
    for package in &cargo_only_rows {
        assert!(
            upload_section.contains(package),
            "{CANDIDATE_RELEASE_DOC} should classify {package} as a tag-phase upload candidate"
        );
    }
    assert!(
        candidate_release_doc.contains("not an instruction to upload all thirteen rows")
            && candidate_release_doc.contains("shared-first registry preflight"),
        "{CANDIDATE_RELEASE_DOC} should separate dependency order from the enforced upload precondition"
    );
    assert!(
        release_doc.contains("exactly twelve `0.1.0` namespace rows")
            && release_doc.contains("topology-selected candidate has thirteen rows"),
        "{RELEASE_DOC} should bind both release phase counts to {PACKAGE_TOPOLOGY}"
    );
    let ci_doc = read_workspace_file(&root, CI_DOC);
    assert!(
        ci_doc.contains("thirteen-row cargo-allow candidate")
            && ci_doc.contains("three selected shared rows")
            && ci_doc.contains("expected missing uploads are the ten cargo-allow-family rows")
            && ci_doc.contains("twelve `0.1.0` namespace rows"),
        "{CI_DOC} should distinguish the topology-derived 12/13/3/10 release sets"
    );
    for operator_doc in [&release_doc, &ci_doc] {
        assert!(
            operator_doc.contains("shared-first") && operator_doc.contains("preflight"),
            "operator docs must document the tag workflow's shared-preflight contract"
        );
    }
    assert!(
        release_doc.contains("Manual fallback does not bypass either release authorization")
            && release_doc.contains("publish only the rows authorized for that rail"),
        "{RELEASE_DOC} should subordinate manual publication to both release authorizations"
    );

    assert!(
        !publish_order.is_empty(),
        "the active release document should define a non-empty publish order"
    );
}

#[test]
fn topology_publish_receipt_preserves_incident_recovery_boundary() {
    let root = workspace_root();
    let schema = read_workspace_file(&root, "docs/schemas/topology-publish-receipt.schema.json");
    let publisher = read_workspace_file(&root, RELEASE_TOPOLOGY_PUBLISHER);

    assert!(
        schema.contains("incident_state")
            && schema.contains("first_irreversible_row")
            && schema.contains("release_incident")
            && schema.contains("partial"),
        "topology receipt schema should expose bounded incident and recovery state"
    );
    assert!(
        publisher.contains("incident_state")
            && publisher.contains("first_irreversible_row")
            && publisher.contains("--recovery-receipt")
            && publisher.contains("--authorization")
            && publisher.contains("load_recovery_receipt")
            && publisher.contains("receipt[\"incident_state\"] = \"partial\"")
            && publisher.contains("receipt[\"incident_state\"] = \"release_incident\""),
        "publisher should persist redacted incident state before failing"
    );
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);
    assert!(
        workflow.contains("recovery_receipt_run_id")
            && workflow.contains("actions/download-artifact")
            && workflow.contains("run-id: ${{ needs.preflight.outputs.recovery_receipt_run_id }}")
            && workflow.contains("--recovery-receipt")
            && workflow.contains("--authorization")
            && workflow.contains("RECOVERY_RECEIPT: target/cargo-allow/recovery-receipt/topology-publish.receipt.json")
            && workflow.contains("actions: read"),
        "recovery should consume the original run receipt through a bounded artifact identity"
    );
    let preflight = workflow
        .find("Prove shared registry preflight before upload")
        .unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "{RELEASE_WORKFLOW} should run shared registry preflight before upload"
            ))
        });
    let upload = workflow
        .find("Publish cargo-allow topology rows in dependency order")
        .unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "{RELEASE_WORKFLOW} should retain the topology upload step"
            ))
        });
    assert!(
        preflight < upload,
        "shared registry preflight must precede upload"
    );
    assert!(
        workflow.contains("--registry-preflight")
            && workflow.contains("shared-registry-preflight.receipt.json")
            && workflow.contains("target/cargo-allow/shared-registry-preflight.receipt.json")
            && workflow.contains("RELEASE_COMMIT")
            && workflow.contains("RELEASE_TREE"),
        "shared registry preflight should emit identity-bound evidence"
    );
    let authorized = read_workspace_file(&root, AUTHORIZED_RELEASE_WORKFLOW);
    assert!(
        authorized.contains("secrets.CARGO_REGISTRY_TOKEN")
            && authorized.contains("--mode namespace")
            && !authorized.contains("crates-io-auth-action@"),
        "namespace publication should use the shared token-backed publisher"
    );
}

#[test]
fn checkpoint_sentinel_refuses_anything_but_the_clean_incident_state() {
    let root = workspace_root();
    let schema: serde_json::Value = serde_json::from_str(&read_workspace_file(
        &root,
        "docs/schemas/topology-publish-receipt.schema.json",
    ))
    .unwrap_or_else(|error| {
        std::panic::panic_any(format!(
            "topology receipt schema should parse as JSON: {error}"
        ))
    });
    let clean = schema
        .get("properties")
        .and_then(|properties| properties.get("incident_state"))
        .and_then(|incident| incident.get("enum"))
        .and_then(serde_json::Value::as_array)
        .and_then(|states| states.first())
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| {
            std::panic::panic_any(
                "incident_state should enumerate its states, clean sentinel first".to_string(),
            )
        });
    assert_eq!(
        clean, "none",
        "the clean sentinel is the string \"none\", not null and not an absent field"
    );
    assert!(
        schema["required"]
            .as_array()
            .is_some_and(|required| required.iter().any(|field| field == "incident_state")),
        "incident_state is required, so an absent field is already schema-invalid"
    );

    // The checkpoint may render only when the receipt is a clean settled batch.
    // `incident_state` is required and enumerates the clean sentinel as a
    // string, so the two ways to get this wrong are opposite: comparing
    // against None refuses every clean receipt, and accepting None (or an
    // absent field) renders a checkpoint over an unsettled publish.
    let clean_predicate = format!("receipt_document.get(\"incident_state\") != \"{clean}\"");
    let inverted_predicate = "receipt_document.get(\"incident_state\") is not None";
    for workflow_path in [RELEASE_WORKFLOW, AUTHORIZED_RELEASE_WORKFLOW] {
        let workflow = read_workspace_file(&root, workflow_path);
        assert!(
            !workflow.contains(inverted_predicate),
            "{workflow_path} must not treat a present incident_state as an incident: \
             the clean sentinel is the string \"{clean}\", which is not None"
        );
        assert_eq!(
            workflow.matches(&clean_predicate).count(),
            1,
            "{workflow_path} should gate the post-observation checkpoint on exactly one \
             comparison against the schema's clean sentinel"
        );
    }
}

#[test]
fn rehearsal_instructions_distinguish_skipped_jobs_from_success() {
    let root = workspace_root();
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);
    let doc = read_workspace_file(&root, RELEASE_DOC);
    let rehearsal = doc
        .split_once("## Manual Dry-Run")
        .and_then(|(_, rest)| rest.split_once("\n## "))
        .map(|(section, _)| section)
        .unwrap_or_default();
    for marker in [
        "publish_recovery",
        "token lookup skipped",
        "shared-registry-preflight.receipt.json",
        "release-publish.receipt.json",
    ] {
        assert!(
            workflow.contains(marker) && rehearsal.contains(marker),
            "verify rehearsal guidance against {RELEASE_WORKFLOW} for {marker}"
        );
    }
    assert!(rehearsal.contains("dry_run: true") && rehearsal.contains("recovery: false"));
    if workflow.contains("independent authority and durable one-use selection are unavailable") {
        assert!(
            rehearsal.contains("#3760")
                && rehearsal.contains("before token access")
                && !doc.contains("Tag pushes always perform real publishes"),
            "the operator guide must retain the clean tag authorization hold"
        );
    }
}

#[test]
fn release_workflow_rehearsal_skips_secret_lookup_but_publication_fails_closed() {
    let root = workspace_root();
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);
    let selected_token_env = concat!(
        "CARGO_REGISTRY_TOKEN: ${{ job.status == 'success' && ",
        "steps.shared_registry_preflight.outcome == 'success' && ",
        "((github.event_name != 'workflow_dispatch' && needs.authorize.outputs.valid == 'true') || ",
        "(inputs.publish_recovery && needs.authorize.outputs.recovery == 'true')) && ",
        "secrets.CARGO_REGISTRY_TOKEN || '' }}",
    );
    let token_step = workflow
        .split("      - name: Resolve crates.io API token")
        .nth(1)
        .and_then(|section| {
            section
                .split("      - name: Require crates.io API token for publication")
                .next()
        })
        .unwrap_or_else(|| std::panic::panic_any("release token step should be present"));

    assert!(
        token_step.contains("DRY_RUN:")
            && token_step.contains("if [ \"${DRY_RUN:-false}\" = \"true\" ]")
            && token_step.contains("token lookup skipped")
            && token_step.contains("source=crates_io_api_token")
            && token_step
                .lines()
                .any(|line| line == "      - name: Prove shared registry preflight before upload")
            && token_step
                .lines()
                .any(|line| line == "        id: shared_registry_preflight")
            && token_step.contains("--registry-preflight")
            && !token_step.contains("continue-on-error:")
            && !token_step.contains("CARGO_REGISTRY_TOKEN"),
        "workflow_dispatch rehearsal and strict shared-registry preflight should run before selected-token access without reading a token"
    );
    let require_token_step = workflow
        .split("      - name: Require crates.io API token for publication")
        .nth(1)
        .and_then(|section| {
            section
                .split("      - name: Publish cargo-allow topology rows")
                .next()
        })
        .unwrap_or_else(|| std::panic::panic_any("publication token step should be present"));
    assert!(
        require_token_step.contains("CARGO_REGISTRY_TOKEN is absent; no upload was attempted")
            && require_token_step.contains("if [ -z \"${CARGO_REGISTRY_TOKEN}\" ]")
            && require_token_step.lines().any(|line| {
                line.trim()
                    == "if: success() && steps.shared_registry_preflight.outcome == 'success' && (needs.authorize.outputs.valid == 'true' || needs.authorize.outputs.recovery == 'true')"
            })
            && require_token_step
                .lines()
                .any(|line| line.trim() == selected_token_env)
            && !require_token_step.contains("continue-on-error:")
            && workflow
                .find("      - name: Prove shared registry preflight before upload")
                .zip(workflow.find("      - name: Require crates.io API token for publication"))
                .zip(workflow.find("      - name: Publish cargo-allow topology rows"))
                .is_some_and(|((preflight, token), publish)| preflight < token && token < publish),
        "tag and recovery publication should fail closed when the token is absent, and selected-token access must follow successful shared-registry preflight and the authorize gate before upload"
    );

    let publish_step = workflow
        .split("      - name: Publish cargo-allow topology rows")
        .nth(1)
        .and_then(|section| section.split("      - name: Record publish receipt").next())
        .unwrap_or_else(|| std::panic::panic_any("release publish step should be present"));
    assert!(
        publish_step.contains("if [ \"${DRY_RUN}\" = \"true\" ]")
            && publish_step.contains("exit 0")
            && publish_step.contains("--publish")
            && publish_step.lines().any(|line| {
                line.trim()
                    == "if: success() && steps.shared_registry_preflight.outcome == 'success'"
            })
            && publish_step
                .lines()
                .any(|line| line.trim() == selected_token_env)
            && !publish_step.contains("continue-on-error:")
            && publish_step.contains("needs.authorize.outputs.valid == 'true'"),
        "rehearsal should exit before the publisher upload path without receiving the token, while real publication retains --publish after successful shared-registry preflight"
    );
}

#[test]
fn candidate_release_record_exposes_the_checked_capability_contract() {
    assert!(
        CANDIDATE_RELEASE_RECORD.contains("## Scanner capability contract"),
        "{CANDIDATE_RELEASE_DOC} should contain a dedicated capability section"
    );
    let Some((_, after_heading)) =
        CANDIDATE_RELEASE_RECORD.split_once("## Scanner capability contract")
    else {
        return;
    };
    let capability_section = after_heading
        .split_once("\n## ")
        .map_or(after_heading, |(section, _)| section);

    assert!(
        capability_section.contains("cargo-allow capabilities --format json"),
        "{CANDIDATE_RELEASE_DOC} should teach the installed capability command"
    );
    assert!(
        capability_section.contains("cargo-allow.sensor-capabilities.v1"),
        "{CANDIDATE_RELEASE_DOC} should name the versioned capability schema"
    );
    assert!(
        capability_section.contains("generation 1")
            && capability_section.contains("source-tree sensors")
            && capability_section.contains(
                "catalog does not claim compilation, type analysis, macro expansion, MIR"
            )
            && capability_section.contains("runtime behavior, or test adequacy"),
        "{CANDIDATE_RELEASE_DOC} should preserve the capability claim boundary"
    );
    assert!(
        capability_section.contains("#2570")
            && capability_section.contains("docs/support-matrix.toml"),
        "{CANDIDATE_RELEASE_DOC} should link the capability source of truth"
    );
    assert!(
        CAPABILITIES_SOURCE.contains("pub(crate) const SENSOR_CAPABILITY_SCHEMA: &str = \"cargo-allow.sensor-capabilities.v1\""),
        "the release record should remain tied to the CLI capability schema source"
    );
}

#[test]
fn candidate_release_docs_preserve_unpublished_extraction_posture() {
    let root = workspace_root();
    let extraction_registry =
        parse_extraction_parity_registry(&read_workspace_file(&root, EXTRACTION_PARITY_POLICY))
            .unwrap_or_else(|err| {
                std::panic::panic_any(format!("parse {EXTRACTION_PARITY_POLICY}: {err}"))
            });
    if extraction_registry
        .case
        .iter()
        .all(|case| case.disposition == ParityDisposition::Proven)
    {
        return;
    }

    for candidate_doc in [CANDIDATE_RELEASE_DOC, CANDIDATE_GITHUB_RELEASE_DOC] {
        let contents = read_workspace_file(&root, candidate_doc);
        let claim_section = contents
            .split_once("## Version and Install")
            .map_or(contents.as_str(), |(section, _)| section);
        let claim_section = claim_section
            .split_once("## Install")
            .map_or(claim_section, |(section, _)| section);
        let status_line = claim_section
            .lines()
            .find(|line| line.starts_with("> **"))
            .unwrap_or_else(|| {
                std::panic::panic_any(format!("read draft status in {candidate_doc}"))
            });
        assert!(
            status_line.contains("Draft") && status_line.contains("not published"),
            "{candidate_doc} should carry an explicit unpublished draft status"
        );
        assert!(
            claim_section.contains("three-product extraction remains"),
            "{candidate_doc} should scope the blocking posture to three-product extraction"
        );
        for required_marker in ["Blocked", "OldPathStillReachable"] {
            assert!(
                claim_section.contains(required_marker),
                "{candidate_doc} claim section should preserve current marker `{required_marker}`"
            );
        }
        assert!(
            !claim_section.contains("migration-parity compat lanes")
                && !claim_section.contains("three-product extraction complete")
                && !claim_section.contains("extraction cutover complete"),
            "{candidate_doc} must not present extraction cutover as complete while policy is not fully proven"
        );
    }
}

#[test]
fn release_workflow_projects_typed_prerelease_posture() {
    let root = workspace_root();
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);
    let preflight = read_workspace_file(&root, "scripts/release-version-preflight.sh");

    assert!(
        workflow
            .contains("github_prerelease: ${{ steps.release_context.outputs.github_prerelease }}"),
        "{RELEASE_WORKFLOW} preflight job should export the typed github_prerelease output"
    );
    assert!(
        workflow.contains("github_prerelease: ${{ needs.preflight.outputs.github_prerelease }}"),
        "{RELEASE_WORKFLOW} publish job should relay the typed github_prerelease output"
    );
    let expected_prerelease =
        "prerelease: ${{ needs.publish.outputs.github_prerelease == 'true' }}";
    assert_eq!(
        workflow.matches(expected_prerelease).count(),
        2,
        "{RELEASE_WORKFLOW} both GitHub release steps should render the typed prerelease posture"
    );
    assert!(
        !workflow.contains("prerelease: false"),
        "{RELEASE_WORKFLOW} must not hard-code a stable prerelease posture; an -rc tag would ship as a stable release"
    );
    assert!(
        workflow.contains(
            "RELEASE_IDENTITY_PROJECTION_FILE=\"target/cargo-allow/release-identity.json\""
        ),
        "{RELEASE_WORKFLOW} preflight should capture the typed release-identity projection"
    );
    // #3786 cutover: the tag-strip derivation is gone — the version comes
    // from the validated typed release-identity projection instead.
    assert!(
        !workflow.contains("version=\"${GITHUB_REF_NAME#v}\""),
        "{RELEASE_WORKFLOW} must not strip the tag from GITHUB_REF_NAME; downstream jobs consume the typed release-identity projection"
    );
    assert!(
        preflight.contains("RELEASE_IDENTITY_PROJECTION_FILE"),
        "release-version-preflight.sh should support emitting the typed projection file"
    );
}

#[test]
fn release_workflow_gates_linux_binary_attachment_on_identity_and_attestation() {
    let root = workspace_root();
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);

    for required in [
        "Build tagged Linux release binary",
        "Package tagged Linux executable archive",
        "Verify tagged Linux executable archive",
        "Attest tagged Linux executable archive",
        "Verify tagged Linux executable attestation",
        "BINARY_PACKAGE_RECEIPT:",
        "BINARY_INSTALL_RECEIPT:",
        "ATTESTATION_VERIFIED=true",
        "gh attestation verify",
        "release-binary.receipt.json",
        "release-binary-install.receipt.json",
        "cargo-allow-${{ github.ref_name }}-x86_64-unknown-linux-gnu.tar.gz",
    ] {
        assert!(
            workflow.contains(required),
            "{RELEASE_WORKFLOW} should contain {required}"
        );
    }
    assert!(
        !workflow.contains("VERSION: \"${GITHUB_REF_NAME#v}\""),
        "{RELEASE_WORKFLOW} should derive the tag-stripped version in the shell"
    );
    assert!(
        workflow.contains("needs: [install-smoke, publish]"),
        "{RELEASE_WORKFLOW} should directly depend on publish for auth_source"
    );

    let package = workflow
        .find("Package tagged Linux executable archive")
        .unwrap_or(usize::MAX);
    let verify = workflow
        .find("Verify tagged Linux executable archive")
        .unwrap_or(usize::MAX);
    let attest = workflow
        .find("Attest tagged Linux executable archive")
        .unwrap_or(usize::MAX);
    let verify_attestation = workflow
        .find("Verify tagged Linux executable attestation")
        .unwrap_or(usize::MAX);
    let manifest = workflow
        .find("Generate release manifest")
        .unwrap_or(usize::MAX);
    let attachment = workflow
        .find("Attach release manifest to GitHub Release")
        .unwrap_or(usize::MAX);
    assert!(
        package < verify
            && verify < attest
            && attest < verify_attestation
            && verify_attestation < manifest
            && manifest < attachment,
        "Linux binary attachment must follow package, clean-install, attestation, and manifest gates"
    );
}

#[test]
fn release_publish_order_matches_internal_dependency_graph() {
    let root = workspace_root();
    let workspace_manifest = read_workspace_file(&root, "Cargo.toml");
    let workspace_version = workspace_package_version(&workspace_manifest);
    let release_doc = fs::read_to_string(root.join(active_publish_order_doc(&workspace_version)))
        .unwrap_or_else(|err| {
            std::panic::panic_any(format!(
                "read {}: {err}",
                active_publish_order_doc(&workspace_version)
            ))
        });
    let publish_order = parse_publish_order(&release_doc);
    let package_manifests = workspace_package_manifests(&root);
    let topology = parse_package_postures_v1(&read_workspace_file(&root, PACKAGE_TOPOLOGY))
        .unwrap_or_else(|err| std::panic::panic_any(format!("parse current V2 topology: {err}")));
    let package_names = topology
        .into_iter()
        .filter(|entry| {
            entry.membership.publish
                && entry.membership.candidate_inclusion
                && matches!(entry.product_family.as_str(), "shared" | "cargo-allow")
        })
        .map(|entry| entry.cargo_package_name)
        .collect::<BTreeSet<_>>();

    assert_eq!(
        publish_order.iter().cloned().collect::<BTreeSet<_>>(),
        package_names,
        "{CANDIDATE_RELEASE_VERSION} publish order should include every candidate package exactly once"
    );
    assert_eq!(
        publish_order.len(),
        package_names.len(),
        "{CANDIDATE_RELEASE_VERSION} publish order should not contain duplicate packages"
    );

    let order_index = publish_order
        .iter()
        .enumerate()
        .map(|(index, package)| (package.as_str(), index))
        .collect::<BTreeMap<_, _>>();

    for (package, manifest) in package_manifests
        .into_iter()
        .filter(|(package, _)| package_names.contains(package))
    {
        let package_index = release_order_index(&order_index, package.as_str());
        for dependency in internal_workspace_dependencies(&manifest, &package_names) {
            let dependency_index = release_order_index(&order_index, dependency.as_str());
            assert!(
                dependency_index < package_index,
                "{package} depends on {dependency}, so {dependency} must be published first"
            );
        }
    }
}

#[test]
fn previous_release_record_keeps_completed_publication_evidence() {
    let root = workspace_root();
    let release_doc = fs::read_to_string(root.join(PREVIOUS_RELEASE_DOC))
        .unwrap_or_else(|err| std::panic::panic_any(format!("read {PREVIOUS_RELEASE_DOC}: {err}")));

    assert!(
        release_doc.contains(&format!("# {PREVIOUS_PUBLISHED_VERSION} Release Record")),
        "release record should name the completed patch release"
    );
    assert!(
        release_doc.contains(&format!("to `{PREVIOUS_PUBLISHED_VERSION}`"))
            || release_doc.contains(&format!("completed `{PREVIOUS_PUBLISHED_VERSION}`")),
        "release record should document the completed version bump"
    );
    assert!(
        release_doc.contains(&format!("--version {PREVIOUS_PUBLISHED_VERSION}")),
        "release record should smoke-test the published {PREVIOUS_PUBLISHED_VERSION} binary"
    );
}

#[test]
fn published_release_versions_match_workspace() {
    let root = workspace_root();
    let release_doc = read_workspace_file(&root, PUBLISHED_RELEASE_DOC);
    let workspace_manifest = read_workspace_file(&root, "Cargo.toml");
    let lockfile = read_workspace_file(&root, "Cargo.lock");
    let package_manifests = workspace_package_manifests(&root);
    let workspace_version = workspace_package_version(&workspace_manifest);

    assert!(
        workspace_version == PUBLISHED_RELEASE_VERSION
            || on_candidate_release_line(&workspace_version),
        "workspace version should be the published ({PUBLISHED_RELEASE_VERSION}) or candidate ({CANDIDATE_RELEASE_VERSION}) release version, got {workspace_version}"
    );
    assert!(
        release_doc.contains(&format!("# {PUBLISHED_RELEASE_VERSION} Release Record")),
        "release note should name itself as a completed release record"
    );
    assert!(
        release_doc.contains(&format!(
            "Workspace package versions were bumped to `{PUBLISHED_RELEASE_VERSION}`"
        )),
        "release note should document the completed version bump"
    );
    assert!(
        release_doc.contains(PUBLISHED_INSTALL_PIN_PHRASE),
        "release note should document the published install pin"
    );

    // Generation-2 topology is the version authority, not the workspace version
    // alone: product-neutral and intent crates carry their own version source
    // while the cargo-allow family stays on the workspace version.
    let topology_source = read_workspace_file(&root, PACKAGE_TOPOLOGY);
    let topology_versions = topology_package_versions(&topology_source);
    let exact_workspace_dependency_names = parse_package_postures_v1(&topology_source)
        .unwrap_or_else(|err| std::panic::panic_any(format!("parse {PACKAGE_TOPOLOGY}: {err}")))
        .into_iter()
        .filter(|row| row.product_family == "cargo-allow")
        .map(|row| row.cargo_package_name)
        .collect::<BTreeSet<_>>();
    let package_names = package_manifests.keys().cloned().collect::<BTreeSet<_>>();
    let undeclared = package_names
        .iter()
        .filter(|package| !topology_versions.contains_key(*package))
        .cloned()
        .collect::<BTreeSet<_>>();
    assert!(
        undeclared.is_empty(),
        "{PACKAGE_TOPOLOGY} should declare a version for every publishable workspace package, missing {undeclared:?}"
    );

    for (package, manifest) in &package_manifests {
        assert_eq!(
            &package_declared_version(manifest, &workspace_version),
            expected_package_version(&topology_versions, package),
            "{package} manifest version should match its declared topology version"
        );
    }

    let workspace_dependency_versions =
        workspace_internal_dependency_versions(&workspace_manifest, &package_names);
    let mut expected_workspace_dependency_names = package_names.clone();
    expected_workspace_dependency_names.remove("cargo-allow");
    assert_eq!(
        workspace_dependency_versions
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>(),
        expected_workspace_dependency_names,
        "workspace dependencies should version every internal library crate"
    );
    for (dependency, requirement) in workspace_dependency_versions {
        let package_version = expected_package_version(&topology_versions, &dependency);
        let expected_requirement = expected_workspace_dependency_requirement(
            package_version,
            exact_workspace_dependency_names.contains(&dependency),
        );
        assert_eq!(
            requirement, expected_requirement,
            "{dependency} workspace dependency should preserve its selected exactness and topology version"
        );
    }

    let lock_versions = lockfile_package_versions(&lockfile, &package_names);
    assert_eq!(
        lock_versions.keys().cloned().collect::<BTreeSet<_>>(),
        package_names,
        "Cargo.lock should contain every workspace package"
    );
    for (package, version) in lock_versions {
        assert_eq!(
            &version,
            expected_package_version(&topology_versions, &package),
            "{package} lockfile entry should carry its declared topology version"
        );
    }
}

#[test]
fn completed_release_record_versions_match_published_release() {
    let root = workspace_root();
    let release_doc = read_workspace_file(&root, PREVIOUS_RELEASE_DOC);

    assert!(
        release_doc.contains(&format!("# {PREVIOUS_PUBLISHED_VERSION} Release Record")),
        "published release note should name itself as a completed release record"
    );
    assert!(
        release_doc.contains(&format!(
            "completed `{PREVIOUS_PUBLISHED_VERSION}` patch release"
        )),
        "published release note should document the completed patch release"
    );
    assert!(
        release_doc.contains("Published Registry State")
            && release_doc.contains(&format!("cargo-allow {PREVIOUS_PUBLISHED_VERSION}")),
        "published release note should record registry visibility"
    );
    assert!(
        release_doc.contains("Final Verification")
            && release_doc.contains(&format!("cargo-allow {PREVIOUS_PUBLISHED_VERSION}")),
        "published release note should record installed-binary verification"
    );
}

#[test]
fn install_examples_use_published_release() {
    let root = workspace_root();
    let release_doc = read_workspace_file(&root, PUBLISHED_RELEASE_DOC);

    assert!(
        release_doc.contains(PUBLISHED_INSTALL_PIN_PHRASE),
        "release record should note that public install examples pin the published release"
    );

    // Doc install surfaces teach the published stable channel and pin it.
    for relative_path in release_doc_install_surfaces() {
        let content = read_workspace_file(&root, relative_path);
        assert!(
            content.contains(&format!(
                "cargo install cargo-allow --version {PUBLISHED_RELEASE_VERSION} --locked"
            )),
            "{relative_path} should install the published cargo-allow {PUBLISHED_RELEASE_VERSION} release"
        );
        assert!(
            !content.contains(&format!(
                "cargo install cargo-allow --version {PREVIOUS_PUBLISHED_VERSION} --locked"
            )),
            "{relative_path} should not keep the previous {PREVIOUS_PUBLISHED_VERSION} install pin after publication"
        );
    }

    // The two GitHub Actions examples are contract-pinned (#3881) to the 0.2
    // artifact-emission surface, which no published build carries (#4567):
    // they install a pinned source-candidate commit and guard the surface
    // before their run steps (ci_workflow_contract pins the same strings).
    // When the 0.2.0 stable release publishes, move the examples onto the
    // crates.io pin and retire this constant.
    for relative_path in release_example_install_surfaces() {
        let content = read_workspace_file(&root, relative_path);
        assert!(
            content.contains(&format!("--rev {EXAMPLE_SOURCE_CANDIDATE_REV}")),
            "{relative_path} should install the pinned source-candidate commit {EXAMPLE_SOURCE_CANDIDATE_REV}"
        );
        assert!(
            !content.contains(&format!(
                "cargo install cargo-allow --version {PUBLISHED_RELEASE_VERSION} --locked"
            )),
            "{relative_path} should not keep the {PUBLISHED_RELEASE_VERSION} install pin whose binary lacks the example's own commands (#4567)"
        );
        assert!(
            content.contains("Verify the installed binary has 0.2 artifact emission"),
            "{relative_path} should guard the 0.2 artifact-emission surface before its run step (#4567)"
        );
    }
}

#[test]
fn release_packages_use_crate_local_readmes() {
    let root = workspace_root();
    let workspace_manifest = read_workspace_file(&root, "Cargo.toml");
    let package_manifests = all_workspace_package_manifest_entries(&root);

    assert!(
        workspace_manifest_contains(
            &workspace_manifest,
            "[workspace.package]",
            r#"readme = "README.md""#
        ),
        "workspace package metadata should keep the root product README"
    );
    for (package, (manifest_path, manifest)) in package_manifests {
        let readme_relative = package_table_value(&manifest, "readme").unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "{} should declare a crate-local readme",
                manifest_path.display()
            ))
        });
        assert_eq!(
            readme_relative, "README.md",
            "{package} should publish its crate-local README"
        );
        assert!(
            !manifest.contains("readme.workspace = true"),
            "{package} should not inherit the root product README as package docs"
        );
        let readme_path = manifest_path
            .parent()
            .unwrap_or_else(|| std::panic::panic_any("crate manifest should have a parent"))
            .join(&readme_relative);
        let readme = fs::read_to_string(&readme_path).unwrap_or_else(|err| {
            std::panic::panic_any(format!("read {}: {err}", readme_path.display()))
        });
        assert!(
            readme.contains(&format!("# {package}")),
            "{} should identify the crate",
            readme_path.display()
        );
        assert!(
            readme.contains("Most users should"),
            "{} should route normal users back to the cargo-allow product",
            readme_path.display()
        );
    }
}

/// #3788: note selection is bound to the typed release-identity projection.
/// The workflow consumes the projected exact note path and fails closed on
/// absence; the file-existence fallback selection is deleted, so release
/// notes can never be synthesized from locally assembled identity text.
#[test]
fn release_workflow_binds_note_selection_to_the_typed_projection() {
    let root = workspace_root();
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);
    let projection_command = read_workspace_file(
        &root,
        "crates/cargo-allow/src/cli/release_identity_command.rs",
    );

    // The typed producer owns the exact evidence paths.
    assert!(
        projection_command.contains("format!(\"docs/release/{canonical_version}.md\")")
            && projection_command
                .contains("format!(\"docs/release/github/v{canonical_version}.md\")"),
        "the release-identity projection should project the exact release-record and GitHub-note paths"
    );

    // The preflight job reads both paths from the validated projection file
    // and exports them as job outputs.
    assert!(
        workflow.contains(
            "release_record_path: ${{ steps.release_context.outputs.release_record_path }}"
        ) && workflow
            .contains("github_note_path: ${{ steps.release_context.outputs.github_note_path }}"),
        "{RELEASE_WORKFLOW} preflight should export the typed release-record and note paths"
    );
    assert!(
        workflow.contains("[\"release_record_path\"]")
            && workflow.contains("[\"github_note_path\"]"),
        "{RELEASE_WORKFLOW} preflight should read both paths from the validated projection file"
    );

    // Publish relays the note path; the GitHub Release job consumes it.
    assert!(
        workflow.contains("github_note_path: ${{ needs.preflight.outputs.github_note_path }}"),
        "{RELEASE_WORKFLOW} publish should relay the typed note path"
    );
    assert!(
        workflow.contains("RELEASE_NOTE_PATH: ${{ needs.publish.outputs.github_note_path }}"),
        "{RELEASE_WORKFLOW} notes step should consume the typed note path from publish"
    );

    // #3788 graph negative: a missing note file is a typed missing-input
    // error, never a synthesized fallback selected by file existence.
    assert!(
        !workflow.contains("/tmp/release-notes.md"),
        "{RELEASE_WORKFLOW} must not synthesize fallback release notes; absence fails the release closed"
    );
    assert!(
        !workflow.contains("notes_path=\"docs/release/github/"),
        "{RELEASE_WORKFLOW} must not assemble the note path from version text; the projected exact path is the only selection"
    );
    assert!(
        workflow.contains("::error::typed release note input missing"),
        "{RELEASE_WORKFLOW} notes step should fail closed with a typed missing-input error"
    );
    assert!(
        workflow.contains("body_path=${RELEASE_NOTE_PATH}"),
        "{RELEASE_WORKFLOW} notes step should pass the exact projected path as the GitHub release body"
    );

    let notes = workflow
        .find("      - name: Resolve release notes")
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("{RELEASE_WORKFLOW} should resolve release notes"))
        });
    let create = workflow
        .find("      - name: Create GitHub Release (draft until manifest attached)")
        .unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "{RELEASE_WORKFLOW} should create the draft GitHub release"
            ))
        });
    assert!(
        notes < create,
        "the typed note selection must precede the GitHub release creation"
    );
}

#[test]
fn release_recovery_binds_one_exact_candidate_context() {
    let root = workspace_root();
    let workflow = read_workspace_file(&root, RELEASE_WORKFLOW);

    for required in [
        "recovery_commit:",
        "recovery_tree:",
        "recovery_authorization:",
        "steps.release_context.outputs.version",
        "steps.release_context.outputs.commit",
        "steps.release_context.outputs.tree",
        "needs.preflight.outputs.version",
        "needs.preflight.outputs.commit",
        "needs.preflight.outputs.tree",
        "recovery tag does not match the supplied commit/tree",
        "recovery checkout is not the exact tagged commit/tree",
        "publish checkout commit differs from preflight",
        "publish checkout tree differs from preflight",
    ] {
        assert!(
            workflow.contains(required),
            "{RELEASE_WORKFLOW} should contain exact recovery binding `{required}`"
        );
    }

    let publish = workflow
        .split("  publish:")
        .nth(1)
        .and_then(|section| section.split("  install-smoke:").next())
        .unwrap_or_else(|| std::panic::panic_any("publish job should be present"));
    assert!(
        publish.contains("refs/tags/{0}"),
        "recovery publish should check out the preflight-selected tag"
    );
    assert!(
        publish.contains(r#"version="${RELEASE_VERSION}""#),
        "publish should consume the preflight-resolved version"
    );
    assert!(
        !publish.contains("awk"),
        "publish must not recompute the version from the current workspace manifest"
    );
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| std::panic::panic_any("cargo-allow manifest should be under crates/"))
        .to_path_buf()
}

fn release_doc_install_surfaces() -> &'static [&'static str] {
    &["README.md", "docs/ci.md", "docs/getting-started.md"]
}

fn release_example_install_surfaces() -> &'static [&'static str] {
    &[
        "examples/github-actions/cargo-allow-check.yml",
        "examples/github-actions/cargo-allow-diff.yml",
    ]
}

fn workspace_manifest_contains(manifest: &str, section: &str, expected: &str) -> bool {
    let mut in_section = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_section = line == section;
            continue;
        }
        if in_section && line == expected {
            return true;
        }
    }
    false
}

fn read_workspace_file(root: &Path, relative_path: &str) -> String {
    fs::read_to_string(root.join(relative_path))
        .unwrap_or_else(|err| std::panic::panic_any(format!("read {relative_path}: {err}")))
}

fn workspace_package_manifests(root: &Path) -> BTreeMap<String, String> {
    all_workspace_package_manifests(root)
        .into_iter()
        .filter(|(_, manifest)| is_publishable_workspace_package(manifest))
        .collect()
}

fn all_workspace_package_manifests(root: &Path) -> BTreeMap<String, String> {
    all_workspace_package_manifest_entries(root)
        .into_iter()
        .map(|(package, (_, manifest))| (package, manifest))
        .collect()
}

fn all_workspace_package_manifest_entries(root: &Path) -> BTreeMap<String, (PathBuf, String)> {
    let crates_dir = root.join("crates");
    let entries = fs::read_dir(&crates_dir)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read crates dir: {err}")));
    let mut manifests = BTreeMap::new();
    for entry in entries {
        let entry =
            entry.unwrap_or_else(|err| std::panic::panic_any(format!("read crate dir: {err}")));
        if !entry
            .file_type()
            .unwrap_or_else(|err| std::panic::panic_any(format!("read crate file type: {err}")))
            .is_dir()
        {
            continue;
        }
        let manifest_path = entry.path().join("Cargo.toml");
        let manifest = fs::read_to_string(&manifest_path).unwrap_or_else(|err| {
            std::panic::panic_any(format!("read {}: {err}", manifest_path.display()))
        });
        let Some(package) = manifest_value(&manifest, "name") else {
            std::panic::panic_any(format!(
                "{} should declare package name",
                manifest_path.display()
            ));
        };
        manifests.insert(package, (manifest_path, manifest));
    }
    manifests
}

fn is_publishable_workspace_package(manifest: &str) -> bool {
    !manifest.contains("publish = false")
}

/// The version a crate's own manifest declares.
///
/// A crate either inherits the workspace release line with
/// `version.workspace = true` or pins its own literal.
///
/// Resolution is scoped to the `[package]` table and tolerates a trailing
/// comment, because both looser readings fail silently rather than loudly. A
/// substring test for `"version.workspace = true"` is satisfied by every
/// crate's `rust-version.workspace = true`, making the check vacuous; and an
/// unscoped search for `version = "..."` would happily return the version of a
/// dependency declared under `[dependencies.serde]`, naming an archive that
/// does not exist.
fn package_declared_version(manifest: &str, workspace_version: &str) -> String {
    if package_table_value(manifest, "version.workspace").as_deref() == Some("true") {
        return workspace_version.to_string();
    }
    package_table_value(manifest, "version").unwrap_or_else(|| {
        std::panic::panic_any(
            "package manifest should either inherit the workspace version or declare its own"
                .to_string(),
        )
    })
}

/// Read package version pairs from the generation-2 package topology authority.
fn topology_package_versions(topology: &str) -> BTreeMap<String, String> {
    let mut versions = BTreeMap::new();
    let mut current_name = None::<String>;
    for line in topology.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            current_name = None;
            continue;
        }
        if let Some(name) = manifest_value(line, "cargo_package_name") {
            current_name = Some(name);
            continue;
        }
        if let Some(version) = manifest_value(line, "package_version")
            && let Some(name) = current_name.take()
        {
            versions.insert(name, version);
        }
    }
    versions
}

fn expected_package_version<'a>(
    topology_versions: &'a BTreeMap<String, String>,
    package: &str,
) -> &'a String {
    if let Some(version) = topology_versions.get(package) {
        version
    } else {
        std::panic::panic_any(format!("{PACKAGE_TOPOLOGY} should declare {package}"));
    }
}

fn expected_workspace_dependency_requirement(version: &str, exact: bool) -> String {
    if exact {
        format!("={version}")
    } else {
        version.to_string()
    }
}

#[test]
fn workspace_dependency_requirement_keeps_selected_exactness() {
    let exact = expected_workspace_dependency_requirement("0.2.0-rc.1", true);
    assert_eq!(exact, "=0.2.0-rc.1");
    for invalid in [
        "0.2.0-rc.1",
        "^0.2.0-rc.1",
        "~0.2.0-rc.1",
        ">=0.2.0-rc.1",
        "0.2.*",
        "*",
        "=0.2.0",
    ] {
        assert_ne!(
            invalid, exact,
            "cargo-allow internal requirements must reject {invalid}"
        );
    }
    assert_eq!(
        expected_workspace_dependency_requirement("0.1.0", false),
        "0.1.0",
        "independently versioned product families keep their existing requirement posture"
    );
    assert_eq!(
        expected_workspace_dependency_requirement("0.2.0-rc.1+build.7", true),
        "=0.2.0-rc.1+build.7",
        "exact requirements preserve complete SemVer identity"
    );
}

#[test]
fn package_declared_version_reads_only_the_package_table() {
    let inherited_with_comment = "\
[package]
name = \"inherit\"
version.workspace = true # valid TOML comment
rust-version.workspace = true
";
    assert_eq!(
        package_declared_version(inherited_with_comment, "0.2.0"),
        "0.2.0",
        "a trailing comment must not defeat workspace inheritance"
    );

    // The decoy that an unscoped search would return instead of the real
    // package version.
    let decoy = "\
[package]
name = \"decoy\"
version.workspace = true

[dependencies.serde]
version = \"1.0.219\"
";
    assert_eq!(
        package_declared_version(decoy, "0.2.0"),
        "0.2.0",
        "a dependency table version must never be read as the package version"
    );

    let literal = "\
[package]
name = \"literal\"
version = \"0.1.0\"

[dependencies.serde]
version = \"1.0.219\"
";
    assert_eq!(
        package_declared_version(literal, "0.2.0"),
        "0.1.0",
        "an independently versioned crate keeps its own literal"
    );

    // `rust-version` is the substring that made the previous inheritance check
    // vacuous for every crate in the workspace.
    let rust_version_only = "\
[package]
name = \"rust-version-only\"
version = \"0.3.0\"
rust-version.workspace = true
";
    assert_eq!(
        package_declared_version(rust_version_only, "0.2.0"),
        "0.3.0",
        "rust-version.workspace must not be mistaken for version.workspace"
    );
}

/// Read `key` from the manifest's `[package]` table, ignoring other tables.
///
/// Returns the value with surrounding quotes and any trailing comment removed.
fn package_table_value(manifest: &str, key: &str) -> Option<String> {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if !in_package {
            continue;
        }
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            // `version-something = ...` merely starts with the key text.
            continue;
        };
        let rest = rest.trim();
        return Some(match rest.strip_prefix('"') {
            // Quoted: the value ends at the closing quote, so a trailing
            // comment cannot leak in.
            Some(quoted) => quoted.split('"').next().unwrap_or_default().to_string(),
            // Bare: strip a trailing comment.
            None => rest
                .split('#')
                .next()
                .unwrap_or_default()
                .trim()
                .to_string(),
        });
    }
    None
}

/// True when the workspace version is a valid typed release identity on the
/// 0.2.0 candidate line. Grammar and channel come from the typed authority;
/// only the campaign line constant is local to this test module.
fn on_candidate_release_line(workspace_version: &str) -> bool {
    ReleaseVersionV1::parse(workspace_version)
        .map(|parsed| parsed.core() == CANDIDATE_RELEASE_VERSION)
        .unwrap_or(false)
}

#[test]
fn candidate_line_classifier_follows_the_typed_grammar() {
    for accepted in ["0.2.0", "0.2.0-rc.1", "0.2.0-rc.2"] {
        assert!(
            on_candidate_release_line(accepted),
            "{accepted} should classify as the candidate release line"
        );
    }
    for rejected in [
        "0.1.11",
        "0.1.10",
        "0.3.0",
        "1.2.0",
        "0.2.0foo",
        "0.2.0-beta.1",
        "0.2.0+build.1",
        "",
    ] {
        assert!(
            !on_candidate_release_line(rejected),
            "{rejected} should not classify as the candidate release line"
        );
    }
}

fn active_publish_order_doc(workspace_version: &str) -> &'static str {
    if on_candidate_release_line(workspace_version) {
        CANDIDATE_RELEASE_DOC
    } else {
        PUBLISHED_RELEASE_DOC
    }
}

fn parse_publish_order(release_doc: &str) -> Vec<String> {
    let Some(section) = release_doc.split("## Publish Order").nth(1) else {
        std::panic::panic_any(format!(
            "{PUBLISHED_RELEASE_VERSION} release doc should contain Publish Order section"
        ));
    };
    let Some(block) = section.split("```text").nth(1) else {
        std::panic::panic_any("Publish Order section should contain text code block");
    };
    let Some(block) = block.split("```").next() else {
        std::panic::panic_any("Publish Order code block should be closed");
    };

    block
        .lines()
        .filter_map(|line| line.split_once('.').map(|(_, package)| package.trim()))
        .filter(|package| !package.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

fn internal_workspace_dependencies(
    manifest: &str,
    package_names: &BTreeSet<String>,
) -> BTreeSet<String> {
    manifest
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once('=')?;
            let name = name.trim();
            let dependency = name
                .strip_suffix(".workspace")
                .filter(|_| value.trim() == "true")
                .unwrap_or(name);
            if package_names.contains(dependency)
                && (value.contains("workspace = true") || name.ends_with(".workspace"))
            {
                Some(dependency.to_string())
            } else {
                None
            }
        })
        .collect()
}

fn workspace_package_version(workspace_manifest: &str) -> String {
    let mut in_workspace_package = false;
    for line in workspace_manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_workspace_package = line == "[workspace.package]";
            continue;
        }
        if in_workspace_package && let Some(version) = manifest_value(line, "version") {
            return version;
        }
    }
    std::panic::panic_any("workspace manifest should declare workspace.package.version");
}

fn workspace_internal_dependency_versions(
    workspace_manifest: &str,
    package_names: &BTreeSet<String>,
) -> BTreeMap<String, String> {
    workspace_manifest
        .lines()
        .filter_map(|line| {
            let (name, value) = line.split_once('=')?;
            let name = name.trim();
            if package_names.contains(name) {
                Some((name.to_string(), inline_table_version(value)))
            } else {
                None
            }
        })
        .collect()
}

fn inline_table_version(value: &str) -> String {
    value
        .split(',')
        .find_map(|field| manifest_value(field.trim().trim_end_matches('}').trim(), "version"))
        .unwrap_or_else(|| std::panic::panic_any(format!("dependency {value} should set version")))
}

fn lockfile_package_versions(
    lockfile: &str,
    package_names: &BTreeSet<String>,
) -> BTreeMap<String, String> {
    let mut versions = BTreeMap::new();
    let mut current_name = None::<String>;
    let mut current_version = None::<String>;

    for line in lockfile.lines() {
        let line = line.trim();
        if line == "[[package]]" {
            record_lockfile_package(
                &mut versions,
                package_names,
                current_name.take(),
                current_version.take(),
            );
            continue;
        }
        if current_name.is_none() {
            current_name = manifest_value(line, "name");
        }
        if current_version.is_none() {
            current_version = manifest_value(line, "version");
        }
    }
    record_lockfile_package(&mut versions, package_names, current_name, current_version);
    versions
}

fn record_lockfile_package(
    versions: &mut BTreeMap<String, String>,
    package_names: &BTreeSet<String>,
    name: Option<String>,
    version: Option<String>,
) {
    let Some(name) = name else {
        return;
    };
    if !package_names.contains(&name) {
        return;
    }
    let Some(version) = version else {
        std::panic::panic_any(format!("lockfile package {name} should include version"));
    };
    versions.insert(name, version);
}

fn release_order_index(order_index: &BTreeMap<&str, usize>, package: &str) -> usize {
    if let Some(index) = order_index.get(package) {
        *index
    } else {
        std::panic::panic_any(format!("release publish order should include {package}"));
    }
}

fn manifest_value(manifest: &str, key: &str) -> Option<String> {
    let prefix = format!("{key} = ");
    manifest.lines().find_map(|line| {
        line.trim()
            .strip_prefix(&prefix)?
            .trim()
            .strip_prefix('"')?
            .strip_suffix('"')
            .map(ToOwned::to_owned)
    })
}
