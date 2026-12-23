use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult, MatchStatus};
use allow_inventory::InventoryCompleteness;
use effortless_repo_protocol::{ClaimBoundaryV1, CompletenessV1, CurrentnessV1, ResultClassV1};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use crate::core_command_summary::{
    CoreCommandActionV1, CoreCommandEffectsV1, CoreCommandPostureV1, CoreCommandReasonV1,
    CoreCommandSummaryInputV1, CoreCommandSummaryV1, CoreSourceSubjectKindV1, CoreSourceSubjectV1,
    build_core_command_summary, core_command_summary_from_error, render_core_command_summary_human,
    render_core_command_summary_json, render_enforcing_check_summary_human,
};
use crate::reporting::{ReportRenderArgs, SourceTreeReportContext};
use crate::{OutputFormat, emit_text};

/// The base a command resolves one of its own artifact paths against.
///
/// Commands do not agree: `--config` is discovered under the source-tree root
/// everywhere, `adopt` resolves `--output` under the root too, while the
/// commands that emit through `emit_text` (and `why --plan`) write relative to
/// the working directory. A conflict is only real when the summary sidecar and
/// the artifact land on the same file, so each candidate must be resolved
/// against the base its own command actually uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConflictBase {
    /// Resolved under the source-tree root (`--config`, `adopt --output`).
    SourceTreeRoot,
    /// Backup of the canonical source-tree target, derived after resolution.
    /// Init's writer uses this spelling, not a backup of a config symlink.
    SourceTreeTargetBackup,
    /// Resolved under the process working directory.
    WorkingDirectory,
}

#[derive(Debug, Clone)]
pub(crate) struct SummaryOutputConfig {
    path: PathBuf,
    conflicts: Vec<(ConflictBase, PathBuf)>,
}

struct ValidatedSummaryOutput {
    requested_path: PathBuf,
    target: effortless_repo_edit::MutationTarget,
}

impl SummaryOutputConfig {
    pub(crate) fn new(path: PathBuf, conflicts: Vec<(ConflictBase, PathBuf)>) -> Self {
        Self { path, conflicts }
    }
}

static SUMMARY_OUTPUT: OnceLock<SummaryOutputConfig> = OnceLock::new();

/// The caller-requested `--command-summary-output` path for this
/// invocation, when the flag configured one (#4393). The artifact-set
/// manifest cites it as `core_command_summary_ref` (#4597).
pub(crate) fn requested_summary_path() -> Option<&'static std::path::Path> {
    SUMMARY_OUTPUT.get().map(|config| config.path.as_path())
}

/// A command's error-summary handoff for one CLI invocation.
///
/// An evaluated domain error may retain the command's own summary only after
/// all detailed output has succeeded. Writing a sidecar alone is insufficient:
/// a later rendering or artifact error still needs the typed hard-error summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorSummaryDisposition {
    Required,
    EvaluatedOutcome,
}

pub(crate) fn configure_summary_output(config: SummaryOutputConfig) -> CargoAllowResult<()> {
    SUMMARY_OUTPUT.set(config).map_err(|_| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "core command summary output was configured more than once",
        )
    })
}

/// Return the same selected step to the optional Markdown and HTML emitters.
pub(crate) fn print_report(args: ReportRenderArgs<'_>) -> CargoAllowResult<Option<String>> {
    if !matches!(args.command, "audit" | "check") {
        return crate::reporting::print_report(args).map(|()| None);
    }
    print_report_with_summary_config(args, SUMMARY_OUTPUT.get())
}

fn print_report_with_summary_config(
    args: ReportRenderArgs<'_>,
    summary_config: Option<&SummaryOutputConfig>,
) -> CargoAllowResult<Option<String>> {
    let summary = build_report_summary(&args)?;
    let step = selected_step(&args, &summary);
    let detail = render_detail(&args, step.as_deref());
    let rendered = if args.format == OutputFormat::Human {
        let opening = if args.command == "check"
            && args.output.is_none()
            && args.enforcement == Some(allow_report::RECEIPT_ENFORCEMENT_ENFORCING)
        {
            render_enforcing_check_summary_human(&summary, args.failed)
        } else {
            render_core_command_summary_human(&summary)
        };
        format!("{opening}\n{detail}")
    } else {
        detail
    };

    write_summary_artifact_with_config(args.scope.root, &summary, summary_config)?;

    emit_text(args.output, &rendered)?;
    Ok(step)
}

/// Emit the same report-derived sidecar when a command intentionally keeps its
/// detailed report off stdout, such as the human receipt-only check route.
pub(crate) fn write_report_summary_artifact(
    args: &ReportRenderArgs<'_>,
) -> CargoAllowResult<Option<String>> {
    let config = SUMMARY_OUTPUT.get();
    if config.is_none() && args.artifact_emission.is_none() {
        return Ok(None);
    }
    let summary = build_report_summary(args)?;
    write_summary_artifact_with_config(args.scope.root, &summary, config)?;
    Ok(selected_step(args, &summary))
}

/// Write the `--summary-output` artifact for a command that builds its own
/// summary. Commands that render through [`print_report`] get this for free;
/// `adopt` and `doctor` keep their own detailed artifacts and call this
/// directly. Does nothing when `--summary-output` was not requested.
pub(crate) fn write_summary_artifact(
    root: &Path,
    summary: &CoreCommandSummaryV1,
) -> CargoAllowResult<()> {
    write_summary_artifact_with_config(root, summary, SUMMARY_OUTPUT.get())
}

