use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult, sha256_v1_bytes};
use clap::{Parser, Subcommand, ValueEnum};
use effortless_repo_edit::{
    assert_path_within_root, write_file, write_file_create_new_atomic_with_permissions,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

use crate::precommit_tool::{
    CargoAllowToolIdentityV1, ToolCompatibilityRequirement, ToolResultClass, ToolSelectionMode,
    ToolSelectionRequest, select_tool, verify_tool_unchanged,
};
use crate::{current_dir_with_prefix, emit_text};

const PLAN_SCHEMA: &str = "cargo-allow.local-hook-plan.v1";
const COMMAND: [&str; 4] = ["cargo-allow", "check", "--mode", "no-new"];

/// Preview and verify local hook plans, inspect status, or run a checked hook.
///
/// Applying or removing a managed hook requires explicit --accept. Keep the
/// selected plan and the apply receipt until removal.
#[derive(Debug, Clone, Parser)]
pub(crate) struct HooksArgs {
    #[command(subcommand)]
    pub(crate) command: HooksCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum HooksCommand {
    /// Preview the checked worktree-advisory hook plan.
    ///
    /// Repo-independent preview: plan resolves no Git root and no hook path,
    /// so it renders the same contract from any directory, including outside
    /// a repository; the `CARGO_ALLOW_ROOT` environment variable (#3230) is
    /// not honored either.
    Plan(HookPlanArgs),
    /// Report the managed Git-hook disposition without changing the repository.
    ///
    /// Resolves the Git root from the current directory only; the
    /// `CARGO_ALLOW_ROOT` environment variable (#3230) is not honored (#4362).
    Status(HookStatusArgs),
    /// Apply a plan only when the Git hook is absent or already managed.
    ///
    /// Resolves the Git root from the current directory only; the
    /// `CARGO_ALLOW_ROOT` environment variable (#3230) is not honored (#4362).
    Apply(HookApplyArgs),
    /// Remove only the exact managed hook created by an apply receipt.
    ///
    /// Resolves the Git root from the current directory only; the
    /// `CARGO_ALLOW_ROOT` environment variable (#3230) is not honored (#4362).
    Remove(HookRemoveArgs),
    /// Verify an explicitly selected cargo-allow executable offline.
    Verify(HookVerifyArgs),
    /// Execute the closed worktree check through an explicitly verified executable.
    ///
    /// The child scan inherits the ambient environment, so `CARGO_ALLOW_ROOT`
    /// (#3230) can steer the child scan root for fixture testing; the
    /// repo-scoped subcommands ignore it (#4362).
    Run(HookRunArgs),
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct HookPlanArgs {
    /// Hook stage to describe.
    #[arg(long, value_enum, default_value_t = HookStage::PreCommit)]
    pub(crate) stage: HookStage,
    /// Output format. Defaults to JSON for `--output` files (the machine
    /// artifact an apply step consumes) and human text for stdout.
    #[arg(long, value_enum)]
    pub(crate) format: Option<HookPlanFormat>,
    /// Write the plan to a file instead of stdout.
    #[arg(long)]
    pub(crate) output: Option<PathBuf>,
    /// Explicit executable for a runtime-verified hook plan. PATH lookup is never performed.
    #[arg(long)]
    pub(crate) binary: Option<PathBuf>,
    /// Expected immutable executable digest for a runtime-verified hook plan.
    #[arg(long)]
    pub(crate) digest: Option<String>,
    /// Selection policy for a runtime-verified hook plan.
    #[arg(long, value_enum, default_value_t = ToolSelectionMode::InstalledPinned)]
    pub(crate) mode: ToolSelectionMode,
    /// Expected build/source commit for a runtime-verified hook plan.
    #[arg(long)]
    pub(crate) expected_build_source_commit: Option<String>,
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct HookStatusArgs {
    /// Hook stage to inspect.
    #[arg(long, value_enum, default_value_t = HookStage::PreCommit)]
    pub(crate) stage: HookStage,
    /// Output format.
    #[arg(long, value_enum, default_value_t = HookPlanFormat::Human)]
    pub(crate) format: HookPlanFormat,
    /// Write the status to a file instead of stdout.
    #[arg(long)]
    pub(crate) output: Option<PathBuf>,
    /// Read the exact JSON plan whose managed hook should be inspected.
    #[arg(long)]
    pub(crate) plan: Option<PathBuf>,
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct HookApplyArgs {
    /// Read the exact JSON plan emitted by `hooks plan`.
    #[arg(long)]
    pub(crate) plan: PathBuf,
    /// Explicitly accept creating the managed hook when it is absent.
    #[arg(long)]
    pub(crate) accept: bool,
    /// Write the apply receipt to this path.
    #[arg(long)]
    pub(crate) receipt: Option<PathBuf>,
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct HookRemoveArgs {
    /// Read the exact apply receipt for the managed hook to remove.
    #[arg(long)]
    pub(crate) receipt: PathBuf,
    /// Read the exact JSON plan when removing a verified managed hook.
    #[arg(long)]
    pub(crate) plan: Option<PathBuf>,
    /// Explicitly accept removing the exact managed hook file.
    #[arg(long)]
    pub(crate) accept: bool,
    /// Write the removal receipt to this path.
    #[arg(long)]
    pub(crate) result_receipt: Option<PathBuf>,
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct HookVerifyArgs {
    /// Executable to verify; PATH lookup is never performed.
    #[arg(long)]
    pub(crate) binary: PathBuf,
    /// Expected immutable executable digest, for example sha256:v1:....
    #[arg(long)]
    pub(crate) digest: String,
    /// Selection policy. Published releases are required by default.
    #[arg(long, value_enum, default_value_t = ToolSelectionMode::InstalledPinned)]
    pub(crate) mode: ToolSelectionMode,
    /// Expected build/source commit, when the consumer has one.
    #[arg(long)]
    pub(crate) expected_build_source_commit: Option<String>,
    /// Output format.
    #[arg(long, value_enum, default_value_t = HookPlanFormat::Human)]
    pub(crate) format: HookPlanFormat,
    /// Write the verification report to a file instead of stdout.
    #[arg(long)]
    pub(crate) output: Option<PathBuf>,
}

#[derive(Debug, Clone, Parser)]
pub(crate) struct HookRunArgs {
    /// Executable to verify and run; PATH lookup is never performed.
    #[arg(long)]
    pub(crate) binary: PathBuf,
    /// Expected immutable executable digest, for example sha256:v1:....
    #[arg(long)]
    pub(crate) digest: String,
    /// Selection policy. Published releases are required by default.
    #[arg(long, value_enum, default_value_t = ToolSelectionMode::InstalledPinned)]
    pub(crate) mode: ToolSelectionMode,
    /// Expected build/source commit, when the consumer has one.
    #[arg(long)]
    pub(crate) expected_build_source_commit: Option<String>,
    /// Closed command to execute after `--`; only `check --mode no-new` is supported.
    #[arg(last = true, required = true)]
    pub(crate) command: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum HookStage {
    #[value(name = "pre-commit")]
    PreCommit,
    #[value(name = "pre-push")]
    PrePush,
}

impl HookStage {
    fn as_str(self) -> &'static str {
        match self {
            Self::PreCommit => "pre-commit",
            Self::PrePush => "pre-push",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum HookPlanFormat {
    Human,
    Json,
}

#[derive(Debug, Clone, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LocalHookPlanV1 {
    schema: String,
    stage: String,
    framework: String,
    source_subject: String,
    argv: Vec<String>,
    pass_filenames: bool,
    always_run: bool,
    binary_resolution: String,
    network_access: bool,
    repository_mutation: bool,
    ci_backstop: String,
    claim_boundary: String,
    installation: String,
    #[serde(default)]
    verified_runtime: Option<HookRuntimeV1>,
    #[serde(default)]
    plan_identity: String,
}

impl LocalHookPlanV1 {
    fn runtime_binary(&self) -> Option<&Path> {
        self.verified_runtime
            .as_ref()
            .map(|runtime| Path::new(&runtime.binary))
    }
}

#[derive(Debug, Clone, Deserialize, Eq, PartialEq, Serialize)]
struct HookRuntimeV1 {
    binary: String,
    digest: String,
    mode: ToolSelectionMode,
    expected_build_source_commit: Option<String>,
}

pub(crate) fn build_plan(stage: HookStage) -> LocalHookPlanV1 {
    build_plan_with_runtime(stage, None)
}

fn build_plan_with_runtime(
    stage: HookStage,
    verified_runtime: Option<HookRuntimeV1>,
) -> LocalHookPlanV1 {
    let (argv, binary_resolution, claim_boundary) = match verified_runtime.as_ref() {
        Some(runtime) => (
            runtime_argv(runtime),
            "explicit_verified_executable".to_string(),
            "Advisory no-new feedback over tracked worktree bytes through a runtime-verified executable; not exact staged-index or pushed-tree evidence.".to_string(),
        ),
        None => (
            COMMAND.iter().map(|value| (*value).to_string()).collect(),
            "ambient_path_installed_cargo_allow".to_string(),
            "Advisory no-new feedback over tracked worktree bytes; not exact staged-index or pushed-tree evidence.".to_string(),
        ),
    };
    let mut plan = LocalHookPlanV1 {
        schema: PLAN_SCHEMA.to_string(),
        stage: stage.as_str().to_string(),
        framework: "pre-commit".to_string(),
        source_subject: "tracked_worktree".to_string(),
        argv,
        pass_filenames: false,
        always_run: true,
        binary_resolution,
        network_access: false,
        repository_mutation: false,
        ci_backstop: "CI remains the authoritative merge backstop; --no-verify is not approval."
            .to_string(),
        claim_boundary,
        installation: "preview_only_no_files_written_no_existing_hook_overwritten".to_string(),
        verified_runtime,
        plan_identity: String::new(),
    };
    plan.plan_identity = plan_identity(&plan);
    plan
}

fn runtime_argv(runtime: &HookRuntimeV1) -> Vec<String> {
    let mut argv = vec![
        runtime.binary.clone(),
        "hooks".to_string(),
        "run".to_string(),
        "--binary".to_string(),
        runtime.binary.clone(),
        "--digest".to_string(),
        runtime.digest.clone(),
        "--mode".to_string(),
        selection_mode_arg(runtime.mode).to_string(),
    ];
    if let Some(commit) = &runtime.expected_build_source_commit {
        argv.extend(["--expected-build-source-commit".to_string(), commit.clone()]);
    }
    argv.extend([
        "--".to_string(),
        "check".to_string(),
        "--mode".to_string(),
        "no-new".to_string(),
    ]);
    argv
}

fn selection_mode_arg(mode: ToolSelectionMode) -> &'static str {
    match mode {
        ToolSelectionMode::InstalledPinned => "installed-pinned",
        ToolSelectionMode::ExplicitToolUnderTest => "explicit-tool-under-test",
    }
}

fn plan_identity(plan: &LocalHookPlanV1) -> String {
    let canonical = format!(
        "{PLAN_SCHEMA}\nschema={}\nstage={}\nframework={}\nsubject={}\nargv={}\npass_filenames={}\nalways_run={}\nbinary={}\nnetwork={}\nmutation={}\nci={}\nclaim={}\ninstallation={}",
        plan.schema,
        plan.stage,
        plan.framework,
        plan.source_subject,
        plan.argv.join("\0"),
        plan.pass_filenames,
        plan.always_run,
        plan.binary_resolution,
        plan.network_access,
        plan.repository_mutation,
        plan.ci_backstop,
        plan.claim_boundary,
        plan.installation,
    );
    sha256_v1_bytes(canonical.as_bytes())
}

pub(crate) fn cmd_hooks(args: &HooksArgs) -> CargoAllowResult<()> {
    match &args.command {
        HooksCommand::Plan(plan_args) => {
            let verified_runtime = plan_runtime(plan_args)?;
            if let Some(runtime) = &verified_runtime {
                verify_plan_runtime(runtime)?;
            }
            let plan = build_plan_with_runtime(plan_args.stage, verified_runtime);
            // #4695: an --output file is the machine artifact an apply step
            // consumes, so a non-explicit format defaults to JSON there;
            // stdout stays human by default.
            let format = plan_args.format.unwrap_or(if plan_args.output.is_some() {
                HookPlanFormat::Json
            } else {
                HookPlanFormat::Human
            });
            let rendered = match format {
                HookPlanFormat::Human => render_human(&plan),
                HookPlanFormat::Json => serde_json::to_string_pretty(&plan).map_err(|error| {
                    CargoAllowError::with_kind(
                        CargoAllowErrorKind::Artifact,
                        format!("failed to render hook plan: {error}"),
                    )
                })?,
            };
            emit_text(plan_args.output.as_deref(), &rendered)
        }
        HooksCommand::Status(status_args) => cmd_status(status_args),
        HooksCommand::Apply(apply_args) => cmd_apply(apply_args),
        HooksCommand::Remove(remove_args) => cmd_remove(remove_args),
        HooksCommand::Verify(verify_args) => cmd_verify(verify_args),
        HooksCommand::Run(run_args) => cmd_run(run_args),
    }
}

fn plan_runtime(args: &HookPlanArgs) -> CargoAllowResult<Option<HookRuntimeV1>> {
    match (&args.binary, &args.digest) {
        (None, None) if args.expected_build_source_commit.is_none() => Ok(None),
        (Some(binary), Some(digest)) => {
            if !binary.is_absolute() {
                return Err(CargoAllowError::with_kind(
                    CargoAllowErrorKind::Usage,
                    "runtime-verified hook plans require an absolute --binary path; PATH lookup is not allowed",
                ));
            }
            if digest.trim().is_empty() {
                return Err(CargoAllowError::with_kind(
                    CargoAllowErrorKind::Usage,
                    "runtime-verified hook plans require a non-empty --digest",
                ));
            }
            Ok(Some(HookRuntimeV1 {
                binary: binary.display().to_string(),
                digest: digest.clone(),
                mode: args.mode,
                expected_build_source_commit: args.expected_build_source_commit.clone(),
            }))
        }
        (Some(_), None) => Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "runtime-verified hook plans require --digest when --binary is supplied",
        )),
        (None, Some(_)) => Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "runtime-verified hook plans require --binary when --digest is supplied",
        )),
        (None, None) => Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "runtime-verified hook plans require --binary and --digest when --expected-build-source-commit is supplied",
        )),
    }
}

fn verify_plan_runtime(runtime: &HookRuntimeV1) -> CargoAllowResult<()> {
    let binary = Path::new(&runtime.binary);
    let identity = read_selected_tool_identity(binary)?;
    let request = selection_request(
        binary,
        &runtime.digest,
        runtime.mode,
        runtime.expected_build_source_commit.clone(),
    );
    select_tool(&request, identity, &ToolCompatibilityRequirement::current())
        .map(|_| ())
        .map_err(|failure| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Unsupported,
                format!(
                    "selected cargo-allow executable was not accepted for the hook plan: {failure}"
                ),
            )
        })
}

