//! Registry admission through the existing evaluator, observer, and composer.

use std::error::Error;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use allow_report::{
    FinalEvidenceNodeResultV1 as Node, FinalEvidencePackageRoleV1, FinalEvidencePackageSubjectV1,
    FinalRegistryContextV1, FinalRegistryObservationOriginV1, FinalRegistryObservationV1,
    FinalRegistryOwnerStateV1, FinalRegistryPreflightInputV1, FinalRegistryPreflightResultV1,
    FinalRegistryProvenanceV1, FinalRegistryPublishAuthorityV1, FinalRegistrySharedAuthorityV1,
    FinalRegistryVersionResponseV1, ObservationFreshnessV1, ObservationReadingV1,
    PackageCandidateFamilyV2, PackageCandidatePayloadV2, RefreshableObservationAdapterV1,
    RefreshableObservationV1, evaluate_final_registry_preflight_v1, final_registry_bindings_v1,
};
use serde_json::{Value as Json, json};

use super::{EvidenceInput, FreezeEvidenceRole, SubjectIdentity};

type TestResult = Result<(), Box<dyn Error>>;

fn digest(bytes: &[u8]) -> String {
    allow_core::sha256_v1_bytes(bytes).replacen("sha256:v1:", "sha256:", 1)
}

/// Reuse the existing candidate example and production binding derivation.
/// The independent context and all positive authority here are explicitly test
/// fixtures. A clean semantic evaluation must not become production authority.
pub(super) fn fixture(
    subject: &SubjectIdentity,
    selected: Option<&[FinalEvidencePackageSubjectV1]>,
) -> Result<
    (
        FinalRegistryPreflightInputV1,
        Vec<FinalEvidencePackageSubjectV1>,
        FinalRegistryContextV1,
    ),
    Box<dyn Error>,
> {
    let mut candidate: PackageCandidatePayloadV2 = serde_json::from_str(include_str!(
        "../../../../docs/dogfood/receipts/package-candidate-v2.example.json"
    ))?;
    candidate.repository_commit = subject.commit.clone();
    candidate.repository_tree = subject.tree.clone();
    candidate.cargo_lock_digest = subject
        .cargo_lock_digest
        .replacen("sha256:v1:", "sha256:", 1);
    candidate.topology_digest = Some(subject.topology_digest.replacen("sha256:v1:", "sha256:", 1));
    candidate.root_package_version = subject.version.clone();
    let selected = selected.map(|rows| rows.to_vec()).unwrap_or_else(|| {
        candidate
            .rows
            .iter()
            .map(|row| {
                let shared = row.product_family == PackageCandidateFamilyV2::Shared01;
                let expected_digest = digest(row.cargo_package_name.as_bytes());
                FinalEvidencePackageSubjectV1 {
                    logical_id: row.logical_id.clone(),
                    package_name: row.cargo_package_name.clone(),
                    version: row.cargo_package_version.clone(),
                    role: if shared {
                        FinalEvidencePackageRoleV1::ExistingSharedPrerequisite
                    } else {
                        FinalEvidencePackageRoleV1::UploadCandidate
                    },
                    observed_digest: (!shared).then(|| expected_digest.clone()),
                    expected_digest,
                }
            })
            .collect()
    });
    let mut shared_authorities = Vec::new();
    let mut observations = Vec::new();
    let provenance = FinalRegistryProvenanceV1 {
        origin: FinalRegistryObservationOriginV1::TestFixture,
        provider: "explicit-unit-fixture".to_string(),
        source: "fixture://registry-admission".to_string(),
        evidence_digest: digest(b"fixture provider bytes"),
        observed_at_unix_seconds: 100,
    };
    for row in &mut candidate.rows {
        let selected = selected
            .iter()
            .find(|selected| {
                selected.package_name == row.cargo_package_name
                    && selected.version == row.cargo_package_version
            })
            .ok_or("selected fixture package is absent")?;
        let checksum = selected
            .expected_digest
            .replacen("sha256:v1:", "sha256:", 1);
        row.crate_digest = Some(checksum.clone());
        row.crate_size_bytes = Some(1);
        let shared = row.product_family == PackageCandidateFamilyV2::Shared01;
        if shared {
            shared_authorities.push(FinalRegistrySharedAuthorityV1 {
                package_name: row.cargo_package_name.clone(),
                package_version: row.cargo_package_version.clone(),
                expected_checksum: checksum.clone(),
                authority_digest: subject.topology_digest.replacen("sha256:v1:", "sha256:", 1),
            });
        }
        observations.push(FinalRegistryObservationV1 {
            package_name: row.cargo_package_name.clone(),
            package_version: row.cargo_package_version.clone(),
            version: if shared {
                FinalRegistryVersionResponseV1::Found {
                    checksum,
                    yanked: false,
                }
            } else {
                FinalRegistryVersionResponseV1::Missing {}
            },
            version_provenance: Some(provenance.clone()),
            owner: FinalRegistryOwnerStateV1::OwnedByExpectedPrincipal,
            owner_provenance: Some(provenance.clone()),
            publish_authority: FinalRegistryPublishAuthorityV1::Proven,
            authority_provenance: Some(provenance.clone()),
        });
    }
    let (candidate_digest, denominator_digest) =
        final_registry_bindings_v1(&candidate, &shared_authorities)?;
    let context = FinalRegistryContextV1 {
        candidate_digest,
        denominator_digest,
        workflow_digest: digest(b"independent fixture workflow"),
        principal: "fixture-principal".to_string(),
        environment: "fixture-environment".to_string(),
        owner_team_digest: digest(b"independent fixture owner team"),
        release_controls_digest: digest(b"independent fixture live controls"),
        provider_state_digest: digest(b"independent fixture provider state"),
    };
    let input = FinalRegistryPreflightInputV1 {
        schema_id: allow_report::FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID.to_string(),
        schema_version: allow_report::FINAL_REGISTRY_PREFLIGHT_SCHEMA_VERSION,
        candidate,
        shared_authorities,
        observed_context: context.clone(),
        current_context: context.clone(),
        evaluated_at_unix_seconds: 110,
        maximum_age_seconds: 10,
        observations,
    };
    Ok((input, selected, context))
}

fn retained(subject: &SubjectIdentity, value: Json) -> Result<EvidenceInput, Box<dyn Error>> {
    let bytes = serde_json::to_vec(&value)?;
    Ok(EvidenceInput {
        role: FreezeEvidenceRole::RegistryObservation,
        path: "registry-observation.input.json".into(),
        sha256: allow_core::sha256_v1_bytes(&bytes),
        binding_notes: super::bind_evidence(
            subject,
            FreezeEvidenceRole::RegistryObservation,
            &value,
        ),
        value,
    })
}

fn require_result(
    result: &(Node, RefreshableObservationV1, ObservationReadingV1),
    expected: Node,
    freshness: ObservationFreshnessV1,
) -> TestResult {
    if result.0 != expected || result.2.freshness != freshness {
        return Err(format!("expected {expected:?}/{freshness:?}, got {result:?}").into());
    }
    let adapter = super::FreezeObservationAdapter {
        source_current: true,
        registry_reading: result.2.clone(),
    };
    if adapter.refresh(&result.1) != result.2 {
        return Err("the production replay adapter changed the registry reading".into());
    }
    Ok(())
}