/// Write the summary sidecar for a summary-supported command that exited on a
/// hard error, classified by its typed `E000x` code (#4393).
///
/// The sidecar is advisory and best effort: when the operation name or root
/// cannot be established, or the configured sidecar path itself cannot be
/// validated or written, this returns without writing and the command's own
/// error — reported on stderr with its exit code — remains the authoritative
/// failure channel. A consumer reading the sidecar therefore gets either the
/// success projection its command wrote or this typed failure classification,
/// never a missing file for a configured run that failed.
pub(crate) fn write_error_summary_artifact(
    context: Option<(&'static str, Option<PathBuf>)>,
    error: &CargoAllowError,
) {
    let Some((operation, root_override)) = context else {
        return;
    };
    let Some(config) = SUMMARY_OUTPUT.get() else {
        return;
    };
    let Ok(cwd) = std::env::current_dir() else {
        return;
    };
    let Ok(root) = allow_inventory::resolve_source_tree_root(root_override.as_deref(), cwd) else {
        return;
    };
    // The failure path holds no rendered detail artifact, so the subject keeps
    // the same unresolved `local-repository:current` identity the `init` and
    // `diff` summaries emit; the design-pending cross-command identity (#4393
    // gap 4) owns a better format for every surface at once.
    let inventory_source = if allow_inventory::git_worktree_metadata_present(&root) {
        "git_tracked"
    } else {
        "filesystem_fallback"
    };
    let Ok(summary) = build_error_summary(operation, inventory_source, error) else {
        return;
    };
    let _ = write_summary_artifact_with_config(&root, &summary, Some(config));
}

/// Pure projection shared with retained hard-error readback. Subject, effects
/// and claim boundaries come from this emitter, never from a claimed sidecar.
pub(crate) fn build_error_summary(
    operation: &str,
    inventory_source: &str,
    error: &CargoAllowError,
) -> Result<CoreCommandSummaryV1, String> {
    core_command_summary_from_error(
        env!("CARGO_PKG_VERSION"),
        operation,
        CoreSourceSubjectV1::worktree(
            "local-repository:current",
            format!("worktree:{inventory_source}:current-unpinned"),
        ),
        error,
        CoreCommandEffectsV1::read_only(vec![
            "the failed run recorded no completed repository effect; any partial on-disk state is described by the command's error output, not this summary".to_string(),
        ]),
        None,
        ClaimBoundaryV1::new(
            "the failed command's typed error classification and reason only",
        )
        .with_limitations(vec![
            "this error summary does not attest whether source scanning or evaluation completed".to_string(),
            "the failure classification does not establish, repair, or authorize any source exception".to_string(),
        ]),
    )
}

/// Reject a configured command-summary sidecar that aliases a mutation target.
/// This check is needed by commands whose mutation target is discovered rather
/// than supplied as an explicit command argument.
pub(crate) fn reject_configured_summary_output_collision(
    root: &Path,
    mutation_targets: &[&Path],
    message: &'static str,
) -> CargoAllowResult<()> {
    let Some(config) = SUMMARY_OUTPUT.get() else {
        return Ok(());
    };
    let validated = validate_summary_output_path(root, config)?;
    // A later artifact write cannot succeed through an existing file parent
    // or onto a directory. Catch those structural failures before mutation
    // instead of changing live policy and only then returning E0007 (#4714).
    preflight_summary_destination_structure(&validated.requested_path)?;
    for mutation_target in mutation_targets {
        let target = effortless_repo_edit::resolve_mutation_target(mutation_target, root)
            .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        if validated.target.target_fingerprint() == target.target_fingerprint() {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                message,
            ));
        }
    }
    Ok(())
}

/// Refuse deterministically impossible summary destinations without writes.
/// A later disk/permission failure remains possible; the writer rechecks its
/// canonical mutation target when actually publishing the sidecar (#4714).
fn preflight_summary_destination_structure(path: &Path) -> CargoAllowResult<()> {
    let mut candidate = path;
    loop {
        match std::fs::metadata(candidate) {
            Ok(metadata) => {
                let suitable = if candidate == path {
                    metadata.is_file()
                } else {
                    metadata.is_dir()
                };
                if !suitable {
                    return Err(CargoAllowError::with_kind(
                        CargoAllowErrorKind::Artifact,
                        format!(
                            "--command-summary-output {} is not a usable {}",
                            candidate.display(),
                            if candidate == path {
                                "file target"
                            } else {
                                "parent directory"
                            },
                        ),
                    ));
                }
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                candidate = candidate.parent().ok_or_else(|| {
                    CargoAllowError::with_kind(
                        CargoAllowErrorKind::Artifact,
                        "no existing --command-summary-output parent directory",
                    )
                })?;
            }
            Err(error) => {
                return Err(CargoAllowError::with_kind(
                    CargoAllowErrorKind::Artifact,
                    format!(
                        "cannot inspect --command-summary-output {}: {error}",
                        candidate.display()
                    ),
                ));
            }
        }
    }
}

fn write_summary_artifact_with_config(
    root: &Path,
    summary: &CoreCommandSummaryV1,
    summary_config: Option<&SummaryOutputConfig>,
) -> CargoAllowResult<()> {
    let Some(config) = summary_config else {
        return Ok(());
    };
    let validated = validate_summary_output_path(root, config)?;
    let json = render_core_command_summary_json(summary).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!("failed to render core command summary: {error}"),
        )
    })?;
    crate::report_outputs::write(&validated.requested_path, &format!("{json}\n"))
}

