use crate::artifact_emit;
use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_match::{CheckMode, evaluate};

#[path = "audit_args.rs"]
mod audit_args;
pub(crate) use audit_args::ReportArgs;

use crate::{
    EvidenceReportSummary, EvidenceValidationMode, ProfileArg, ReportRenderArgs,
    evidence_inventory::current_evidence_source_tree_files, load_compat_world,
    load_read_only_world_with_selected_policy, policy_baseline_debt_entries, print_report,
    reject_compat_only_kind_filter, report_config, reporting::SourceTreeReportContext, spec_system,
};

pub(crate) fn cmd_audit(args: &ReportArgs) -> CargoAllowResult<()> {
    if matches!(args.profile, Some(ProfileArg::SpecSystem)) {
        reject_source_exception_options(args.compat, args.kind.as_deref(), args.include_untracked)?;
        // #4547-class: the spec-system path never reads these flags; fail
        // honest instead of silently ignoring them behind a green exit.
        if args.emit.is_some() || args.artifact_dir.is_some() {
            return Err(CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Unsupported,
                "audit --profile spec-system does not support multi-format artifact emission; \
                 drop --emit and --artifact-dir, then retry",
            ));
        }
        return spec_system::cmd_spec_system(spec_system::SpecSystemCommandArgs {
            command: "audit",
            root: &args.root,
            config: args.config.as_deref(),
            format: args.format,
            output: args.output.as_deref(),
            receipt: None,
            // `audit` is report-only and exposes no `--mode`.
            mode: None,
        });
    }

    // #4632: fail closed before any scan when the kind filter names a
    // compat-only surface the non-compat lane never wires in.
    reject_compat_only_kind_filter("audit", args.compat, args.kind.as_deref())?;

    crate::emit_scan_status("audit", args.format, args.output.as_deref(), None);

    let (world, legacy_compatibility, selected_policy) = if args.compat {
        let (world, legacy) = load_compat_world(
            args.root.root.as_deref(),
            args.config.as_deref(),
            args.kind.as_deref(),
            args.include_untracked,
        )?
        .into_report_parts();
        let policy = crate::compat::compat_selected_policy_path(
            args.config.as_deref(),
            &world.root,
            args.kind.as_deref(),
        );
        (world, legacy, policy)
    } else {
        let (world, policy) = load_read_only_world_with_selected_policy(
            args.root.root.as_deref(),
            args.config.as_deref(),
            false,
            args.kind.as_deref(),
            args.include_untracked,
            EvidenceValidationMode::ReportOnly,
        )?;
        (world, None, policy)
    };
    let crate::world::CoreWorldContext {
        root,
        cfg,
        findings,
        mut inventory_facts,
        federation,
    } = world;
    // Keep the path selected during evaluation. Non-Rust compat also carries
    // the digest from its diagnostic read. Only older adapters need a fallback.
    if args.compat
        && inventory_facts.policy_digest.is_none()
        && let Some(legacy_policy) = selected_policy.as_deref()
    {
        let digest = std::fs::read_to_string(legacy_policy)
            .ok()
            .map(|text| allow_core::sha256_v1_bytes(text.as_bytes()));
        inventory_facts = inventory_facts.with_optional_policy_digest(digest);
    }
    // #4592: refuse an artifact directory that would contain the selected
    // policy BEFORE any report/receipt output is written, so a refusal
    // never leaves success-shaped evidence on disk.
    if let (Some(artifact_dir), Some(_)) = (&args.artifact_dir, &args.emit) {
        artifact_emit::ensure_artifact_dir_separate(artifact_dir, selected_policy.as_deref())
            .map_err(|error| {
                CargoAllowError::with_kind(allow_core::CargoAllowErrorKind::Usage, error)
            })?;
    }
    let report_cfg = report_config(&cfg, args.kind.as_deref())?;
    let as_of = allow_core::SimpleDate::today_utc_approx();
    let outcomes = evaluate(&report_cfg, &findings, CheckMode::Audit, as_of);
    let projected_outcomes = allow_report::ledger_project_outcomes(&report_cfg, &outcomes, as_of);
    let evidence_source_tree_files =
        current_evidence_source_tree_files(&root, args.include_untracked);
    let evidence = EvidenceReportSummary::from_policy_with_source_tree_files(
        &root,
        &report_cfg,
        &outcomes,
        evidence_source_tree_files.as_ref(),
    );
    let gate = crate::federation_report::FederationGate::from_evaluation(&federation);
    let step = print_report(ReportRenderArgs {
        command: "audit",
        format: args.format,
        baseline_debt_entries: policy_baseline_debt_entries(&report_cfg),
        evidence,
        findings: &findings,
        outcomes: &projected_outcomes,
        failed: false,
        output: args.output.as_deref(),
        scope: crate::core_command_summary::CommandScope {
            root: &root,
            // A follow-up check can inherit CARGO_ALLOW_CONFIG even though
            // audit does not. Pin the discovered ledger as well as overrides.
            config: args.config.as_deref().or_else(|| {
                let path = selected_policy.as_deref()?;
                Some(if args.compat {
                    path
                } else {
                    path.strip_prefix(&root).unwrap_or(path)
                })
            }),
            include_untracked: args.include_untracked,
        },
        selection: crate::reporting::ReportSelection {
            policy: if args.compat {
                crate::reporting::ReportPolicy::Legacy
            } else if selected_policy.is_none() {
                crate::reporting::ReportPolicy::Missing
            } else if args.config.is_none() {
                crate::reporting::ReportPolicy::Discovered
            } else {
                crate::reporting::ReportPolicy::Canonical
            },
            kind: args.kind.as_deref(),
            federation: gate,
        },
        inventory_facts,
        legacy_compatibility: legacy_compatibility.as_ref(),
        inventory_source_identity: None,
        // `audit` never fails a run; its pass is advisory by definition.
        enforcement: Some(allow_report::RECEIPT_ENFORCEMENT_ADVISORY),
        denied_classes: None,
        outcome_failures: None,
        artifact_emission: args.artifact_dir.as_deref(),
    })?;

    if let (Some(artifact_dir), Some(emit_raw)) = (&args.artifact_dir, &args.emit) {
        // The identical mistake on `check` exits 2 with a typed Usage error
        // (#4505): route bad --emit values through the same typed path.
        // The parse is deliberately late: the router's usage-failure contract
        // requires the evaluation flow's route outputs (the report, the
        // sidecar) to exist before the failure lands. The sidecar itself is
        // safe either way — the CLI error path writes an error-classified
        // summary for any failure (#4393) — but the parse must not preempt
        // the flow that produces the rest.
        let formats = artifact_emit::parse_emit_formats(emit_raw).map_err(|error| {
            CargoAllowError::with_kind(allow_core::CargoAllowErrorKind::Usage, error)
        })?;
        let source_ctx = SourceTreeReportContext::new(&root, inventory_facts);
        let mut artifact_context =
            source_ctx.report(Some(policy_baseline_debt_entries(&report_cfg)));
        gate.apply_to(&mut artifact_context);
        evidence.apply_to(&mut artifact_context);
        artifact_context.legacy_compatibility = legacy_compatibility.as_ref();
        artifact_context.enforcement = Some(allow_report::RECEIPT_ENFORCEMENT_ADVISORY);
        artifact_context.tool_version = Some(env!("CARGO_PKG_VERSION"));
        let emit_ctx = artifact_emit::ArtifactEmitContext {
            command: "audit",
            findings: &findings,
            outcomes: &projected_outcomes,
            failed: false,
            guidance: allow_report::ReportGuidance {
                next_step: step.as_deref(),
                outcome_failures: None,
            },
            report_context: &artifact_context,
            receipt_context: None,
        };
        let source_subj = format!("audit:{}", args.kind.as_deref().unwrap_or("all"));
        let artifacts = artifact_emit::emit_artifact_set(
            artifact_dir,
            &artifact_emit::EmitConfig {
                operation: "audit",
                formats: &formats,
                result_class: allow_report::EvaluationResultClassV2::Advisory,
                blocking: false,
                resolved_config_identity: &inventory_facts.policy_digest_text().unwrap_or_default(),
                source_subject: &source_subj,
                // Audit has no mode; the kind filter is recorded in
                // source_subject, not here (#4597).
                mode: None,
            },
            &emit_ctx,
        )
        .map_err(|error| {
            CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Artifact,
                format!("artifact emit: {error}"),
            )
        })?;
        // Validate the emitted set like check does (#4526): a parser-accepted
        // format whose render fails (for example `--emit human`) must fail
        // the invocation, not exit 0 with a RenderFailed manifest.
        let validation = artifacts.validate();
        if !matches!(
            validation.result,
            allow_report::EvaluationArtifactSetResultV2::Complete
                | allow_report::EvaluationArtifactSetResultV2::SemanticNonGreen
        ) {
            let details = validation
                .gaps
                .into_iter()
                .chain(
                    artifacts
                        .artifacts
                        .iter()
                        .flat_map(|artifact| artifact.render_errors.iter().cloned()),
                )
                .collect::<Vec<_>>();
            let error = CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Artifact,
                format!(
                    "artifact emit {:?}: {}",
                    validation.result,
                    details.join("; ")
                ),
            );
            if artifacts
                .artifacts
                .iter()
                .any(|artifact| !artifact.render_errors.is_empty())
            {
                // RenderFailure details name the format-level remedy (drop the
                // failing format or use its dedicated command); type it so the
                // Next line doesn't fall back to the generic output-path hint
                // (#4526/#4503-class).
                return Err(error.with_next_step(
                    "drop the failing format from --emit (or use that format's dedicated command), then retry.",
                ));
            }
            // Non-render failures (for example InstrumentFailure structural
            // gaps) cannot be fixed by dropping a format; point at the
            // manifest's reported gaps instead (#4551).
            return Err(error.with_next_step(
                "inspect the failing gaps recorded in the artifact-set manifest, resolve the reported condition, then retry.",
            ));
        }
    }
    Ok(())
}

fn reject_source_exception_options(
    compat: bool,
    kind: Option<&str>,
    include_untracked: bool,
) -> CargoAllowResult<()> {
    if compat {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "--compat is not supported with --profile spec-system; remove --compat or drop --profile spec-system",
        ));
    }
    if kind.is_some() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "--kind is not supported with --profile spec-system; remove --kind or drop --profile spec-system",
        ));
    }
    if include_untracked {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "--include-untracked is not supported with --profile spec-system; remove --include-untracked or drop --profile spec-system",
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "audit_tests.rs"]
mod tests;