#[test]
fn legacy_rows_and_retained_context_cannot_make_registry_current() -> TestResult {
    use ObservationFreshnessV1 as Freshness;
    let subject = super::tests::subject();
    let (input, selected, context) = fixture(&subject, None)?;
    let evaluated = evaluate_final_registry_preflight_v1(&input);
    if evaluated.result != FinalRegistryPreflightResultV1::Complete {
        return Err(
            format!("the exact typed fixture is not semantically complete: {evaluated:?}").into(),
        );
    }
    let mut legacy = retained(
        &subject,
        json!({"shared_prerequisites": [1, null, "anything"]}),
    )?;
    legacy.role = FreezeEvidenceRole::Rehearsal;
    let result = super::registry::reconcile(&subject, &selected, &[legacy], None);
    require_result(&result, Node::NotProven, Freshness::ProviderUnavailable)?;
    if !result.2.detail.contains("legacy rehearsal") || result.1.observed_at_utc != "unavailable" {
        return Err("legacy evidence acquired a timestamp or lost its denial".into());
    }
    let evidence = [retained(&subject, serde_json::to_value(&input)?)?];
    for expected in [None, Some((&context, 110, 10))] {
        let result = super::registry::reconcile(&subject, &selected, &evidence, expected);
        require_result(&result, Node::NotProven, Freshness::ProviderUnavailable)?;
        if result.1.observed_at_utc != "1970-01-01T00:01:40Z"
            || !result
                .2
                .detail
                .contains(&evidence.first().ok_or("input absent")?.sha256)
            || !result.2.detail.contains("TestFixture provenance")
            || (expected.is_none() && !result.2.detail.contains("#3792/#2501"))
        {
            return Err(format!("registry provenance/authority boundary lost: {result:?}").into());
        }
    }
    for value in [
        json!({"shared_prerequisites": [1, 2, 3]}),
        serde_json::to_value(evaluated)?,
    ] {
        let result =
            super::registry::reconcile(&subject, &selected, &[retained(&subject, value)?], None);
        require_result(&result, Node::Malformed, Freshness::InstrumentFailure)?;
    }
    let duplicate = [
        retained(&subject, serde_json::to_value(&input)?)?,
        retained(&subject, serde_json::to_value(&input)?)?,
    ];
    require_result(
        &super::registry::reconcile(&subject, &selected, &duplicate, Some((&context, 110, 10))),
        Node::Malformed,
        Freshness::InstrumentFailure,
    )?;
    Ok(())
}

#[test]
fn registry_candidate_and_checksums_bind_the_selected_freeze_bytes() -> TestResult {
    let subject = super::tests::subject();
    let (input, selected, context) = fixture(&subject, None)?;
    let base = serde_json::to_value(&input)?;
    for (pointer, value) in [
        ("/candidate/repository_commit", json!("1".repeat(40))),
        ("/candidate/repository_tree", json!("2".repeat(40))),
        ("/candidate/root_package_version", json!("0.2.0-rc.1")),
        ("/candidate/cargo_lock_digest", json!(digest(b"wrong lock"))),
        ("/candidate/topology_digest", Json::Null),
        (
            "/candidate/rows/0/crate_digest",
            json!(digest(b"different archive")),
        ),
        (
            "/shared_authorities/0/expected_checksum",
            json!(digest(b"different prerequisite")),
        ),
    ] {
        let mut changed = base.clone();
        super::rehearsal_tests::replace(&mut changed, pointer, value)?;
        let result = super::registry::reconcile(
            &subject,
            &selected,
            &[retained(&subject, changed)?],
            Some((&context, 110, 10)),
        );
        require_result(&result, Node::Mismatch, ObservationFreshnessV1::Mismatch)?;
    }
    for change in 0..5 {
        let mut rows = selected.clone();
        let first = rows.first_mut().ok_or("selected row absent")?;
        match change {
            0 => first.expected_digest = digest(b"selected bytes moved"),
            1 => first.package_name = "unselected-package".to_string(),
            2 => first.version = "0.2.0-rc.1".to_string(),
            3 => first.role = FinalEvidencePackageRoleV1::ExistingSharedPrerequisite,
            _ => {
                rows.pop();
            }
        }
        let result = super::registry::reconcile(
            &subject,
            &rows,
            &[retained(&subject, base.clone())?],
            Some((&context, 110, 10)),
        );
        require_result(&result, Node::Mismatch, ObservationFreshnessV1::Mismatch)?;
    }
    Ok(())
}

#[test]
fn registry_retains_denominator_state_and_independent_provenance_failures() -> TestResult {
    use ObservationFreshnessV1 as Freshness;
    let subject = super::tests::subject();
    let (input, selected, context) = fixture(&subject, None)?;
    let base = serde_json::to_value(&input)?;
    let shared_index = input
        .candidate
        .rows
        .iter()
        .position(|row| row.product_family == PackageCandidateFamilyV2::Shared01)
        .ok_or("shared row absent")?;
    let shared_path = format!("/observations/{shared_index}/version");
    let exact = selected
        .first()
        .ok_or("first selected row absent")?
        .expected_digest
        .clone();
    for (pointer, value, node, freshness) in [
        (
            "/schema_version",
            json!(99),
            Node::Unsupported,
            Freshness::InstrumentFailure,
        ),
        (
            "/observations/0/package_name",
            json!("effortless-repo-protocol"),
            Node::Malformed,
            Freshness::InstrumentFailure,
        ),
        (
            "/observations/0/package_version",
            json!("0.1.0"),
            Node::Malformed,
            Freshness::InstrumentFailure,
        ),
        (
            "/observations/0/version",
            json!({"status": "found", "yanked": false}),
            Node::Malformed,
            Freshness::InstrumentFailure,
        ),
        (
            "/observations/0/version",
            json!({"status": "found", "checksum": "malformed", "yanked": false}),
            Node::Malformed,
            Freshness::InstrumentFailure,
        ),
        (
            "/observations/0/version",
            json!({
                "status": "found",
                "checksum": digest(b"different registry bytes"),
                "yanked": false
            }),
            Node::Conflict,
            Freshness::Mismatch,
        ),
        (
            "/observations/0/version",
            json!({"status": "found", "checksum": exact, "yanked": true}),
            Node::Conflict,
            Freshness::Mismatch,
        ),
        (
            "/observations/0/version",
            json!({"status": "name_unavailable"}),
            Node::Incomplete,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/version",
            json!({"status": "visibility_pending"}),
            Node::Incomplete,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/version",
            json!({"status": "timeout"}),
            Node::ProviderUnavailable,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/version",
            json!({"status": "rate_limited"}),
            Node::ProviderUnavailable,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/version",
            json!({"status": "provider_unavailable"}),
            Node::ProviderUnavailable,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/version",
            json!({"status": "malformed_response"}),
            Node::InstrumentFailure,
            Freshness::InstrumentFailure,
        ),
        (
            shared_path.as_str(),
            json!({"status": "missing"}),
            Node::Incomplete,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/owner",
            json!("unexpected_owner"),
            Node::Conflict,
            Freshness::Mismatch,
        ),
        (
            "/observations/0/owner",
            json!("provider_unavailable"),
            Node::ProviderUnavailable,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/owner",
            json!("permission_not_proven"),
            Node::NotProven,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/publish_authority",
            json!("not_proven"),
            Node::NotProven,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/publish_authority",
            json!("supporting_evidence_only"),
            Node::NotProven,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/publish_authority",
            json!("conflict"),
            Node::Conflict,
            Freshness::Mismatch,
        ),
        (
            "/observations/0/publish_authority",
            json!("provider_unavailable"),
            Node::ProviderUnavailable,
            Freshness::ProviderUnavailable,
        ),
        (
            "/observations/0/publish_authority",
            json!("instrument_failure"),
            Node::InstrumentFailure,
            Freshness::InstrumentFailure,
        ),
    ] {
        let mut changed = base.clone();
        super::rehearsal_tests::replace(&mut changed, pointer, value)?;
        let result = super::registry::reconcile(
            &subject,
            &selected,
            &[retained(&subject, changed)?],
            Some((&context, 110, 10)),
        );
        require_result(&result, node, freshness)?;
    }
    for dimension in ["version", "owner", "authority"] {
        for (suffix, value, expected) in [
            ("", Json::Null, Node::Malformed),
            ("/provider", json!(""), Node::Malformed),
            ("/source", json!(""), Node::Malformed),
            ("/evidence_digest", json!("sha256:invalid"), Node::Malformed),
            (
                "/observed_at_unix_seconds",
                json!("yesterday"),
                Node::Malformed,
            ),
            ("/observed_at_unix_seconds", Json::Null, Node::Malformed),
            ("/observed_at_unix_seconds", json!(99), Node::Stale),
            ("/observed_at_unix_seconds", json!(111), Node::Stale),
        ] {
            let mut changed = base.clone();
            let pointer = format!("/observations/0/{dimension}_provenance{suffix}");
            super::rehearsal_tests::replace(&mut changed, &pointer, value)?;
            let result = super::registry::reconcile(
                &subject,
                &selected,
                &[retained(&subject, changed)?],
                Some((&context, 110, 10)),
            );
            let freshness = if expected == Node::Stale {
                Freshness::Stale
            } else {
                Freshness::InstrumentFailure
            };
            require_result(&result, expected, freshness)?;
        }
    }
    for change in 0..4 {
        let mut changed = input.clone();
        let first = changed
            .observations
            .first()
            .ok_or("observation absent")?
            .clone();
        match change {
            0 => {
                changed.observations.pop();
            }
            1 => changed.observations.push(first),
            2 => {
                *changed
                    .observations
                    .get_mut(shared_index)
                    .ok_or("shared observation absent")? = first;
            }
            _ => changed.observations.reverse(),
        }
        let result = super::registry::reconcile(
            &subject,
            &selected,
            &[retained(&subject, serde_json::to_value(changed)?)?],
            Some((&context, 110, 10)),
        );
        require_result(&result, Node::Malformed, Freshness::InstrumentFailure)?;
    }
    Ok(())
}

