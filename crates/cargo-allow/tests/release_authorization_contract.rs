use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use ReleaseAuthorizationConsumptionV1 as Consumption;
use ReleaseAuthorizationResultV1 as State;
use allow_report::{
    CargoAllowReleaseAuthorizationV1, RELEASE_AUTHORIZATION_AUTH_CLASS,
    RELEASE_AUTHORIZATION_FINAL_OPERATION, RELEASE_AUTHORIZATION_FINAL_TAG,
    RELEASE_AUTHORIZATION_FINAL_VERSION, RELEASE_AUTHORIZATION_SCHEMA_ID,
    RELEASE_AUTHORIZATION_SCHEMA_VERSION, RELEASE_AUTHORIZATION_SELECTION,
    RELEASE_AUTHORIZATION_STABLE_CHANNEL, ReleaseAuthorizationAuthorityKindV1,
    ReleaseAuthorizationAuthorityV1, ReleaseAuthorizationConsumptionV1,
    ReleaseAuthorizationEvidenceV1, ReleaseAuthorizationFreezeV1, ReleaseAuthorizationInputV1,
    ReleaseAuthorizationOperationV1, ReleaseAuthorizationPackageRowV1,
    ReleaseAuthorizationResultV1, ReleaseAuthorizationSharedRowV1,
    ReleaseAuthorizationSourceKindV1, ReleaseAuthorizationSourceV1,
    compile_release_authorization_v1, release_authorization_denominator_binding_v1,
    render_release_authorization_v1, transition_authorization_consumption,
};

const EXPECTED_CONTEXT_SCHEMA_ID: &str = "cargo-allow.release-authorization-expected-context.v1";
const REPOSITORY: &str = "EffortlessMetrics/cargo-allow";
const EXACT_STATEMENT: &str = "Authorize publish_cargo_allow_final_0_2_0 for v0.2.0.";

fn digest(n: u64) -> String {
    format!("sha256:{n:064x}")
}

fn require(ok: bool, message: impl Into<String>) -> Result<(), Box<dyn Error>> {
    if ok {
        Ok(())
    } else {
        Err(io::Error::other(message.into()).into())
    }
}

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates_dir = manifest_dir
        .parent()
        .ok_or_else(|| io::Error::other("cargo-allow manifest has no crates parent"))?;
    let root = crates_dir
        .parent()
        .ok_or_else(|| io::Error::other("cargo-allow crates directory has no repository parent"))?;
    Ok(root.to_path_buf())
}

