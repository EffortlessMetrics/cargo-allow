//! Reuse the archived V1 transport fixtures. Only the installed-core
//! walkthrough can qualify here. No fixture is evidence of an external pilot.

use super::*;
use serde_json::{Value, json};

const INPUT: &str = "evidence:experience-input";
const OUTPUT: &str = "evidence:release-experience";
const JOURNEY: &str = "experience:exact-candidate";
const GUIDE: &str = "experience:docs:installed-core";

fn field<'a>(value: &'a Value, pointer: &str) -> ExperienceResult<&'a Value> {
    value
        .pointer(pointer)
        .ok_or_else(|| format!("missing {pointer}").into())
}

fn value(b: &OriginalBundle, id: &str) -> ExperienceResult<Value> {
    let (_, member) = b.readback.member(id)?.ok_or("missing fixture")?;
    Ok(serde_json::from_slice(&member.bytes)?)
}

fn save(b: &mut OriginalBundle, id: &str, data: &Value) -> ExperienceResult<String> {
    let role = match id {
        INPUT => "Evidence:experience-input",
        OUTPUT => "Evidence:release-experience",
        _ => "ExperienceReference",
    };
    b.put(id, role, serde_json::to_vec(data)?)
}

fn bind(b: &mut OriginalBundle, input: &Value) -> ExperienceResult {
    let digest = save(b, INPUT, input)?;
    let receipt = json!({
        "schema_id": "cargo-allow.release-experience.v2", "schema_version": 2,
        "scope": "installed_core_0_2", "result": "complete",
        "repository_commit": b.subject.commit, "repository_tree": b.subject.tree,
        "input_digest": digest, "limitations": [
            "#2466: external adoption unproven", "#3151: exhaustive installed examples unproven"
        ],
    });
    save(b, OUTPUT, &receipt)?;
    Ok(())
}

fn installed() -> ExperienceResult<OriginalBundle> {
    let mut b = bundle()?;
    let artifact = b.readback.artifacts.first_mut().ok_or("missing artifact")?;
    artifact.members.retain(|item| {
        matches!(
            item.logical_id.as_str(),
            "experience:package-candidate" | "experience:isolated-install" | JOURNEY
        )
    });
    artifact.transfer.provider_artifact_name = "installed-core-experience".to_string();
    artifact.transfer.producer.workflow_path = ".github/workflows/ci.yml".to_string();
    artifact.expected_producer = artifact.transfer.producer.clone();
    let oracle: Value = serde_json::from_str(include_str!("installed_core_v2.json"))?;
    let guide =
        include_str!("../../../../docs/how-to/check-installed-candidate.md").replace("\r\n", "\n");
    let doc_digest = b.put(GUIDE, "ExperienceReference", guide.into_bytes())?;
    if field(&oracle, "/documentation_digest")? != &doc_digest {
        return Err(
            "the installed guide changed, review both guide and expected walkthrough".into(),
        );
    }
    let mut journey = value(&b, JOURNEY)?;
    *journey
        .pointer_mut("/journey_steps")
        .ok_or("/journey_steps")? = field(&oracle, "/journey_steps")?.clone();
    *journey
        .pointer_mut("/artifact_schema_results")
        .ok_or("/artifact_schema_results")? = field(&oracle, "/artifact_schema_results")?.clone();
    *journey
        .pointer_mut("/diff_base_identity")
        .ok_or("/diff_base_identity")? = json!("3".repeat(40));
    *journey
        .pointer_mut("/support_matrix_generation")
        .ok_or("/support_matrix_generation")? = json!("1");
    let journey_digest = save(&mut b, JOURNEY, &journey)?;
    let input = json!({
        "schema_id": "cargo-allow.release-experience-input.v2", "schema_version": 2,
        "candidate_digest": b.input.candidate_digest, "install_digest": b.input.install_digest,
        "binary_digest": b.input.binary_digest, "journey_digest": journey_digest,
        "documentation_digest": doc_digest, "commands": field(&oracle,"/commands")?,
    });
    bind(&mut b, &input)?;
    Ok(b)
}