const HOOK_BINARY_VERIFICATION_SCHEMA: &str = "cargo-allow.local-hook-binary-verification.v1";

#[derive(Debug, Serialize)]
struct HookBinaryVerificationV1 {
    schema: &'static str,
    binary: String,
    expected_digest: String,
    mode: ToolSelectionMode,
    result: ToolResultClass,
    selected: bool,
    identity: Option<CargoAllowToolIdentityV1>,
    preview_evidence: bool,
    error: Option<String>,
    claim_boundary: &'static str,
}

fn cmd_verify(args: &HookVerifyArgs) -> CargoAllowResult<()> {
    let identity = read_selected_tool_identity(&args.binary)?;
    let request = selection_request(
        &args.binary,
        &args.digest,
        args.mode,
        args.expected_build_source_commit.clone(),
    );
    let result = select_tool(
        &request,
        identity.clone(),
        &ToolCompatibilityRequirement::current(),
    );
    let report = match &result {
        Ok(receipt) => HookBinaryVerificationV1 {
            schema: HOOK_BINARY_VERIFICATION_SCHEMA,
            binary: args.binary.display().to_string(),
            expected_digest: args.digest.clone(),
            mode: args.mode,
            result: receipt.result.clone(),
            selected: true,
            identity: Some(receipt.identity.clone()),
            preview_evidence: receipt.preview_evidence,
            error: None,
            claim_boundary: "Offline verification of one explicitly selected executable, its immutable digest, reported tool identity, and current capability generations; it does not install or execute a hook.",
        },
        Err(failure) => HookBinaryVerificationV1 {
            schema: HOOK_BINARY_VERIFICATION_SCHEMA,
            binary: args.binary.display().to_string(),
            expected_digest: args.digest.clone(),
            mode: args.mode,
            result: failure.result.clone(),
            selected: false,
            identity: Some(identity),
            preview_evidence: matches!(args.mode, ToolSelectionMode::ExplicitToolUnderTest),
            error: Some(failure.message.clone()),
            claim_boundary: "Offline verification of one explicitly selected executable, its immutable digest, reported tool identity, and current capability generations; it does not install or execute a hook.",
        },
    };
    let rendered = match args.format {
        HookPlanFormat::Json => serde_json::to_string_pretty(&report).map_err(|error| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!("failed to render hook binary verification JSON: {error}"),
            )
        })?,
        HookPlanFormat::Human => render_binary_verification(&report),
    };
    emit_text(args.output.as_deref(), &rendered)?;
    result.map(|_| ()).map_err(|failure| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Unsupported,
            format!(
                "selected cargo-allow executable was not accepted: {}",
                failure
            ),
        )
    })
}

#[cfg_attr(test, inline(never))]
fn cmd_run(args: &HookRunArgs) -> CargoAllowResult<()> {
    let expected_command = ["check", "--mode", "no-new"];
    if args.command.iter().map(String::as_str).collect::<Vec<_>>() != expected_command {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "hooks run only permits the exact `check --mode no-new` command",
        ));
    }
    let identity = read_selected_tool_identity(&args.binary)?;
    let request = selection_request(
        &args.binary,
        &args.digest,
        args.mode,
        args.expected_build_source_commit.clone(),
    );
    let receipt = select_tool(&request, identity, &ToolCompatibilityRequirement::current())
        .map_err(|failure| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Unsupported,
                format!("selected cargo-allow executable was not accepted: {failure}"),
            )
        })?;
    run_verified_command(
        &args.binary,
        &args.command,
        &receipt.executable_digest,
        verify_hook_binary,
        execute_hook_command,
    )
}

#[cfg_attr(test, inline(never))]
fn run_verified_command<Verify, Execute>(
    binary: &Path,
    command: &[String],
    digest: &str,
    mut verify: Verify,
    execute: Execute,
) -> CargoAllowResult<()>
where
    Verify: FnMut(&Path, &str) -> CargoAllowResult<()>,
    Execute: FnOnce(&Path, &[String]) -> CargoAllowResult<std::process::ExitStatus>,
{
    verify(binary, digest).map_err(|failure| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InstrumentFailure,
            format!("verified cargo-allow executable changed before hook run: {failure}"),
        )
    })?;
    let status = execute(binary, command).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InstrumentFailure,
            format!(
                "failed to execute verified cargo-allow executable `{}`: {error}",
                binary.display()
            ),
        )
    })?;
    verify(binary, digest).map_err(|failure| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InstrumentFailure,
            format!("verified cargo-allow executable changed during hook run: {failure}"),
        )
    })?;
    if !status.success() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::InstrumentFailure,
            format!(
                "verified hook command exited with {}",
                status
                    .code()
                    .map(|code| code.to_string())
                    .unwrap_or_else(|| "a signal".to_string())
            ),
        ));
    }
    Ok(())
}

fn verify_hook_binary(binary: &Path, digest: &str) -> CargoAllowResult<()> {
    verify_tool_unchanged(binary, digest).map_err(|failure| {
        CargoAllowError::with_kind(CargoAllowErrorKind::InstrumentFailure, failure.to_string())
    })
}

fn execute_hook_command(
    binary: &Path,
    command: &[String],
) -> CargoAllowResult<std::process::ExitStatus> {
    Command::new(binary)
        .args(command)
        .status()
        .map_err(|error| {
            CargoAllowError::with_kind(CargoAllowErrorKind::InstrumentFailure, error.to_string())
        })
}

#[cfg_attr(test, inline(never))]
fn read_selected_tool_identity(binary: &Path) -> CargoAllowResult<CargoAllowToolIdentityV1> {
    if !binary.is_absolute() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!(
                "selected cargo-allow executable `{}` must be an absolute path; PATH lookup is not allowed",
                binary.display()
            ),
        ));
    }
    let identity_output = Command::new(binary)
        .args(["tool", "identity", "--format", "json"])
        .output()
        .map_err(|error| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::InstrumentFailure,
                format!(
                "failed to invoke selected cargo-allow executable `{}` for tool identity: {error}",
                binary.display()
                ),
            )
        })?;
    if !identity_output.status.success() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::InstrumentFailure,
            format!(
                "selected cargo-allow executable `{}` could not report tool identity: {}",
                binary.display(),
                String::from_utf8_lossy(&identity_output.stderr).trim()
            ),
        ));
    }
    serde_json::from_slice(&identity_output.stdout).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InstrumentFailure,
            format!(
            "selected cargo-allow executable `{}` returned malformed tool identity JSON: {error}",
            binary.display()
            ),
        )
    })
}

#[cfg_attr(test, inline(never))]
fn selection_request(
    binary: &Path,
    digest: &str,
    mode: ToolSelectionMode,
    expected_build_source_commit: Option<String>,
) -> ToolSelectionRequest {
    ToolSelectionRequest {
        mode,
        executable: binary.to_path_buf(),
        expected_digest: Some(digest.to_string()),
        expected_build_source_commit,
        preview_authorized: matches!(mode, ToolSelectionMode::ExplicitToolUnderTest),
    }
}

#[derive(Debug, Serialize)]
struct HookStatusV1 {
    schema: &'static str,
    stage: String,
    plan_identity: String,
    hook_path: String,
    disposition: &'static str,
    repository_mutation: bool,
    claim_boundary: String,
}

#[derive(Debug, Serialize)]
struct HookApplyReceiptV1 {
    schema: &'static str,
    stage: String,
    plan_identity: String,
    hook_path: String,
    disposition: &'static str,
    operation: &'static str,
    applied: bool,
    rollback: &'static str,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadHookApplyReceiptV1 {
    schema: String,
    stage: String,
    plan_identity: String,
    hook_path: String,
    disposition: String,
    operation: String,
    applied: bool,
    rollback: String,
}

#[derive(Debug, Serialize)]
struct HookRemoveReceiptV1 {
    schema: &'static str,
    stage: String,
    plan_identity: String,
    hook_path: String,
    disposition: &'static str,
    operation: &'static str,
    removed: bool,
    rollback: &'static str,
}

const HOOK_STATUS_SCHEMA: &str = "cargo-allow.local-hook-status.v1";
const HOOK_APPLY_RECEIPT_SCHEMA: &str = "cargo-allow.local-hook-apply-receipt.v1";
const HOOK_REMOVE_RECEIPT_SCHEMA: &str = "cargo-allow.local-hook-remove-receipt.v1";
const MANAGED_BEGIN: &str = "# BEGIN cargo-allow managed hook: ";
const MANAGED_END: &str = "# END cargo-allow managed hook";
const MANAGED_SHEBANG: &str = "#!/bin/sh";
const MANAGED_HEADER: &str = "# cargo-allow managed hook; source subject: tracked_worktree";

fn cmd_status(args: &HookStatusArgs) -> CargoAllowResult<()> {
    let root = source_tree_root()?;
    let plan = if let Some(plan_path) = &args.plan {
        let plan = read_plan(plan_path)?;
        validate_plan(&plan)?;
        if plan.stage != args.stage.as_str() {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!(
                    "status plan targets `{}`, but `--stage` selected `{}`",
                    plan.stage,
                    args.stage.as_str()
                ),
            ));
        }
        plan
    } else {
        build_plan(args.stage)
    };
    let hook_path = hook_path(&root, args.stage)?;
    if let Some(output) = &args.output {
        crate::report_outputs::protect_plan_input(output, &hook_path)?;
        if let Some(binary) = plan.runtime_binary() {
            crate::report_outputs::protect_plan_input(output, binary)?;
        }
    }
    let disposition = hook_disposition(&hook_path, &plan)?;
    let status = HookStatusV1 {
        schema: HOOK_STATUS_SCHEMA,
        stage: plan.stage.clone(),
        plan_identity: plan.plan_identity.clone(),
        hook_path: portable_path(&root, &hook_path),
        disposition,
        repository_mutation: false,
        claim_boundary: "Read-only status of the exact managed Git-hook identity; it does not prove hook execution or exact staged-index evidence.".to_string(),
    };
    let rendered = match args.format {
        HookPlanFormat::Human => render_status(&status),
        HookPlanFormat::Json => serde_json::to_string_pretty(&status).map_err(|error| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!("failed to render hook status: {error}"),
            )
        })?,
    };
    crate::emit_text(args.output.as_deref(), &rendered)
}

