//! Drift-guard law tests and the live four-product grading (#3903 PR
//! D): identity movement (dependency, feature, target, MSRV,
//! package-set, or manifest movement shows up as one of the identity
//! digests, the MSRV, or the roots) stales or incompletes the affected
//! request, non-clean rows stay visible, only release-set drift blocks,
//! and every retained receipt on the current tree grades current
//! against the live manifest-derived observation.

use allow_report::{
    DRIFT_RELEASE_SET_PRODUCT, MinimumFloorResultV1, MinimumVersionDriftEvaluationV1,
    MinimumVersionDriftFloorRowV1, MinimumVersionDriftObservationV1, MinimumVersionDriftVerdictV1,
    MinimumVersionExecutionProvenanceV1, MinimumVersionProofReceiptV1, MinimumVersionRowResultV1,
    evaluate_minimum_version_drift,
};

use crate::minimum_version_selection::{
    derive_selection, manifest_set_digest, selected_source_digest, workspace_msrv,
};

fn floor_row(package: &str) -> MinimumVersionDriftFloorRowV1 {
    MinimumVersionDriftFloorRowV1 {
        package: package.to_string(),
        declared_requirement: "1.0".to_string(),
        selected_floor: "1.0.150".to_string(),
    }
}

fn observation(product: &str) -> MinimumVersionDriftObservationV1 {
    MinimumVersionDriftObservationV1 {
        product: product.to_string(),
        package_roots: vec![format!("{product}-root")],
        msrv: "1.95".to_string(),
        target: "host (product closure default target)".to_string(),
        manifest_set_digest: "manifests-current".to_string(),
        lock_digest: "lock-current".to_string(),
        selected_source_digest: Some("0".repeat(64)),
        floors: vec![floor_row("serde")],
    }
}

fn row(package: &str, result: MinimumFloorResultV1) -> MinimumVersionRowResultV1 {
    MinimumVersionRowResultV1 {
        package: package.to_string(),
        declared_requirement: "1.0".to_string(),
        tested_floor: "1.0.150".to_string(),
        resolved_version: "1.0.150".to_string(),
        source_identity: "registry:crates.io".to_string(),
        result,
        limitation: if result.is_clean() {
            None
        } else {
            Some("bounded limitation recorded".to_string())
        },
    }
}

fn receipt(product: &str, rows: Vec<MinimumVersionRowResultV1>) -> MinimumVersionProofReceiptV1 {
    MinimumVersionProofReceiptV1 {
        schema_id: "cargo-allow.minimum-direct-version.v1".to_string(),
        schema_version: 1,
        product: product.to_string(),
        package_roots: vec![format!("{product}-root")],
        msrv: "1.95".to_string(),
        toolchain: "1.95.0".to_string(),
        target: "host:x86_64-pc-windows-msvc".to_string(),
        manifest_set_digest: "manifests-current".to_string(),
        lock_digest: "lock-current".to_string(),
        rows,
        commands: vec!["cargo check --locked".to_string()],
        floor_lock_digest: "sha256:v1:floor-lock".to_string(),
        execution_provenance: Some(provenance(&"0".repeat(64))),
        limitations: Vec::new(),
        claim_boundary: "bounded".to_string(),
    }
}

/// A well-formed execution provenance row over `digest`, with the
/// executable-identity pair recorded canonically (the shape #4225's
/// fill must satisfy).
fn provenance(digest: &str) -> MinimumVersionExecutionProvenanceV1 {
    MinimumVersionExecutionProvenanceV1 {
        command: "bash scripts/proof-direct-floors.sh".to_string(),
        working_directory: "/checkout".to_string(),
        source_commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
        source_tree: "fedcba9876543210fedcba9876543210fedcba98".to_string(),
        selected_source_digest: digest.to_string(),
        selected_source_scope: vec!["crates/**/*.rs".to_string()],
        selected_source_exclusions: vec!["target/".to_string()],
        toolchain_identity: Some("rustc 1.95.0 (1111) x86_64-unknown-linux-gnu".to_string()),
        profile: Some("dev".to_string()),
        executable_path: Some("/usr/local/bin/cargo".to_string()),
        executable_digest: Some(format!("sha256:v1:{}", "a".repeat(64))),
    }
}

