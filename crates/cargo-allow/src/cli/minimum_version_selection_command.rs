//! Read-only drift guard over the retained direct minimum version
//! floor receipts (#3903 PR D).
//!
//! Exit contract: only release-set (`cargo-allow`) drift blocks — a
//! stale, unproven, or incomplete release-set proof exits nonzero so a
//! hosted lane can gate on it. Advisory product drift reports the same
//! verdicts and exits zero: report-only products never gate the
//! release set (negative control 10).

use std::path::{Path, PathBuf};

use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_report::{
    MinimumVersionDriftEvaluationV1, MinimumVersionDriftObservationV1,
    MinimumVersionProofReceiptV1, evaluate_minimum_version_drift,
    render_minimum_version_drift_human, render_minimum_version_drift_json,
};
use clap::{Parser, Subcommand};

use crate::minimum_version_selection::{
    ProductSelection, derive_selection, lock_digest, manifest_set_digest, product_roots, products,
    retained_receipt_path, selected_source_digest, workspace_msrv,
};

const REGENERATION: &str = "follow the floor-receipt-regeneration workflow in docs/ci/direct-floor-proof.md to collect fresh evidence.";

/// Read-only direct-floor drift evaluation (hidden automation tooling).
#[derive(Debug, Clone, Parser)]
#[command(disable_version_flag = true)]
pub(crate) struct MinVersionDriftArgs {
    #[command(subcommand)]
    pub(crate) command: MinVersionDriftSubcommand,
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum MinVersionDriftSubcommand {
    /// Grade one product's retained receipt against the live tree.
    #[command(hide = true)]
    Evaluate(MinVersionDriftEvaluateArgs),
    /// Grade every registered product's retained receipt.
    #[command(hide = true)]
    Check(MinVersionDriftCheckArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum MinVersionDriftOutputFormat {
    Json,
    Human,
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct MinVersionDriftEvaluateArgs {
    /// The proof product to grade.
    #[arg(long)]
    pub(crate) product: String,
    /// Repository root to observe (defaults to the current directory).
    #[arg(long, default_value = ".")]
    pub(crate) root: PathBuf,
    /// Receipt JSON file, relative to the current directory or absolute.
    ///
    /// An omitted or missing file yields `unproven`. Use `min-version-drift check`
    /// to read the repository receipts under --root.
    #[arg(long)]
    pub(crate) receipt: Option<PathBuf>,
    /// Output rendering.
    #[arg(long, default_value = "json")]
    pub(crate) format: MinVersionDriftOutputFormat,
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct MinVersionDriftCheckArgs {
    /// Repository root to observe (defaults to the current directory).
    #[arg(long, default_value = ".")]
    pub(crate) root: PathBuf,
    /// Output rendering.
    #[arg(long, default_value = "human")]
    pub(crate) format: MinVersionDriftOutputFormat,
}

pub(super) fn cmd_min_version_drift(args: &MinVersionDriftArgs) -> CargoAllowResult<()> {
    match &args.command {
        MinVersionDriftSubcommand::Evaluate(evaluate) => {
            let observation = build_observation(&evaluate.root, &evaluate.product)?;
            let receipt = load_receipt(evaluate.receipt.as_deref())?;
            let evaluation = evaluate_minimum_version_drift(&observation, receipt.as_ref());
            render(&evaluation, evaluate.format)?;
            let next_step = match (&evaluate.receipt, &receipt) {
                (None, _) => {
                    "pass --receipt for one file or use `min-version-drift check` for the repository receipts."
                }
                (Some(_), None) => {
                    "check the --receipt path. Relative paths start in the current directory."
                }
                (Some(_), Some(_)) => REGENERATION,
            };
            finish(evaluation, next_step)
        }
        MinVersionDriftSubcommand::Check(check) => {
            let mut evaluations = Vec::new();
            for product in products() {
                let observation = build_observation(&check.root, product)?;
                let receipt = load_receipt(Some(&check.root.join(retained_receipt_path(product))))?;
                evaluations.push(evaluate_minimum_version_drift(
                    &observation,
                    receipt.as_ref(),
                ));
            }
            // One valid machine-readable document: the JSON view is a
            // single array of the evaluations, while the human view
            // renders one block per product.
            if check.format == MinVersionDriftOutputFormat::Json {
                crate::emit_text(
                    None,
                    &serde_json::to_string_pretty(&evaluations).map_err(|error| {
                        CargoAllowError::with_kind(
                            CargoAllowErrorKind::InstrumentFailure,
                            format!("evaluation serialization: {error}"),
                        )
                    })?,
                )?;
            } else {
                for evaluation in &evaluations {
                    render(evaluation, check.format)?;
                }
            }
            let blocked: Vec<&MinimumVersionDriftEvaluationV1> = evaluations
                .iter()
                .filter(|evaluation| evaluation.blocking)
                .collect();
            if blocked.is_empty() {
                Ok(())
            } else {
                Err(CargoAllowError::with_kind(
                    CargoAllowErrorKind::PolicyViolation,
                    format!(
                        "release-set floor drift blocks: {}",
                        blocked
                            .iter()
                            .map(|evaluation| format!(
                                "{} {} ({})",
                                evaluation.product,
                                evaluation.verdict.label(),
                                evaluation.reasons.join("; ")
                            ))
                            .collect::<Vec<_>>()
                            .join(" | ")
                    ),
                )
                .with_next_step(REGENERATION))
            }
        }
    }
}

fn build_observation(
    root: &Path,
    product: &str,
) -> CargoAllowResult<MinimumVersionDriftObservationV1> {
    if product_roots(product).is_none() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!("product {product} is not in the floor-proof registry"),
        ));
    }
    let selection: ProductSelection = derive_selection(root, product).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!("selection derivation for {product}: {error}"),
        )
    })?;
    let observation = MinimumVersionDriftObservationV1 {
        product: product.to_string(),
        package_roots: selection.roots.clone(),
        msrv: workspace_msrv(root).map_err(|error| {
            CargoAllowError::with_kind(CargoAllowErrorKind::InvalidConfig, error)
        })?,
        // The proof lane's constant target posture: the emitter records
        // exactly this string, so a receipt produced under a different
        // target is named by the drift evaluation.
        target: "host (product closure default target)".to_string(),
        manifest_set_digest: manifest_set_digest(root)
            .map_err(|error| CargoAllowError::with_kind(CargoAllowErrorKind::Inventory, error))?,
        lock_digest: lock_digest(root)
            .map_err(|error| CargoAllowError::with_kind(CargoAllowErrorKind::Inventory, error))?,
        // The #4214 selected-source projection: the same digest the
        // producer records in a receipt's execution provenance, so a
        // Rust-source-only edit stales a provenance-carrying receipt
        // even when the manifest and lock digests are equal.
        selected_source_digest: Some(
            selected_source_digest(root).map_err(|error| {
                CargoAllowError::with_kind(CargoAllowErrorKind::Inventory, error)
            })?,
        ),
        floors: selection
            .floors
            .into_iter()
            .map(|(package, declared_requirement, selected_floor)| {
                allow_report::MinimumVersionDriftFloorRowV1 {
                    package,
                    declared_requirement,
                    selected_floor,
                }
            })
            .collect(),
    };
    Ok(observation)
}

