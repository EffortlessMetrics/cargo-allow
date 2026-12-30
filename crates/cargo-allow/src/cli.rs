use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand, ValueEnum};
use std::env;
use std::ffi::OsStr;
use std::path::PathBuf;

use crate::{
    add, adoption, audit, cadence, capabilities, changie, check, completions, diff, doctor,
    explain, extraction_parity_command, hooks, init, list, migrate, precommit_tool, propose, prune,
    reference, refresh, vocabulary, why, worklist,
};

mod campaign_closeout_command;
pub(crate) mod candidate_preparation_command;
mod ci_pregate_command;
mod core_command_migration_command;
mod dependency_graph_delta_command;
mod dependency_graph_evidence_command;
pub(crate) mod discovery;
mod frozen_subject_lock_command;
mod minimum_version_selection_command;
mod reconcile_package_publication_command;
pub(crate) mod release_authorization_command;
mod release_final_tag_bridge;
pub(crate) mod release_freeze_command;
mod release_freeze_rehearsal;
mod release_identity_command;
mod release_impact_command;
mod release_manifest_command;
mod review_disposition_command;
mod review_readiness_command;
mod workflow_construction_command;
mod workflow_date;
mod workflow_security_command;
mod workflow_syntax_command;

/// The selected GNU archive has the same bound at manifest and freeze readback.
const MAX_LINUX_ARCHIVE_BYTES: u64 = 12 * 1024 * 1024;

/// The one authoritative `--command-summary-output` supported set (#4393).
///
/// This is the exact set of router arms in `configure_summary_output` below.
/// The `--help` doc comment on the flag repeats it as prose because clap doc
/// comments cannot interpolate; `cli_help_names_the_supported_summary_set`
/// fails when the two drift. `docs/schemas/README.md` carries the same list.
pub(crate) const COMMAND_SUMMARY_SUPPORTED_COMMANDS: &str = "adopt, doctor, audit, check, diff, init, propose, add, refresh, prune, migrate, explain, why, and worklist";

#[derive(Debug, Parser)]
#[command(
    name = "cargo-allow",
    about = "Source-tree exception ledger and policy scanner for Rust repositories",
    version,
    propagate_version = true,
    help_template = discovery::root_help_template(),
    mut_subcommands = discovery::describe_command
)]
pub(crate) struct CargoAllowCli {
    /// Style human reports on stdout.
    ///
    /// `auto` detects a terminal, `always` forces color and `never` disables it.
    /// Machine formats, output files, `cadence` and `capabilities` stay plain.
    ///
    /// An explicit `always` or `never` takes priority over NO_COLOR, then CLICOLOR_FORCE,
    /// then CARGO_TERM_COLOR=never and finally terminal detection.
    #[arg(long, value_enum, default_value_t = ColorChoice::Auto, global = true)]
    pub(crate) color: ColorChoice,
    /// Shorten human reports. Keep the summary, result and counts while
    /// hiding the matched file list and advisory details.
    #[arg(short = 'q', long, global = true)]
    pub(crate) quiet: bool,
    /// Save a separate JSON command summary.
    ///
    /// Available for `adopt`, `doctor`, `audit`, `check`, `diff`, `init`, `propose`,
    /// `add`, `refresh`, `prune`, `migrate`, `explain`, `why`, and `worklist`.
    /// Use `--summary-output` on `add`, `propose` or `migrate` for their
    /// command-specific summaries.
    #[arg(long, global = true, value_name = "PATH")]
    pub(crate) command_summary_output: Option<PathBuf>,
    #[command(subcommand)]
    pub(crate) command: Option<CargoAllowCommand>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum ColorChoice {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Subcommand)]