#[test]
fn minimum_direct_version_drift_missing_receipt_is_unproven() {
    // A product with no retained receipt is unproven — never current —
    // and an advisory product's unproven state does not block.
    let evaluation = evaluate_minimum_version_drift(&observation("shared"), None);
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Unproven);
    assert!(!evaluation.blocking, "advisory unproven never blocks");
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("no retained receipt")),
        "the missing receipt is named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_wrong_product_receipt_is_unproven() {
    let foreign = receipt(
        "cargo-proof",
        vec![row("serde", MinimumFloorResultV1::Proven)],
    );
    let evaluation = evaluate_minimum_version_drift(&observation("shared"), Some(&foreign));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Unproven);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("receipt names product cargo-proof, not shared")),
        "the wrong product is named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_identity_movement_stales_with_named_reasons() {
    // Negative control 8: every identity movement — MSRV, manifests,
    // lock, or package roots — invalidates the evidence and names the
    // exact movement.
    let current = receipt(
        "cargo-allow",
        vec![row("serde", MinimumFloorResultV1::Proven)],
    );

    let mut msrv_moved = observation("cargo-allow");
    msrv_moved.msrv = "1.96".to_string();
    let evaluation = evaluate_minimum_version_drift(&msrv_moved, Some(&current));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Stale);
    assert!(evaluation.blocking, "release-set drift blocks");
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("msrv moved: receipt 1.95 vs current 1.96")),
        "the msrv movement is named: {:?}",
        evaluation.reasons
    );

    let mut manifests_moved = observation("cargo-allow");
    manifests_moved.manifest_set_digest = "manifests-moved".to_string();
    let evaluation = evaluate_minimum_version_drift(&manifests_moved, Some(&current));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Stale);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("manifests moved")),
        "the manifest movement is named: {:?}",
        evaluation.reasons
    );

    let mut lock_moved = observation("cargo-allow");
    lock_moved.lock_digest = "lock-moved".to_string();
    let evaluation = evaluate_minimum_version_drift(&lock_moved, Some(&current));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Stale);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("Cargo.lock moved")),
        "the lock movement is named: {:?}",
        evaluation.reasons
    );

    let mut roots_moved = observation("cargo-allow");
    roots_moved.package_roots = vec!["allow-core".to_string()];
    let evaluation = evaluate_minimum_version_drift(&roots_moved, Some(&current));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Stale);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("package roots moved")),
        "the roots movement is named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_coverage_gaps_are_named_in_both_directions() {
    // A declared floor without a receipt row and a receipt row that is
    // no longer declared are both named, and the evaluation is
    // incomplete rather than silently passing.
    let mut current = observation("cargo-allow");
    current.floors = vec![floor_row("serde"), floor_row("clap")];
    let stale_row = receipt(
        "cargo-allow",
        vec![
            row("serde", MinimumFloorResultV1::Proven),
            row("rayon", MinimumFloorResultV1::Proven),
        ],
    );
    let evaluation = evaluate_minimum_version_drift(&current, Some(&stale_row));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(evaluation.blocking, "release-set incompleteness blocks");
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("no receipt row for declared floor clap")),
        "the missing floor row is named: {:?}",
        evaluation.reasons
    );
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("receipt row rayon is no longer a declared floor")),
        "the orphaned receipt row is named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_non_clean_rows_stay_visible() {
    // Unsupported and instrument-failed rows never default to
    // current-lock success: the evaluation stays incomplete and names
    // the dispositions.
    let failing = receipt(
        "cargo-allow",
        vec![row("serde", MinimumFloorResultV1::UnsupportedCombination)],
    );
    let evaluation = evaluate_minimum_version_drift(&observation("cargo-allow"), Some(&failing));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(evaluation.blocking, "release-set non-clean rows block");
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("non-clean dispositions: serde")),
        "the non-clean disposition is named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_aligned_receipt_is_current() {
    let evaluation = evaluate_minimum_version_drift(
        &observation("cargo-allow"),
        Some(&receipt(
            "cargo-allow",
            vec![row("serde", MinimumFloorResultV1::Proven)],
        )),
    );
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Current);
    assert!(!evaluation.blocking, "a current release set does not block");
    assert!(evaluation.reasons.is_empty());
    assert_eq!(
        evaluation.schema_id,
        "cargo-allow.minimum-direct-version-drift.v1"
    );
}