/// Already-evaluated facts shared by live report projection and retained readback.
/// This boundary does not contain findings to rescan or policy to reevaluate.
pub(crate) struct ReportSummaryFacts<'a> {
    pub(crate) command: &'a str,
    pub(crate) scope: crate::core_command_summary::CommandScope<'a>,
    pub(crate) selection: crate::reporting::ReportSelection<'a>,
    pub(crate) inventory_facts: crate::InventoryFacts,
    pub(crate) failed: bool,
    pub(crate) advisory_count: usize,
    pub(crate) subject: CoreSourceSubjectV1,
    /// The paired `--artifact-dir` target when artifact emission is active,
    /// so the operation's own write posture reflects the emitted files
    /// instead of a hardcoded read-only claim (#4566).
    pub(crate) artifact_emission: Option<&'a Path>,
}

fn build_report_summary(args: &ReportRenderArgs<'_>) -> CargoAllowResult<CoreCommandSummaryV1> {
    build_report_summary_from_facts(ReportSummaryFacts {
        command: args.command,
        scope: args.scope,
        selection: args.selection,
        inventory_facts: args.inventory_facts,
        failed: args.failed,
        advisory_count: report_advisory_count(args.outcomes, args.evidence),
        subject: report_subject(args)?,
        artifact_emission: args.artifact_emission,
    })
}

pub(crate) fn build_report_summary_from_facts(
    facts: ReportSummaryFacts<'_>,
) -> CargoAllowResult<CoreCommandSummaryV1> {
    let completeness = summary_completeness(&facts.inventory_facts);
    let advisory_count = facts.advisory_count;
    let federation_failure = facts.selection.federation.failure();
    let (result_class, posture, reason) = if completeness != CompletenessV1::Complete {
        (
            ResultClassV1::PartialData,
            CoreCommandPostureV1::Blocking,
            CoreCommandReasonV1 {
                code: format!("{}.partial_coverage", facts.command),
                message: {
                    let coverage = partial_coverage_reason(&facts.inventory_facts);
                    match federation_failure {
                        Some(reason) => format!("{reason}. {coverage}"),
                        None => coverage,
                    }
                },
            },
        )
    } else if facts.failed {
        (
            ResultClassV1::Findings,
            CoreCommandPostureV1::Blocking,
            CoreCommandReasonV1 {
                code: format!("{}.blocking_findings", facts.command),
                message: match (federation_failure, advisory_count) {
                    (Some(reason), _) => reason.to_owned(),
                    (None, 0) => {
                        "a repository check failed. Review the diagnostics for this run".to_string()
                    }
                    (None, _) => {
                        format!("{advisory_count} blocking or review outcome(s) require attention")
                    }
                },
            },
        )
    } else if advisory_count > 0 || federation_failure.is_some() {
        (
            ResultClassV1::Findings,
            CoreCommandPostureV1::Advisory,
            CoreCommandReasonV1 {
                code: format!("{}.advisory_findings", facts.command),
                message: match federation_failure {
                    Some(reason) => reason.to_owned(),
                    None => format!("{advisory_count} advisory or review outcome(s) remain"),
                },
            },
        )
    } else {
        (
            ResultClassV1::Completed,
            CoreCommandPostureV1::Satisfied,
            CoreCommandReasonV1 {
                code: format!("{}.satisfied", facts.command),
                message: "the selected source-exception posture is satisfied".to_string(),
            },
        )
    };

    let (primary_action, next_proof) = report_follow_ups(&facts, completeness);

    let subject = facts.subject;
    let mut limitations = vec![
        "cargo metadata, rustc, Clippy, build scripts, proc macros, tests, and repository code were not invoked"
            .to_string(),
        "macro expansion, type information, MIR, control flow, and data flow were not analyzed"
            .to_string(),
    ];
    limitations.extend(subject.limitations.iter().cloned());

    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: facts.command.to_string(),
        mode: None,
        profile: None,
        subject,
        result_class,
        posture,
        completeness,
        currentness: CurrentnessV1::Current,
        reason,
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        // #4566: with artifact emission active the operation writes the
        // rendered report files into --artifact-dir; the summary's own
        // write posture must name that instead of claiming read-only.
        operation_effects: facts
            .artifact_emission
            .map(|dir| {
                // The emitter resolves a relative --artifact-dir against the
                // process working directory, not against --root; name the
                // same location the write lands on (#4575 review).
                let resolved = if dir.is_absolute() {
                    dir.to_path_buf()
                } else {
                    std::env::current_dir()
                        .map(|cwd| cwd.join(dir))
                        .unwrap_or_else(|_| dir.to_path_buf())
                };
                let dir_text = crate::policy_config::portable_relative_under_root(
                    facts.scope.root,
                    &resolved,
                )
                .map(|relative| {
                    relative
                        .to_string_lossy()
                        .replace(std::path::MAIN_SEPARATOR, "/")
                })
                .unwrap_or_else(|_| resolved.display().to_string());
                CoreCommandEffectsV1 {
                    reads_repository: true,
                    writes_repository: true,
                    executes_repository_code: false,
                    invokes_network: false,
                    write_paths: vec![dir_text],
                    explicit_non_effects: vec![
                        "does not modify source, policy, Git, hooks, workflows, or GitHub settings".to_string(),
                        "writes only the rendered report artifacts under the artifact directory".to_string(),
                    ],
                }
            })
            .unwrap_or_else(|| {
                CoreCommandEffectsV1::read_only(vec![
                    "does not modify source, policy, Git, hooks, workflows, or GitHub settings".to_string(),
                    "does not execute repository code or external evidence tools".to_string(),
                ])
            }),
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(
            "cargo-allow evaluated selected source-tree syntax and source-exception ledger posture only",
        )
        .with_limitations(limitations),
    })
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("failed to build core command summary: {error}"),
        )
    })
}