#[test]
fn registry_freshness_uses_independent_context_clock_and_selected_window() -> TestResult {
    let subject = super::tests::subject();
    let (mut input, selected, context) = fixture(&subject, None)?;
    // The caller's wide window and old evaluation time cannot rescue expired
    // observations at the independently selected evaluation clock.
    input.evaluated_at_unix_seconds = 100;
    input.maximum_age_seconds = u64::MAX;
    let evidence = [retained(&subject, serde_json::to_value(&input)?)?];
    for (now, age, expected) in [
        (111, 10, Node::Stale),
        (99, 10, Node::Stale),
        (110, 0, Node::Malformed),
    ] {
        let result =
            super::registry::reconcile(&subject, &selected, &evidence, Some((&context, now, age)));
        let freshness = if expected == Node::Stale {
            ObservationFreshnessV1::Stale
        } else {
            ObservationFreshnessV1::InstrumentFailure
        };
        require_result(&result, expected, freshness)?;
    }
    let context_json = serde_json::to_value(&context)?;
    for field in [
        "candidate_digest",
        "denominator_digest",
        "workflow_digest",
        "principal",
        "environment",
        "owner_team_digest",
        "release_controls_digest",
        "provider_state_digest",
    ] {
        let mut moved = context_json.clone();
        let value = if field.ends_with("digest") {
            digest(field.as_bytes())
        } else {
            format!("moved-{field}")
        };
        super::rehearsal_tests::replace(&mut moved, &format!("/{field}"), json!(value))?;
        let independent: FinalRegistryContextV1 = serde_json::from_value(moved)?;
        let result = super::registry::reconcile(
            &subject,
            &selected,
            &evidence,
            Some((&independent, 110, 10)),
        );
        require_result(&result, Node::Stale, ObservationFreshnessV1::Stale)?;
        if !result.2.detail.contains(&format!("context moved: {field}")) {
            return Err(format!("context drift diagnostic lost: {result:?}").into());
        }
    }
    Ok(())
}

#[test]
fn complete_adapter_contract_requires_selected_context_and_no_fixture_origin() -> TestResult {
    use ObservationFreshnessV1 as Freshness;

    let subject = super::tests::subject();
    let (input, selected, context) = fixture(&subject, None)?;
    // This is an explicit adapter-contract fixture, not the public observer.
    // Its synthetic proven permissions exercise the consumer's Complete arm;
    // no public observation is upgraded to manufacture those permissions.
    let mut external = serde_json::to_value(&input)?;
    for (index, _) in input.observations.iter().enumerate() {
        for dimension in ["version", "owner", "authority"] {
            super::rehearsal_tests::replace(
                &mut external,
                &format!("/observations/{index}/{dimension}_provenance/origin"),
                json!("external_provider"),
            )?;
        }
    }
    let input: FinalRegistryPreflightInputV1 = serde_json::from_value(external.clone())?;
    if evaluate_final_registry_preflight_v1(&input).result
        != FinalRegistryPreflightResultV1::Complete
    {
        return Err("the explicit complete adapter fixture is not Complete".into());
    }
    let evidence = [retained(&subject, external.clone())?];
    require_result(
        &super::registry::reconcile(&subject, &selected, &evidence, Some((&context, 110, 10))),
        Node::Complete,
        Freshness::Current,
    )?;
    require_result(
        &super::registry::reconcile(&subject, &selected, &evidence, None),
        Node::NotProven,
        Freshness::ProviderUnavailable,
    )?;
    for dimension in ["version", "owner", "authority"] {
        let mut changed = external.clone();
        super::rehearsal_tests::replace(
            &mut changed,
            &format!("/observations/0/{dimension}_provenance/origin"),
            json!("test_fixture"),
        )?;
        if changed == external {
            return Err("the individual fixture-origin control did not change input".into());
        }
        let evidence = [retained(&subject, changed)?];
        for expected in [None, Some((&context, 110, 10))] {
            let result = super::registry::reconcile(&subject, &selected, &evidence, expected);
            require_result(&result, Node::NotProven, Freshness::ProviderUnavailable)?;
            if !result.2.detail.contains("TestFixture provenance") {
                return Err("the individual fixture-origin authority hold disappeared".into());
            }
        }
    }
    Ok(())
}

/// The two provider-unavailable failures present differently. A missing
/// independent authority holds an answered provider observation non-Current
/// with an authority-missing note; a real transport outage stays non-Current
/// with a transport note and never acquires the authority-hold note (#4426).
#[test]
fn registry_authority_hold_and_transport_outage_present_different_failures() -> TestResult {
    use ObservationFreshnessV1 as Freshness;
    let subject = super::tests::subject();
    let (input, selected, context) = fixture(&subject, None)?;
    let mut external = serde_json::to_value(&input)?;
    for (index, _) in input.observations.iter().enumerate() {
        for dimension in ["version", "owner", "authority"] {
            super::rehearsal_tests::replace(
                &mut external,
                &format!("/observations/{index}/{dimension}_provenance/origin"),
                json!("external_provider"),
            )?;
        }
    }
    // Authority-missing: the provider answered every row, so the hold keeps
    // the canonical Complete evaluation non-Current and the note names the
    // missing independent registry authority instead of an outage.
    let held = super::registry::reconcile(
        &subject,
        &selected,
        &[retained(&subject, external.clone())?],
        None,
    );
    require_result(&held, Node::NotProven, Freshness::ProviderUnavailable)?;
    if !held
        .2
        .detail
        .contains("not because of a provider transport outage")
        || !held
            .2
            .detail
            .contains("independent registry authority is unavailable")
        || !held.2.detail.contains("#3792/#2501")
        || held.2.detail.contains("version provider unavailable")
    {
        return Err(format!("authority hold lost its discriminating note: {held:?}").into());
    }
    // Transport outage: a real provider failure keeps the observation
    // non-Current through the typed outcome map, carrying the transport note
    // and never the authority-hold note.
    let mut outage_input: FinalRegistryPreflightInputV1 = serde_json::from_value(external)?;
    let row = outage_input
        .observations
        .first_mut()
        .ok_or("observation absent")?;
    row.version = FinalRegistryVersionResponseV1::ProviderUnavailable {};
    let outage = super::registry::reconcile(
        &subject,
        &selected,
        &[retained(&subject, serde_json::to_value(&outage_input)?)?],
        Some((&context, 110, 10)),
    );
    require_result(
        &outage,
        Node::ProviderUnavailable,
        Freshness::ProviderUnavailable,
    )?;
    if !outage.2.detail.contains("version provider unavailable")
        || outage
            .2
            .detail
            .contains("not because of a provider transport outage")
        || outage.2.detail.contains("#3792/#2501")
    {
        return Err(format!("transport outage lost its discriminating note: {outage:?}").into());
    }
    Ok(())
}

/// Execute the delivered observer's actual main, HTTP response projection,
/// evidence retention, and candidate-input merge. Only the HTTP transport and
/// clock are fixtures; owner/authority outputs are never upgraded.
fn observe(
    input: &FinalRegistryPreflightInputV1,
) -> Result<FinalRegistryPreflightInputV1, Box<dyn Error>> {
    observe_scenario(input, "authority_not_proven").map(|(observed, _)| observed)
}