#[test]
fn minimum_direct_version_drift_accepts_full_git_ids_in_either_format() {
    let live = observation("cargo-allow");
    let mut proof = receipt(
        "cargo-allow",
        vec![row("serde", MinimumFloorResultV1::Proven)],
    );
    for width in [40, 64] {
        let mut identity = provenance(&"0".repeat(64));
        identity.source_commit = "a".repeat(width);
        identity.source_tree = "b".repeat(width);
        proof.execution_provenance = Some(identity);
        let result = evaluate_minimum_version_drift(&live, Some(&proof));
        assert_eq!(
            result.verdict,
            MinimumVersionDriftVerdictV1::Current,
            "{:?}",
            result.reasons
        );
    }
}

#[test]
fn minimum_direct_version_drift_legacy_roots_binding_stays_optional() {
    // A receipt that predates root recording (empty roots) carries no
    // roots binding; the observation's roots govern coverage alone.
    let mut legacy = receipt("shared", vec![row("serde", MinimumFloorResultV1::Proven)]);
    legacy.package_roots = Vec::new();
    let evaluation = evaluate_minimum_version_drift(&observation("shared"), Some(&legacy));
    assert_eq!(
        evaluation.verdict,
        MinimumVersionDriftVerdictV1::Current,
        "no roots movement is invented for a legacy receipt: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_selected_source_movement_stales_with_equal_manifests_and_lock() {
    // #4214: with the manifest-set and lock digests unchanged, a
    // Rust-source-only edit still moves the selected-source projection,
    // and the receipt cannot inherit the earlier proof.
    let mut moved = observation("cargo-allow");
    moved.selected_source_digest =
        Some("1111111111111111111111111111111111111111111111111111111111111111".to_string());
    let mut receipt = receipt(
        "cargo-allow",
        vec![row("serde", MinimumFloorResultV1::Proven)],
    );
    receipt.execution_provenance = Some(provenance(
        "2222222222222222222222222222222222222222222222222222222222222222",
    ));
    let evaluation = evaluate_minimum_version_drift(&moved, Some(&receipt));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Stale);
    assert!(evaluation.blocking, "release-set source drift blocks");
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("selected source moved since the receipt")),
        "the source movement is named: {:?}",
        evaluation.reasons
    );
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("manifests and Cargo.lock are unchanged")),
        "the equal manifest/lock digests are named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_restored_selected_source_requalifies() {
    // Restoring the exact selected source (or regenerating the receipt
    // on it) returns the receipt to current: the projection digest is
    // the non-circular requalification key.
    let digest = "3333333333333333333333333333333333333333333333333333333333333333";
    let mut observation = observation("cargo-allow");
    observation.selected_source_digest = Some(digest.to_string());
    let mut receipt = receipt(
        "cargo-allow",
        vec![row("serde", MinimumFloorResultV1::Proven)],
    );
    receipt.execution_provenance = Some(provenance(digest));
    let evaluation = evaluate_minimum_version_drift(&observation, Some(&receipt));
    assert_eq!(
        evaluation.verdict,
        MinimumVersionDriftVerdictV1::Current,
        "an exact-source receipt is current: {:?}",
        evaluation.reasons
    );
    assert!(evaluation.reasons.is_empty());
    assert!(!evaluation.blocking);
}

#[test]
fn minimum_direct_version_drift_missing_source_is_unproven() -> Result<(), serde_json::Error> {
    for product in ["cargo-allow", "shared", "cargo-intent", "cargo-proof"] {
        let mut live = observation(product);
        let proof = receipt(product, vec![row("serde", MinimumFloorResultV1::Proven)]);

        // Omit the field entirely, as in receipts produced before #4214.
        let mut old = serde_json::to_value(&proof)?;
        if let serde_json::Value::Object(fields) = &mut old {
            fields.remove("execution_provenance");
        }
        let legacy: MinimumVersionProofReceiptV1 = serde_json::from_value(old)?;
        assert!(legacy.execution_provenance.is_none());
        let no_provenance = evaluate_minimum_version_drift(&live, Some(&legacy));

        live.selected_source_digest = None;
        let no_digest = evaluate_minimum_version_drift(&live, Some(&proof));
        let neither = evaluate_minimum_version_drift(&live, Some(&legacy));
        for result in [&no_provenance, &no_digest, &neither] {
            assert_eq!(result.verdict, MinimumVersionDriftVerdictV1::Unproven);
            assert_eq!(result.blocking, product == DRIFT_RELEASE_SET_PRODUCT);
            assert!(!result.reasons.join(" ").contains("moved"));
            let human = allow_report::render_minimum_version_drift_human(result);
            assert!(human.contains("verdict=unproven"));
            let json = allow_report::render_minimum_version_drift_json(result)?;
            let parsed: MinimumVersionDriftEvaluationV1 = serde_json::from_str(&json)?;
            assert_eq!(&parsed, result);
        }
        let receipt_gap = "receipt lacks execution provenance";
        let live_gap = "live observation lacks the selected-source digest";
        assert!(no_provenance.reasons.join(" ").contains(receipt_gap));
        assert!(no_digest.reasons.join(" ").contains(live_gap));
        assert!(neither.reasons.join(" ").contains(receipt_gap));
        assert!(neither.reasons.join(" ").contains(live_gap));
    }
    Ok(())
}