fn report_follow_ups(
    facts: &ReportSummaryFacts<'_>,
    completeness: CompletenessV1,
) -> (Option<CoreCommandActionV1>, Option<CoreCommandActionV1>) {
    let selection = facts.selection;
    let compat = selection.policy == crate::reporting::ReportPolicy::Legacy;
    // Legacy config paths resolve against the original working directory.
    // Keep the absolute spelling even inside the root. CommandScope normally
    // makes a canonical policy relative to that root for a portable replay.
    let mut scope = facts.scope;
    let legacy_path = if compat {
        scope
            .config
            .take()
            .and_then(|path| std::path::absolute(path).ok())
    } else {
        None
    };
    let can_replay = scope.root.to_str().is_some()
        && (facts.scope.config.is_none()
            || scope
                .config
                .or(legacy_path.as_deref())
                .and_then(Path::to_str)
                .is_some());
    let action_args = |command: &str, options: &[&str]| {
        let mut argv = vec![command.to_owned()];
        argv.extend(options.iter().map(|value| (*value).to_owned()));
        if let Some(config) = legacy_path.as_deref().and_then(Path::to_str) {
            allow_report::push_option_value(&mut argv, "--config", config);
        }
        // The canonical audit follow-up is deliberately a full check.
        // In compatibility mode the kind selects the legacy policy dialect.
        if compat {
            argv.push("--compat".to_owned());
        }
        if (compat || command == "worklist")
            && let Some(kind) = selection.kind
        {
            argv.extend(["--kind".to_owned(), kind.to_owned()]);
        }
        argv
    };
    let needs_review = completeness != CompletenessV1::Complete
        || facts.advisory_count > 0
        || facts.failed
        // Even a clean audit normally suggests a check or adoption preview.
        // An unrepresentable path needs a decision in its place. Otherwise
        // the detailed report could suggest checking a different ledger.
        || (facts.command == "audit" && !can_replay)
        || selection.federation.failure().is_some();
    // Neither doctor nor worklist can read an index snapshot or a legacy
    // policy. A working-tree command could send the user to a different ledger.
    let review_title = if selection.federation.failure().is_some() {
        if facts.subject.kind == CoreSourceSubjectKindV1::Index {
            Some("Review .allow/config.toml and the registered ledgers for the selected Git index")
        } else {
            Some("Review .allow/config.toml and the registered ledgers in the selected repository")
        }
    } else if !can_replay {
        Some("Review the report locally using the original root and policy paths")
    } else if facts.subject.kind == CoreSourceSubjectKindV1::Index {
        Some("Review the source and policy in the Git index")
    } else if compat {
        Some("Review the legacy policy and coverage in this report")
    } else {
        None
    };
    let primary_action = if let Some(title) = review_title.filter(|_| needs_review) {
        Some(
            CoreCommandActionV1::decision(
                if facts.subject.kind == CoreSourceSubjectKindV1::Index
                    && selection.federation.failure().is_none()
                {
                    "check.inspect_index".to_owned()
                } else {
                    format!("{}.review_selection", facts.command)
                },
                title,
            )
            .with_contract(
                "the standard worklist or doctor command cannot reproduce this selection",
                "the operator reviews the original inputs and report",
                "review alone does not change policy or prove the gate",
            ),
        )
    } else if completeness != CompletenessV1::Complete {
        Some(
            scope.action(
                format!("{}.diagnose_coverage", facts.command),
                "Diagnose coverage",
                "cargo-allow",
                action_args("doctor", &[]),
            )
            .with_contract(
                "coverage limitations must be diagnosed before a clean result is possible",
                "the selected inventory, scanner, policy, and support limitations are explained",
                "doctor remains read-only and does not repair or authorize exceptions",
            ),
        )
    } else if can_replay && selection.policy == crate::reporting::ReportPolicy::Missing {
        Some(
            scope
                .action(
                    "audit.preview_adoption",
                    "Preview adoption",
                    "cargo-allow",
                    action_args("adopt", &[]),
                )
                .with_contract(
                    "audit found no policy for worklist or check to read",
                    "preview a read-only adoption recommendation for this repository",
                    "the preview does not write or approve a ledger",
                ),
        )
    } else if facts.advisory_count > 0 || facts.failed {
        Some(
            scope
                .action(
                    format!("{}.inspect_worklist", facts.command),
                    "Inspect the worklist",
                    "cargo-allow",
                    action_args("worklist", &["--format", "json"]),
                )
                .with_contract(
                    "the report contains one or more exact maintenance or repair outcomes",
                    "the current typed work items and their detailed actions are emitted",
                    "the worklist is guidance and does not mutate source or policy",
                ),
        )
    } else {
        None
    };

    let next_proof = (facts.command == "audit"
        && completeness == CompletenessV1::Complete
        && selection.policy != crate::reporting::ReportPolicy::Missing
        && selection.federation.failure().is_none()
        && can_replay)
        .then(|| {
            scope
                .action(
                    "audit.full_no_new_check",
                    "Run the enforcing no-new check",
                    "cargo-allow",
                    action_args("check", &["--mode", "no-new"]),
                )
                .with_contract(
                    "audit is informational even when its source inputs are complete",
                    "the current repository is evaluated under the no-new gate",
                    "the source-syntax gate does not prove compiled or runtime correctness",
                )
        });

    (primary_action, next_proof)
}