#[test]
fn installed_core_admits_only_the_checked_walkthrough_with_both_limitations() -> ExperienceResult {
    let b = installed()?;
    let admission = b.admission()?;
    if admission.result != State::Complete {
        return Err(format!("expected complete core: {:?}", admission.notes).into());
    }
    if admission.currentness != FinalEvidenceCurrentnessV1::Current {
        return Err("provider fixture should be current".into());
    }
    for id in ["#2466", "#3151"] {
        if !admission.notes.join(" ").contains(id) {
            return Err(format!("missing limitation {id}").into());
        }
    }
    let unchecked = command::experience::reconcile(&b.subject, &b.packages, &b.evidence()?, None);
    if unchecked.result != State::NotProven {
        return Err("walkthrough without provider unexpectedly admitted".into());
    }
    Ok(())
}

#[test]
fn installed_core_rejects_rehashed_transcript_and_identity_substitutions() -> ExperienceResult {
    for case in 0..15 {
        let mut b = installed()?;
        let mut record = value(&b, INPUT)?;
        match case {
            0 => {
                *record
                    .pointer_mut("/commands/6/exit_code")
                    .ok_or("/commands/6/exit_code")? = json!(0)
            }
            1 => {
                *record
                    .pointer_mut("/commands/7/stdout")
                    .ok_or("/commands/7/stdout")? = json!(["{}\n"])
            }
            2 => {
                *record
                    .pointer_mut("/commands/12/stderr")
                    .ok_or("/commands/12/stderr")? = json!([])
            }
            3 => {
                *record
                    .pointer_mut("/commands/2/command")
                    .ok_or("/commands/2/command")? = json!("cargo-allow --version")
            }
            4 => {
                *record
                    .pointer_mut("/commands/4/policy")
                    .ok_or("/commands/4/policy")? = field(&record, "/commands/5/policy")?.clone()
            }
            5 => {
                *record
                    .pointer_mut("/commands/8/source")
                    .ok_or("/commands/8/source")? = field(&record, "/commands/12/source")?.clone()
            }
            6 => {
                *record
                    .pointer_mut("/commands/5/tracked")
                    .ok_or("/commands/5/tracked")? = json!([])
            }
            7 => {
                record
                    .get_mut("commands")
                    .and_then(Value::as_array_mut)
                    .ok_or("commands")?
                    .pop();
            }
            8 => {
                *record
                    .pointer_mut("/binary_digest")
                    .ok_or("/binary_digest")? = json!(digest(b"other binary"))
            }
            9 => {
                *record
                    .pointer_mut("/candidate_digest")
                    .ok_or("/candidate_digest")? = json!(digest(b"other package"))
            }
            10 => {
                *record
                    .pointer_mut("/install_digest")
                    .ok_or("/install_digest")? = json!(digest(b"other installation"))
            }
            11 => {
                *record
                    .pointer_mut("/documentation_digest")
                    .ok_or("/documentation_digest")? =
                    json!(b.put(GUIDE, "ExperienceReference", b"changed guide".to_vec())?)
            }
            12 => {
                b.put(GUIDE, "ExperienceReference", b"foreign guide".to_vec())?;
            }
            13 => {
                record
                    .pointer_mut("/commands/3")
                    .and_then(Value::as_object_mut)
                    .ok_or("command")?
                    .insert("simulated".to_string(), json!(true));
            }
            _ => {
                record
                    .pointer_mut("/commands/0")
                    .and_then(Value::as_object_mut)
                    .ok_or("command")?
                    .remove("policy");
            }
        }
        bind(&mut b, &record)?;
        if b.admission()?.result == State::Complete {
            return Err(format!("accepted changed record, case {case}").into());
        }
    }
    Ok(())
}