pub(crate) enum CargoAllowCommand {
    /// Create policy/allow.toml by default. Preview with --dry-run.
    Init(init::InitArgs),
    /// Recommend one next step without changing policy. Scans may cache results.
    Adopt(adoption::AdoptionArgs),
    /// Inventory exceptions and policy health.
    Audit(audit::ReportArgs),
    /// CI gate for the exception ledger.
    Check(check::CheckArgs),
    /// Show the source-tree sensor capability and claim matrix.
    Capabilities(capabilities::CapabilitiesArgs),
    /// PR-oriented report with git changed files.
    Diff(diff::DiffArgs),
    /// List allow entries.
    List(list::ListArgs),
    /// Explain one allow entry.
    Explain(explain::ExplainArgs),
    /// Explain why a finding at a path/line is unreceipted.
    Why(why::WhyArgs),
    /// Preview one entry. Use --update to edit policy or --write to save a file.
    Add(add::AddArgs),
    /// Preview temporary baseline_debt entries. Save a draft with --write.
    Propose(propose::ProposeArgs),
    /// Emit actionable work items for humans or agents.
    Worklist(worklist::WorklistArgs),
    /// Classify policy lifecycle cadence at an explicit as-of date.
    Cadence(cadence::CadenceArgs),
    /// Convert legacy policy and write policy/allow.toml or the --output file.
    Migrate(migrate::MigrateArgs),
    /// Preview a location refresh for one entry. Apply with --write.
    Refresh(refresh::RefreshArgs),
    /// Preview stale entries. Remove them with --write.
    Prune(prune::PruneArgs),
    /// Validate local setup.
    Doctor(doctor::DoctorArgs),
    /// List finding kinds, evidence prefixes, and match statuses.
    Vocabulary(vocabulary::VocabularyArgs),
    /// Inspect the selected cargo-allow tool identity and capabilities.
    Tool(precommit_tool::ToolArgs),
    /// Generate a shell completion script.
    Completions(completions::CompletionsArgs),
    /// Generate a deterministic command reference with checked support metadata.
    Reference(reference::ReferenceArgs),
    /// Plan, inspect, apply, or remove checked local hooks.
    Hooks(hooks::HooksArgs),
    /// Emit development-only runtime parity evidence for extraction stages.
    #[command(hide = true)]
    ExtractionParity(extraction_parity_command::ParityArgs),
    /// Run the Rust-native Changie static sensor over one exact source subject.
    Changie(changie::ChangieArgs),
    /// Classify one package publication for manifest construction.
    #[command(hide = true)]
    ReconcilePackagePublication(
        reconcile_package_publication_command::ReconcilePackagePublicationArgs,
    ),
    /// Read back retained command-case evidence without executing a candidate.
    #[command(hide = true)]
    CommandMigrationEvidence(core_command_migration_command::CommandMigrationEvidenceArgs),
    /// Validate and project release identity for repository automation.
    #[command(hide = true)]
    ReleaseIdentity(release_identity_command::ReleaseIdentityArgs),
    /// Validate one out-of-tree release authorization against observed facts.
    #[command(hide = true)]
    ReleaseAuthorization(release_authorization_command::ReleaseAuthorizationArgs),
    /// Produce and validate the typed ReleaseManifestV2 release evidence.
    #[command(hide = true)]
    ReleaseManifest(release_manifest_command::ReleaseManifestArgs),
    /// Project release-candidate preparation without writing.
    #[command(hide = true)]
    PrepCandidate(candidate_preparation_command::PrepCandidateArgs),
    /// Compose and replay the final release freeze from retained evidence.
    #[command(hide = true)]
    ReleaseFreeze(release_freeze_command::ReleaseFreezeArgs),
    /// Apply typed final-tag driver reducers to bounded process input.
    #[command(hide = true)]
    ReleaseFinalTagBridge(release_final_tag_bridge::ReleaseFinalTagBridgeArgs),
    /// Evaluate the frozen-subject lock against ordinary mutation.
    #[command(hide = true)]
    FrozenSubjectLock(frozen_subject_lock_command::FrozenSubjectLockArgs),
    /// Verify one campaign closeout record against the live state.
    #[command(hide = true)]
    CampaignCloseout(campaign_closeout_command::CampaignCloseoutArgs),
    /// Verify one exact-head review disposition against a live source.
    #[command(hide = true)]
    ReviewDisposition(review_disposition_command::ReviewDispositionArgs),
    /// Project review state onto the stable readiness check context.
    #[command(hide = true)]
    ReviewReadiness(review_readiness_command::ReviewReadinessArgs),
    /// Evaluate the Stage 1 pre-gate aggregate.
    #[command(hide = true)]
    CiPregate(ci_pregate_command::CiPregateArgs),
    /// Grade the retained direct-floor receipts against the live tree.
    #[command(hide = true)]
    MinVersionDrift(minimum_version_selection_command::MinVersionDriftArgs),
    /// Grade the pinned syntax lane over the construction denominator.
    #[command(hide = true)]
    WorkflowSyntax(workflow_syntax_command::WorkflowSyntaxArgs),
    /// Grade the qualified security lane over the denominator.
    #[command(hide = true)]
    WorkflowSecurity(workflow_security_command::WorkflowSecurityArgs),
    /// Aggregate the construction lanes into one semantic report.
    #[command(hide = true)]
    WorkflowConstruction(workflow_construction_command::WorkflowConstructionArgs),
    /// Attach evidence authorities to one compiled dependency delta.
    #[command(hide = true)]
    DependencyGraphEvidence(dependency_graph_evidence_command::DependencyGraphEvidenceArgs),
    /// Compile a base/head dependency graph delta receipt.
    #[command(hide = true)]
    DependencyGraphDelta(dependency_graph_delta_command::DependencyGraphDeltaArgs),
    /// Route one exact subject through the release-impact rehearsal graph.
    #[command(hide = true)]
    ReleaseImpact(release_impact_command::ReleaseImpactArgs),
}