/// The returned digest comes from the separately retained response artifact.
/// A test-selected context can bind it without copying current_context from
/// the observer's merged input. This is not a production authority producer.
fn observe_scenario(
    input: &FinalRegistryPreflightInputV1,
    scenario: &str,
) -> Result<(FinalRegistryPreflightInputV1, String), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("cannot locate registry observer")?;
    let mut child = Command::new("python")
        .args(["-I", "-B", "-c", OBSERVER_FIXTURE])
        .arg(root.join("scripts/final-registry-observation.py"))
        .arg(scenario)
        .env_remove("CARGO_REGISTRY_TOKEN")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("observer fixture stdin unavailable")?
        .write_all(&serde_json::to_vec(input)?)?;
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err(format!(
            "registry observer fixture failed: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    let envelope: Json = serde_json::from_slice(&output.stdout)?;
    let observed = serde_json::from_value(
        envelope
            .get("input")
            .ok_or("observer fixture input absent")?
            .clone(),
    )?;
    let provider_digest = envelope
        .get("provider_state_digest")
        .and_then(Json::as_str)
        .ok_or("retained response binding absent")?
        .to_string();
    Ok((observed, provider_digest))
}

const OBSERVER_FIXTURE: &str = r#"
import contextlib
import importlib.util
import io
import json
import os
import sys
import tempfile
from pathlib import Path
from unittest import mock
from urllib.error import HTTPError

spec = importlib.util.spec_from_file_location('final_registry_observation', sys.argv[1])
if spec is None or spec.loader is None:
    raise RuntimeError('cannot load the production observer')
producer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(producer)
sys.path.insert(0, str(Path(sys.argv[1]).resolve().parent))
from release_test_fixtures import write_published_fixture
candidate = json.load(sys.stdin)
shared = {row['package_name']: row['expected_checksum'] for row in candidate['shared_authorities']}
versions = {name: version for _, name, version, family in producer.SELECTION if family == 'shared'}
scenario = sys.argv[2]
expected_calls = {'authority_not_proven': 23, 'name_unavailable': 23,
                  'shared_prerequisite_absent': 24, 'provider_unavailable': 24}
if scenario not in expected_calls:
    raise RuntimeError('unknown registry observer scenario')
first_upload = next(row[1] for row in producer.SELECTION if row[3] == 'cargo-allow')
first_shared = next(row[1] for row in producer.SELECTION if row[3] == 'shared')
calls = []

def transport(request, *, timeout):
    url = request.full_url
    prefix = producer.API_BASE + '/'
    if request.get_method() != 'GET' or not url.startswith(prefix):
        raise RuntimeError('fixture observed an unexpected provider operation')
    parts = url[len(prefix):].split('/')
    calls.append(url)
    name = parts[0]
    if scenario == 'provider_unavailable' and name == first_upload:
        raise HTTPError(url, 503, 'fixture provider unavailable', {}, None)
    if len(parts) == 1:
        if scenario == 'name_unavailable' and name == first_upload:
            raise HTTPError(url, 404, 'fixture name unavailable', {}, None)
        payload = {'crate': {'id': name}}
    elif len(parts) == 2 and parts[1] == '0.2.0':
        raise HTTPError(url, 404, 'fixture exact version absent', {}, None)
    elif len(parts) == 2 and name in shared and parts[1] == versions[name]:
        if scenario == 'shared_prerequisite_absent' and name == first_shared:
            raise HTTPError(url, 404, 'fixture prerequisite absent', {}, None)
        payload = {'version': {'num': versions[name], 'checksum': shared[name].removeprefix('sha256:'), 'yanked': False}}
    else:
        raise RuntimeError('fixture received an unselected identity')
    return io.BytesIO(json.dumps(payload).encode('utf-8'))

with tempfile.TemporaryDirectory(prefix='freeze-registry-observer-') as temporary:
    root = Path(temporary)
    source = root / 'candidate-input.json'
    merged = root / 'observer-input.json'
    evidence = root / 'provider-evidence.json'
    topology = root / 'topology.toml'
    write_published_fixture(topology)
    source.write_text(json.dumps(candidate), encoding='utf-8')
    with contextlib.ExitStack() as stack:
        stack.enter_context(mock.patch.dict(os.environ, {}, clear=True))
        stack.enter_context(mock.patch.object(producer, 'urlopen', side_effect=transport))
        stack.enter_context(mock.patch.object(producer, 'now_seconds', return_value=100))
        stack.enter_context(mock.patch.object(producer.time, 'sleep', return_value=None))
        stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
        code = producer.main(['--topology', str(topology), '--observations-out', str(root / 'observations.json'),
                              '--evidence-out', str(evidence), '--candidate-input', str(source),
                              '--input-out', str(merged)])
    result = json.loads(merged.read_text(encoding='utf-8'))
    retained = json.loads(evidence.read_text(encoding='utf-8'))
    if code != 0 or len(calls) != expected_calls[scenario] or len(retained['rows']) != 13:
        raise RuntimeError('the real observer did not execute the full exact denominator')
    if any(row['owner'] != 'permission_not_proven' or row['publish_authority'] != 'not_proven'
           for row in result['observations']):
        raise RuntimeError('the fixture upgraded public observer authority')
    if result['observed_context']['provider_state_digest'] != retained['provider_state_digest']:
        raise RuntimeError('the real observer lost its retained provider-state binding')
    if any(row[dimension + '_provenance']['origin'] != 'external_provider'
           for row in result['observations'] for dimension in ('version', 'owner', 'authority')):
        raise RuntimeError('the observer did not retain its actual provider provenance')
    target = first_shared if scenario == 'shared_prerequisite_absent' else first_upload
    target_row = next(row for row in result['observations'] if row['package_name'] == target)
    expected_state = {'authority_not_proven': 'missing', 'name_unavailable': 'name_unavailable',
                      'shared_prerequisite_absent': 'missing',
                      'provider_unavailable': 'provider_unavailable'}[scenario]
    if target_row['version']['status'] != expected_state:
        raise RuntimeError('the observed response did not exercise the selected negative state')
print(json.dumps({'input': result, 'provider_state_digest': retained['provider_state_digest']},
                 sort_keys=True))
"#;

#[test]
fn delivered_public_observer_cannot_supply_missing_freeze_authority() -> TestResult {
    let subject = super::tests::subject();
    let (input, selected, _) = fixture(&subject, None)?;
    let observed = observe(&input)?;
    let evaluated = evaluate_final_registry_preflight_v1(&observed);
    if evaluated.result != FinalRegistryPreflightResultV1::CompleteWithResidualAuthorityRisk {
        return Err(format!("public observer characterization changed: {evaluated:?}").into());
    }
    let result = super::registry::reconcile(
        &subject,
        &selected,
        &[retained(&subject, serde_json::to_value(observed)?)?],
        None,
    );
    require_result(
        &result,
        Node::NotProven,
        ObservationFreshnessV1::ProviderUnavailable,
    )?;
    if !result
        .2
        .detail
        .contains("owner permission remains unproven")
        || !result
            .2
            .detail
            .contains("publication authority remains unproven")
        || !result.2.detail.contains("#3792/#2501")
    {
        return Err(
            format!("public observer limitation lost at freeze admission: {result:?}").into(),
        );
    }
    Ok(())
}

/// Exercise negative semantics through the actual observer and the same full
/// composition entry point as production. Only the preselected test context's
/// provider binding comes from the separately retained response artifact;
/// neither current_context nor the input's clock/window supplies authority.
fn require_negative_outcomes_composition(
    root: &Path,
    args: &super::ReleaseFreezeComposeArgs,
    subject: &SubjectIdentity,
    selected: &[FinalEvidencePackageSubjectV1],
    input: &FinalRegistryPreflightInputV1,
    selected_context: &FinalRegistryContextV1,
) -> TestResult {
    use FinalRegistryPreflightResultV1 as Preflight;
    use ObservationFreshnessV1 as Freshness;
    use allow_report::FinalRegistryNextActionV1 as Action;

    for (scenario, semantic, node, action) in [
        (
            "authority_not_proven",
            Preflight::CompleteWithResidualAuthorityRisk,
            Node::NotProven,
            Action::ObtainAuthorityEvidence,
        ),
        (
            "name_unavailable",
            Preflight::Incomplete,
            Node::Incomplete,
            Action::AwaitVisibility,
        ),
        (
            "shared_prerequisite_absent",
            Preflight::Incomplete,
            Node::Incomplete,
            Action::ObtainPrerequisite,
        ),
        (
            "visibility_pending",
            Preflight::Incomplete,
            Node::Incomplete,
            Action::AwaitVisibility,
        ),
        (
            "provider_unavailable",
            Preflight::ProviderUnavailable,
            Node::ProviderUnavailable,
            Action::RestoreProvider,
        ),
    ] {
        let (target_name, target_role) = if scenario == "shared_prerequisite_absent" {
            (
                "effortless-repo-protocol",
                FinalEvidencePackageRoleV1::ExistingSharedPrerequisite,
            )
        } else {
            ("allow-core", FinalEvidencePackageRoleV1::UploadCandidate)
        };
        let target = selected
            .iter()
            .find(|row| row.package_name == target_name && row.role == target_role)
            .ok_or("negative registry target absent")?;
        let observer_scenario = if scenario == "visibility_pending" {
            "authority_not_proven"
        } else {
            scenario
        };
        let (mut observed, provider_digest) = observe_scenario(input, observer_scenario)?;
        if scenario == "visibility_pending" {
            // The delivered public observer does not emit VisibilityPending.
            // This companion is explicitly a typed response mutation, with
            // owner/permission fields still exactly as the observer emitted.
            let row = observed
                .observations
                .iter_mut()
                .find(|row| row.package_name == target.package_name)
                .ok_or("visibility control row absent")?;
            if !matches!(row.version, FinalRegistryVersionResponseV1::Missing {}) {
                return Err("visibility control did not start from observed absence".into());
            }
            row.version = FinalRegistryVersionResponseV1::VisibilityPending {};
        }
        let mut context = selected_context.clone();
        context.provider_state_digest = provider_digest;
        let evaluated = evaluate_final_registry_preflight_v1(&observed);
        let target_row = evaluated
            .upload_rows
            .iter()
            .chain(&evaluated.shared_prerequisites)
            .find(|row| row.expected.package_name == target.package_name)
            .ok_or("canonical negative row absent")?;
        if evaluated.result != semantic
            || target_row.next_action != action
            || evaluated.upload_rows.len() != 10
            || evaluated.shared_prerequisites.len() != 3
        {
            return Err(
                format!("{scenario}: canonical negative outcome changed: {evaluated:?}").into(),
            );
        }
        let current = if semantic == Preflight::ProviderUnavailable {
            Freshness::ProviderUnavailable
        } else {
            Freshness::Current
        };
        require_outcome_composition(
            root,
            args,
            subject,
            &observed,
            Some((&context, 110, 10)),
            (node, current),
        )?;
        require_outcome_composition(
            root,
            args,
            subject,
            &observed,
            None,
            (node, Freshness::ProviderUnavailable),
        )?;
        for dimension in ["version", "owner", "authority"] {
            let original = serde_json::to_value(&observed)?;
            let mut changed = original.clone();
            super::rehearsal_tests::replace(
                &mut changed,
                &format!("/observations/0/{dimension}_provenance/origin"),
                json!("test_fixture"),
            )?;
            if changed == original {
                return Err("negative fixture-origin control did not change input".into());
            }
            require_outcome_composition(
                root,
                args,
                subject,
                &serde_json::from_value(changed)?,
                Some((&context, 110, 10)),
                (node, Freshness::ProviderUnavailable),
            )?;
        }
    }
    Ok(())
}

/// The unqualified command must keep its actual full readiness absent. Apply
/// the existing readiness consumer to its emitted graph with explicitly
/// synthetic post-merge/custody gates only to isolate registry dispositions.
/// No experience nodes are removed or promoted, and this aggregate is never
/// emitted by the production command as qualification or provider evidence.
fn diagnostic_registry_readiness(
    root: &Path,
    args: &super::ReleaseFreezeComposeArgs,
    subject: &SubjectIdentity,
) -> Result<allow_report::CargoAllowFinalReadinessV1, Box<dyn Error>> {
    use allow_report::{
        CargoAllowFinalReadinessV1, FinalEvidenceGraphV1, FinalReadinessRowV1,
        aggregate_final_readiness,
    };

    let actual: Option<CargoAllowFinalReadinessV1> = serde_json::from_slice(&std::fs::read(
        args.out_dir.join("final-freeze.readiness.json"),
    )?)?;
    let rows: Vec<FinalReadinessRowV1> = serde_json::from_slice(&std::fs::read(
        args.out_dir.join("final-freeze.readiness-rows.json"),
    )?)?;
    let expected = [
        "post-merge-qualification",
        "custody-readback",
        "evaluation-clock",
        "authorization-window",
    ];
    if actual.is_some()
        || rows.len() != expected.len()
        || expected.iter().any(|id| {
            rows.iter()
                .filter(|row| row.evidence_id.as_deref() == Some(*id))
                .count()
                != 1
        })
    {
        return Err("unqualified registry composition fabricated readiness facts".into());
    }
    let graph: FinalEvidenceGraphV1 = serde_json::from_slice(&std::fs::read(
        args.out_dir.join("final-freeze.evidence-graph.json"),
    )?)?;
    let evidence = super::collect_evidence(root, args, subject)?;
    let selection = super::load_selection(root, subject)?;
    let decisions = super::readiness_decision_inputs(subject, &selection, &evidence);
    Ok(aggregate_final_readiness(&graph, &decisions))
}

fn require_outcome_composition(
    root: &Path,
    args: &super::ReleaseFreezeComposeArgs,
    subject: &SubjectIdentity,
    input: &FinalRegistryPreflightInputV1,
    authority: Option<(&FinalRegistryContextV1, u64, u64)>,
    expected: (Node, ObservationFreshnessV1),
) -> TestResult {
    use ObservationFreshnessV1 as Freshness;
    use allow_report::{
        CargoAllowFinalFreezeReplayV1, FinalEvidenceCurrentnessV1 as Currentness,
        FinalFreezeReplayResultV1, FinalFreezeReplayRowKindV1, FinalReadinessRowKindV1 as RowKind,
        FinalReadinessVerdictV1, RefreshableObservationKindV1,
    };

    let bytes = serde_json::to_vec(input)?;
    let path = root.join("target/freeze-evidence/registry-observation.input.json");
    std::fs::write(path, &bytes)?;
    let evidence = super::collect_evidence(root, args, subject)?;
    let shared = super::load_shared_prerequisites(root)?;
    let selected = subject.package_rows(&shared, &evidence)?;
    let reconciled = super::registry::reconcile(subject, &selected, &evidence, authority);
    require_result(&reconciled, expected.0, expected.1)?;
    super::compose_fixture_tests::require_incomplete_summary(root, args, subject, authority)?;
    let readiness = diagnostic_registry_readiness(root, args, subject)?;
    let replay: CargoAllowFinalFreezeReplayV1 = serde_json::from_slice(&std::fs::read(
        args.out_dir.join("final-freeze.replay.json"),
    )?)?;
    let (currentness, row_kind, next_action) = match expected {
        (Node::Incomplete, Freshness::Current) => (
            Currentness::Current,
            RowKind::MissingEvidence,
            "produce the exact evidence result on the selected subject",
        ),
        (Node::NotProven, Freshness::Current) => (
            Currentness::Current,
            RowKind::NotProven,
            "produce the exact current evidence for this required row; a narrowing cannot substitute",
        ),
        // A real provider transport failure keeps the outage row and action.
        (Node::ProviderUnavailable, Freshness::ProviderUnavailable) => (
            Currentness::ProviderUnavailable,
            RowKind::ProviderUnavailable,
            "restore provider access and re-observe through the exact producer",
        ),
        // The authority hold keeps the same non-Current row kind and outcome,
        // but names the missing independent registry authority (#4426).
        (_, Freshness::ProviderUnavailable) => (
            Currentness::ProviderUnavailable,
            RowKind::ProviderUnavailable,
            "assemble the independent current registry context and re-evaluate without granting Current",
        ),
        _ => return Err("unexpected negative registry test expectation".into()),
    };
    let mut required = readiness
        .required_evidence
        .iter()
        .filter(|row| row.evidence_id == "registry-observation");
    let row = required.next().ok_or("required registry row absent")?;
    if required.next().is_some() || row.result != expected.0 || row.currentness != currentness {
        return Err(format!("registry graph outcome lost: {row:?}").into());
    }
    let mut dispositions = readiness
        .rows
        .iter()
        .filter(|row| row.evidence_id.as_deref() == Some("registry-observation"));
    let disposition = dispositions
        .next()
        .ok_or("registry readiness action absent")?;
    if dispositions.next().is_some()
        || disposition.kind != row_kind
        || disposition.next_action != next_action
    {
        return Err(format!("wrong registry-specific repair: {disposition:?}").into());
    }
    let mut readings = replay
        .observation_readings
        .iter()
        .filter(|row| row.observation_id == "obs:registry-feasibility");
    let reading = readings.next().ok_or("registry replay reading absent")?;
    if readings.next().is_some()
        || reading.kind != RefreshableObservationKindV1::RegistryFeasibility
        || reading.freshness != expected.1
        || !reading.authoritative
        || reading.detail != reconciled.2.detail
        || !reading
            .detail
            .contains(&allow_core::sha256_v1_bytes(&bytes))
        || readiness.graph_digest != replay.evidence_graph_digest
        || readiness.verdict == FinalReadinessVerdictV1::ReadyForFreeze
        || replay.result == FinalFreezeReplayResultV1::CompleteEquivalent
    {
        return Err(format!("registry semantics/provenance lost in replay: {reading:?}").into());
    }
    let mut observation_rows = replay
        .rows
        .iter()
        .filter(|row| row.subject.as_deref() == Some("obs:registry-feasibility"));
    if expected.1 == Freshness::Current {
        if observation_rows.next().is_some() {
            return Err("current negative registry reading acquired a replay failure row".into());
        }
    } else {
        let row = observation_rows
            .next()
            .ok_or("registry outage/hold row absent")?;
        if row.kind != FinalFreezeReplayRowKindV1::ProviderUnavailable
            || observation_rows.next().is_some()
        {
            return Err(format!("registry outage/hold lost in replay: {row:?}").into());
        }
    }
    Ok(())
}

/// Extend the real committed composition fixture without manufacturing a
/// successful rehearsal or registry authorization. Inspect the specific registry
/// row in graph/readiness/replay so another blocker cannot make this test pass.
pub(super) fn require_noncomplete_composition(
    root: &Path,
    args: &super::ReleaseFreezeComposeArgs,
    subject: &SubjectIdentity,
) -> TestResult {
    use allow_report::{
        CargoAllowFinalFreezeReplayV1, FinalFreezeReplayResultV1, FinalReadinessVerdictV1,
    };

    let evidence = super::collect_evidence(root, args, subject)?;
    let shared = super::load_shared_prerequisites(root)?;
    let selected = subject.package_rows(&shared, &evidence)?;
    let (input, _, context) = fixture(subject, Some(&selected))?;
    let observed = observe(&input)?;
    let mut args = args.clone();
    let path = root.join("target/freeze-evidence/registry-observation.input.json");
    args.evidence
        .push(format!("registry-observation={}", path.display()));
    let actual = serde_json::to_value(&observed)?;
    for (pointer, replacement, expected) in [
        ("", actual.clone(), Node::NotProven),
        (
            "",
            json!({"shared_prerequisites": [1, 2, 3]}),
            Node::Malformed,
        ),
        (
            "/observations/0/version",
            json!({"status": "provider_unavailable"}),
            Node::ProviderUnavailable,
        ),
        (
            "/observations/0/version_provenance/observed_at_unix_seconds",
            json!(0),
            Node::Stale,
        ),
        (
            "/observations/0/version_provenance/observed_at_unix_seconds",
            json!("unknown"),
            Node::Malformed,
        ),
        ("/observations", json!([]), Node::Malformed),
    ] {
        let value = if pointer.is_empty() {
            replacement
        } else {
            let mut value = actual.clone();
            super::rehearsal_tests::replace(&mut value, pointer, replacement)?;
            value
        };
        let bytes = serde_json::to_vec(&value)?;
        std::fs::write(&path, &bytes)?;
        super::compose_fixture_tests::require_incomplete_summary(root, &args, subject, None)?;
        let readiness = diagnostic_registry_readiness(root, &args, subject)?;
        let replay: CargoAllowFinalFreezeReplayV1 = serde_json::from_slice(&std::fs::read(
            args.out_dir.join("final-freeze.replay.json"),
        )?)?;
        let row = readiness
            .required_evidence
            .iter()
            .find(|row| row.evidence_id == "registry-observation")
            .ok_or("required registry row absent")?;
        let reading = replay
            .observation_readings
            .iter()
            .find(|row| row.observation_id == "obs:registry-feasibility")
            .ok_or("registry replay reading absent")?;
        if row.result != expected
            || reading.freshness == ObservationFreshnessV1::Current
            || !reading.authoritative
            || !reading
                .detail
                .contains(&allow_core::sha256_v1_bytes(&bytes))
            || readiness.verdict == FinalReadinessVerdictV1::ReadyForFreeze
            || replay.result == FinalFreezeReplayResultV1::CompleteEquivalent
        {
            return Err(format!(
                "registry denial/provenance disappeared in composition: {row:?}/{reading:?}"
            )
            .into());
        }
    }
    require_negative_outcomes_composition(root, &args, subject, &selected, &input, &context)?;
    let raw = serde_json::to_string(&actual)?;
    let duplicate = raw.replace(
        "\"observed_at_unix_seconds\":100",
        "\"observed_at_unix_seconds\":0,\"observed_at_unix_seconds\":100",
    );
    if raw == duplicate {
        return Err("duplicate registry timestamp control did not mutate bytes".into());
    }
    std::fs::write(&path, duplicate)?;
    std::fs::remove_dir_all(&args.out_dir)?;
    let error = super::cmd_compose(root, &args)
        .err()
        .ok_or("duplicate registry timestamp admitted")?;
    if !error.to_string().contains("duplicate JSON object key") || args.out_dir.exists() {
        return Err(format!(
            "duplicate registry timestamp was not rejected before composition: {error}"
        )
        .into());
    }
    Ok(())
}

#[test]
fn status_only_prepublication_record_cannot_be_an_exact_manifest() -> TestResult {
    let value = json!({"version":"0.2.0","publication_state":"IncompletePrePublication"});
    let role = FreezeEvidenceRole::ReleaseManifest;
    let root = super::compose_fixture_tests::committed_subject_fixture()?;
    let path = root.join("release-manifest-v2.json");
    std::fs::write(&path, serde_json::to_vec(&value)?)?;
    let input = EvidenceInput {
        role,
        path,
        sha256: allow_core::sha256_v1_bytes(&serde_json::to_vec(&value)?),
        binding_notes: super::bind_evidence(&super::tests::subject(), role, &value),
        value,
    };
    let result = super::manifest_binding(&mut [input], &super::tests::subject(), &[])?
        .0
        .result;
    std::fs::remove_dir_all(&root)?;
    if result != allow_report::FinalFreezeManifestResultV1::Failed {
        return Err("status JSON acquired an Exact binding without a V2 envelope".into());
    }
    Ok(())
}

fn verify_local_snapshot(
    root: &Path,
    registry_prefix: &str,
    subject: &SubjectIdentity,
    packages: &[FinalEvidencePackageSubjectV1],
    members: Vec<super::DiagnosticMember>,
) -> TestResult {
    let mut rows = packages.to_vec();
    for row in &mut rows {
        row.expected_digest = super::canonical_digest(&row.expected_digest);
    }
    let package_set = EvidenceInput {
        role: FreezeEvidenceRole::PackageSet,
        path: root.join(registry_prefix).join("package-set.json"),
        sha256: allow_core::sha256_v1_bytes(b"{}"),
        value: json!({}),
        binding_notes: vec![],
    };
    let archives = super::ArchiveSet::collect(&[package_set], &rows)?;
    let (custody, retained) =
        super::diagnostic_inventory(subject, &rows, archives, b"freeze receipt", members)?;
    if retained.len() != 19 || custody.items.len() != retained.len() {
        return Err(
            "expected ten archives, one receipt, the registry input and seven assets".into(),
        );
    }
    let registry = format!("{registry_prefix}preflight.json");
    let mut expected = vec![(
        "evidence:registry-observation",
        registry.as_str(),
        "Evidence:registry-observation",
    )];
    expected.extend(
        allow_report::RELEASE_OPERATION_ASSET_SELECTION
            .into_iter()
            .map(|(id, path)| {
                if id == "release-manifest" {
                    ("release-manifest-v2", path, "ReleaseManifest")
                } else {
                    (id, path, "ReleaseAsset")
                }
            }),
    );
    let names = rows
        .iter()
        .filter(|row| row.role == FinalEvidencePackageRoleV1::UploadCandidate)
        .map(|row| {
            (
                row.package_name.as_str(),
                format!(
                    "{registry_prefix}packages/{}-{}.crate",
                    row.package_name, row.version
                ),
            )
        })
        .collect::<Vec<_>>();
    expected.extend(
        names
            .iter()
            .map(|(id, name)| (*id, name.as_str(), "PackageArchive")),
    );
    expected.push((
        "final-freeze-receipt",
        "final-freeze.receipt.json",
        "FreezeReceipt",
    ));
    for (id, name, role) in expected {
        let raw = if role == "FreezeReceipt" {
            b"freeze receipt".to_vec()
        } else {
            std::fs::read(root.join(name))?
        };
        let digest = allow_core::sha256_v1_bytes(&raw);
        let item = custody
            .items
            .iter()
            .find(|item| item.artifact_id == id)
            .ok_or(id)?;
        let copy = retained
            .iter()
            .find(|item| item.artifact_id == id)
            .ok_or(id)?;
        if item.role != role
            || copy.role != role
            || copy.bytes != allow_report::RetainedArtifactBytesV1::new(raw.clone())
            || copy.declared_sha256 != digest
            || item.readback_verified
            || item.readback_sha256.is_some()
            || !item.storage_locator.is_empty()
            || !item.retention_expiry_utc.is_empty()
            || !matches!(item.files.as_slice(), [one] if one.sha256 == digest
                    && one.size_bytes == raw.len() as u64 && one.path == name)
        {
            return Err(
                format!("local inventory changed {id} or claimed provider readback").into(),
            );
        }
    }
    Ok(())
}

fn prepared_manifest_inputs(
    root: &Path,
    registry_dir: &Path,
    subject: &SubjectIdentity,
) -> Result<
    (
        FinalRegistryPreflightInputV1,
        Vec<FinalEvidencePackageSubjectV1>,
    ),
    Box<dyn Error>,
> {
    let (mut input, rows, _) = fixture(subject, None)?;
    std::fs::create_dir(registry_dir.join("packages"))?;
    for row in &mut input.candidate.rows {
        if row.product_family == PackageCandidateFamilyV2::Shared01 {
            // The VCS rebuild is diagnostic for a shared namespace row.
            row.crate_digest = Some(digest(b"later rebuild"));
        } else {
            let path = registry_dir.join("packages").join(format!(
                "{}-{}.crate",
                row.cargo_package_name, row.cargo_package_version
            ));
            std::fs::write(path, row.cargo_package_name.as_bytes())?;
            row.crate_size_bytes = Some(row.cargo_package_name.len() as u64);
        }
    }
    rebind(&mut input)?;
    let archive = "cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz";
    let archive_digest = digest(b"linux fixture");
    let executable_digest = digest(b"executable fixture");
    std::fs::write(root.join(archive), b"linux fixture")?;
    std::fs::write(
        root.join(format!("{archive}.sha256")),
        format!(
            "{}  {archive}\n",
            archive_digest.trim_start_matches("sha256:")
        ),
    )?;
    std::fs::write(
        root.join(format!("{archive}.executable.sha256")),
        format!(
            "{}  cargo-allow\n",
            executable_digest.trim_start_matches("sha256:")
        ),
    )?;
    let mut document = json!({
        "schema_id": "cargo-allow.release-binary-package.v1", "schema_version": 1,
        "result": "packaged", "archive_format": "tar.gz",
        "claim_boundary": "Bytes were built and packaged for one exact Linux target; attestation, clean-install proof, and publication are not claimed.",
        "version": subject.version, "target_triple": "x86_64-unknown-linux-gnu",
        "archive_name": archive, "archive_sha256": archive_digest,
        "executable_name": "cargo-allow", "executable_sha256": executable_digest,
        "tag": subject.tag, "commit": subject.commit, "tree": subject.tree,
    });
    std::fs::write(
        root.join("release-binary.receipt.json"),
        serde_json::to_vec(&document)?,
    )?;
    let document = document
        .as_object_mut()
        .ok_or("package document is not an object")?;
    document.remove("archive_format");
    document.insert(
        "schema_id".to_owned(),
        json!("cargo-allow.release-binary-install.v1"),
    );
    document.insert("result".to_owned(), json!("pass"));
    document.insert(
        "clean_install_commands".to_owned(),
        json!([
            "cargo-allow --version",
            "cargo-allow doctor",
            "cargo-allow audit",
            "cargo-allow init --root .",
            "cargo-allow check --mode no-new",
            "cargo-allow --help"
        ]),
    );
    document.insert("attestation_verified".to_owned(), json!(false));
    document.insert("claim_boundary".to_owned(), json!(
        "The archive checksum, envelope, executable version, and clean-repository command surface passed; GitHub attestation and publication are not claimed."
    ));
    std::fs::write(
        root.join("release-binary-install.receipt.json"),
        serde_json::to_vec(&document)?,
    )?;
    Ok((input, rows))
}

fn rebind(input: &mut FinalRegistryPreflightInputV1) -> TestResult {
    let (candidate, denominator) =
        final_registry_bindings_v1(&input.candidate, &input.shared_authorities)?;
    input.current_context.candidate_digest = candidate;
    input.current_context.denominator_digest = denominator;
    input.observed_context = input.current_context.clone();
    Ok(())
}

#[test]
fn prepared_manifest_replays_selected_archives_and_pre_attestation_install() -> TestResult {
    check_snapshot_layout("", "")
}

#[test]
fn prepared_manifest_preserves_nested_registry_and_package_paths() -> TestResult {
    check_snapshot_layout("snapshot", "observations/")
}

#[test]
fn prepared_manifest_preserves_default_output_layout() -> TestResult {
    check_snapshot_layout("target/cargo-allow", "")?;
    check_snapshot_layout("target/cargo-allow", "observations/")
}

fn check_snapshot_layout(directory: &str, registry_prefix: &str) -> TestResult {
    use super::super::release_manifest_command::{ReleaseManifestArgs, cmd_release_manifest};
    use allow_report::FinalFreezeManifestResultV1::{Exact, Failed};
    use clap::Parser;
    let subject = super::tests::subject();
    let repo = super::compose_fixture_tests::committed_subject_fixture()?;
    let root = repo.join(directory);
    let registry_dir = root.join(registry_prefix);
    std::fs::create_dir_all(&registry_dir)?;
    let (input, rows) = prepared_manifest_inputs(&root, &registry_dir, &subject)?;
    let registry_name = format!("{registry_prefix}preflight.json");
    let registry = root.join(&registry_name);
    let path = root.join("release-manifest-v2.json");
    let result = root.join("result.json");
    let registry_bytes = serde_json::to_vec(&input)?;
    std::fs::write(&registry, &registry_bytes)?;
    let args = ReleaseManifestArgs::try_parse_from([
        "release-manifest",
        "--repository",
        super::REPOSITORY,
        "--version",
        &subject.version,
        "--tag",
        &subject.tag,
        "--commit",
        &subject.commit,
        "--tree",
        &subject.tree,
        "--auth-source",
        "crates_io_api_token",
        "--workflow-run-id",
        "816",
        "--workflow-attempt",
        "2",
        "--registry-observation",
        registry.to_str().ok_or("registry path")?,
        "--output",
        path.to_str().ok_or("manifest path")?,
        "--result-out",
        result.to_str().ok_or("receipt path")?,
        "--require-result",
        "incomplete_pre_publication",
    ])?;
    // An ordinary JSON map keeps the last value and hides the conflicting
    // first one. Reject the input before reserving any of the seven files.
    for (file, earlier) in [
        ("release-binary.receipt.json", r#""commit":"wrong""#),
        ("release-binary-install.receipt.json", r#""result":"fail""#),
        (
            "release-binary-install.receipt.json",
            r#""attestati\u006fn_verified":true"#,
        ),
        (registry_name.as_str(), r#""evaluated_at_unix_seconds":1"#),
    ] {
        let target = root.join(file);
        let original = std::fs::read_to_string(&target)?;
        let conflicting = original.replacen('{', &format!("{{{earlier},"), 1);
        std::fs::write(&target, conflicting)?;
        let outcome = cmd_release_manifest(&args);
        std::fs::write(&target, original)?;
        if !outcome.is_err_and(|error| error.to_string().contains("duplicate JSON object key"))
            || path.exists()
            || path.with_extension("sha256").exists()
            || result.exists()
        {
            return Err(format!("ambiguous {file} reached snapshot generation").into());
        }
    }
    cmd_release_manifest(&args)?;
    let bytes = std::fs::read(&path)?;
    let envelope: allow_report::ReleaseManifestEnvelopeV2 = serde_json::from_slice(&bytes)?;
    if envelope.payload.package_rows.len() != 13
        || envelope
            .payload
            .package_rows
            .iter()
            .filter(|row| row.registry_checksum.is_some())
            .count()
            != 3
        || envelope.payload.consumed_evidence.len() != 16
        || envelope.authorization_reference.is_some()
        || envelope.payload.candidate_digest.as_ref()
            != Some(&input.current_context.candidate_digest)
    {
        return Err("selected snapshot did not preserve its prepublication identity".into());
    }
    let selected = |subject: &SubjectIdentity,
                    packages: &[FinalEvidencePackageSubjectV1],
                    registry: &[u8]|
     -> Result<_, Box<dyn Error>> {
        let bytes = std::fs::read(&path)?;
        let mut inputs = [
            EvidenceInput {
                role: FreezeEvidenceRole::RegistryObservation,
                path: root.join(&registry_name),
                sha256: allow_core::sha256_v1_bytes(registry),
                value: serde_json::from_slice(registry)?,
                binding_notes: vec![],
            },
            EvidenceInput {
                role: FreezeEvidenceRole::ReleaseManifest,
                path: path.clone(),
                sha256: allow_core::sha256_v1_bytes(&bytes),
                value: serde_json::from_slice(&bytes)?,
                binding_notes: vec![],
            },
        ];
        let (binding, retained) = super::manifest_binding(&mut inputs, subject, packages)?;
        if !retained
            .iter()
            .any(|member| member.id == "release-manifest-v2" && member.bytes == bytes)
            || binding.payload_sha256 != allow_core::sha256_v1_bytes(&bytes)
        {
            return Err("retention or the raw envelope checksum changed".into());
        }
        if binding.result == Exact {
            verify_local_snapshot(&root, registry_prefix, subject, packages, retained)?;
        } else if retained.len() != 1 {
            return Err("a rejected snapshot retained unverified companions".into());
        }
        Ok(binding.result)
    };
    let disposition = || selected(&subject, &rows, &registry_bytes);
    if disposition()? != Exact {
        return Err("valid prepublication envelope lost its exact byte binding".into());
    }
    if !directory.is_empty() {
        // Remove the original checkout location before opening the moved
        // bundle. No input can be recovered from the old directory.
        let relocated = repo.join("retained bundle");
        std::fs::rename(&root, &relocated)?;
        let moved = relocated.join("release-manifest-v2.json");
        let (replayed, originals) = super::super::release_manifest_command::replay_selected(
            &moved,
            &std::fs::read(&moved)?,
        )?;
        if replayed != envelope
            || originals.len() != 17
            || !originals.contains_key(&registry_name)
            || !originals.contains_key(&format!("{registry_prefix}packages/allow-core-0.2.0.crate"))
        {
            return Err("moved snapshot lost its bundle-relative inputs".into());
        }
        std::fs::rename(relocated, &root)?;
    }
    // This path is operator-selected and can be outside the bundle. A
    // missing or stale diagnostic cannot change the derived verdict.
    let diagnostic = std::fs::read(&result)?;
    std::fs::rename(&result, root.join("operator-diagnostic.json"))?;
    if disposition()? != Exact {
        return Err("snapshot depended on a separate command result".into());
    }
    std::fs::write(&result, br#"{"result":"complete"}"#)?;
    if disposition()? != Exact {
        return Err("unrelated diagnostic changed the snapshot".into());
    }
    std::fs::write(&result, diagnostic)?;
    let validate = ReleaseManifestArgs::try_parse_from([
        "release-manifest",
        "--manifest",
        path.to_str().ok_or("manifest path")?,
        "--result-out",
        result.to_str().ok_or("receipt path")?,
        "--require-result",
        "incomplete_pre_publication",
    ])?;
    cmd_release_manifest(&validate)?;
    let sum = path.with_extension("sha256");
    let original = std::fs::read(&sum)?;
    let mut forged = envelope.clone();
    forged.generated_at = "2031-07-15T00:00:00Z".to_owned();
    let mut dated = serde_json::to_vec_pretty(&forged)?;
    dated.push(b'\n');
    for (case, altered) in [
        ("metadata", dated),
        ("whitespace", [bytes.as_slice(), b" "].concat()),
    ] {
        let hex = digest(&altered);
        std::fs::write(&path, &altered)?;
        std::fs::write(
            &sum,
            format!(
                "{}  release-manifest-v2.json\n",
                hex.trim_start_matches("sha256:")
            ),
        )?;
        if disposition()? != Failed || cmd_release_manifest(&validate).is_ok() {
            return Err(format!("accepted {case} drift with a recomputed sidecar").into());
        }
    }
    std::fs::write(&path, &bytes)?;
    std::fs::remove_file(&sum)?;
    if disposition()? != Failed || cmd_release_manifest(&validate).is_ok() {
        return Err("selected manifest validated without its sidecar".into());
    }
    std::fs::write(&sum, &original)?;
    cmd_release_manifest(&validate)?;
    let prior = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    for target in [&path, &sum] {
        std::fs::File::options()
            .write(true)
            .open(target)?
            .set_modified(prior)?;
    }
    cmd_release_manifest(&args)?;
    if std::fs::read(&path)? != bytes
        || std::fs::read(&sum)? != original
        || std::fs::metadata(&path)?.modified()? != prior
        || std::fs::metadata(&sum)?.modified()? != prior
        || envelope.generated_at != "1970-01-01T00:01:50Z"
    {
        return Err("an identical retry must verify the original pair in place".into());
    }
    let saved_result = std::fs::read(&result)?;
    for (target, restored) in [(&path, &bytes), (&sum, &original)] {
        std::fs::write(target, b"previous review")?;
        if cmd_release_manifest(&args).is_ok() || std::fs::read(target)? != b"previous review" {
            return Err("existing snapshot member was silently replaced".into());
        }
        std::fs::remove_file(target)?;
        if cmd_release_manifest(&args).is_ok() || target.try_exists()? {
            return Err("partial snapshot was silently completed".into());
        }
        std::fs::write(target, restored)?;
        if std::fs::read(&path)? != bytes
            || std::fs::read(&sum)? != original
            || std::fs::read(&result)? != saved_result
        {
            return Err("refusal changed an earlier output".into());
        }
    }
    let mut foreign = super::tests::subject();
    foreign.tree = "b".repeat(40);
    let mut wrong = rows.clone();
    wrong.first_mut().ok_or("upload")?.expected_digest = digest(b"other");
    if selected(&foreign, &rows, &registry_bytes)? != Failed
        || selected(&subject, &wrong, &registry_bytes)? != Failed
        || selected(&subject, &rows, b"{}")? != Failed
    {
        return Err("detached source, package or registry evidence was accepted".into());
    }
    let archive = format!("{registry_prefix}packages/allow-core-0.2.0.crate");
    for name in [
        archive.as_str(),
        "release-binary.receipt.json",
        "release-binary-install.receipt.json",
        "release-manifest-v2.sha256",
        "release-manifest-v2.json",
    ] {
        let file = root.join(name);
        let saved = std::fs::read(&file)?;
        std::fs::write(&file, [saved.as_slice(), b" "].concat())?;
        if disposition()? != Failed {
            return Err(format!("raw drift in {name} was accepted").into());
        }
        std::fs::write(file, saved)?;
    }
    let install = root.join("release-binary-install.receipt.json");
    let saved = std::fs::read(&install)?;
    let mut rewrite: Json = serde_json::from_slice(&saved)?;
    *rewrite
        .get_mut("attestation_verified")
        .ok_or("missing attestation field")? = json!(true);
    std::fs::write(&install, serde_json::to_vec(&rewrite)?)?;
    if disposition()? != Failed || cmd_release_manifest(&args).is_ok() {
        return Err("post-attestation rewrite passed as an original input".into());
    }
    std::fs::write(&install, saved)?;
    for case in [
        "size",
        "wrong shared authority",
        "foreign commit",
        "already published",
    ] {
        let mut bad = input.clone();
        match case {
            "size" => {
                bad.candidate
                    .rows
                    .first_mut()
                    .ok_or("missing row")?
                    .crate_size_bytes = Some(99)
            }
            "wrong shared authority" => {
                bad.shared_authorities
                    .first_mut()
                    .ok_or("missing shared authority")?
                    .expected_checksum = digest(b"foreign")
            }
            "foreign commit" => bad.candidate.repository_commit = "a".repeat(40),
            _ => {
                bad.observations
                    .first_mut()
                    .ok_or("missing observation")?
                    .version = FinalRegistryVersionResponseV1::Found {
                    checksum: digest(b"allow-core"),
                    yanked: false,
                }
            }
        }
        rebind(&mut bad)?;
        std::fs::write(&registry, serde_json::to_vec(&bad)?)?;
        if cmd_release_manifest(&args).is_ok() || std::fs::read(&path)? != bytes {
            return Err(format!("producer did not refuse {case} before writing").into());
        }
    }
    std::fs::write(&registry, &registry_bytes)?;
    std::fs::remove_file(registry_dir.join("packages/cargo-allow-0.2.0.crate"))?;
    if disposition()? != Failed || cmd_release_manifest(&args).is_ok() {
        return Err("missing candidate archive did not block generation and freeze".into());
    }
    std::fs::remove_dir_all(repo)?;
    Ok(())
}