#[test]
fn installed_core_rejects_different_scope_provider_and_missing_originals() -> ExperienceResult {
    for case in 0..13 {
        let mut b = installed()?;
        let mut receipt = value(&b, OUTPUT)?;
        match case {
            0 => *receipt.pointer_mut("/limitations").ok_or("/limitations")? = json!([]),
            1 => *receipt.pointer_mut("/scope").ok_or("/scope")? = json!("all_examples"),
            2 => *receipt.pointer_mut("/result").ok_or("/result")? = json!("skipped"),
            3 => {
                *receipt
                    .pointer_mut("/input_digest")
                    .ok_or("/input_digest")? = json!(digest(b"other input"))
            }
            4 => {
                *receipt
                    .pointer_mut("/repository_tree")
                    .ok_or("/repository_tree")? = json!("f".repeat(40))
            }
            5 => {
                *receipt
                    .pointer_mut("/repository_commit")
                    .ok_or("/repository_commit")? = json!("e".repeat(40))
            }
            6 => {
                *receipt.pointer_mut("/schema_id").ok_or("/schema_id")? =
                    json!("cargo-allow.release-experience.v1")
            }
            7 => b.subject.channel = "pilot".to_string(),
            8 => {
                let a = b.readback.artifacts.first_mut().ok_or("missing artifact")?;
                a.transfer.producer.git_ref = "refs/pull/1/merge".to_string();
                a.expected_producer = a.transfer.producer.clone();
            }
            9 => b
                .readback
                .artifacts
                .first_mut()
                .ok_or("missing artifact")?
                .members
                .retain(|member| member.logical_id != GUIDE),
            10 => {
                b.put(
                    "evidence:command-case-admission",
                    "Evidence:command-case-admission",
                    b"{}".to_vec(),
                )?;
            }
            11 => {
                b.put(GUIDE, "EvidenceGraph", b"wrong role".to_vec())?;
            }
            _ => {
                receipt
                    .as_object_mut()
                    .ok_or("receipt")?
                    .insert("external_adoption".to_string(), json!(true));
            }
        }
        save(&mut b, OUTPUT, &receipt)?;
        if b.admission()?.result == State::Complete {
            return Err(format!("accepted changed record, case {case}").into());
        }
    }
    Ok(())
}

#[test]
fn installed_core_replays_exact_lifecycle_and_compared_revision() -> ExperienceResult {
    for case in 0..7 {
        let mut b = installed()?;
        let mut journey = value(&b, JOURNEY)?;
        match case {
            0 => {
                *journey
                    .pointer_mut("/journey_steps")
                    .ok_or("/journey_steps")? = json!([{"id":"version","exit_code":0}])
            }
            1 => {
                *journey
                    .pointer_mut("/journey_steps/8/id")
                    .ok_or("/journey_steps/8/id")? = json!("version")
            }
            2 => {
                *journey
                    .pointer_mut("/artifact_schema_results")
                    .ok_or("/artifact_schema_results")? = json!([])
            }
            3 => {
                *journey
                    .pointer_mut("/scanner_completeness")
                    .ok_or("/scanner_completeness")? = json!("partial")
            }
            4 => {
                *journey
                    .pointer_mut("/diff_base_identity")
                    .ok_or("/diff_base_identity")? = json!("baseline-commit")
            }
            5 => {
                *journey
                    .pointer_mut("/diff_base_identity")
                    .ok_or("/diff_base_identity")? = json!("0".repeat(40))
            }
            _ => {
                *journey
                    .pointer_mut("/support_matrix_generation")
                    .ok_or("/support_matrix_generation")? = json!("stale")
            }
        }
        let mut record = value(&b, INPUT)?;
        *record
            .pointer_mut("/journey_digest")
            .ok_or("/journey_digest")? = json!(save(&mut b, JOURNEY, &journey)?);
        bind(&mut b, &record)?;
        if b.admission()?.result == State::Complete {
            return Err(format!("accepted changed record, case {case}").into());
        }
    }
    Ok(())
}