/// Resolve the process output style from the flag, the environment, and
/// terminal capability (#2572).
///
/// This is the only place the colour environment is read. `IsTerminal` comes
/// from std, so no dependency is needed for capability detection.
fn resolve_output_style(choice: ColorChoice) -> allow_report::Style {
    use std::io::IsTerminal;

    let no_color = env::var("NO_COLOR").ok();
    let clicolor_force = env::var("CLICOLOR_FORCE").ok();
    let cargo_term_color = env::var("CARGO_TERM_COLOR").ok();

    let (style, _reason) = allow_report::resolve_style(
        match choice {
            ColorChoice::Auto => allow_report::ColorChoice::Auto,
            ColorChoice::Always => allow_report::ColorChoice::Always,
            ColorChoice::Never => allow_report::ColorChoice::Never,
        },
        allow_report::StyleEnv {
            no_color: no_color.as_deref(),
            clicolor_force: clicolor_force.as_deref(),
            cargo_term_color: cargo_term_color.as_deref(),
            stdout_is_terminal: std::io::stdout().is_terminal(),
        },
    );
    style
}

fn suggest_manual(mut error: clap::Error) -> clap::Error {
    use clap::error::{ContextKind, ContextValue};

    // Clap considers hidden commands for typos. Keep other hints such as `hooks man` -> `plan`.
    if let Some(ContextValue::String(name)) = error.get(ContextKind::InvalidSubcommand)
        && name == "man"
        && let Some(ContextValue::Strings(hints)) = error.get(ContextKind::SuggestedSubcommand)
        && hints.as_slice() == ["command-migration-evidence"]
    {
        error.remove(ContextKind::SuggestedSubcommand);
        error.insert(
            ContextKind::Suggested,
            ContextValue::StyledStrs(vec!["use 'cargo-allow reference --format man'".into()]),
        );
    }
    error
}