fn decision() -> Result<ReleaseAuthorizationInputV1, Box<dyn Error>> {
    let mut packages = Vec::new();
    let mut shared = Vec::new();
    for (index, (logical, package, version, is_shared)) in
        RELEASE_AUTHORIZATION_SELECTION.into_iter().enumerate()
    {
        if is_shared {
            shared.push(ReleaseAuthorizationSharedRowV1 {
                logical_id: logical.to_string(),
                package_name: package.to_string(),
                package_version: version.to_string(),
                expected_checksum: digest(20 + index as u64),
                authority_digest: digest(40 + index as u64),
            });
        } else {
            packages.push(ReleaseAuthorizationPackageRowV1 {
                logical_id: logical.to_string(),
                package_name: package.to_string(),
                package_version: version.to_string(),
                package_digest: digest(10 + index as u64),
                package_size_bytes: 10_000 + index as u64,
            });
        }
    }
    let mut document = ReleaseAuthorizationInputV1 {
        schema_id: RELEASE_AUTHORIZATION_SCHEMA_ID.to_string(),
        schema_version: RELEASE_AUTHORIZATION_SCHEMA_VERSION,
        operation: ReleaseAuthorizationOperationV1 {
            name: RELEASE_AUTHORIZATION_FINAL_OPERATION.to_string(),
            version: RELEASE_AUTHORIZATION_FINAL_VERSION.to_string(),
            tag: RELEASE_AUTHORIZATION_FINAL_TAG.to_string(),
            channel: RELEASE_AUTHORIZATION_STABLE_CHANNEL.to_string(),
            github_prerelease: false,
            authority_kind: ReleaseAuthorizationAuthorityKindV1::Clean,
        },
        freeze: ReleaseAuthorizationFreezeV1 {
            receipt_digest: digest(1),
            candidate_digest: digest(2),
            denominator_digest: String::new(),
            commit: "a".repeat(40),
            tree: "b".repeat(40),
            lock_digest: digest(4),
            topology_id: "CARGO-ALLOW-PKG-TOPOLOGY-V2-0001".to_string(),
            packages,
            shared_prerequisites: shared,
        },
        evidence: ReleaseAuthorizationEvidenceV1 {
            package_docs_digest: digest(30),
            preflight_result:
                allow_report::FinalRegistryPreflightResultV1::CompleteWithResidualAuthorityRisk,
            preflight_evaluated_at_unix_seconds: 100,
            preflight_maximum_age_seconds: 30,
            support_digest: digest(31),
            manifest_digest: digest(32),
            rehearsal_complete_except_authorization: true,
            rehearsal_digest: digest(33),
            source_controls_digest: digest(34),
            live_controls_digest: digest(35),
            workflow_digest: digest(36),
            action_inventory_digest: digest(37),
            observed_context_digest: digest(38),
            current_context_digest: digest(38),
        },
        authority: ReleaseAuthorizationAuthorityV1 {
            selected_auth_class: RELEASE_AUTHORIZATION_AUTH_CLASS.to_string(),
            maintainer_actor: "release-operator".to_string(),
            maintainer_role: "release-maintainer".to_string(),
            source: ReleaseAuthorizationSourceV1 {
                kind: ReleaseAuthorizationSourceKindV1::IssueComment,
                repository: REPOSITORY.to_string(),
                reference: "issue:2502#comment:1".to_string(),
                author: "release-operator".to_string(),
                body_digest: digest(60),
                statement: EXACT_STATEMENT.to_string(),
            },
            created_at_unix_seconds: 90,
            expires_at_unix_seconds: 200,
            one_run_scope: true,
            nonce: "nonce-0-2-0-0001".to_string(),
        },
    };
    document.freeze.denominator_digest =
        release_authorization_denominator_binding_v1(&document.freeze)?;
    Ok(document)
}

fn expected_context(document: &ReleaseAuthorizationInputV1) -> serde_json::Value {
    serde_json::json!({
        "schema_id": EXPECTED_CONTEXT_SCHEMA_ID,
        "schema_version": 1,
        "repository": REPOSITORY,
        "freeze": document.freeze.clone(),
        "evidence": document.evidence.clone(),
        "secret_availability": {
            "redacted": true,
            "state": "unknown"
        },
        "use_observation": {
            "state": "available",
            "consumed_nonces": []
        },
        "frozen_file_digests": [digest(70), digest(71)],
        "evaluated_at_unix_seconds": 110
    })
}

fn receipt(
    document: &ReleaseAuthorizationInputV1,
    context: &serde_json::Value,
) -> Result<CargoAllowReleaseAuthorizationV1, Box<dyn Error>> {
    Ok(compile_release_authorization_v1(
        document,
        &serde_json::to_vec(context)?,
    ))
}

#[test]
fn exact_decision_compiles_against_external_context() -> Result<(), Box<dyn Error>> {
    let document = decision()?;
    let context = expected_context(&document);
    let compiled = receipt(&document, &context)?;
    require(
        compiled.result == State::Complete,
        format!("exact decision must compile: {compiled:?}"),
    )?;
    require(
        !compiled.authorization_digest.is_empty() && !compiled.expected_context_digest.is_empty(),
        "compiled receipt must carry both independent identities",
    )?;
    require(
        compiled
            .claim_boundary
            .contains("independently supplied trusted"),
        "compiled receipt lost its two-sided claim boundary",
    )
}