#[test]
fn minimum_direct_version_drift_malformed_live_digest_is_incomplete() {
    let mut live = observation("cargo-allow");
    live.selected_source_digest = Some("g".repeat(64));
    let proof = receipt(
        "cargo-allow",
        vec![row("serde", MinimumFloorResultV1::Proven)],
    );
    let result = evaluate_minimum_version_drift(&live, Some(&proof));
    assert_eq!(result.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(result.blocking);
    let reasons = result.reasons.join(" ");
    assert!(reasons.contains("live selected-source digest"));
    assert!(!reasons.contains("moved"));
}

#[test]
fn minimum_direct_version_drift_present_but_invalid_provenance_is_named_incomplete() {
    // #4225. Break one field at a time. A malformed identity must never
    // become a source movement diagnosis, even if the digests differ.
    type Fault = fn(&mut MinimumVersionExecutionProvenanceV1);
    let cases: &[(&str, Fault)] = &[
        ("the command is empty", |p| p.command.clear()),
        ("the working directory is empty", |p| {
            p.working_directory = "   ".into()
        }),
        ("the source commit is empty", |p| p.source_commit.clear()),
        ("the source tree is empty", |p| p.source_tree.clear()),
        ("the source commit is not a full Git object ID", |p| {
            p.source_commit = "HEAD".into()
        }),
        ("the source commit is not a full Git object ID", |p| {
            p.source_commit = "abcdef0".into()
        }),
        ("the source tree is not a full Git object ID", |p| {
            p.source_tree = "workspace".into()
        }),
        ("the source tree is not a full Git object ID", |p| {
            p.source_tree = "0".repeat(40)
        }),
        ("the source tree is not a full Git object ID", |p| {
            p.source_tree = "x".repeat(64)
        }),
        (
            "the source commit and tree use different Git object formats",
            |p| p.source_commit = "b".repeat(64),
        ),
        (
            "the selected-source scope is empty or contains a blank entry",
            |p| p.selected_source_scope.clear(),
        ),
        (
            "the selected-source scope is empty or contains a blank entry",
            |p| p.selected_source_scope.push(" ".into()),
        ),
        (
            "the selected-source exclusions are empty or contain a blank entry",
            |p| p.selected_source_exclusions.clear(),
        ),
        (
            "the selected-source exclusions are empty or contain a blank entry",
            |p| p.selected_source_exclusions.push("\t".into()),
        ),
        ("the selected-source digest is not bare sha256 hex", |p| {
            p.selected_source_digest = "short".into()
        }),
        ("the executable path is empty", |p| {
            p.executable_path = Some("  ".into())
        }),
        ("an executable digest is recorded without its path", |p| {
            p.executable_path = None
        }),
        ("an executable path is recorded without its digest", |p| {
            p.executable_digest = None
        }),
        (
            "the executable digest is not canonical sha256:v1: hex",
            |p| p.executable_digest = Some("deadbeef".into()),
        ),
    ];
    for (product, blocking) in [
        ("cargo-allow", true),
        ("shared", false),
        ("cargo-intent", false),
        ("cargo-proof", false),
    ] {
        let live = observation(product);
        let mut proof = receipt(product, vec![row("serde", MinimumFloorResultV1::Proven)]);
        for digest in ["0".repeat(64), "7".repeat(64)] {
            for &(detail, corrupt) in cases {
                let mut entry = provenance(&digest);
                corrupt(&mut entry);
                proof.execution_provenance = Some(entry);
                let result = evaluate_minimum_version_drift(&live, Some(&proof));
                assert_eq!(
                    (result.verdict, result.blocking),
                    (MinimumVersionDriftVerdictV1::Incomplete, blocking),
                    "{product}, {detail}, digest {digest}: {:?}",
                    result.reasons
                );
                assert_eq!(
                    result.reasons,
                    [format!("execution provenance is malformed: {detail}")],
                    "{product}, digest {digest}"
                );
            }
        }
    }
}

#[test]
fn minimum_direct_version_drift_views_render_deterministically() {
    let evaluation = evaluate_minimum_version_drift(
        &observation("shared"),
        Some(&receipt(
            "shared",
            vec![row("serde", MinimumFloorResultV1::Proven)],
        )),
    );
    let human = allow_report::render_minimum_version_drift_human(&evaluation);
    assert!(
        human.starts_with("minimum-version-drift: product=shared verdict=current"),
        "{human}"
    );
    assert!(human.contains("claim boundary:"), "{human}");
    let json = allow_report::render_minimum_version_drift_json(&evaluation).expect("json renders");
    let parsed: MinimumVersionDriftEvaluationV1 = serde_json::from_str(&json).expect("json parses");
    assert_eq!(parsed, evaluation, "the JSON view round-trips");
}

#[test]
fn minimum_direct_version_drift_empty_denominator_fails_closed() {
    // Empty observation floors plus empty receipt rows must not pass
    // as current: the release set cannot be current without proving
    // any dependency floor.
    let mut empty = observation("cargo-allow");
    empty.floors = Vec::new();
    let evaluation =
        evaluate_minimum_version_drift(&empty, Some(&receipt("cargo-allow", Vec::new())));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation.blocking,
        "an empty release-set denominator blocks"
    );
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("empty floor denominator")),
        "the empty denominator is named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_rejects_altered_proof_details() {
    // A receipt whose package names and Proven dispositions stay
    // intact but whose proof details moved is incomplete, with the
    // exact alteration named: declared requirement, tested floor,
    // resolved substitution, schema identity, toolchain, and command
    // evidence each gate the current verdict.
    let base = observation("cargo-allow");
    let base_receipt = || {
        receipt(
            "cargo-allow",
            vec![row("serde", MinimumFloorResultV1::Proven)],
        )
    };

    let mut requirement_moved = base.clone();
    for floor in &mut requirement_moved.floors {
        floor.declared_requirement = "1.1".to_string();
    }
    let evaluation = evaluate_minimum_version_drift(&requirement_moved, Some(&base_receipt()));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("declared requirement moved for serde")),
        "the requirement movement is named: {:?}",
        evaluation.reasons
    );

    let mut floor_moved = base.clone();
    for floor in &mut floor_moved.floors {
        floor.selected_floor = "1.0.200".to_string();
    }
    let evaluation = evaluate_minimum_version_drift(&floor_moved, Some(&base_receipt()));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("tested floor moved for serde")),
        "the floor movement is named: {:?}",
        evaluation.reasons
    );

    let mut substituted = base_receipt();
    for row in &mut substituted.rows {
        row.resolved_version = "1.0.228".to_string();
    }
    let evaluation = evaluate_minimum_version_drift(&base, Some(&substituted));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("resolved substitution for serde")),
        "the substitution is named: {:?}",
        evaluation.reasons
    );

    let mut schema_moved = base_receipt();
    schema_moved.schema_id = "cargo-allow.some-other-contract.v1".to_string();
    let evaluation = evaluate_minimum_version_drift(&base, Some(&schema_moved));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("receipt schema cargo-allow.some-other-contract.v1")),
        "the schema mismatch is named: {:?}",
        evaluation.reasons
    );

    let mut version_moved = base_receipt();
    version_moved.schema_version = 2;
    let evaluation = evaluate_minimum_version_drift(&base, Some(&version_moved));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("receipt schema version 2")),
        "the schema version mismatch is named: {:?}",
        evaluation.reasons
    );

    let mut toolchain_moved = base_receipt();
    toolchain_moved.toolchain = "1.96.0".to_string();
    let evaluation = evaluate_minimum_version_drift(&base, Some(&toolchain_moved));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation.reasons.iter().any(|reason| reason
            .contains("receipt toolchain 1.96.0 does not match the claimed msrv 1.95")),
        "the toolchain mismatch is named: {:?}",
        evaluation.reasons
    );

    let mut target_moved = base_receipt();
    target_moved.target = "aarch64-apple-darwin".to_string();
    let evaluation = evaluate_minimum_version_drift(&base, Some(&target_moved));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("target moved: receipt aarch64-apple-darwin")),
        "the target mismatch is named: {:?}",
        evaluation.reasons
    );

    let mut commandless = base_receipt();
    commandless.commands = Vec::new();
    let evaluation = evaluate_minimum_version_drift(&base, Some(&commandless));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("receipt records no executed commands")),
        "the missing command evidence is named: {:?}",
        evaluation.reasons
    );
}