pub(crate) fn run() -> CargoAllowResult<()> {
    // Preserve OS-native argv all the way into clap. `std::env::args()` panics
    // when any argument is not valid UTF-8, which rejected otherwise supported
    // Unix repository roots before staged delegation could pass the path to
    // `Command::arg` as an `OsStr` (#2883).
    let mut parser = CargoAllowCli::command();
    let matches = parser
        .try_get_matches_from_mut(normalized_args(env::args_os()))
        .map_err(suggest_manual)
        .unwrap_or_else(|error| error.exit());
    let mut cli = CargoAllowCli::from_arg_matches(&matches).unwrap_or_else(|error| error.exit());
    // Preserve the distinction between an omitted format and explicit human
    // output, even when a caller chose an extension such as .json (#3210).
    if let Some(CargoAllowCommand::Check(args)) = cli.command.as_mut()
        && !args.staged
        && !args.staged_identity_only
        && args.profile.is_none()
        && let Some((_, check)) = matches.subcommand()
        && check.value_source("format") == Some(clap::parser::ValueSource::DefaultValue)
    {
        args.format = check::infer_format_from_output(args.format, args.output.as_deref());
    }
    // One shared style decision for the whole process (#2572). Renderers do
    // not read the environment themselves; `print_report` applies this only to
    // human output going to stdout.
    crate::reporting::set_output_style(resolve_output_style(cli.color));
    if cli.quiet {
        // Report renderers check this env var to suppress non-essential output
        // (claim boundary, matched inventory, advisory outcomes). #2785.
        // Safety: set_var is safe here because we're single-threaded before
        // any scan/match work begins.
        unsafe {
            std::env::set_var("CARGO_ALLOW_QUIET", "1");
        }
    }
    let Some(command) = cli.command else {
        if cli.command_summary_output.is_some() {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                format!(
                    "--command-summary-output requires the {COMMAND_SUMMARY_SUPPORTED_COMMANDS} subcommand"
                ),
            ));
        }
        CargoAllowCli::command().print_help().map_err(|e| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!("failed to print help: {e}"),
            )
        })?;
        // Help already rendered through clap; the trailing blank line is prose
        // output, so route it through the shared emitter like any other report
        // text (an exited `--help | head` consumer must not panic).
        crate::emit_text(None, "")?;
        return Ok(());
    };
    configure_summary_output(cli.command_summary_output, &command)?;
    // A descriptor cannot select a repository. Reject conflicting options
    // before output preflight attempts to access that repository.
    if let CargoAllowCommand::Capabilities(args) = &command {
        capabilities::validate_provider_options(args)?;
    }
    if let CargoAllowCommand::ExtractionParity(args) = &command {
        extraction_parity_command::validate_fixture_environment(args)?;
    }
    if let Some(cmd) = matches
        .subcommand_name()
        .and_then(|name| parser.find_subcommand(name))
        && (!cmd.is_hide_set() || matches!(command, CargoAllowCommand::ExtractionParity(_)))
    {
        crate::report_outputs::configure(
            &matches,
            cmd.get_arguments().any(|arg| arg.get_id() == "root")
                && !matches!(&command, CargoAllowCommand::Capabilities(args) if args.provider_contract),
        )?;
    }
    let mut error_summary = crate::core_command_router::ErrorSummaryDisposition::Required;
    let result: CargoAllowResult<()> = match &command {
        CargoAllowCommand::Init(args) => init::cmd_init(args),
        CargoAllowCommand::Adopt(args) => {
            adoption::cmd_adopt_with_summary_disposition(args, &mut error_summary)
        }
        CargoAllowCommand::Audit(args) => audit::cmd_audit(args),
        CargoAllowCommand::Check(args) => check::cmd_check(args),
        CargoAllowCommand::Capabilities(args) => capabilities::cmd_capabilities(args),
        CargoAllowCommand::Diff(args) => diff::cmd_diff(args),
        CargoAllowCommand::List(args) => list::cmd_list(args),
        CargoAllowCommand::Explain(args) => explain::cmd_explain(args),
        CargoAllowCommand::Why(args) => why::cmd_why(args),
        CargoAllowCommand::Add(args) => add::cmd_add(args),
        CargoAllowCommand::Propose(args) => propose::cmd_propose(args),
        CargoAllowCommand::Worklist(args) => worklist::cmd_worklist(args),
        CargoAllowCommand::Cadence(args) => cadence::cmd_cadence(args),
        CargoAllowCommand::Migrate(args) => migrate::cmd_migrate(args),
        CargoAllowCommand::Refresh(args) => refresh::cmd_refresh(args),
        CargoAllowCommand::Prune(args) => prune::cmd_prune(args),
        CargoAllowCommand::Doctor(args) => {
            doctor::cmd_doctor_with_summary_disposition(args, &mut error_summary)
        }
        CargoAllowCommand::Vocabulary(args) => vocabulary::cmd_vocabulary(args),
        CargoAllowCommand::Tool(args) => precommit_tool::cmd_tool(args),
        CargoAllowCommand::Completions(args) => completions::cmd_completions(args),
        CargoAllowCommand::Reference(args) => reference::cmd_reference(args),
        CargoAllowCommand::Hooks(args) => hooks::cmd_hooks(args),
        CargoAllowCommand::ExtractionParity(args) => extraction_parity_command::cmd_parity(args),
        CargoAllowCommand::Changie(args) => changie::cmd_changie(&args.clone()),
        CargoAllowCommand::ReconcilePackagePublication(args) => {
            reconcile_package_publication_command::cmd_reconcile_package_publication(args)
        }
        CargoAllowCommand::CommandMigrationEvidence(args) => {
            core_command_migration_command::cmd_command_migration_evidence(args)
        }
        CargoAllowCommand::ReleaseIdentity(args) => {
            release_identity_command::cmd_release_identity(args)
        }
        CargoAllowCommand::ReleaseAuthorization(args) => {
            release_authorization_command::cmd_release_authorization(args)
        }
        CargoAllowCommand::ReleaseManifest(args) => {
            release_manifest_command::cmd_release_manifest(args)
        }
        CargoAllowCommand::PrepCandidate(args) => {
            candidate_preparation_command::cmd_prep_candidate(args)
        }
        CargoAllowCommand::ReleaseFreeze(args) => release_freeze_command::cmd_release_freeze(args),
        CargoAllowCommand::ReleaseFinalTagBridge(args) => {
            release_final_tag_bridge::cmd_release_final_tag_bridge(args)
        }
        CargoAllowCommand::FrozenSubjectLock(args) => {
            frozen_subject_lock_command::cmd_frozen_subject_lock(args)
        }
        CargoAllowCommand::CampaignCloseout(args) => {
            campaign_closeout_command::cmd_campaign_closeout(args)
        }
        CargoAllowCommand::ReviewDisposition(args) => {
            review_disposition_command::cmd_review_disposition(args)
        }
        CargoAllowCommand::ReviewReadiness(args) => {
            review_readiness_command::cmd_review_readiness(args)
        }
        CargoAllowCommand::CiPregate(args) => ci_pregate_command::cmd_ci_pregate(args),
        CargoAllowCommand::MinVersionDrift(args) => {
            minimum_version_selection_command::cmd_min_version_drift(args)
        }
        CargoAllowCommand::WorkflowSyntax(args) => {
            workflow_syntax_command::cmd_workflow_syntax(args)
        }
        CargoAllowCommand::WorkflowSecurity(args) => {
            workflow_security_command::cmd_workflow_security(args)
        }
        CargoAllowCommand::WorkflowConstruction(args) => {
            workflow_construction_command::cmd_workflow_construction(args)
        }
        CargoAllowCommand::DependencyGraphEvidence(args) => {
            dependency_graph_evidence_command::cmd_dependency_graph_evidence(args)
        }
        CargoAllowCommand::DependencyGraphDelta(args) => {
            dependency_graph_delta_command::cmd_dependency_graph_delta(args)
        }
        CargoAllowCommand::ReleaseImpact(args) => release_impact_command::cmd_release_impact(args),
    };
    // #4393: a summary-supported command that exits on a hard error still
    // writes its `--command-summary-output` sidecar, classified by the typed
    // error code, so the failure class is reachable through the sidecar.
    if let (Err(error), crate::core_command_router::ErrorSummaryDisposition::Required) =
        (result.as_ref(), error_summary)
    {
        crate::core_command_router::write_error_summary_artifact(
            summary_error_context(&command),
            error,
        );
    }
    result
}