/// Exercise the real argv and binary without a shell, tag, provider, or token.
/// Pin the argument template before substituting synthetic preflight facts so
/// a workflow edit cannot redirect this test's file reads or writes.
#[test]
fn workflow_authorization_invocation_checks_observed_facts() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    let workflow = fs::read_to_string(root.join(".github/workflows/release.yml"))?;
    let (invocation, _) = workflow
        .split_once("\n  authorize:")
        .and_then(|(_, job)| job.split_once("\n  publish:"))
        .and_then(|(job, _)| {
            job.split_once("compiled=\"$(cargo run -p cargo-allow --locked --quiet -- ")
        })
        .and_then(|(_, command)| command.split_once(")\""))
        .ok_or_else(|| io::Error::other("missing release authorization invocation"))?;
    let argv = invocation
        .split_whitespace()
        .filter(|word| *word != "\\")
        .collect::<Vec<_>>();
    let expected = r#"release-authorization
        --document target/cargo-allow/authorization/authorization.json
        --expected-context target/cargo-allow/authorization/expected-context.json
        --expected-commit "${COMMIT}" --expected-tree "${TREE}"
        --expected-version "${VERSION}" --expected-tag "${TAG}"
        --expected-authorization-digest "${advertised}" --observed-at-unix-seconds "${observed_at}"
        --freeze-receipt target/cargo-allow/authorization/freeze.receipt.json
        --out-receipt target/cargo-allow/authorization.compiled.receipt.json
        --transition-to selected-for-run
        --transition-out target/cargo-allow/authorization.selected.json"#;
    require(
        argv.iter().copied().eq(expected.split_whitespace()),
        format!("review changed authorization arguments: {argv:?}"),
    )?;

    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let scratch =
        std::env::temp_dir().join(format!("authorization-{}-{nonce}", std::process::id()));
    fs::create_dir(&scratch)?;
    let output = scratch.join("target/cargo-allow");
    let bundle = output.join("authorization");
    fs::create_dir_all(&bundle)?;
    let compiled = output.join("authorization.compiled.receipt.json");
    let selected = output.join("authorization.selected.json");
    let freeze = bundle.join("freeze.receipt.json");
    let bytes = b"{\"synthetic\":true}";
    let mut document = decision()?;
    document.freeze.receipt_digest =
        allow_core::sha256_v1_bytes(bytes).replacen("sha256:v1:", "sha256:", 1);
    let context = expected_context(&document);
    fs::write(
        bundle.join("authorization.json"),
        serde_json::to_vec(&document)?,
    )?;
    fs::write(
        bundle.join("expected-context.json"),
        serde_json::to_vec(&context)?,
    )?;
    fs::write(&freeze, bytes)?;
    let tree = "b".repeat(40);
    let digest = receipt(&document, &context)?.authorization_digest;
    let run = |commit: &str, advertised: &str, observed_at: &str| {
        Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(&scratch)
            .env_clear()
            .args(argv.iter().map(|word| match *word {
                r#""${COMMIT}""# => commit,
                r#""${TREE}""# => &tree,
                r#""${VERSION}""# => RELEASE_AUTHORIZATION_FINAL_VERSION,
                r#""${TAG}""# => RELEASE_AUTHORIZATION_FINAL_TAG,
                r#""${advertised}""# => advertised,
                r#""${observed_at}""# => observed_at,
                literal => literal,
            }))
            .output()
    };
    let commit = "a".repeat(40);
    let mismatch = run(&"c".repeat(40), &digest, "115")?;
    require(
        !mismatch.status.success()
            && String::from_utf8_lossy(&mismatch.stderr).contains("differs from observed")
            && !compiled.exists()
            && !selected.exists(),
        format!("expected refusal on preflight commit drift: {mismatch:?}"),
    )?;
    fs::write(&freeze, b"{}")?;
    let drift = run(&commit, &digest, "115")?;
    require(
        !drift.status.success()
            && String::from_utf8_lossy(&drift.stderr).contains("freeze receipt bytes do not match")
            && !compiled.exists()
            && !selected.exists(),
        format!("expected refusal on freeze byte drift: {drift:?}"),
    )?;
    fs::write(&freeze, bytes)?;
    for (advertised, observed_at, reason) in [
        (
            format!("sha256:{}", "a".repeat(64)),
            "115",
            "digest differs",
        ),
        (digest.clone(), "109", "dated after"),
        (digest.clone(), "131", "registry preflight"),
        (digest.clone(), "201", "expired"),
    ] {
        let result = run(&commit, &advertised, observed_at)?;
        require(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains(reason)
                && !compiled.exists()
                && !selected.exists(),
            format!("expected refusal for {reason}: {result:?}"),
        )?;
    }
    let valid = run(&commit, &digest, "115")?;
    require(
        valid.status.success(),
        format!("authorization failed: {valid:?}"),
    )?;
    let actual: CargoAllowReleaseAuthorizationV1 = serde_json::from_slice(&fs::read(compiled)?)?;
    let transitioned: serde_json::Value = serde_json::from_slice(&fs::read(selected)?)?;
    require(
        actual == receipt(&document, &context)?
            && actual.result == State::Complete
            && String::from_utf8(valid.stdout)?.trim()
                == format!(
                    "authorization {} compiled complete for {}",
                    actual.authorization_digest, RELEASE_AUTHORIZATION_FINAL_OPERATION
                )
            && transitioned
                .pointer("/use_observation/state")
                .and_then(serde_json::Value::as_str)
                == Some("selected_for_run"),
        "workflow must receive the compiled digest, complete receipt and selected context",
    )?;
    fs::remove_dir_all(scratch)?;
    Ok(())
}