#[test]
fn minimum_direct_version_drift_blocking_follows_the_release_set_only() {
    // Negative control 10: the identical stale state blocks for the
    // cargo-allow release set and stays advisory for a report-only
    // product.
    for product in ["cargo-allow", "shared", "cargo-intent", "cargo-proof"] {
        let mut moved = observation(product);
        moved.manifest_set_digest = "manifests-moved".to_string();
        let evaluation = evaluate_minimum_version_drift(
            &moved,
            Some(&receipt(
                product,
                vec![row("serde", MinimumFloorResultV1::Proven)],
            )),
        );
        assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Stale);
        assert_eq!(
            evaluation.blocking,
            product == DRIFT_RELEASE_SET_PRODUCT,
            "only the release set blocks ({product})"
        );
    }
}

#[test]
fn minimum_direct_version_drift_non_clean_advisory_is_visible_but_not_blocking() {
    let failing = receipt(
        "cargo-intent",
        vec![row("serde", MinimumFloorResultV1::UnsupportedCombination)],
    );
    let evaluation = evaluate_minimum_version_drift(&observation("cargo-intent"), Some(&failing));
    assert_eq!(evaluation.verdict, MinimumVersionDriftVerdictV1::Incomplete);
    assert!(
        !evaluation.blocking,
        "report-only product rows never block cargo-allow"
    );
    assert!(
        evaluation
            .reasons
            .iter()
            .any(|reason| reason.contains("non-clean dispositions: serde"))
    );
}