/// The operation name and `--root` override a hard-error summary needs for
/// each `--command-summary-output` command (#4393).
///
/// This mirrors the supported-set arms in [`configure_summary_output`]; a
/// command outside the set has no sidecar to write, so the context is `None`.
fn summary_error_context(command: &CargoAllowCommand) -> Option<(&'static str, Option<PathBuf>)> {
    match command {
        CargoAllowCommand::Adopt(args) => Some(("adopt", args.root.root.clone())),
        CargoAllowCommand::Doctor(args) => Some(("doctor", args.root.root.clone())),
        CargoAllowCommand::Audit(args) => Some(("audit", args.root.root.clone())),
        CargoAllowCommand::Check(args) => Some(("check", args.root.root.clone())),
        CargoAllowCommand::Diff(args) => Some(("diff", args.root.root.clone())),
        CargoAllowCommand::Init(args) => Some(("init", args.root.root.clone())),
        CargoAllowCommand::Propose(args) => Some(("propose", args.root.root.clone())),
        CargoAllowCommand::Add(args) => Some(("add", args.root.root.clone())),
        CargoAllowCommand::Refresh(args) => Some(("refresh", args.root.root.clone())),
        CargoAllowCommand::Prune(args) => Some(("prune", args.root.root.clone())),
        CargoAllowCommand::Migrate(args) => {
            // Use the same tree as the output hold and mutation even when the
            // import selected a different checkout without an explicit --root.
            let root = migrate::migration_root(
                args.root.root.as_deref(),
                args.from.as_deref(),
                args.repo_policy.as_deref(),
            )
            .ok()?;
            Some(("migrate", Some(root)))
        }
        CargoAllowCommand::Explain(args) => Some(("explain", args.root.root.clone())),
        CargoAllowCommand::Why(args) => Some(("why", args.root.root.clone())),
        CargoAllowCommand::Worklist(args) => Some(("worklist", args.root.root.clone())),
        _ => None,
    }
}