fn cmd_apply(args: &HookApplyArgs) -> CargoAllowResult<()> {
    if !args.accept {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "hook apply is preview-safe by default; pass --accept to create the managed hook",
        )
        .with_next_step("rerun with `--accept` to create the managed hook."));
    }
    let root = source_tree_root()?;
    apply_resolved(args, &root)
}

/// The apply body after repo resolution; split out so tests can drive it
/// against a fixture root in-process instead of only through spawned
/// subprocesses.
fn apply_resolved(args: &HookApplyArgs, root: &Path) -> CargoAllowResult<()> {
    let plan = read_plan(&args.plan)?;
    validate_plan(&plan)?;
    let hook_path = hook_path(root, stage_from_str(&plan.stage)?)?;
    let receipt_path = args.receipt.clone().unwrap_or_else(|| {
        root.join("target/cargo-allow/hooks")
            .join(format!("{}.apply.receipt.json", plan.stage))
    });
    let mut inputs = vec![args.plan.as_path(), hook_path.as_path()];
    inputs.extend(plan.runtime_binary());
    let receipt_target =
        crate::report_outputs::Destination::hook_receipt(root, &receipt_path, &inputs)?;

    let disposition = hook_disposition(&hook_path, &plan)?;
    if matches!(disposition, "AlreadyPresent" | "Composed") {
        write_json_receipt(
            &receipt_target,
            &HookApplyReceiptV1 {
                schema: HOOK_APPLY_RECEIPT_SCHEMA,
                stage: plan.stage.clone(),
                plan_identity: plan.plan_identity.clone(),
                hook_path: portable_path(root, &hook_path),
                disposition,
                operation: "none",
                applied: false,
                rollback: "no mutation; the recognized managed block already matches this plan",
            },
        )?;
        crate::emit_text(
            None,
            &format!(
                "hooks apply: disposition {disposition} at {}; receipt: {}",
                hook_path.display(),
                receipt_path.display()
            ),
        )?;
        return Ok(());
    }
    if disposition != "Missing" {
        write_json_receipt(
            &receipt_target,
            &HookApplyReceiptV1 {
                schema: HOOK_APPLY_RECEIPT_SCHEMA,
                stage: plan.stage.clone(),
                plan_identity: plan.plan_identity.clone(),
                hook_path: portable_path(root, &hook_path),
                disposition,
                operation: "none",
                applied: false,
                rollback: "no mutation; manual merge is required and arbitrary hooks are never overwritten",
            },
        )?;
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Unsupported,
            format!(
                "existing hook has disposition {disposition}; no files were changed, see receipt {}",
                receipt_path.display()
            ),
        )
        .with_next_step(
            "merge the managed block manually per the apply receipt (or remove the foreign hook), then rerun `hooks apply --accept`.",
        ));
    }

    let contents = render_managed_hook(&plan);
    write_file_create_new_atomic_with_permissions(&hook_path, &contents, hook_permissions())
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    write_created_hook_receipt(root, &plan, &hook_path, &receipt_target)?;
    crate::emit_text(
        None,
        &format!(
            "hooks apply: created managed hook {}; receipt: {}",
            hook_path.display(),
            receipt_path.display()
        ),
    )?;
    Ok(())
}

pub(crate) fn write_created_hook_receipt(
    root: &Path,
    plan: &LocalHookPlanV1,
    hook_path: &Path,
    receipt_target: &crate::report_outputs::Destination,
) -> CargoAllowResult<()> {
    let receipt = HookApplyReceiptV1 {
        schema: HOOK_APPLY_RECEIPT_SCHEMA,
        stage: plan.stage.clone(),
        plan_identity: plan.plan_identity.clone(),
        hook_path: portable_path(root, hook_path),
        disposition: "Missing",
        operation: "create",
        applied: true,
        rollback: "run `cargo-allow hooks remove --receipt <this receipt> --accept`; verified plans also require `--plan <same plan>`",
    };
    write_json_receipt(receipt_target, &receipt).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!(
                "created managed hook {} but failed to write the apply receipt: {error}",
                hook_path.display()
            ),
        )
    })
}

fn cmd_remove(args: &HookRemoveArgs) -> CargoAllowResult<()> {
    if !args.accept {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "hook remove is preview-safe by default; pass --accept to remove the exact managed hook",
        )
        .with_next_step("rerun with `--accept` to remove the exact managed hook."));
    }

    let root = source_tree_root()?;
    remove_resolved(args, &root)
}

/// The remove body after repo resolution; split out so tests can drive it
/// against a fixture root in-process instead of only through spawned
/// subprocesses.
fn remove_resolved(args: &HookRemoveArgs, root: &Path) -> CargoAllowResult<()> {
    let receipt = read_apply_receipt(&args.receipt)?;
    let stage = stage_from_str(&receipt.stage)?;
    let plan = if let Some(plan_path) = &args.plan {
        let plan = read_plan(plan_path)?;
        validate_plan(&plan)?;
        if plan.stage != receipt.stage {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!(
                    "remove plan targets `{}`, but apply receipt targets `{}`",
                    plan.stage, receipt.stage
                ),
            ));
        }
        plan
    } else {
        build_plan(stage)
    };
    validate_apply_receipt(&receipt, &plan)?;
    let hook_path = hook_path(root, stage)?;
    let expected_hook_path = portable_path(root, &hook_path);
    if receipt.hook_path != expected_hook_path {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!(
                "apply receipt targets `{}`, but the current managed hook is `{expected_hook_path}`",
                receipt.hook_path
            ),
        ));
    }

    let result_receipt = args.result_receipt.clone().unwrap_or_else(|| {
        root.join("target/cargo-allow/hooks")
            .join(format!("{}.remove.receipt.json", plan.stage))
    });
    let mut inputs = vec![args.receipt.as_path(), hook_path.as_path()];
    inputs.extend(args.plan.as_deref());
    inputs.extend(plan.runtime_binary());
    let result_target =
        crate::report_outputs::Destination::hook_receipt(root, &result_receipt, &inputs)?;

    let finish = |receipt: &HookRemoveReceiptV1, action: &str| {
        finish_removal(&result_target, receipt, root, &result_receipt, || {
            crate::emit_text(
                None,
                &format!(
                    "hooks remove: {action} {}; receipt: {}",
                    hook_path.display(),
                    result_receipt.display()
                ),
            )
        })
    };

    let metadata = match fs::symlink_metadata(&hook_path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let receipt = HookRemoveReceiptV1 {
                schema: HOOK_REMOVE_RECEIPT_SCHEMA,
                stage: plan.stage,
                plan_identity: plan.plan_identity,
                hook_path: expected_hook_path,
                disposition: "Missing",
                operation: "none",
                removed: false,
                rollback: "no mutation; re-run hooks apply with a matching plan if the hook should be restored",
            };
            return finish(&receipt, "no managed hook at");
        }
        Err(error) => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!(
                    "failed to inspect existing hook {}: {error}",
                    hook_path.display()
                ),
            ));
        }
    };
    if metadata.file_type().is_symlink() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "managed hook removal refuses symbolic links; inspect and remove the link manually",
        ));
    }

    let contents = fs::read_to_string(&hook_path).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!(
                "failed to read managed hook {} before removal: {error}",
                hook_path.display()
            ),
        )
    })?;
    if normalize_hook_text(&contents) == normalize_hook_text(&render_managed_hook(&plan)) {
        fs::remove_file(&hook_path).map_err(|error| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!(
                    "failed to remove exact managed hook {}: {error}",
                    hook_path.display()
                ),
            )
        })?;
        let receipt = HookRemoveReceiptV1 {
            schema: HOOK_REMOVE_RECEIPT_SCHEMA,
            stage: plan.stage,
            plan_identity: plan.plan_identity,
            hook_path: expected_hook_path,
            disposition: "Managed",
            operation: "remove",
            removed: true,
            rollback: "re-run hooks plan for this stage and hooks apply with --accept to recreate the managed hook",
        };
        return finish(&receipt, "removed managed hook");
    }

    match locate_managed_block(&contents, &plan) {
        ManagedBlockPosture::Exact { start, end } => {
            let start = managed_prelude_start(&contents, start);
            match strip_managed_identity(&contents, start, end)? {
                Some(retained) => {
                    write_file(&hook_path, &retained)
                        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
                    let receipt = HookRemoveReceiptV1 {
                        schema: HOOK_REMOVE_RECEIPT_SCHEMA,
                        stage: plan.stage,
                        plan_identity: plan.plan_identity,
                        hook_path: expected_hook_path,
                        disposition: "Composed",
                        operation: "remove_block",
                        removed: true,
                        rollback: "re-run hooks plan for this stage and hooks apply with --accept to recreate the managed block",
                    };
                    finish(&receipt, "removed managed block from")
                }
                None => {
                    // Nothing user-authored remains around the managed
                    // identity, so remove the file entirely instead of
                    // leaving an orphan shebang or managed header that
                    // would block a later `hooks apply` (#4361).
                    fs::remove_file(&hook_path).map_err(|error| {
                        CargoAllowError::with_kind(
                            CargoAllowErrorKind::Artifact,
                            format!(
                                "failed to remove exact managed hook {}: {error}",
                                hook_path.display()
                            ),
                        )
                    })?;
                    let receipt = HookRemoveReceiptV1 {
                        schema: HOOK_REMOVE_RECEIPT_SCHEMA,
                        stage: plan.stage,
                        plan_identity: plan.plan_identity,
                        hook_path: expected_hook_path,
                        disposition: "Composed",
                        operation: "remove",
                        removed: true,
                        rollback: "re-run hooks plan for this stage and hooks apply with --accept to recreate the managed hook",
                    };
                    finish(&receipt, "removed managed block from")
                }
            }
        }
        ManagedBlockPosture::Missing => remove_conflict_receipt(
            &result_receipt,
            &result_target,
            &plan,
            expected_hook_path,
            "Changed",
            "managed hook is Changed: content changed and no exact managed block remains",
        ),
        ManagedBlockPosture::Malformed => remove_conflict_receipt(
            &result_receipt,
            &result_target,
            &plan,
            expected_hook_path,
            "Conflict",
            "managed hook is Conflict: it contains duplicate or malformed cargo-allow markers",
        ),
    }
}

// Never announce a removal before saving its result. Once the receipt
// exists, a reporting error can safely direct the caller to it.
fn finish_removal(
    target: &crate::report_outputs::Destination,
    receipt: &HookRemoveReceiptV1,
    root: &Path,
    result_receipt: &Path,
    report: impl FnOnce() -> CargoAllowResult<()>,
) -> CargoAllowResult<()> {
    write_json_receipt(target, receipt).map_err(|error| {
        if receipt.removed {
            error.with_next_step(
                "keep the apply receipt. The hook changed, so inspect it before retrying.",
            )
        } else {
            error
        }
    })?;
    report().map_err(|error| {
        let saved = match result_receipt.strip_prefix(root) {
            Ok(path) => format!("{path:?} (from the repository root)"),
            Err(_) if !result_receipt.has_root() => {
                format!("{result_receipt:?} (from the current directory)")
            }
            Err(_) => format!("{result_receipt:?}"),
        };
        error.with_next_step(format!(
            "inspect the saved removal receipt at {saved} before retrying."
        ))
    })
}

fn remove_conflict_receipt(
    result_receipt: &Path,
    result_target: &crate::report_outputs::Destination,
    plan: &LocalHookPlanV1,
    hook_path: String,
    disposition: &'static str,
    message: &str,
) -> CargoAllowResult<()> {
    let receipt = HookRemoveReceiptV1 {
        schema: HOOK_REMOVE_RECEIPT_SCHEMA,
        stage: plan.stage.clone(),
        plan_identity: plan.plan_identity.clone(),
        hook_path,
        disposition,
        operation: "none",
        removed: false,
        rollback: "no mutation; restore the exact managed identity or remove it manually after review",
    };
    write_json_receipt(result_target, &receipt)?;
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::Artifact,
        format!(
            "{message}; no files were changed, see receipt {}",
            result_receipt.display()
        ),
    ))
}

fn read_apply_receipt(path: &Path) -> CargoAllowResult<ReadHookApplyReceiptV1> {
    let bytes = fs::read_to_string(path).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!(
                "failed to read hook apply receipt {}: {error}",
                path.display()
            ),
        )
    })?;
    serde_json::from_str(&bytes).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!(
                "failed to parse hook apply receipt {}: {error}",
                path.display()
            ),
        )
    })
}