fn report_subject(args: &ReportRenderArgs<'_>) -> CargoAllowResult<CoreSourceSubjectV1> {
    Ok(report_subject_from_identity(
        &canonical_report_identity(args)?,
        args.inventory_facts,
        args.inventory_source_identity,
    ))
}

pub(crate) fn report_subject_from_identity(
    semantic_identity: &str,
    inventory_facts: crate::InventoryFacts,
    inventory_source_identity: Option<&str>,
) -> CoreSourceSubjectV1 {
    let (kind, portable_identity, limitations) = match inventory_source_identity {
        Some(identity) => (
            CoreSourceSubjectKindV1::Index,
            identity.to_string(),
            Vec::new(),
        ),
        None => (
            CoreSourceSubjectKindV1::Worktree,
            format!(
                "worktree:{}:current-unpinned",
                inventory_facts.source.as_str()
            ),
            vec![
                "the current worktree result is not bound to a commit, tree, or Git-index identity"
                    .to_string(),
            ],
        ),
    };
    CoreSourceSubjectV1 {
        kind,
        repository_identity: format!("local-repository:{semantic_identity}"),
        portable_identity,
        base: None,
        head: None,
        paths: Vec::new(),
        limitations,
    }
}

fn canonical_report_identity(args: &ReportRenderArgs<'_>) -> CargoAllowResult<String> {
    canonical_semantic_identity(&render_detail_json(args), None)
}

/// Derive a relocation-stable semantic identity from a command's own JSON
/// artifact.
///
/// Absolute roots, config paths, and run-scoped fields are scrubbed first so
/// the same repository content yields the same identity from any checkout
/// location or working directory.
///
/// `redact_root` additionally replaces the selected root wherever it is
/// embedded *inside* a string value — suggested commands, diagnostics, and
/// rendered paths — which key scrubbing alone cannot reach. Callers whose
/// artifacts already carry no root-derived prose pass `None` so their existing
/// identities are unaffected.
pub(crate) fn canonical_semantic_identity(
    artifact_json: &str,
    redact_root: Option<&Path>,
) -> CargoAllowResult<String> {
    let mut value: Value = serde_json::from_str(artifact_json).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!("failed to parse report identity input: {error}"),
        )
    })?;
    scrub_local_guidance(&mut value);
    scrub_non_semantic_fields(&mut value);
    if let Some(root) = redact_root {
        redact_root_text(&mut value, root);
    }
    sort_json_keys(&mut value);
    let bytes = serde_json::to_vec(&value).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!("failed to canonicalize report identity input: {error}"),
        )
    })?;
    Ok(allow_core::sha256_v1_bytes(&bytes))
}

/// A checkout name can change a command's quoting or suppress it entirely.
/// Hash the observations that produced the advice, even when the operator
/// has to select the repository manually. Only edit the digest input.
fn scrub_local_guidance(report: &mut Value) {
    fn remove_actions(section: &mut Value) {
        if let Some(fields) = section.as_object_mut() {
            for key in ["suggested_actions", "proof_commands", "proof_plans"] {
                fields.remove(key);
            }
        }
    }

    match report.get("schema_id").and_then(Value::as_str) {
        Some(allow_report::WHY_SCHEMA_ID | allow_report::EXPLAIN_SCHEMA_ID) => {
            if let Some(next) = report.get_mut("next") {
                remove_actions(next);
            }
        }
        Some(allow_report::WORKLIST_SCHEMA_ID) => {
            if let Some(items) = report.get_mut("work_items").and_then(Value::as_array_mut) {
                items.iter_mut().for_each(remove_actions);
            }
        }
        Some(allow_report::DOCTOR_SCHEMA_ID) => {
            if let Some(config) = report.get_mut("config").and_then(Value::as_object_mut) {
                config.remove("suggested_init_command");
            }
        }
        _ => {}
    }
}

fn scrub_non_semantic_fields(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for key in [
                "root",
                "source_tree_root",
                "policy_config",
                "started_at",
                "run_id",
            ] {
                map.remove(key);
            }
            for child in map.values_mut() {
                scrub_non_semantic_fields(child);
            }
        }
        Value::Array(values) => {
            for child in values {
                scrub_non_semantic_fields(child);
            }
        }
        _ => {}
    }
}

/// Replace every embedded occurrence of the selected root with a stable
/// placeholder, in both native and forward-slash spelling, so a relocated or
/// differently-spelled checkout of the same content hashes identically.
fn redact_root_text(value: &mut Value, root: &Path) {
    let spellings = root_spellings(root);
    if spellings.is_empty() {
        return;
    }
    redact_root_spellings(value, &spellings);
}