#[test]
fn redigested_submission_cannot_move_trusted_freeze() -> Result<(), Box<dyn Error>> {
    let mut document = decision()?;
    let context = expected_context(&document);
    document
        .freeze
        .packages
        .first_mut()
        .ok_or_else(|| io::Error::other("package row absent"))?
        .package_size_bytes += 1;
    document.freeze.denominator_digest =
        release_authorization_denominator_binding_v1(&document.freeze)?;
    let compiled = receipt(&document, &context)?;
    require(
        compiled.result == State::Mismatch,
        format!("redigested forged denominator compiled: {compiled:?}"),
    )
}

#[test]
fn typed_broad_prose_and_external_reuse_fail() -> Result<(), Box<dyn Error>> {
    let mut document = decision()?;
    let mut context = expected_context(&document);
    document.authority.source.statement = "ship it".to_string();
    require(
        receipt(&document, &context)?.result == State::Unauthorized,
        "typed broad prose compiled clean",
    )?;

    document.authority.source.statement = EXACT_STATEMENT.to_string();
    let nonce = serde_json::Value::String(document.authority.nonce.clone());
    let use_observation = context
        .get_mut("use_observation")
        .and_then(serde_json::Value::as_object_mut)
        .ok_or_else(|| io::Error::other("use observation is not an object"))?;
    use_observation.insert(
        "consumed_nonces".to_string(),
        serde_json::Value::Array(vec![nonce]),
    );
    require(
        receipt(&document, &context)?.result == State::Reused,
        "externally consumed nonce compiled clean",
    )
}

#[test]
fn state_machine_records_append_only_operation_progress() -> Result<(), Box<dyn Error>> {
    require(
        transition_authorization_consumption(Consumption::Available, Consumption::SelectedForRun)?
            == Consumption::SelectedForRun,
        "available must select",
    )?;
    require(
        transition_authorization_consumption(
            Consumption::SelectedForRun,
            Consumption::IrreversibleOperationStarted,
        )? == Consumption::IrreversibleOperationStarted,
        "selection must start the irreversible operation",
    )?;
    require(
        transition_authorization_consumption(
            Consumption::IrreversibleOperationStarted,
            Consumption::ConsumedIncident,
        )? == Consumption::ConsumedIncident,
        "started operation must retain incident completion",
    )?;
    require(
        transition_authorization_consumption(
            Consumption::ConsumedIncident,
            Consumption::SelectedForRun,
        )
        .is_err(),
        "terminal incident state reselected",
    )
}

#[test]
fn rendered_receipt_validates_against_json_schema() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    let schema: serde_json::Value = serde_json::from_str(&fs::read_to_string(
        root.join("docs/schemas/cargo-allow.release-authorization.v1.schema.json"),
    )?)?;
    let document = decision()?;
    let context = expected_context(&document);
    let rendered: serde_json::Value = serde_json::from_str(&render_release_authorization_v1(
        &receipt(&document, &context)?,
    )?)?;
    let validator = jsonschema::validator_for(&schema)
        .map_err(|error| io::Error::other(format!("authorization schema compiles: {error}")))?;
    validator.validate(&rendered).map_err(|error| {
        io::Error::other(format!(
            "rendered authorization receipt violates schema: {error}"
        ))
    })?;
    for field in [
        "schema_id",
        "schema_version",
        "result",
        "findings",
        "caveats",
        "authorization_digest",
        "expected_context_digest",
        "evaluated_at_unix_seconds",
        "claim_boundary",
    ] {
        require(
            rendered.get(field).is_some(),
            format!("rendered receipt dropped required field {field}"),
        )?;
    }
    require(
        rendered.get("result").and_then(serde_json::Value::as_str) == Some("complete"),
        "rendered receipt must carry the compiled result",
    )
}