/// `None` when no receipt path was given or the file does not exist
/// (an unproven product is a graded state, not an error); a malformed
/// receipt file fails closed.
fn load_receipt(path: Option<&Path>) -> CargoAllowResult<Option<MinimumVersionProofReceiptV1>> {
    let Some(path) = path else {
        return Ok(None);
    };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Inventory,
                format!("cannot read receipt {}: {error}", path.display()),
            )
            .with_next_step("check the receipt path and read permissions, then retry."));
        }
    };
    let receipt: MinimumVersionProofReceiptV1 =
        serde_json::from_slice(&bytes).map_err(|error| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::InvalidConfig,
                format!("cannot parse receipt {}: {error}", path.display()),
            ).with_next_step("select a direct-floor JSON receipt and verify it against the original workflow artifact.")
        })?;
    Ok(Some(receipt))
}

fn render(
    evaluation: &MinimumVersionDriftEvaluationV1,
    format: MinVersionDriftOutputFormat,
) -> CargoAllowResult<()> {
    match format {
        MinVersionDriftOutputFormat::Json => {
            crate::emit_text(
                None,
                &render_minimum_version_drift_json(evaluation).map_err(|error| {
                    CargoAllowError::with_kind(
                        CargoAllowErrorKind::InstrumentFailure,
                        format!("evaluation serialization: {error}"),
                    )
                })?,
            )?;
        }
        MinVersionDriftOutputFormat::Human => {
            crate::emit_text(None, &render_minimum_version_drift_human(evaluation))?;
        }
    }
    Ok(())
}