/// Every spelling of the root that can appear inside an artifact string.
///
/// A Windows artifact can carry the native backslash form, the portable
/// forward-slash form, and — because `#3180` strips the Win32 verbatim prefix
/// from operator-facing text while the resolved root may still carry it — the
/// prefix-stripped form of either. Longest first, so a longer spelling is never
/// left half-redacted by a shorter prefix of itself.
fn root_spellings(root: &Path) -> Vec<String> {
    let native = root.to_string_lossy().to_string();
    // `strip_win32_verbatim_prefix` returns the forward-slash form, so each
    // base is expanded into both separator spellings rather than assuming one.
    let bases = [
        native.clone(),
        allow_core::strip_win32_verbatim_prefix(&native),
    ];
    let mut spellings = Vec::new();
    for base in bases {
        spellings.push(base.replace('\\', "/"));
        spellings.push(base.replace('/', "\\"));
        spellings.push(base);
    }
    // A root that is only separators (`/` or `\`) would match every path
    // separator in the document and destroy its structure. Such a root is not a
    // real repository checkout, so redact nothing.
    spellings.retain(|spelling| {
        spelling
            .chars()
            .any(|character| !matches!(character, '/' | '\\'))
    });
    // A shell display can wrap a path in quotes or escape an apostrophe
    // inside it. Replace the whole argument, including any quoting, before
    // replacing a raw root so the checkout name cannot change the digest.
    let displayed: Vec<_> = spellings
        .iter()
        .filter_map(|spelling| allow_report::try_render_argv_for_display(spelling, &[]).ok())
        .collect();
    spellings.extend(displayed);
    // Longest first, so a longer spelling is never left half-redacted by a
    // shorter prefix of itself.
    spellings.sort_by(|left, right| right.len().cmp(&left.len()).then_with(|| left.cmp(right)));
    spellings.dedup();
    spellings
}

fn redact_root_spellings(value: &mut Value, spellings: &[String]) {
    const PLACEHOLDER: &str = "<repository-root>";
    match value {
        Value::Object(map) => {
            for child in map.values_mut() {
                redact_root_spellings(child, spellings);
            }
        }
        Value::Array(values) => {
            for child in values {
                redact_root_spellings(child, spellings);
            }
        }
        Value::String(text) => {
            for spelling in spellings {
                if text.contains(spelling.as_str()) {
                    *text = text.replace(spelling.as_str(), PLACEHOLDER);
                }
            }
        }
        _ => {}
    }
}

fn sort_json_keys(value: &mut Value) {
    match value {
        Value::Object(map) => {
            let mut entries = std::mem::take(map).into_iter().collect::<Vec<_>>();
            entries.sort_by(|left, right| left.0.cmp(&right.0));
            for (key, mut child) in entries {
                sort_json_keys(&mut child);
                map.insert(key, child);
            }
        }
        Value::Array(values) => {
            for child in values {
                sort_json_keys(child);
            }
        }
        _ => {}
    }
}

/// Map already-computed inventory facts onto summary coverage.
///
/// Every command that projects the common summary reads coverage from the same
/// facts its own report already carries, so `audit`, `check`, `explain`, `why`,
/// and `worklist` cannot disagree about whether a run was complete.
pub(crate) fn summary_completeness(facts: &crate::InventoryFacts) -> CompletenessV1 {
    if facts.rust_files_skipped > 0
        || facts.rust_files_with_parse_errors > 0
        || facts.inventory_skipped_paths > 0
        || facts.reparse_skipped_paths > 0
        || facts.deleted_tracked.unwrap_or(0) > 0
        || facts.empty_git_tracked
    {
        return CompletenessV1::Partial;
    }
    // `allow_inventory::inventory` assigns Partial before Fallback and
    // Scoped whenever deleted, submodule, or skipped paths exist (#4646).
    // The explicit Rust scanner checks above cover later read/parse
    // omissions.
    match facts.completeness {
        InventoryCompleteness::Complete | InventoryCompleteness::Scoped => CompletenessV1::Complete,
        InventoryCompleteness::Fallback | InventoryCompleteness::Partial => CompletenessV1::Partial,
    }
}

pub(crate) fn report_advisory_count(
    outcomes: &[allow_core::MatchOutcome],
    evidence: crate::EvidenceReportSummary,
) -> usize {
    let outcomes = outcomes
        .iter()
        .filter(|outcome| outcome.status != MatchStatus::Matched)
        .count();
    outcomes
        + evidence.policy_missing_evidence_entries
        + evidence.broken_evidence_links
        + evidence.weak_evidence_references
        + evidence.occurrence_headroom_entries
}

/// Explain, in the operator's own vocabulary, why coverage was not complete.
pub(crate) fn partial_coverage_reason(facts: &crate::InventoryFacts) -> String {
    let mut reasons = Vec::new();
    if facts.empty_git_tracked {
        reasons.push("Git reported no tracked files".to_string());
    }
    if facts.deleted_tracked.unwrap_or(0) > 0 {
        reasons.push(format!(
            "{} tracked path(s) are absent from the worktree",
            facts.deleted_tracked.unwrap_or(0)
        ));
    }
    if facts.rust_files_skipped > 0 {
        reasons.push(format!(
            "{} Rust file(s) were skipped",
            facts.rust_files_skipped
        ));
    }
    if facts.rust_files_with_parse_errors > 0 {
        reasons.push(format!(
            "{} Rust file(s) contained parse errors",
            facts.rust_files_with_parse_errors
        ));
    }
    if facts.inventory_skipped_paths > 0 {
        reasons.push(format!(
            "{} source path(s) were skipped by the inventory walk",
            facts.inventory_skipped_paths
        ));
    }
    if facts.reparse_skipped_paths > 0 {
        reasons.push(format!(
            "{} source path(s) behind directory links (junctions) were skipped",
            facts.reparse_skipped_paths
        ));
    }
    if matches!(
        facts.completeness,
        InventoryCompleteness::Fallback | InventoryCompleteness::Partial
    ) {
        reasons.push(format!(
            "inventory completeness is {}",
            facts.completeness.as_str()
        ));
    }
    if reasons.is_empty() {
        "source inventory or scanner coverage is incomplete".to_string()
    } else {
        reasons.join("; ")
    }
}