fn validate_apply_receipt(
    receipt: &ReadHookApplyReceiptV1,
    plan: &LocalHookPlanV1,
) -> CargoAllowResult<()> {
    if receipt.schema != HOOK_APPLY_RECEIPT_SCHEMA
        || receipt.stage != plan.stage
        || receipt.plan_identity != plan.plan_identity
        || receipt.rollback.is_empty()
    {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "hook apply receipt is not an exact successful create or recognized-block receipt for the current supported plan",
        ));
    }
    let exact_create =
        receipt.disposition == "Missing" && receipt.operation == "create" && receipt.applied;
    let exact_recognized_block =
        matches!(receipt.disposition.as_str(), "AlreadyPresent" | "Composed")
            && receipt.operation == "none"
            && !receipt.applied;
    if !exact_create && !exact_recognized_block {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "hook apply receipt is not an exact create or recognized-block receipt for the current supported plan",
        ));
    }
    Ok(())
}

fn hook_permissions() -> Option<fs::Permissions> {
    #[cfg(unix)]
    {
        Some(fs::Permissions::from_mode(0o755))
    }
    #[cfg(not(unix))]
    {
        None
    }
}

fn source_tree_root() -> CargoAllowResult<PathBuf> {
    let current = current_dir_with_prefix("failed to read current directory: ")?;
    allow_inventory::discover_source_tree_root(current)
}

fn read_plan(path: &Path) -> CargoAllowResult<LocalHookPlanV1> {
    let bytes = fs::read_to_string(path).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!("failed to read hook plan {}: {error}", path.display()),
        )
    })?;
    serde_json::from_str(&bytes).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!("failed to parse hook plan {}: {error}", path.display()),
        )
        .with_next_step(
            "regenerate the plan with `cargo-allow hooks plan --output <path>` (the plan \
             file must contain the JSON plan, not the human preview), repeating the \
             original --stage and any --binary/--digest runtime options — the default \
             plan is pre-commit with the ambient executable — then retry.",
        )
    })
}

fn validate_plan(plan: &LocalHookPlanV1) -> CargoAllowResult<()> {
    if plan.schema != PLAN_SCHEMA {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Unsupported,
            format!(
                "unsupported hook plan schema `{}`; expected `{PLAN_SCHEMA}`",
                plan.schema
            ),
        ));
    }
    if plan.plan_identity.is_empty() || plan.plan_identity != plan_identity(plan) {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "hook plan identity is missing or stale; regenerate it with `cargo-allow hooks plan --format json`",
        ));
    }
    let stage = stage_from_str(&plan.stage)?;
    match &plan.verified_runtime {
        Some(runtime)
            if !Path::new(&runtime.binary).is_absolute()
                || runtime.digest.trim().is_empty()
                || plan.argv != runtime_argv(runtime)
                || plan.binary_resolution != "explicit_verified_executable" =>
        {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                "runtime-verified hook plan does not match its declared executable contract",
            ));
        }
        _ => {}
    }
    if *plan != build_plan_with_runtime(stage, plan.verified_runtime.clone()) {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "hook plan is stale or outside the supported offline tracked-worktree contract; regenerate it from this cargo-allow binary",
        ));
    }
    Ok(())
}

fn stage_from_str(stage: &str) -> CargoAllowResult<HookStage> {
    match stage {
        "pre-commit" => Ok(HookStage::PreCommit),
        "pre-push" => Ok(HookStage::PrePush),
        other => Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Unsupported,
            format!("unsupported hook stage `{other}`"),
        )),
    }
}

fn hook_path(root: &Path, stage: HookStage) -> CargoAllowResult<PathBuf> {
    let hooks_dir = git_path(root, "hooks")?;
    let git_common_dir = git_path(root, "--git-common-dir")?;
    let git_common_dir = if git_common_dir.is_absolute() {
        git_common_dir
    } else {
        root.join(git_common_dir)
    };
    let git_common_dir = git_common_dir.canonicalize().map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            format!(
                "failed to canonicalize Git common directory {}: {error}",
                git_common_dir.display()
            ),
        )
    })?;
    let hooks_dir = if hooks_dir.is_absolute() {
        hooks_dir
    } else {
        root.join(hooks_dir)
    };
    assert_path_within_root(&git_common_dir, &hooks_dir)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    Ok(hooks_dir.join(stage.as_str()))
}

fn git_path(root: &Path, argument: &str) -> CargoAllowResult<PathBuf> {
    let git_args = match argument {
        "--git-common-dir" => vec!["rev-parse", "--git-common-dir"],
        "hooks" => vec!["rev-parse", "--git-path", "hooks"],
        other => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Inventory,
                format!("unsupported Git hook path query `{other}`"),
            ));
        }
    };
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(git_args)
        .output()
        .map_err(|error| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Inventory,
                format!("failed to invoke git for hook path: {error}"),
            )
        })?;
    if !output.status.success() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            format!(
                "git could not resolve hook path from the current directory; \
                 repo-scoped hooks commands resolve the Git root from the \
                 current directory and do not honor CARGO_ALLOW_ROOT (#3230): {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ),
        ));
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            "git returned an empty hook path",
        ));
    }
    Ok(PathBuf::from(value))
}

fn hook_disposition(path: &Path, plan: &LocalHookPlanV1) -> CargoAllowResult<&'static str> {
    let contents = match fs::read_to_string(path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok("Missing"),
        Err(error) => {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!(
                    "failed to inspect existing hook {}: {error}",
                    path.display()
                ),
            ));
        }
    };
    match locate_managed_block(&contents, plan) {
        ManagedBlockPosture::Exact { .. } => {
            if normalize_hook_text(&contents) == normalize_hook_text(&render_managed_hook(plan)) {
                return Ok("AlreadyPresent");
            }
            return Ok("Composed");
        }
        ManagedBlockPosture::Malformed => return Ok("Conflict"),
        ManagedBlockPosture::Missing => {}
    }
    Ok("ManualMerge")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManagedBlockPosture {
    Missing,
    Exact { start: usize, end: usize },
    Malformed,
}

fn locate_managed_block(text: &str, plan: &LocalHookPlanV1) -> ManagedBlockPosture {
    let expected = managed_block(plan)
        .lines()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let lines = text
        .split_inclusive('\n')
        .scan(0usize, |offset, raw| {
            let start = *offset;
            *offset += raw.len();
            let line = raw
                .strip_suffix('\n')
                .unwrap_or(raw)
                .strip_suffix('\r')
                .unwrap_or_else(|| raw.strip_suffix('\n').unwrap_or(raw));
            Some((start, *offset, line))
        })
        .collect::<Vec<_>>();

    let mut matches = Vec::new();
    for window in lines.windows(expected.len()) {
        if window
            .iter()
            .zip(&expected)
            .all(|((_, _, actual), expected)| *actual == expected)
        {
            let Some(first) = window.first() else {
                continue;
            };
            let Some(last) = window.last() else {
                continue;
            };
            matches.push((first.0, last.1));
        }
    }

    let has_marker = text.contains(MANAGED_BEGIN) || text.contains(MANAGED_END);
    match matches.first().copied() {
        Some((start, end)) if matches.len() == 1 => {
            if !has_marker_except_exact(text, (start, end), &expected) {
                ManagedBlockPosture::Exact { start, end }
            } else {
                ManagedBlockPosture::Malformed
            }
        }
        None if !has_marker => ManagedBlockPosture::Missing,
        _ => ManagedBlockPosture::Malformed,
    }
}

fn has_marker_except_exact(text: &str, exact: (usize, usize), expected: &[String]) -> bool {
    let Some(prefix) = text.get(..exact.0) else {
        return true;
    };
    let Some(suffix) = text.get(exact.1..) else {
        return true;
    };
    let Some(block) = text.get(exact.0..exact.1) else {
        return true;
    };
    let outside = format!("{prefix}{suffix}");
    outside.contains(MANAGED_BEGIN)
        || outside.contains(MANAGED_END)
        || expected
            .iter()
            .any(|line| line.starts_with(MANAGED_BEGIN) && block.matches(line).count() != 1)
}

fn managed_block(plan: &LocalHookPlanV1) -> String {
    format!(
        "{MANAGED_BEGIN}{}\nexec {}\n{MANAGED_END}",
        plan.plan_identity,
        plan.argv
            .iter()
            .map(|word| format!("'{}'", word.replace('\'', "'\\''")))
            .collect::<Vec<_>>()
            .join(" ")
    )
}

pub(crate) fn render_managed_hook(plan: &LocalHookPlanV1) -> String {
    format!(
        "{MANAGED_SHEBANG}\n{MANAGED_HEADER}\n{}\n",
        managed_block(plan)
    )
}

/// Byte offset where the managed identity begins: the managed block plus,
/// when they immediately precede the BEGIN marker, the managed shebang and
/// header lines that `render_managed_hook` writes outside the block (#4361).
/// The comparison tolerates CRLF line endings, matching the block locator's
/// own `\r`-stripping, so a CRLF composed hook loses its prelude too.
fn managed_prelude_start(contents: &str, block_start: usize) -> usize {
    let prelude = format!("{MANAGED_SHEBANG}\n{MANAGED_HEADER}\n");
    let prelude_crlf = format!("{MANAGED_SHEBANG}\r\n{MANAGED_HEADER}\r\n");
    match contents.get(..block_start) {
        Some(prefix) if prefix.ends_with(&prelude) => block_start - prelude.len(),
        Some(prefix) if prefix.ends_with(&prelude_crlf) => block_start - prelude_crlf.len(),
        _ => block_start,
    }
}

/// Retain the unrelated bytes around the managed identity. Returns `None`
/// when nothing user-authored remains, so the caller can remove the file
/// entirely instead of leaving an orphan shebang and managed header (#4361).
fn strip_managed_identity(
    contents: &str,
    start: usize,
    end: usize,
) -> CargoAllowResult<Option<String>> {
    let prefix = contents.get(..start).ok_or_else(|| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Scan,
            "managed hook block boundary was not valid UTF-8",
        )
    })?;
    let suffix = contents.get(end..).ok_or_else(|| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Scan,
            "managed hook block boundary was not valid UTF-8",
        )
    })?;
    let mut retained = String::with_capacity(contents.len() - (end - start));
    retained.push_str(prefix);
    retained.push_str(suffix);
    if retained.chars().all(char::is_whitespace) {
        return Ok(None);
    }
    Ok(Some(retained))
}

fn normalize_hook_text(text: &str) -> String {
    text.replace("\r\n", "\n")
}

fn portable_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|relative| relative.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"))
}

fn write_json_receipt<T: Serialize>(
    path: &crate::report_outputs::Destination,
    receipt: &T,
) -> CargoAllowResult<()> {
    let rendered = serde_json::to_string_pretty(receipt).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!("failed to render hook receipt: {error}"),
        )
    })?;
    path.write(
        &format!("{rendered}\n"),
        effortless_repo_edit::SingleTargetApplyMode::AtomicReplace,
    )
}

fn render_status(status: &HookStatusV1) -> String {
    format!(
        "Local hook status\n\
stage: {}\n\
hook: {}\n\
disposition: {}\n\
plan identity: {}\n\
repository mutation: {}\n\
claim boundary: {}",
        status.stage,
        status.hook_path,
        status.disposition,
        status.plan_identity,
        status.repository_mutation,
        status.claim_boundary,
    )
}

fn render_binary_verification(report: &HookBinaryVerificationV1) -> String {
    let digest = report
        .identity
        .as_ref()
        .map(|identity| identity.executable_digest.as_str())
        .unwrap_or("unavailable");
    format!(
        "Hook binary verification\n\
schema: {}\n\
binary: {}\n\
expected digest: {}\n\
observed digest: {}\n\
mode: {:?}\n\
result: {:?}\n\
selected: {}\n\
preview evidence: {}\n\
claim boundary: {}{}",
        report.schema,
        report.binary,
        report.expected_digest,
        digest,
        report.mode,
        report.result,
        report.selected,
        report.preview_evidence,
        report.claim_boundary,
        report
            .error
            .as_deref()
            .map(|error| format!("\nerror: {error}"))
            .unwrap_or_default(),
    )
}