fn finish(evaluation: MinimumVersionDriftEvaluationV1, next_step: &str) -> CargoAllowResult<()> {
    if evaluation.blocking {
        Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::PolicyViolation,
            format!(
                "release-set floor proof is {} for {}: {}",
                evaluation.verdict.label(),
                evaluation.product,
                evaluation.reasons.join("; ")
            ),
        )
        .with_next_step(next_step))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn workspace_root() -> PathBuf {
        PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set"))
            .join("../..")
            .canonicalize()
            .expect("workspace root resolves")
    }

    #[test]
    fn evaluate_rejects_an_unregistered_product() {
        let args = MinVersionDriftArgs {
            command: MinVersionDriftSubcommand::Evaluate(MinVersionDriftEvaluateArgs {
                product: "not-a-product".to_string(),
                root: workspace_root(),
                receipt: None,
                format: MinVersionDriftOutputFormat::Human,
            }),
        };
        let outcome = cmd_min_version_drift(&args);
        let error = outcome.expect_err("an unregistered product fails closed");
        assert!(
            error
                .to_string()
                .contains("not in the floor-proof registry"),
            "the error names the registry: {error}"
        );
    }

    #[test]
    fn evaluate_fails_closed_on_a_malformed_receipt() -> Result<(), String> {
        let root = workspace_root();
        // A readable file, but not a JSON receipt.
        let path = root.join("Cargo.toml");
        let args = MinVersionDriftArgs {
            command: MinVersionDriftSubcommand::Evaluate(MinVersionDriftEvaluateArgs {
                product: "shared".to_string(),
                root,
                receipt: Some(path),
                format: MinVersionDriftOutputFormat::Human,
            }),
        };
        let Err(error) = cmd_min_version_drift(&args) else {
            return Err("a malformed receipt must fail even for an advisory product".to_string());
        };
        assert_eq!(error.kind(), CargoAllowErrorKind::InvalidConfig);
        assert!(error.message().contains("cannot parse receipt"), "{error}");
        assert!(
            error
                .next_step()
                .is_some_and(|step| step.contains("JSON receipt"))
        );
        Ok(())
    }

    #[test]
    fn evaluate_treats_a_missing_receipt_as_unproven_per_posture() -> Result<(), String> {
        let root = workspace_root();
        let missing = root.join("target/does-not-exist-receipt.json");
        for (receipt, hint) in [
            (None, "min-version-drift check"),
            (Some(missing.clone()), "current directory"),
        ] {
            let release_set = MinVersionDriftArgs {
                command: MinVersionDriftSubcommand::Evaluate(MinVersionDriftEvaluateArgs {
                    product: "cargo-allow".to_string(),
                    root: root.clone(),
                    receipt,
                    format: MinVersionDriftOutputFormat::Human,
                }),
            };
            let Err(error) = cmd_min_version_drift(&release_set) else {
                return Err("a release-set product with no receipt must block".to_string());
            };
            assert_eq!(error.kind(), CargoAllowErrorKind::PolicyViolation);
            assert!(error.message().contains("unproven"), "{error}");
            assert!(
                error
                    .next_step()
                    .is_some_and(|step| step.contains("--receipt") && step.contains(hint)),
                "{error:?}"
            );
        }
        let advisory = MinVersionDriftArgs {
            command: MinVersionDriftSubcommand::Evaluate(MinVersionDriftEvaluateArgs {
                product: "shared".to_string(),
                root,
                receipt: Some(missing),
                format: MinVersionDriftOutputFormat::Json,
            }),
        };
        assert!(
            cmd_min_version_drift(&advisory).is_ok(),
            "an advisory product with no receipt reports without blocking"
        );
        Ok(())
    }

    #[test]
    fn receipt_read_errors_are_distinct_from_missing_evidence() -> Result<(), String> {
        let root = workspace_root();
        // Unix reports a non-directory path component separately from a missing file.
        let path = if cfg!(unix) {
            root.join("Cargo.toml/receipt.json")
        } else {
            root
        };
        let Err(error) = load_receipt(Some(&path)) else {
            return Err("a receipt read error was graded as missing evidence".to_string());
        };
        assert_eq!(error.kind(), CargoAllowErrorKind::Inventory);
        assert!(error.message().contains("cannot read receipt"), "{error}");
        assert!(
            error
                .next_step()
                .is_some_and(|step| step.contains("read permissions"))
        );
        Ok(())
    }

    #[test]
    fn evaluate_names_lock_drift_and_missing_source() -> Result<(), Box<dyn std::error::Error>> {
        use std::io::Write;

        let root = workspace_root();
        let product = "cargo-allow";
        let live = build_observation(&root, product)?;
        let name = format!("min-drift-{}.json", std::process::id());
        let path = std::env::temp_dir().join(name);
        let args = MinVersionDriftArgs {
            command: MinVersionDriftSubcommand::Evaluate(MinVersionDriftEvaluateArgs {
                product: product.to_string(),
                root,
                receipt: Some(path.clone()),
                format: MinVersionDriftOutputFormat::Human,
            }),
        };

        // Exercise the actual product and file. A different product or a
        // missing file would also fail, but would test a different reason.
        let current = live.lock_digest.as_str();
        for (lock, expected) in [
            ("old", "Cargo.lock moved since the receipt"),
            (current, "receipt lacks execution provenance"),
        ] {
            let bytes = serde_json::to_vec(&serde_json::json!({
                "schema_id": "cargo-allow.minimum-direct-version.v1",
                "schema_version": 1,
                "product": product,
                "msrv": live.msrv,
                "toolchain": format!("{}.0", live.msrv),
                "target": "host:x86_64-unknown-linux-gnu",
                "manifest_set_digest": live.manifest_set_digest,
                "lock_digest": lock,
                "claim_boundary": "test fixture without source identity",
            }))?;
            let mut file = std::fs::File::create_new(&path)?;
            let written = file.write_all(&bytes);
            drop(file);
            let outcome = written.map(|()| cmd_min_version_drift(&args));
            std::fs::remove_file(&path)?;
            let Err(error) = outcome? else {
                return Err(format!("expected a blocking diagnosis for {expected}").into());
            };
            assert_eq!(error.kind(), CargoAllowErrorKind::PolicyViolation);
            assert!(error.to_string().contains(expected), "{error}");
            assert!(
                error
                    .next_step()
                    .is_some_and(|step| step.contains("docs/ci/direct-floor-proof.md")),
                "{error}"
            );
        }
        Ok(())
    }

    #[test]
    fn check_exits_zero_when_every_release_set_receipt_is_current() {
        let args = MinVersionDriftArgs {
            command: MinVersionDriftSubcommand::Check(MinVersionDriftCheckArgs {
                root: workspace_root(),
                format: MinVersionDriftOutputFormat::Human,
            }),
        };
        // The retained receipts on the current tree are current by the
        // live drift test; this asserts the command's exit contract is
        // tied to that same graded state.
        let outcome = cmd_min_version_drift(&args);
        assert!(outcome.is_ok(), "all four retained receipts are current");
    }
}