/// Generic repair commands assume the current working tree and default
/// policy. For a selected input, use the same action as the typed summary
/// instead of suggesting a second, less precise command further down.
fn selected_step(args: &ReportRenderArgs<'_>, summary: &CoreCommandSummaryV1) -> Option<String> {
    use crate::reporting::ReportPolicy;

    let selection = args.selection;
    let action = summary
        .primary_action
        .as_ref()
        .or(summary.next_proof.as_ref());
    // A default audit pins its ledger for replay, but the roadmap still
    // applies at the repo root unless a bare check would read an override.
    let default_policy = match selection.policy {
        ReportPolicy::Discovered => std::env::var_os("CARGO_ALLOW_CONFIG").is_none(),
        ReportPolicy::Canonical => args.scope.config.is_none(),
        ReportPolicy::Legacy | ReportPolicy::Missing => false,
    };
    if default_policy
        && action.is_none_or(|step| step.program.is_some())
        && selection.federation.failure().is_none()
        && selection.kind.is_none()
        && !args.scope.include_untracked
        && args.inventory_source_identity.is_none()
        && summary.completeness == CompletenessV1::Complete
        && std::fs::canonicalize(".").is_ok_and(|cwd| cwd == args.scope.root)
    {
        return None;
    }
    action
        .map(crate::core_command_summary::render_action_display)
        .map(|step| allow_report::sanitize_terminal_text(&step))
}

fn render_detail(args: &ReportRenderArgs<'_>, step: Option<&str>) -> String {
    let source_context = SourceTreeReportContext::new_with_identity(
        args.scope.root,
        args.inventory_facts,
        args.inventory_source_identity,
    );
    let mut context = source_context.report(Some(args.baseline_debt_entries));
    args.evidence.apply_to(&mut context);
    context.legacy_compatibility = args.legacy_compatibility;
    context.enforcement = args.enforcement;
    context.denied_classes = args.denied_classes;
    // #4677: an enforcing check that fails only through the completeness gate
    // has zero blocking outcomes to name. Compose the partial-coverage
    // explanation from the same facts the gate read so the human and markdown
    // failure labels disclose the cause instead of a bare `failed`.
    let partial_coverage_reason_text;
    if args.command == "check"
        && args.enforcement == Some(allow_report::RECEIPT_ENFORCEMENT_ENFORCING)
        && crate::check::check_selected_input_incomplete(&args.inventory_facts)
    {
        partial_coverage_reason_text = partial_coverage_reason(&args.inventory_facts);
        context.partial_coverage_reason = Some(&partial_coverage_reason_text);
    }
    context.style = if args.format == OutputFormat::Human && args.output.is_none() {
        crate::reporting::output_style()
    } else {
        allow_report::Style::PLAIN
    };
    if matches!(
        args.format,
        OutputFormat::Human | OutputFormat::Markdown | OutputFormat::Html
    ) {
        args.selection.federation.apply_to(&mut context);
    }
    let guidance = allow_report::ReportGuidance {
        next_step: step,
        outcome_failures: args.outcome_failures,
    };
    match args.format {
        OutputFormat::Human => allow_report::render_human_with_guidance(
            args.command,
            args.findings,
            args.outcomes,
            args.failed,
            context,
            guidance,
        ),
        OutputFormat::Json => allow_report::render_json_with_context(
            args.command,
            args.findings,
            args.outcomes,
            args.failed,
            context,
        ),
        OutputFormat::Html => allow_report::render_html_with_guidance(
            args.command,
            args.findings,
            args.outcomes,
            args.failed,
            context,
            guidance,
        ),
        OutputFormat::Sarif => allow_report::render_sarif_with_context(
            args.command,
            args.findings,
            args.outcomes,
            args.failed,
            context,
        ),
        OutputFormat::Markdown => allow_report::render_markdown_with_guidance(
            args.command,
            args.findings,
            args.outcomes,
            args.failed,
            context,
            guidance,
        ),
    }
}

fn render_detail_json(args: &ReportRenderArgs<'_>) -> String {
    let source_context = SourceTreeReportContext::new_with_identity(
        args.scope.root,
        args.inventory_facts,
        args.inventory_source_identity,
    );
    let mut context = source_context.report(Some(args.baseline_debt_entries));
    args.evidence.apply_to(&mut context);
    context.legacy_compatibility = args.legacy_compatibility;
    context.enforcement = args.enforcement;
    allow_report::render_json_with_context(
        args.command,
        args.findings,
        args.outcomes,
        args.failed,
        context,
    )
}

fn validate_summary_output_path(
    root: &Path,
    config: &SummaryOutputConfig,
) -> CargoAllowResult<ValidatedSummaryOutput> {
    let requested_path = resolve_summary_output_request(&config.path)?;
    Ok(ValidatedSummaryOutput {
        requested_path: requested_path.clone(),
        target: resolve_summary_output_target(root, &requested_path, config)?,
    })
}