fn configure_summary_output(
    summary_output: Option<PathBuf>,
    command: &CargoAllowCommand,
) -> CargoAllowResult<()> {
    let Some(path) = summary_output else {
        return Ok(());
    };
    use crate::core_command_router::ConflictBase::{
        SourceTreeRoot, SourceTreeTargetBackup, WorkingDirectory,
    };
    // `--config` is discovered under the source-tree root for every command, and
    // `adopt` resolves `--output` under the root as well. The rest write through
    // `emit_text`/`write_file`, which are relative to the working directory.
    let conflicts: Vec<_> = match command {
        CargoAllowCommand::Audit(args) if args.profile.is_none() => vec![
            (WorkingDirectory, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Check(args) if args.profile.is_none() && !args.staged_identity_only => {
            vec![
                (WorkingDirectory, args.output.clone()),
                (WorkingDirectory, args.receipt.clone()),
                (SourceTreeRoot, args.config.clone()),
            ]
        }
        CargoAllowCommand::Adopt(args) => vec![
            (SourceTreeRoot, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Doctor(args) if args.profile.is_none() => vec![
            (WorkingDirectory, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
            (WorkingDirectory, args.support_bundle.clone()),
        ],
        CargoAllowCommand::Explain(args) if args.profile.is_none() => vec![
            (WorkingDirectory, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        // `why --plan` writes a candidate add-finding plan, so the summary
        // sidecar must not be allowed to overwrite it.
        CargoAllowCommand::Why(args) => vec![
            (WorkingDirectory, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
            (WorkingDirectory, args.plan.clone()),
        ],
        CargoAllowCommand::Worklist(args) if args.profile.is_none() => vec![
            (WorkingDirectory, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Diff(args) => vec![
            (WorkingDirectory, args.output.clone()),
            (WorkingDirectory, args.receipt.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Init(args) if args.profile.is_none() => {
            // Reserve recovery bytes even for previews and error summaries.
            // Match write_file_no_overwrite's existing backup naming law;
            // the router resolves the policy before deriving its actual backup
            // on every validation, including preview and error emission.
            vec![
                (SourceTreeRoot, Some(args.config.clone())),
                (SourceTreeRoot, Some(args.config.with_extension("toml.bak"))),
                (SourceTreeTargetBackup, Some(args.config.clone())),
            ]
        }
        CargoAllowCommand::Propose(args) => vec![
            (WorkingDirectory, args.write.clone()),
            (WorkingDirectory, args.summary_output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Add(args) => vec![
            (WorkingDirectory, args.write.clone()),
            (WorkingDirectory, args.from_plan.clone()),
            (WorkingDirectory, args.summary_output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Refresh(args) => vec![
            (WorkingDirectory, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Prune(args) => vec![
            (WorkingDirectory, args.output.clone()),
            (SourceTreeRoot, args.config.clone()),
        ],
        CargoAllowCommand::Migrate(args) => vec![
            (WorkingDirectory, args.out.clone()),
            (WorkingDirectory, args.summary_output.clone()),
        ],
        _ => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                format!(
                    "--command-summary-output currently supports the source-exception {COMMAND_SUMMARY_SUPPORTED_COMMANDS} commands only"
                ),
            ));
        }
    }
    .into_iter()
    .filter_map(|(base, path)| path.map(|path| (base, path)))
    .collect();
    crate::core_command_router::configure_summary_output(
        crate::core_command_router::SummaryOutputConfig::new(path, conflicts),
    )
}

pub(crate) fn normalized_args<I, S>(args: I) -> Vec<S>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut args = args.into_iter().collect::<Vec<_>>();
    if let Some(index) = leading_cargo_allow_shim_index(&args) {
        args.remove(index);
    }
    args
}

/// Locate the cargo-plugin `allow` shim token (`cargo allow …`).
///
/// Cargo invokes this binary as `cargo-allow` and inserts a literal `allow`
/// before the real subcommand or root flags. Strip that shim when:
/// - a known subcommand follows (flags may appear in between), or
/// - only root flags follow (for example `cargo allow --version`).
///
/// Bare `cargo-allow allow` with no further tokens keeps `allow` so a future
/// `Allow` subcommand is not permanently reserved. Unknown non-flag tokens
/// after `allow` also keep it (for example `cargo-allow allow future-cmd`).
fn leading_cargo_allow_shim_index<S>(args: &[S]) -> Option<usize>
where
    S: AsRef<OsStr>,
{
    let mut tokens = args.iter().enumerate().skip(1);
    let mut shim = None;
    while let Some((index, arg)) = tokens.next() {
        let arg = arg.as_ref();
        match arg.to_str() {
            // Never reinterpret an option value (even "allow" or a command
            // name) as syntax. Leave option validation to Clap.
            Some("--color" | "--command-summary-output") => {
                tokens.next();
            }
            // A terminator ends option parsing. Keep any prefix we already
            // saw, but never look for a shim among the remaining operands.
            Some("--") => return shim,
            Some("allow") if shim.is_none() && tokens.len() > 0 => shim = Some(index),
            // Clap generates "help" when it builds the command. Its derive
            // already knows every declared subcommand, including hidden ones.
            Some("help") => return shim,
            Some(name) if CargoAllowCommand::has_subcommand(name) => return shim,
            _ if arg.as_encoded_bytes().starts_with(b"-") => {}
            _ => return None,
        }
    }
    shim
}

#[cfg(test)]
mod command_summary_supported_set_tests {
    use super::{COMMAND_SUMMARY_SUPPORTED_COMMANDS, CargoAllowCli, CargoAllowCommand};
    use clap::{CommandFactory, Subcommand};

    /// #4393: the supported set must be one list on every surface. The runtime
    /// messages interpolate [`COMMAND_SUMMARY_SUPPORTED_COMMANDS`] directly, so
    /// this pins the two surfaces that cannot interpolate: the flag's `--help`
    /// doc text and the set of real subcommands the list names.
    #[test]
    fn cli_help_names_the_supported_summary_set() {
        let flag_help = CargoAllowCli::command()
            .get_arguments()
            .find(|argument| argument.get_id() == "command_summary_output")
            .and_then(|argument| argument.get_long_help())
            .map(|help| help.to_string());
        for name in supported_summary_command_names() {
            assert!(
                flag_help
                    .as_deref()
                    .is_some_and(|help| help.contains(&format!("`{name}`"))),
                "--help must name `{name}` as a --command-summary-output command; flag help text: {flag_help:?}"
            );
        }
    }

    #[test]
    fn hooks_help_names_mutating_subcommands() {
        // #4333: the parent one-liner must not promise "without changing
        // the repository" while `apply`/`remove` mutate Git hooks.
        let about = CargoAllowCli::command()
            .find_subcommand("hooks")
            .and_then(|command| command.get_about())
            .map(|about| about.to_string());
        assert!(
            about
                .as_deref()
                .is_some_and(|text| text.contains("apply") && text.contains("remove")),
            "hooks --help must name apply/remove; about: {about:?}"
        );
        assert!(
            !about
                .as_deref()
                .is_some_and(|text| text.contains("without changing")),
            "hooks --help must not claim no repository change; about: {about:?}"
        );
    }

    #[test]
    fn supported_summary_set_names_only_real_subcommands() {
        for name in supported_summary_command_names() {
            assert!(
                CargoAllowCommand::has_subcommand(name),
                "supported summary set names `{name}`, which is not a subcommand"
            );
        }
    }

    /// Parse the prose list ("a, b, and c") back into its command names.
    fn supported_summary_command_names() -> Vec<&'static str> {
        COMMAND_SUMMARY_SUPPORTED_COMMANDS
            .split(", and ")
            .flat_map(|part| part.split(", "))
            .collect()
    }
}