fn render_human(plan: &LocalHookPlanV1) -> String {
    format!(
        "Local hook plan (preview only)\n\
schema: {}\n\
stage: {}\n\
framework: {}\n\
source subject: {}\n\
command: {}\n\
binary: {}\n\
pass filenames: {}\n\
always run: {}\n\
network access: {}\n\
repository mutation: {}\n\
installation: {}\n\
CI backstop: {}\n\
claim boundary: {}",
        plan.schema,
        plan.stage,
        plan.framework,
        plan.source_subject,
        plan.argv.join(" "),
        plan.binary_resolution,
        plan.pass_filenames,
        plan.always_run,
        plan.network_access,
        plan.repository_mutation,
        plan.installation,
        plan.ci_backstop,
        plan.claim_boundary,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn output_path(format: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "cargo-allow-hook-plan-{format}-{}",
            std::process::id()
        ))
    }

    fn render_to_file(stage: HookStage, format: HookPlanFormat) -> Result<String, String> {
        let path = output_path(match format {
            HookPlanFormat::Human => "human",
            HookPlanFormat::Json => "json",
        });
        let args = HooksArgs {
            command: HooksCommand::Plan(HookPlanArgs {
                stage,
                format: Some(format),
                output: Some(path.clone()),
                binary: None,
                digest: None,
                mode: ToolSelectionMode::InstalledPinned,
                expected_build_source_commit: None,
            }),
        };
        let result = cmd_hooks(&args).map_err(|error| error.to_string());
        let contents = fs::read_to_string(&path).map_err(|error| error.to_string());
        let _ = fs::remove_file(&path);
        result.and(contents)
    }

    /// #4695: with no explicit --format, an --output file carries the JSON
    /// plan (the artifact an apply step consumes), not the human preview.
    #[test]
    fn plan_output_defaults_to_json_for_the_apply_step() -> Result<(), String> {
        let path = output_path("default-output");
        let args = HooksArgs {
            command: HooksCommand::Plan(HookPlanArgs {
                stage: HookStage::PreCommit,
                format: None,
                output: Some(path.clone()),
                binary: None,
                digest: None,
                mode: ToolSelectionMode::InstalledPinned,
                expected_build_source_commit: None,
            }),
        };
        let result = cmd_hooks(&args).map_err(|error| error.to_string());
        let contents = fs::read_to_string(&path).map_err(|error| error.to_string());
        let _ = fs::remove_file(&path);
        let contents = result.and(contents)?;
        let parsed: serde_json::Value =
            serde_json::from_str(&contents).map_err(|error| error.to_string())?;
        if parsed.get("schema") != Some(&serde_json::json!(PLAN_SCHEMA)) {
            return Err("default --output must carry the JSON plan".to_string());
        }
        Ok(())
    }

    #[test]
    fn plan_json_is_subject_honest_and_non_mutating() -> Result<(), String> {
        let plan = build_plan(HookStage::PreCommit);
        let json = serde_json::to_value(&plan).map_err(|error| error.to_string())?;
        for (pointer, expected) in [
            ("/schema", PLAN_SCHEMA),
            ("/stage", "pre-commit"),
            ("/source_subject", "tracked_worktree"),
            ("/binary_resolution", "ambient_path_installed_cargo_allow"),
            (
                "/installation",
                "preview_only_no_files_written_no_existing_hook_overwritten",
            ),
        ] {
            if json.pointer(pointer).and_then(serde_json::Value::as_str) != Some(expected) {
                return Err(format!("{pointer} did not retain `{expected}`"));
            }
        }
        if json.pointer("/repository_mutation") != Some(&serde_json::Value::Bool(false))
            || json.pointer("/network_access") != Some(&serde_json::Value::Bool(false))
        {
            return Err("hook plan must be read-only and offline".to_string());
        }
        if json.get("argv")
            != Some(&serde_json::json!([
                "cargo-allow",
                "check",
                "--mode",
                "no-new"
            ]))
        {
            return Err("hook plan argv drifted from the checked hook template".to_string());
        }
        Ok(())
    }

    #[test]
    fn plan_supports_both_checked_hook_stages() -> Result<(), String> {
        if build_plan(HookStage::PreCommit).stage != "pre-commit"
            || build_plan(HookStage::PrePush).stage != "pre-push"
        {
            return Err("hook stage projection did not preserve the checked stages".to_string());
        }
        let human = render_human(&build_plan(HookStage::PrePush));
        for text in ["pre-push", "tracked_worktree", "not exact staged-index"] {
            if !human.contains(text) {
                return Err(format!("human hook plan omitted `{text}`"));
            }
        }
        Ok(())
    }

    #[test]
    fn command_emits_human_and_json_plans_to_requested_files() -> Result<(), String> {
        let human = render_to_file(HookStage::PrePush, HookPlanFormat::Human)?;
        if !human.starts_with("Local hook plan (preview only)")
            || !human.contains("stage: pre-push")
        {
            return Err("human hook plan output did not preserve the selected stage".to_string());
        }

        let json = render_to_file(HookStage::PreCommit, HookPlanFormat::Json)?;
        let value: serde_json::Value =
            serde_json::from_str(&json).map_err(|error| error.to_string())?;
        if value.get("stage").and_then(serde_json::Value::as_str) != Some("pre-commit")
            || value.get("schema").and_then(serde_json::Value::as_str) != Some(PLAN_SCHEMA)
        {
            return Err("JSON hook plan output did not preserve its contract".to_string());
        }
        Ok(())
    }

    #[test]
    fn apply_rejects_stale_or_unsupported_plan_identity() -> Result<(), String> {
        let mut stale = build_plan(HookStage::PreCommit);
        stale.plan_identity = "stale-plan".to_string();
        if validate_plan(&stale).is_ok() {
            return Err("stale plan identity was accepted".to_string());
        }

        let mut unsupported = build_plan(HookStage::PreCommit);
        unsupported.source_subject = "exact_staged_index".to_string();
        unsupported.plan_identity = plan_identity(&unsupported);
        if validate_plan(&unsupported).is_ok() {
            return Err("unsupported source subject was accepted".to_string());
        }
        Ok(())
    }

    #[test]
    fn apply_requires_explicit_acceptance_before_reading_the_plan() -> Result<(), String> {
        let args = HookApplyArgs {
            plan: PathBuf::from("does-not-exist.json"),
            accept: false,
            receipt: None,
        };
        let error = cmd_apply(&args)
            .err()
            .ok_or_else(|| "apply ran without --accept".to_string())?;
        if !error.to_string().contains("--accept") {
            return Err("apply did not name the --accept gate".to_string());
        }
        Ok(())
    }

    fn built_binary() -> Result<Option<PathBuf>, String> {
        let current = std::env::current_exe().map_err(|error| error.to_string())?;
        let target_debug = current
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| "test executable was not under target/debug/deps".to_string())?;
        let binary = target_debug.join(format!("cargo-allow{}", std::env::consts::EXE_SUFFIX));
        if !binary.is_file() {
            return Ok(None);
        }
        Ok(Some(binary))
    }

    fn binary_digest(binary: &Path) -> Result<String, String> {
        let output = std::process::Command::new(binary)
            .args(["tool", "identity", "--format", "json"])
            .output()
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "built cargo-allow identity failed: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let identity: CargoAllowToolIdentityV1 =
            serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())?;
        Ok(identity.executable_digest)
    }

    #[test]
    fn run_rejects_unapproved_commands_before_binary_selection() -> Result<(), String> {
        let args = HookRunArgs {
            binary: PathBuf::from("does-not-exist"),
            digest: "sha256:v1:unused".to_string(),
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
            command: vec!["audit".to_string()],
        };
        let error = cmd_run(&args)
            .err()
            .ok_or_else(|| "unapproved hook command was accepted".to_string())?;
        if error.kind() != CargoAllowErrorKind::Usage {
            return Err(format!(
                "unapproved hook command had kind {}, expected usage",
                error.kind()
            ));
        }
        if !error.to_string().contains("only permits") {
            return Err("unapproved hook command did not name the closed contract".to_string());
        }
        Ok(())
    }

    #[test]
    fn run_rejects_relative_binary_before_path_lookup() -> Result<(), String> {
        let args = HookRunArgs {
            binary: PathBuf::from("cargo-allow"),
            digest: "sha256:v1:unused".to_string(),
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
            command: vec![
                "check".to_string(),
                "--mode".to_string(),
                "no-new".to_string(),
            ],
        };
        let error = cmd_run(&args)
            .err()
            .ok_or_else(|| "relative hook binary was accepted".to_string())?;
        if error.kind() != CargoAllowErrorKind::Usage {
            return Err(format!(
                "relative hook binary had kind {}, expected usage",
                error.kind()
            ));
        }
        if !error.to_string().contains("absolute path") {
            return Err("relative hook binary did not name the path requirement".to_string());
        }
        Ok(())
    }

    #[test]
    fn run_rejects_digest_mismatch_before_execution() -> Result<(), String> {
        let Some(binary) = built_binary()? else {
            eprintln!(
                "skipped: the built cargo-allow binary is absent, so this live probe cannot run"
            );
            return Ok(());
        };
        let args = HookRunArgs {
            binary,
            digest: "sha256:v1:deliberate-mismatch".to_string(),
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
            command: vec![
                "check".to_string(),
                "--mode".to_string(),
                "no-new".to_string(),
            ],
        };
        let error = cmd_run(&args)
            .err()
            .ok_or_else(|| "digest-mismatched hook binary was accepted".to_string())?;
        if !error.to_string().contains("was not accepted") {
            return Err("digest mismatch did not fail closed".to_string());
        }
        Ok(())
    }

    /// A child command for the hook probes, stripped of the ambient policy
    /// and Git overrides (#4377): an inherited `CARGO_ALLOW_CONFIG` could
    /// select a foreign policy and `GIT_DIR`/`GIT_WORK_TREE`/
    /// `GIT_INDEX_FILE` could redirect the Git inventory away from the
    /// fixture (#4247 fixture isolation).
    fn probe_child_command(binary: &Path) -> Command {
        let mut command = Command::new(binary);
        for variable in [
            "CARGO_ALLOW_CONFIG",
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
        ] {
            command.env_remove(variable);
        }
        command
    }

    /// Build a committed minimal governed fixture: a finding-free source
    /// tree with an initialized policy. The probe verdict then depends
    /// only on fixture bytes, never on the caller's worktree state
    /// (#4247).
    fn hook_probe_fixture(binary: &Path) -> Result<PathBuf, String> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let unique = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = std::env::temp_dir().join(format!(
            "cargo-allow-hook-probe-{}-{unique}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("src")).map_err(|error| error.to_string())?;
        std::fs::write(
            root.join("src/lib.rs"),
            b"pub fn one() -> u32 {
    1
}
",
        )
        .map_err(|error| error.to_string())?;
        let init = probe_child_command(binary)
            .arg("init")
            .current_dir(&root)
            .output()
            .map_err(|error| error.to_string())?;
        if !init.status.success() {
            return Err(format!(
                "fixture init failed: {}",
                String::from_utf8_lossy(&init.stderr)
            ));
        }
        let git = |args: &[&str]| -> Result<(), String> {
            let mut command = probe_child_command(Path::new("git"));
            command.args(args).current_dir(&root);
            let output = command.output().map_err(|error| error.to_string())?;
            if output.status.success() {
                Ok(())
            } else {
                Err(format!(
                    "fixture git {:?} failed: {}",
                    args,
                    String::from_utf8_lossy(&output.stderr)
                ))
            }
        };
        git(&["init", "-q"])?;
        git(&["config", "user.email", "hook-probe@example.invalid"])?;
        git(&["config", "user.name", "hook probe"])?;
        git(&["add", "-A"])?;
        git(&["commit", "-m", "hook probe fixture"])?;
        Ok(root)
    }

    #[test]
    fn run_executes_the_verified_closed_command() -> Result<(), String> {
        let Some(binary) = built_binary()? else {
            eprintln!(
                "skipped: the built cargo-allow binary is absent, so this live probe cannot run"
            );
            return Ok(());
        };
        let fixture = hook_probe_fixture(&binary)?;
        let digest = binary_digest(&binary)?;
        // The closed hook command contract admits exactly `check --mode
        // no-new`, so the scan root is steered through the documented
        // CARGO_ALLOW_ROOT environment surface (#3230) on the child
        // process: the verdict depends only on fixture bytes, never on
        // the caller's worktree state (#4247). The probe drives
        // `run_verified_command` — the same runner `cmd_run` composes —
        // with the real verifier and a root-carrying executor; the
        // closed-command and selection layers around it keep their own
        // dedicated tests.
        let command = vec![
            "check".to_string(),
            "--mode".to_string(),
            "no-new".to_string(),
        ];
        let outcome = run_verified_command(
            &binary,
            &command,
            &digest,
            verify_hook_binary,
            |binary, command| {
                probe_child_command(binary)
                    .args(command)
                    .env("CARGO_ALLOW_ROOT", &fixture)
                    .status()
                    .map_err(|error| {
                        CargoAllowError::with_kind(
                            CargoAllowErrorKind::InstrumentFailure,
                            error.to_string(),
                        )
                    })
            },
        )
        .map_err(|error| error.to_string());
        let _ = std::fs::remove_dir_all(&fixture);
        outcome
    }

    #[test]
    fn run_hook_probe_fails_closed_on_a_fixture_finding() -> Result<(), String> {
        // Negative control: a finding-bearing fixture must fail the
        // verified hook command through its normal exit contract, so a
        // fixture-isolated probe still tests enforcement, not just
        // green-path plumbing (#4247).
        let Some(binary) = built_binary()? else {
            eprintln!(
                "skipped: the built cargo-allow binary is absent, so this live probe cannot run"
            );
            return Ok(());
        };
        let fixture = hook_probe_fixture(&binary)?;
        std::fs::write(
            fixture.join("src/lib.rs"),
            b"pub fn two() -> u32 {
    let v: Vec<u8> = Vec::new();
    v[0]
}
",
        )
        .map_err(|error| error.to_string())?;
        let digest = binary_digest(&binary)?;
        let command = vec![
            "check".to_string(),
            "--mode".to_string(),
            "no-new".to_string(),
        ];
        // The child report is captured so the negative control can prove
        // the nonzero exit names the fixture finding (#4377), not merely
        // any process failure.
        let child_output = std::cell::RefCell::new(None::<std::process::Output>);
        let result = run_verified_command(
            &binary,
            &command,
            &digest,
            verify_hook_binary,
            |binary, command| {
                let output = probe_child_command(binary)
                    .args(command)
                    .env("CARGO_ALLOW_ROOT", &fixture)
                    .output()
                    .map_err(|error| {
                        CargoAllowError::with_kind(
                            CargoAllowErrorKind::InstrumentFailure,
                            error.to_string(),
                        )
                    })?;
                let status = output.status;
                *child_output.borrow_mut() = Some(output);
                Ok(status)
            },
        );
        let _ = std::fs::remove_dir_all(&fixture);
        let error = result
            .err()
            .ok_or("a fixture finding must fail the verified hook command".to_string())?;
        if !error.to_string().contains("exited with") {
            return Err(format!(
                "the fixture finding did not fail through the exit contract: {error}"
            ));
        }
        // #4377: an unrelated nonzero exit satisfies the exit contract, so
        // the captured report must also identify the specific fixture
        // finding — the deliberate unreceipted panic.indexing at its exact
        // fixture path and line.
        let output = child_output
            .into_inner()
            .ok_or("the verified hook command never executed".to_string())?;
        let report = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if !report.contains("panic.indexing at src/lib.rs:3") {
            return Err(format!(
                "the nonzero hook exit did not identify the fixture finding: {report}"
            ));
        }
        Ok(())
    }

    #[test]
    fn probe_children_strip_inherited_policy_and_git_overrides() -> Result<(), String> {
        // #4377 negative control: hook probe children must explicitly remove
        // the ambient policy and Git repository-selection overrides, so a
        // hostile inherited CARGO_ALLOW_CONFIG/GIT_DIR/GIT_WORK_TREE/
        // GIT_INDEX_FILE cannot steer policy selection or the Git inventory
        // away from the fixture.
        let command = probe_child_command(Path::new("cargo-allow"));
        for variable in [
            "CARGO_ALLOW_CONFIG",
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_INDEX_FILE",
        ] {
            if !command
                .get_envs()
                .any(|(key, value)| key == std::ffi::OsStr::new(variable) && value.is_none())
            {
                return Err(format!(
                    "hook probe children must remove the inherited {variable}"
                ));
            }
        }
        Ok(())
    }

    fn status_with_exit_code(code: i32) -> Result<std::process::ExitStatus, String> {
        #[cfg(windows)]
        let status = std::process::Command::new("cmd")
            .args(["/C", "exit", &code.to_string()])
            .status();
        #[cfg(not(windows))]
        let status = std::process::Command::new("sh")
            .args(["-c", &format!("exit {code}")])
            .status();
        status.map_err(|error| error.to_string())
    }

    #[test]
    fn verified_runner_reports_each_process_boundary_failure() -> Result<(), String> {
        let binary = Path::new("/absolute/cargo-allow");
        let command = ["check".to_string()];
        let error = run_verified_command(
            binary,
            &command,
            "sha256:v1:test",
            |_, _| Err(CargoAllowError::new("changed")),
            |_, _| Err(CargoAllowError::new("should not execute")),
        )
        .err()
        .ok_or_else(|| "pre-run verification failure was accepted".to_string())?;
        if !error.to_string().contains("before hook run") {
            return Err("pre-run verification failure was not identified".to_string());
        }

        let error = run_verified_command(
            binary,
            &command,
            "sha256:v1:test",
            |_, _| Ok(()),
            |_, _| Err(CargoAllowError::new("spawn failed")),
        )
        .err()
        .ok_or_else(|| "process execution failure was accepted".to_string())?;
        if !error.to_string().contains("failed to execute") {
            return Err("process execution failure was not identified".to_string());
        }

        let mut verification_count = 0;
        let error = run_verified_command(
            binary,
            &command,
            "sha256:v1:test",
            |_, _| {
                verification_count += 1;
                if verification_count == 2 {
                    Err(CargoAllowError::new("changed"))
                } else {
                    Ok(())
                }
            },
            |_, _| status_with_exit_code(0).map_err(CargoAllowError::new),
        )
        .err()
        .ok_or_else(|| "post-run verification failure was accepted".to_string())?;
        if !error.to_string().contains("during hook run") {
            return Err("post-run verification failure was not identified".to_string());
        }

        let error = run_verified_command(
            binary,
            &command,
            "sha256:v1:test",
            |_, _| Ok(()),
            |_, _| status_with_exit_code(7).map_err(CargoAllowError::new),
        )
        .err()
        .ok_or_else(|| "nonzero hook status was accepted".to_string())?;
        if !error.to_string().contains("exited with 7") {
            return Err("nonzero hook status was not preserved".to_string());
        }

        run_verified_command(
            binary,
            &command,
            "sha256:v1:test",
            |_, _| Ok(()),
            |_, _| status_with_exit_code(0).map_err(CargoAllowError::new),
        )
        .map_err(|error| error.to_string())
    }

    #[test]
    fn validate_plan_rejects_unsupported_schema() -> Result<(), String> {
        let mut plan = build_plan(HookStage::PreCommit);
        plan.schema = "cargo-allow.local-hook-plan.v99".to_string();
        plan.plan_identity = plan_identity(&plan);
        if validate_plan(&plan).is_ok() {
            return Err("unsupported schema was accepted".to_string());
        }
        Ok(())
    }

    #[test]
    fn plan_parser_rejects_unknown_fields() -> Result<(), String> {
        let plan = build_plan(HookStage::PreCommit);
        let mut value = serde_json::to_value(plan).map_err(|error| error.to_string())?;
        value
            .as_object_mut()
            .ok_or_else(|| "serialized plan was not an object".to_string())?
            .insert("unexpected".to_string(), serde_json::json!(true));
        if serde_json::from_value::<LocalHookPlanV1>(value).is_ok() {
            return Err("plan parser accepted an unknown field".to_string());
        }
        Ok(())
    }

    #[test]
    fn ambient_v1_plan_without_runtime_field_remains_compatible() -> Result<(), String> {
        let plan = build_plan(HookStage::PreCommit);
        let mut value = serde_json::to_value(plan).map_err(|error| error.to_string())?;
        value
            .as_object_mut()
            .ok_or_else(|| "serialized plan was not an object".to_string())?
            .remove("verified_runtime");
        let old_plan: LocalHookPlanV1 =
            serde_json::from_value(value).map_err(|error| error.to_string())?;
        validate_plan(&old_plan).map_err(|error| error.to_string())
    }

    #[test]
    fn runtime_plan_arguments_fail_closed_and_preserve_optional_commit() -> Result<(), String> {
        let mut args = HookPlanArgs {
            stage: HookStage::PreCommit,
            format: Some(HookPlanFormat::Json),
            output: None,
            binary: None,
            digest: None,
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
        };
        if plan_runtime(&args)
            .map_err(|error| error.to_string())?
            .is_some()
        {
            return Err("ambient plan unexpectedly selected a verified runtime".to_string());
        }

        args.binary = Some(PathBuf::from("cargo-allow"));
        args.digest = Some("sha256:v1:test".to_string());
        if !plan_runtime(&args)
            .err()
            .is_some_and(|error| error.to_string().contains("absolute"))
        {
            return Err("relative runtime binary was accepted".to_string());
        }

        args.binary = Some(
            std::env::current_dir()
                .map_err(|error| error.to_string())?
                .join(format!("cargo-allow{}", std::env::consts::EXE_SUFFIX)),
        );
        args.digest = None;
        if !plan_runtime(&args)
            .err()
            .is_some_and(|error| error.to_string().contains("--digest"))
        {
            return Err("runtime plan without a digest was accepted".to_string());
        }

        args.binary = None;
        args.digest = Some("sha256:v1:test".to_string());
        if !plan_runtime(&args)
            .err()
            .is_some_and(|error| error.to_string().contains("--binary"))
        {
            return Err("runtime plan without a binary was accepted".to_string());
        }

        args.binary = None;
        args.digest = None;
        args.expected_build_source_commit = Some("source-commit".to_string());
        if !plan_runtime(&args)
            .err()
            .is_some_and(|error| error.to_string().contains("--binary and --digest"))
        {
            return Err("commit-only runtime plan was accepted".to_string());
        }

        args.binary = Some(
            std::env::current_dir()
                .map_err(|error| error.to_string())?
                .join(format!("cargo-allow{}", std::env::consts::EXE_SUFFIX)),
        );
        args.digest = Some(" ".to_string());
        if !plan_runtime(&args)
            .err()
            .is_some_and(|error| error.to_string().contains("non-empty"))
        {
            return Err("empty runtime digest was accepted".to_string());
        }

        args.digest = Some("sha256:v1:test".to_string());
        let runtime = plan_runtime(&args)
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "valid runtime plan was not selected".to_string())?;
        let argv = runtime_argv(&runtime);
        if !argv.windows(2).any(|pair| {
            pair == [
                "--expected-build-source-commit".to_string(),
                "source-commit".to_string(),
            ]
        }) {
            return Err("runtime argv omitted the expected source commit".to_string());
        }
        Ok(())
    }

    #[test]
    fn runtime_plan_validation_rejects_mismatched_argv() -> Result<(), String> {
        let binary = std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join(format!("cargo-allow{}", std::env::consts::EXE_SUFFIX));
        let runtime = HookRuntimeV1 {
            binary: binary.display().to_string(),
            digest: "sha256:v1:test".to_string(),
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
        };
        let mut plan = build_plan_with_runtime(HookStage::PreCommit, Some(runtime));
        plan.argv.push("unexpected".to_string());
        plan.plan_identity = plan_identity(&plan);
        if !validate_plan(&plan)
            .err()
            .is_some_and(|error| error.to_string().contains("executable contract"))
        {
            return Err("mismatched runtime argv was accepted".to_string());
        }
        Ok(())
    }

    #[test]
    fn runtime_plan_argument_failures_have_usage_kind() -> Result<(), String> {
        let mut args = HookPlanArgs {
            stage: HookStage::PreCommit,
            format: Some(HookPlanFormat::Json),
            output: None,
            binary: Some(PathBuf::from("relative-cargo-allow")),
            digest: Some("sha256:v1:test".to_string()),
            mode: ToolSelectionMode::InstalledPinned,
            expected_build_source_commit: None,
        };
        let error = plan_runtime(&args)
            .err()
            .ok_or_else(|| "relative runtime binary was accepted".to_string())?;
        if error.kind() != CargoAllowErrorKind::Usage {
            return Err(format!(
                "relative runtime binary had kind {}, expected usage",
                error.kind()
            ));
        }

        args.binary = None;
        args.digest = Some("sha256:v1:test".to_string());
        let error = plan_runtime(&args)
            .err()
            .ok_or_else(|| "digest-only runtime plan was accepted".to_string())?;
        if error.kind() != CargoAllowErrorKind::Usage {
            return Err(format!(
                "digest-only runtime plan had kind {}, expected usage",
                error.kind()
            ));
        }
        Ok(())
    }

    #[test]
    fn rejected_verified_tools_have_unsupported_kind() -> Result<(), String> {
        let Some(binary) = built_binary()? else {
            eprintln!(
                "skipped: the built cargo-allow binary is absent, so this live probe cannot run"
            );
            return Ok(());
        };
        let runtime = HookRuntimeV1 {
            binary: binary.display().to_string(),
            digest: "sha256:v1:deliberate-mismatch".to_string(),
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
        };
        let error = verify_plan_runtime(&runtime)
            .err()
            .ok_or_else(|| "mismatched verified plan binary was accepted".to_string())?;
        if error.kind() != CargoAllowErrorKind::Unsupported {
            return Err(format!(
                "rejected verified plan binary had kind {}, expected unsupported",
                error.kind()
            ));
        }

        let output = output_path("verify-error-kind");
        let args = HookVerifyArgs {
            binary: binary.clone(),
            digest: runtime.digest.clone(),
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
            format: HookPlanFormat::Json,
            output: Some(output.clone()),
        };
        let error = cmd_verify(&args)
            .err()
            .ok_or_else(|| "hooks verify accepted a mismatched binary".to_string())?;
        let _ = fs::remove_file(output);
        if error.kind() != CargoAllowErrorKind::Unsupported {
            return Err(format!(
                "hooks verify mismatch had kind {}, expected unsupported",
                error.kind()
            ));
        }

        let args = HookRunArgs {
            binary,
            digest: runtime.digest,
            mode: ToolSelectionMode::ExplicitToolUnderTest,
            expected_build_source_commit: None,
            command: vec![
                "check".to_string(),
                "--mode".to_string(),
                "no-new".to_string(),
            ],
        };
        let error = cmd_run(&args)
            .err()
            .ok_or_else(|| "hooks run accepted a mismatched binary".to_string())?;
        if error.kind() != CargoAllowErrorKind::Unsupported {
            return Err(format!(
                "hooks run mismatch had kind {}, expected unsupported",
                error.kind()
            ));
        }
        Ok(())
    }

    #[test]
    fn missing_verified_tool_and_process_boundaries_have_instrument_kind() -> Result<(), String> {
        let missing = std::env::current_dir()
            .map_err(|error| error.to_string())?
            .join("cargo-allow-missing-hook-binary");
        let error = read_selected_tool_identity(&missing)
            .err()
            .ok_or_else(|| "missing verified tool unexpectedly returned identity".to_string())?;
        if error.kind() != CargoAllowErrorKind::InstrumentFailure {
            return Err(format!(
                "missing verified tool had kind {}, expected instrument_failure",
                error.kind()
            ));
        }

        let error = verify_hook_binary(&missing, "sha256:v1:test")
            .err()
            .ok_or_else(|| "missing verified tool passed unchanged verification".to_string())?;
        if error.kind() != CargoAllowErrorKind::InstrumentFailure {
            return Err(format!(
                "tool verification failure had kind {}, expected instrument_failure",
                error.kind()
            ));
        }

        let error = execute_hook_command(&missing, &[])
            .err()
            .ok_or_else(|| "missing verified tool unexpectedly executed".to_string())?;
        if error.kind() != CargoAllowErrorKind::InstrumentFailure {
            return Err(format!(
                "tool execution failure had kind {}, expected instrument_failure",
                error.kind()
            ));
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn selected_tool_identity_process_and_json_failures_have_instrument_kind() -> Result<(), String>
    {
        use std::os::unix::fs::PermissionsExt;

        let fixture = HookFixture::new("identity-errors")?;
        let failing = fixture.path.join("failing-tool");
        fs::write(&failing, "#!/bin/sh\nexit 7\n").map_err(|error| error.to_string())?;
        let mut permissions = fs::metadata(&failing)
            .map_err(|error| error.to_string())?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&failing, permissions).map_err(|error| error.to_string())?;
        let error = read_selected_tool_identity(&failing)
            .err()
            .ok_or_else(|| "failing identity tool unexpectedly succeeded".to_string())?;
        if error.kind() != CargoAllowErrorKind::InstrumentFailure {
            return Err(format!(
                "failing identity tool had kind {}, expected instrument_failure",
                error.kind()
            ));
        }

        let malformed = fixture.path.join("malformed-tool");
        fs::write(&malformed, "#!/bin/sh\nprintf 'not-json\\n'\n")
            .map_err(|error| error.to_string())?;
        let mut permissions = fs::metadata(&malformed)
            .map_err(|error| error.to_string())?
            .permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&malformed, permissions).map_err(|error| error.to_string())?;
        let error = read_selected_tool_identity(&malformed)
            .err()
            .ok_or_else(|| "malformed identity tool unexpectedly succeeded".to_string())?;
        if error.kind() != CargoAllowErrorKind::InstrumentFailure {
            return Err(format!(
                "malformed identity tool had kind {}, expected instrument_failure",
                error.kind()
            ));
        }
        Ok(())
    }

    #[test]
    fn managed_block_shell_quotes_each_argument() -> Result<(), String> {
        let mut plan = build_plan(HookStage::PreCommit);
        plan.argv = vec![
            "cargo allow".to_string(),
            "check".to_string(),
            "--mode".to_string(),
            "no-new; touch compromised".to_string(),
            "quote'word".to_string(),
        ];
        let block = managed_block(&plan);
        for expected in [
            "'cargo allow'",
            "'check'",
            "'--mode'",
            "'no-new; touch compromised'",
            "'quote'\\''word'",
        ] {
            if !block.contains(expected) {
                return Err(format!("managed block did not quote `{expected}`"));
            }
        }
        Ok(())
    }

    #[test]
    fn human_status_names_the_non_execution_claim_boundary() -> Result<(), String> {
        let status = HookStatusV1 {
            schema: HOOK_STATUS_SCHEMA,
            stage: "pre-commit".to_string(),
            plan_identity: "test-plan".to_string(),
            hook_path: ".git/hooks/pre-commit".to_string(),
            disposition: "Missing",
            repository_mutation: false,
            claim_boundary: "status is read-only".to_string(),
        };
        let rendered = render_status(&status);
        for expected in ["pre-commit", "Missing", "status is read-only"] {
            if !rendered.contains(expected) {
                return Err(format!("human status omitted `{expected}`"));
            }
        }
        Ok(())
    }

    #[test]
    fn hook_helpers_report_invalid_inputs_without_running_git() -> Result<(), String> {
        if stage_from_str("unsupported").is_ok() {
            return Err("unsupported hook stage was accepted".to_string());
        }
        if git_path(Path::new("."), "unsupported-query").is_ok() {
            return Err("unsupported Git path query was accepted".to_string());
        }
        let fixture = HookFixture::new("invalid-plan")?;
        let path = fixture.path.join("plan.json");
        fs::write(&path, "not json").map_err(|error| error.to_string())?;
        if read_plan(&path).is_ok() {
            return Err("malformed plan was accepted".to_string());
        }
        if git_path(&fixture.path, "hooks").is_ok() {
            return Err("Git path lookup succeeded outside a repository".to_string());
        }
        let invalid_hook = fixture.path.join("invalid-hook");
        fs::write(&invalid_hook, [0xff, 0xfe]).map_err(|error| error.to_string())?;
        if hook_disposition(&invalid_hook, &build_plan(HookStage::PreCommit)).is_ok() {
            return Err("invalid UTF-8 hook was accepted".to_string());
        }
        Ok(())
    }

    #[test]
    fn hook_disposition_is_fail_closed_for_existing_files() -> Result<(), String> {
        let root = HookFixture::new("disposition")?;
        let path = root.path.join("pre-commit");
        let plan = build_plan(HookStage::PreCommit);

        if hook_disposition(&path, &plan).map_err(|error| error.to_string())? != "Missing" {
            return Err("missing hook did not report Missing".to_string());
        }
        fs::write(&path, "#!/bin/sh\ncustom-hook\n").map_err(|error| error.to_string())?;
        if hook_disposition(&path, &plan).map_err(|error| error.to_string())? != "ManualMerge" {
            return Err("unmanaged hook did not require ManualMerge".to_string());
        }
        fs::write(&path, render_managed_hook(&plan)).map_err(|error| error.to_string())?;
        if hook_disposition(&path, &plan).map_err(|error| error.to_string())? != "AlreadyPresent" {
            return Err("matching managed hook was not recognized".to_string());
        }
        fs::write(
            &path,
            format!("{MANAGED_BEGIN}other-plan\nexec cargo-allow check\n{MANAGED_END}\n"),
        )
        .map_err(|error| error.to_string())?;
        if hook_disposition(&path, &plan).map_err(|error| error.to_string())? != "Conflict" {
            return Err("mismatched managed marker did not report Conflict".to_string());
        }
        Ok(())
    }

    #[test]
    fn composed_removal_strips_the_managed_prelude_and_keeps_unrelated_bytes() -> Result<(), String>
    {
        let plan = build_plan(HookStage::PreCommit);
        let user = "#!/bin/sh\necho unrelated pre-work\n";
        let composed = format!("{user}{}", render_managed_hook(&plan));
        let ManagedBlockPosture::Exact { start, end } = locate_managed_block(&composed, &plan)
        else {
            return Err("composed hook did not locate an exact managed block".to_string());
        };
        let retained =
            strip_managed_identity(&composed, managed_prelude_start(&composed, start), end)
                .map_err(|error| error.to_string())?;
        if retained.as_deref() != Some(user) {
            return Err(format!(
                "composed removal did not leave exactly the unrelated bytes: {retained:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn composed_removal_strips_a_crlf_managed_prelude() -> Result<(), String> {
        // A CRLF composed hook must lose its managed prelude too: the
        // block locator strips \r, so the prelude comparison has to
        // match the CRLF form or the removal leaves an orphan shebang
        // and header behind (#4371 review).
        let plan = build_plan(HookStage::PreCommit);
        let user = "#!/bin/sh\r\necho unrelated pre-work\r\n";
        let composed = format!("{user}{}", render_managed_hook(&plan).replace('\n', "\r\n"));
        let ManagedBlockPosture::Exact { start, end } = locate_managed_block(&composed, &plan)
        else {
            return Err("composed CRLF hook did not locate an exact managed block".to_string());
        };
        let retained =
            strip_managed_identity(&composed, managed_prelude_start(&composed, start), end)
                .map_err(|error| error.to_string())?;
        if retained.as_deref() != Some(user) {
            return Err(format!(
                "CRLF composed removal did not leave exactly the unrelated bytes: {retained:?}"
            ));
        }
        Ok(())
    }

    #[test]
    fn composed_removal_keeps_a_prelude_that_is_not_immediately_before_the_block()
    -> Result<(), String> {
        let plan = build_plan(HookStage::PreCommit);
        let prelude = format!("{MANAGED_SHEBANG}\n{MANAGED_HEADER}\n");
        let user_head = "#!/bin/sh\necho user\n";
        let between = "echo between\n";
        let composed = format!("{user_head}{prelude}{between}{}", managed_block(&plan));
        let ManagedBlockPosture::Exact { start, end } = locate_managed_block(&composed, &plan)
        else {
            return Err("composed hook did not locate an exact managed block".to_string());
        };
        if managed_prelude_start(&composed, start) != start {
            return Err("a non-adjacent prelude was consumed with the block".to_string());
        }
        let retained =
            strip_managed_identity(&composed, start, end).map_err(|error| error.to_string())?;
        if retained.as_deref() != Some(&format!("{user_head}{prelude}{between}")) {
            return Err("unrelated bytes were dropped during composed removal".to_string());
        }
        Ok(())
    }

    #[test]
    fn composed_removal_drops_the_file_when_nothing_user_authored_remains() -> Result<(), String> {
        let plan = build_plan(HookStage::PreCommit);
        // A composed file whose only non-managed byte is a trailing newline:
        // the residue is whitespace only, so removal must drop the file
        // instead of leaving an orphan shebang and managed header (#4361).
        let contents = format!("{}\n", render_managed_hook(&plan));
        let ManagedBlockPosture::Exact { start, end } = locate_managed_block(&contents, &plan)
        else {
            return Err("composed hook did not locate an exact managed block".to_string());
        };
        let retained =
            strip_managed_identity(&contents, managed_prelude_start(&contents, start), end)
                .map_err(|error| error.to_string())?;
        if retained.is_some() {
            return Err("whitespace-only residue was written back as a hook file".to_string());
        }
        Ok(())
    }

    #[test]
    fn composed_hook_removal_leaves_exactly_the_unrelated_bytes() -> Result<(), String> {
        let Some(binary) = built_binary()? else {
            eprintln!(
                "skipped: the built cargo-allow binary is absent, so this live probe cannot run"
            );
            return Ok(());
        };
        let root = HookFixture::new("composed-remove")?;
        init_git_fixture(&root.path)?;
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "plan",
                "--stage",
                "pre-commit",
                "--format",
                "json",
                "--output",
                "plan.json",
            ],
            &root.path,
            None,
        )?;
        if !ok {
            return Err(format!("hooks plan failed: {output}"));
        }
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "apply",
                "--plan",
                "plan.json",
                "--receipt",
                "apply-receipt.json",
                "--accept",
            ],
            &root.path,
            None,
        )?;
        if !ok {
            return Err(format!("hooks apply failed: {output}"));
        }
        let hook_path = root.path.join(".git").join("hooks").join("pre-commit");
        let managed = fs::read_to_string(&hook_path).map_err(|error| error.to_string())?;
        let user = "#!/bin/sh\necho unrelated pre-work\n";
        fs::write(&hook_path, format!("{user}{managed}")).map_err(|error| error.to_string())?;
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "status",
                "--stage",
                "pre-commit",
                "--format",
                "json",
            ],
            &root.path,
            None,
        )?;
        if !ok || !output.contains("\"disposition\": \"Composed\"") {
            return Err(format!(
                "composed hook was not reported as Composed: {output}"
            ));
        }
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "remove",
                "--receipt",
                "apply-receipt.json",
                "--accept",
            ],
            &root.path,
            None,
        )?;
        if !ok {
            return Err(format!("hooks remove failed: {output}"));
        }
        let retained = fs::read_to_string(&hook_path).map_err(|error| error.to_string())?;
        if retained != user {
            return Err(format!(
                "composed removal left orphan managed residue: {retained:?}"
            ));
        }
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "status",
                "--stage",
                "pre-commit",
                "--format",
                "json",
            ],
            &root.path,
            None,
        )?;
        if !ok || !output.contains("\"disposition\": \"ManualMerge\"") {
            return Err(format!(
                "leftover unmanaged hook was not reported: {output}"
            ));
        }
        Ok(())
    }

    #[test]
    fn composed_hook_removal_without_user_bytes_allows_a_clean_reapply() -> Result<(), String> {
        let Some(binary) = built_binary()? else {
            eprintln!(
                "skipped: the built cargo-allow binary is absent, so this live probe cannot run"
            );
            return Ok(());
        };
        let root = HookFixture::new("composed-remove-reapply")?;
        init_git_fixture(&root.path)?;
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "plan",
                "--stage",
                "pre-commit",
                "--format",
                "json",
                "--output",
                "plan.json",
            ],
            &root.path,
            None,
        )?;
        if !ok {
            return Err(format!("hooks plan failed: {output}"));
        }
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "apply",
                "--plan",
                "plan.json",
                "--receipt",
                "apply-receipt.json",
                "--accept",
            ],
            &root.path,
            None,
        )?;
        if !ok {
            return Err(format!("hooks apply failed: {output}"));
        }
        let hook_path = root.path.join(".git").join("hooks").join("pre-commit");
        let managed = fs::read_to_string(&hook_path).map_err(|error| error.to_string())?;
        // Compose the managed identity back with only a trailing newline:
        // nothing user-authored surrounds it (#4361).
        fs::write(&hook_path, format!("{managed}\n")).map_err(|error| error.to_string())?;
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "status",
                "--stage",
                "pre-commit",
                "--format",
                "json",
            ],
            &root.path,
            None,
        )?;
        if !ok || !output.contains("\"disposition\": \"Composed\"") {
            return Err(format!(
                "composed hook was not reported as Composed: {output}"
            ));
        }
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "remove",
                "--receipt",
                "apply-receipt.json",
                "--accept",
            ],
            &root.path,
            None,
        )?;
        if !ok {
            return Err(format!("hooks remove failed: {output}"));
        }
        if hook_path.exists() {
            return Err("removal left a hook file with no user-authored bytes".to_string());
        }
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "status",
                "--stage",
                "pre-commit",
                "--format",
                "json",
            ],
            &root.path,
            None,
        )?;
        if !ok || !output.contains("\"disposition\": \"Missing\"") {
            return Err(format!(
                "removed hook was not reported as Missing: {output}"
            ));
        }
        let (ok, output) = run_hook_command(
            &binary,
            &["hooks", "apply", "--plan", "plan.json", "--accept"],
            &root.path,
            None,
        )?;
        if !ok {
            return Err(format!("hooks apply could not recreate the hook: {output}"));
        }
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "status",
                "--stage",
                "pre-commit",
                "--format",
                "json",
            ],
            &root.path,
            None,
        )?;
        if !ok || !output.contains("\"disposition\": \"AlreadyPresent\"") {
            return Err(format!(
                "recreated hook was not reported as AlreadyPresent: {output}"
            ));
        }
        Ok(())
    }

    #[test]
    fn repo_scoped_hooks_commands_ignore_cargo_allow_root() -> Result<(), String> {
        let Some(binary) = built_binary()? else {
            eprintln!(
                "skipped: the built cargo-allow binary is absent, so this live probe cannot run"
            );
            return Ok(());
        };
        let repo = HookFixture::new("hook-root-repo")?;
        init_git_fixture(&repo.path)?;
        let outside = HookFixture::new("hook-root-outside")?;
        // Positive control: from the repository itself the status resolves.
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "status",
                "--stage",
                "pre-commit",
                "--format",
                "json",
            ],
            &repo.path,
            None,
        )?;
        if !ok || !output.contains("\"disposition\": \"Missing\"") {
            return Err(format!(
                "hooks status failed inside the repository: {output}"
            ));
        }
        // The CARGO_ALLOW_ROOT surface (#3230) must not steer repo-scoped
        // hooks commands (#4362): from a non-repository directory with the
        // environment variable set, status must fail and name the
        // current-directory rule.
        let (ok, output) = run_hook_command(
            &binary,
            &[
                "hooks",
                "status",
                "--stage",
                "pre-commit",
                "--format",
                "json",
            ],
            &outside.path,
            Some(&repo.path),
        )?;
        if ok {
            return Err("hooks status honored CARGO_ALLOW_ROOT outside a repository".to_string());
        }
        if !output.contains("do not honor CARGO_ALLOW_ROOT") {
            return Err(format!(
                "hooks status did not name the current-directory rule: {output}"
            ));
        }
        Ok(())
    }

    fn init_git_fixture(root: &Path) -> Result<(), String> {
        let git = |args: &[&str]| -> Result<(), String> {
            let output = std::process::Command::new("git")
                .args(args)
                .current_dir(root)
                .output()
                .map_err(|error| error.to_string())?;
            if output.status.success() {
                Ok(())
            } else {
                Err(format!(
                    "fixture git {:?} failed: {}",
                    args,
                    String::from_utf8_lossy(&output.stderr)
                ))
            }
        };
        git(&["init", "-q"])
    }

    fn run_hook_command(
        binary: &Path,
        args: &[&str],
        cwd: &Path,
        allow_root: Option<&Path>,
    ) -> Result<(bool, String), String> {
        let mut command = std::process::Command::new(binary);
        command.args(args).current_dir(cwd);
        if let Some(root) = allow_root {
            command.env("CARGO_ALLOW_ROOT", root);
        }
        let output = command.output().map_err(|error| error.to_string())?;
        Ok((
            output.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        ))
    }

    struct HookFixture {
        path: PathBuf,
    }

    impl HookFixture {
        fn new(label: &str) -> Result<Self, String> {
            let path = std::env::temp_dir()
                .join(format!("cargo-allow-hooks-{label}-{}", std::process::id()));
            if path.exists() {
                fs::remove_dir_all(&path).map_err(|error| error.to_string())?;
            }
            fs::create_dir_all(&path).map_err(|error| error.to_string())?;
            Ok(Self { path })
        }
    }

    impl Drop for HookFixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn removal_reports_only_after_saving_its_own_receipt() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = HookFixture::new("remove-receipt-race")?;
        let hook = root.path.join("pre-push");
        let plan = build_plan(HookStage::PrePush);
        for removed in [true, false] {
            let receipt = HookRemoveReceiptV1 {
                schema: HOOK_REMOVE_RECEIPT_SCHEMA,
                stage: plan.stage.clone(),
                plan_identity: plan.plan_identity.clone(),
                hook_path: portable_path(&root.path, &hook),
                disposition: if removed { "Composed" } else { "Missing" },
                operation: if removed { "remove_block" } else { "none" },
                removed,
                rollback: "fixture",
            };
            let path = root.path.join(format!("remove-{removed}.json"));
            let target =
                crate::report_outputs::Destination::hook_receipt(&root.path, &path, &[&hook])?;

            // A second writer wins the race after destination validation.
            fs::write(&path, b"other writer")?;
            let mut announced = false;
            let error = finish_removal(&target, &receipt, &root.path, &path, || {
                announced = true;
                Ok(())
            })
            .err()
            .ok_or("overwrote another writer's receipt")?;
            if announced || fs::read(&path)? != b"other writer" {
                return Err("announced success or replaced the other writer's file".into());
            }
            let hint = error.next_step().unwrap_or_default();
            if hint.contains("keep the apply receipt") != removed || hint.contains("saved removal")
            {
                return Err(
                    format!("misleading recovery advice after a failed save: {hint}").into(),
                );
            }

            // A failed announcement must point to a complete, readable result.
            let path = root.path.join(format!("saved-{removed}.json"));
            let target =
                crate::report_outputs::Destination::hook_receipt(&root.path, &path, &[&hook])?;
            let mut expected = serde_json::to_vec_pretty(&receipt)?;
            expected.push(b'\n');
            let mut observed = None;
            let error = finish_removal(&target, &receipt, &root.path, &path, || {
                observed = fs::read(&path).ok();
                Err(CargoAllowError::new("stdout unavailable"))
            })
            .err()
            .ok_or("ignored a reporting error")?;
            if observed.as_ref() != Some(&expected) || fs::read(&path)? != expected {
                return Err("receipt was incomplete when reporting started".into());
            }
            let hint = error.next_step().unwrap_or_default();
            if !hint.contains(&format!("saved-{removed}.json")) || !hint.contains("repository root")
            {
                return Err(format!("missing saved receipt location: {hint}").into());
            }
        }
        Ok(())
    }

    #[test]
    fn apply_and_remove_resolved_drive_the_fixture_repo_in_process() -> Result<(), String> {
        // In-process coverage for the apply/remove bodies (tarpaulin cannot
        // see spawned subprocesses): the same plan/apply/status/remove
        // flow the subprocess tests drive, against a fixture root.
        let root = HookFixture::new("composed-cmd-coverage")?;
        init_git_fixture(&root.path)?;
        // Emit the plan through the same CLI command the adopting repo
        // runs, so the file content matches what read_plan consumes.
        let plan_path = root.path.join("plan.json");
        cmd_hooks(&HooksArgs {
            command: HooksCommand::Plan(HookPlanArgs {
                stage: HookStage::PreCommit,
                format: Some(HookPlanFormat::Json),
                output: Some(plan_path.clone()),
                binary: None,
                digest: None,
                mode: ToolSelectionMode::InstalledPinned,
                expected_build_source_commit: None,
            }),
        })
        .map_err(|error| error.to_string())?;
        let apply_receipt = root.path.join("apply-receipt.json");

        apply_resolved(
            &HookApplyArgs {
                plan: plan_path.clone(),
                accept: true,
                receipt: Some(apply_receipt.clone()),
            },
            &root.path,
        )
        .map_err(|error| error.to_string())?;
        let hook_path = root.path.join(".git").join("hooks").join("pre-commit");
        if !hook_path.is_file() {
            return Err("apply_resolved did not create the managed hook".to_string());
        }

        // Compose user bytes around the managed identity, then remove and
        // confirm the unrelated bytes survive (#4361).
        let user = "#!/bin/sh
echo unrelated pre-work
";
        let managed = fs::read_to_string(&hook_path).map_err(|error| error.to_string())?;
        fs::write(&hook_path, format!("{user}{managed}")).map_err(|error| error.to_string())?;
        let remove_receipt = root.path.join("remove-receipt.json");
        // Verify the disposition the same way the adopting flow does
        // before removal.
        let disposition = hook_disposition(&hook_path, &build_plan(HookStage::PreCommit))
            .map_err(|error| error.to_string())?;
        if disposition != "Composed" {
            return Err(format!(
                "composed hook was not reported as Composed before removal: {disposition}"
            ));
        }
        remove_resolved(
            &HookRemoveArgs {
                receipt: apply_receipt.clone(),
                plan: None,
                accept: true,
                result_receipt: Some(remove_receipt.clone()),
            },
            &root.path,
        )
        .map_err(|error| error.to_string())?;
        let retained = fs::read_to_string(&hook_path).map_err(|error| error.to_string())?;
        if retained != user {
            return Err(format!(
                "composed removal did not leave exactly the unrelated bytes: {retained:?}"
            ));
        }

        // A second remove after the managed hook file is gone reports
        // Missing without mutating anything.
        fs::remove_file(&hook_path).map_err(|error| error.to_string())?;
        remove_resolved(
            &HookRemoveArgs {
                receipt: apply_receipt,
                plan: None,
                accept: true,
                result_receipt: Some(remove_receipt),
            },
            &root.path,
        )
        .map_err(|error| error.to_string())?;
        Ok(())
    }
}
