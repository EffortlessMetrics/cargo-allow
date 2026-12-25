//! Admission for the narrower installed-core scope selected for 0.2 (#2501).
//! Never reinterpret a V1 pilot claim as a successful V2 walkthrough.

use super::{
    Admission, EvidenceInput, FinalEvidencePackageSubjectV1, FreezeEvidenceRole,
    InstalledReferences, ReadbackInput, State, SubjectIdentity, bind_installed, original,
    reference, rust_floor_satisfied, rust_floor_token, rust_toolchain_version, same_digest,
};
use allow_report::{ExactCandidateJourneyStepV2, TrustClassV1};
use serde::Deserialize;

const INPUT: &str = "cargo-allow.release-experience-input.v2";
const RECEIPT: &str = "cargo-allow.release-experience.v2";
const LIMITATIONS: [&str; 2] = [
    "#2466: external adoption unproven",
    "#3151: exhaustive installed examples unproven",
];
pub(super) const CLAIM: &str = "Installed 0.2 core, Linux GNU x86_64. 15 lifecycle steps and 15 documented commands. #2466: external adoption unproven. #3151: exhaustive installed examples unproven.";

#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Observation {
    command: String,
    exit_code: i32,
    stdout: Vec<String>,
    stderr: Vec<String>,
    source: String,
    policy: String,
    tracked: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Oracle {
    documentation_digest: String,
    journey_steps: Vec<ExactCandidateJourneyStepV2>,
    artifact_schema_results: Vec<String>,
    commands: Vec<Observation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Original {
    schema_id: String,
    schema_version: u32,
    candidate_digest: String,
    install_digest: String,
    journey_digest: String,
    binary_digest: String,
    documentation_digest: String,
    commands: Vec<Observation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    schema_id: String,
    schema_version: u32,
    scope: String,
    result: String,
    repository_commit: String,
    repository_tree: String,
    input_digest: String,
    limitations: Vec<String>,
}

pub(super) fn selected(evidence: &[EvidenceInput]) -> bool {
    evidence.iter().any(|item| {
        matches!(
            item.role,
            FreezeEvidenceRole::ReleaseExperienceInput | FreezeEvidenceRole::ReleaseExperience
        ) && matches!(
            item.value
                .get("schema_id")
                .and_then(serde_json::Value::as_str),
            Some(INPUT | RECEIPT)
        )
    })
}

fn require_one_producer(readback: &ReadbackInput) -> Result<(), Admission> {
    let ids = [
        "evidence:experience-input",
        "evidence:release-experience",
        "experience:package-candidate",
        "experience:isolated-install",
        "experience:exact-candidate",
        "experience:docs:installed-core",
    ];
    let mut first = None;
    for id in ids {
        let transfer = readback
            .experience_transfer(id)
            .map_err(|error| Admission::issue(State::InstrumentFailure, error.to_string()))?
            .ok_or_else(|| Admission::issue(State::Incomplete, format!("missing original {id}")))?;
        // Readback already checked the producer, source, interval, successful
        // transfer and member hashes. Bind every original to one object.
        if transfer.provider_artifact_name != "installed-core-experience"
            || transfer.trust_class != TrustClassV1::ManualDispatch
            || transfer.producer.workflow_path != ".github/workflows/ci.yml"
            || transfer.producer.git_ref != "refs/heads/main"
            || transfer.files.len() != ids.len()
            || first
                .replace(&transfer.stable_artifact_id)
                .is_some_and(|prior| prior != &transfer.stable_artifact_id)
        {
            return Err(Admission::issue(
                State::Mismatch,
                "installed core requires one six-member artifact from a checked CI dispatch on main",
            ));
        }
    }
    Ok(())
}

pub(super) fn reconcile(
    subject: &SubjectIdentity,
    selected_packages: &[FinalEvidencePackageSubjectV1],
    evidence: &[EvidenceInput],
    readback: Option<&ReadbackInput>,
) -> Result<(), Admission> {
    let input = original(evidence, FreezeEvidenceRole::ReleaseExperienceInput)?;
    let outcome = original(evidence, FreezeEvidenceRole::ReleaseExperience)?;
    let record: Original = serde_json::from_value(input.value.clone()).map_err(|error| {
        Admission::issue(State::Malformed, format!("installed core input: {error}"))
    })?;
    let receipt: Receipt = serde_json::from_value(outcome.value.clone()).map_err(|error| {
        Admission::issue(State::Malformed, format!("installed core receipt: {error}"))
    })?;
    if record.schema_id != INPUT
        || record.schema_version != 2
        || receipt.schema_id != RECEIPT
        || receipt.schema_version != 2
    {
        return Err(Admission::issue(
            State::Unsupported,
            "installed core requires both V2 originals",
        ));
    }
    if evidence.iter().any(|item| {
        matches!(
            item.role,
            FreezeEvidenceRole::CommandCaseAdmission | FreezeEvidenceRole::CommandCaseContext
        )
    }) {
        return Err(Admission::issue(
            State::Mismatch,
            "keep broader #3149 command-case evidence separate from the installed-core claim",
        ));
    }
    if subject.version != "0.2.0"
        || subject.tag != "v0.2.0"
        || subject.channel != "stable"
        || receipt.scope != "installed_core_0_2"
        || receipt.result != "complete"
        || receipt.repository_commit != subject.commit
        || receipt.repository_tree != subject.tree
        || !same_digest(&receipt.input_digest, &input.sha256)
        || receipt.limitations != LIMITATIONS
    {
        return Err(Admission::issue(
            State::Mismatch,
            "installed core scope, result, source, input digest or limitations differ",
        ));
    }
    // Preserve line endings in every output string. JSON whitespace outside
    // strings is not part of the portable transcript.
    let oracle: Oracle = serde_json::from_str(::std::include_str!("installed_core_v2.json"))
        .map_err(|error| {
            Admission::issue(
                State::InstrumentFailure,
                format!("installed core oracle: {error}"),
            )
        })?;
    if record.documentation_digest != oracle.documentation_digest
        || record.commands.len() != 15
        || record.commands != oracle.commands
    {
        return Err(Admission::issue(
            State::Mismatch,
            "installed guide, commands, output, exits or file state differ from the reviewed walkthrough",
        ));
    }
    let readback = readback.ok_or_else(|| {
        Admission::issue(
            State::NotProven,
            "installed core requires checked provider readback",
        )
    })?;
    require_one_producer(readback)?;
    reference(
        readback,
        "experience:docs:installed-core",
        &record.documentation_digest,
    )?;
    let journey = bind_installed(
        subject,
        selected_packages,
        InstalledReferences {
            candidate_digest: &record.candidate_digest,
            install_digest: &record.install_digest,
            journey_digest: &record.journey_digest,
            binary_digest: &record.binary_digest,
            support_matrix_generation: "1",
        },
        readback,
    )?;
    let toolchain = rust_floor_token(env!("CARGO_PKG_RUST_VERSION"))
        .zip(rust_toolchain_version(&journey.toolchain))
        .is_some_and(|(floor, used)| rust_floor_satisfied(&floor, &used));
    if journey.platform != "x86_64-unknown-linux-gnu"
        || !toolchain
        || journey.journey_steps.len() != 15
        || journey.journey_steps != oracle.journey_steps
        || journey.artifact_schema_results != oracle.artifact_schema_results
        || journey.scanner_completeness != "complete"
        || journey.diff_base_identity.len() != 40
        || !journey
            .diff_base_identity
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || journey.diff_base_identity.bytes().all(|b| b == b'0')
    {
        return Err(Admission::issue(
            State::Mismatch,
            "installed lifecycle, platform, Rust floor, scanner, schemas or diff base differ",
        ));
    }
    Ok(())
}