#[test]
fn minimum_direct_version_drift_retained_receipts_are_current_with_the_live_tree() {
    // The live drift guard: every retained receipt must grade current
    // against the live manifest-derived observation. Any dependency,
    // feature, target, MSRV, package-set, or manifest movement without
    // a regenerated receipt fails right here, naming the drift.
    let root = std::path::PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set"),
    )
    .join("../..")
    .canonicalize()
    .expect("workspace root resolves");
    let msrv = workspace_msrv(&root).expect("the workspace MSRV derives");
    // Each retained proof must cover this live source projection (#4214).
    let live_source_digest = selected_source_digest(&root).expect("the source digest derives");
    assert_eq!(
        live_source_digest.len(),
        64,
        "the projection digest is bare sha256 hex"
    );
    for product in crate::minimum_version_selection::products() {
        let selection = derive_selection(&root, product)
            .unwrap_or_else(|error| panic!("the {product} selection derives: {error}"));
        let observation = MinimumVersionDriftObservationV1 {
            product: product.to_string(),
            package_roots: selection.roots.clone(),
            msrv: msrv.clone(),
            target: format!("host:{}", crate::minimum_version_selection::RETAINED_HOST),
            manifest_set_digest: manifest_set_digest(&root).expect("the digest derives"),
            lock_digest: crate::minimum_version_selection::lock_digest(&root)
                .expect("the digest derives"),
            selected_source_digest: Some(live_source_digest.clone()),
            floors: selection
                .floors
                .iter()
                .map(
                    |(package, requirement, floor)| MinimumVersionDriftFloorRowV1 {
                        package: package.clone(),
                        declared_requirement: requirement.clone(),
                        selected_floor: floor.clone(),
                    },
                )
                .collect(),
        };
        let receipt_text = std::fs::read_to_string(root.join(
            crate::minimum_version_selection::retained_receipt_path(product),
        ))
        .unwrap_or_else(|error| panic!("the retained {product} receipt reads: {error}"));
        let receipt: MinimumVersionProofReceiptV1 = serde_json::from_str(&receipt_text)
            .unwrap_or_else(|error| panic!("the retained {product} receipt parses: {error}"));

        let evaluation = evaluate_minimum_version_drift(&observation, Some(&receipt));
        assert_eq!(
            evaluation.verdict,
            MinimumVersionDriftVerdictV1::Current,
            "the retained {product} proof drifted from the live tree: {:?}",
            evaluation.reasons
        );
        assert!(!evaluation.blocking, "a current product never blocks");
        assert!(
            !receipt.rows.is_empty(),
            "the {product} receipt certifies a non-empty floor inventory"
        );
        assert_eq!(
            receipt.rows.len(),
            observation.floors.len(),
            "the {product} receipt covers exactly the product's own floors"
        );
    }
}