/// Resolve the operator-requested summary sidecar path (#4363).
///
/// Relative paths resolve against the process working directory — the same
/// base as `--output` on the working-directory commands and `migrate --out`
/// (`adopt --output` resolves against the source-tree root) — and
/// absolute paths are kept verbatim. The caller then
/// fails closed with the `E0002_INVALID_CONFIG` containment error when the
/// resolved path falls outside the source-tree root, so a sidecar requested
/// from a scratch directory can never land silently inside the scanned tree.
fn resolve_summary_output_request(path: &Path) -> CargoAllowResult<PathBuf> {
    if path.is_absolute() {
        return Ok(path.to_path_buf());
    }
    let cwd = std::env::current_dir().map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!(
                "cannot resolve --command-summary-output against the working directory: {error}"
            ),
        )
    })?;
    Ok(cwd.join(path))
}

fn resolve_summary_output_target(
    root: &Path,
    path: &Path,
    config: &SummaryOutputConfig,
) -> CargoAllowResult<effortless_repo_edit::MutationTarget> {
    if let Err(error) = crate::assert_path_within_root(root, path) {
        // A path that is lexically inside the root but resolves outside it
        // through a symlinked ancestor is the escape the ownership check
        // below used to report as Usage; keep that kind. A lexically
        // outside path keeps the E0002 containment error.
        let lexical_root = effortless_repo_edit::canonicalize_lexically(root);
        let lexical_path = effortless_repo_edit::canonicalize_lexically(path);
        if lexical_path.starts_with(&lexical_root) {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--command-summary-output must resolve inside the source-tree root",
            ));
        }
        return Err(error);
    }
    let summary_target = effortless_repo_edit::resolve_mutation_target(path, root)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    if summary_target.ownership() != effortless_repo_edit::MutationTargetOwnership::SourceTreeOwned
    {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "--command-summary-output must resolve inside the source-tree root",
        ));
    }
    // Resolve each candidate against the base its own command writes with, so a
    // relative `--root` can neither hide a real collision nor invent one between
    // two paths that land on different files.
    for (base, conflict) in &config.conflicts {
        let candidate = match base {
            ConflictBase::SourceTreeRoot => resolve_under_root(root, conflict),
            ConflictBase::SourceTreeTargetBackup => {
                let policy = resolve_under_root(root, conflict);
                let target = effortless_repo_edit::resolve_mutation_target(&policy, root)
                    .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
                target.normalized_absolute().with_extension("toml.bak")
            }
            // An absolute conflict resolves to itself, so it needs no base at all.
            // Only a relative one has to consult the working directory, and if that
            // is unavailable the collision is undecidable — refuse rather than skip
            // the check, which would let the sidecar clobber the artifact silently.
            ConflictBase::WorkingDirectory if conflict.is_absolute() => conflict.clone(),
            ConflictBase::WorkingDirectory => {
                let cwd = std::env::current_dir().map_err(|error| {
                    CargoAllowError::with_kind(
                        CargoAllowErrorKind::Usage,
                        format!(
                            "cannot resolve --command-summary-output against the working directory to check for a conflict: {error}"
                        ),
                    )
                })?;
                resolve_under_root(&cwd, conflict)
            }
        };
        let candidate_target = effortless_repo_edit::resolve_mutation_target(&candidate, root)
            .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        // All configured conflicts are file-valued, including doctor's JSON
        // support bundle. Neither file may become the other's parent, even
        // before either exists. Component-aware canonical paths retain valid
        // prefix-lookalike siblings and supported parent aliases (#4714).
        let summary_path = summary_target.normalized_absolute();
        let candidate_path = candidate_target.normalized_absolute();
        if summary_target.target_fingerprint() == candidate_target.target_fingerprint()
            || summary_path.starts_with(candidate_path)
            || candidate_path.starts_with(summary_path)
        {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                "--command-summary-output must differ from --output, --receipt, and --config and must not contain or be beneath their file targets",
            ));
        }
    }
    // The conventional ledger location is an implicit collision even when no
    // explicit `--config` names it: commands discover that file on their own,
    // and `init` hands the operator exactly the untracked window where the
    // tracked-file check below cannot see it (#4507). The sidecar write is an
    // unconditional replace, so a summary path that lands on the live ledger
    // would destroy it while the summary claims "Writes: nothing".
    let conventional_ledger = resolve_under_root(root, Path::new("policy/allow.toml"));
    let conventional_target =
        effortless_repo_edit::resolve_mutation_target(&conventional_ledger, root)
            .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    if summary_target.target_fingerprint() == conventional_target.target_fingerprint() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "--command-summary-output may not overwrite the policy ledger at its default location",
        ));
    }
    reject_tracked_summary_output(root, summary_target.normalized_absolute())?;
    Ok(summary_target)
}

fn reject_tracked_summary_output(root: &Path, output: &Path) -> CargoAllowResult<()> {
    if !allow_inventory::git_worktree_metadata_present(root) {
        return Ok(());
    }
    let tracked = allow_inventory::git_ls_files(root).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            format!("cannot verify tracked summary-output collision: {error}"),
        )
    })?;
    let relative = output
        .strip_prefix(root)
        .map(allow_core::normalize_path)
        .unwrap_or_default();
    if tracked
        .iter()
        .any(|path| allow_core::normalize_path(path) == relative)
    {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "--command-summary-output may not overwrite a tracked or staged repository file",
        ));
    }
    Ok(())
}

fn resolve_under_root(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

#[cfg(test)]
mod tests;
