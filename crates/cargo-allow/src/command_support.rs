#[cfg(test)]
pub(crate) use crate::cli::{CargoAllowCli, CargoAllowCommand, normalized_args};
pub(crate) use crate::cli_types::{
    CadenceFormat, HumanJsonFormat, InventoryFacts, OutputFormat, ProfileArg, RootArgs,
    parse_match_status_arg,
};
pub(crate) use crate::companion::{canonical_companion_findings, extend_unique_findings};
pub(crate) use crate::compat::load_compat_world;
pub(crate) use crate::core_command_router::print_report;
pub(crate) use crate::kind_filter::{
    FamilyFilter, KindFilter, is_clippy_compat_kind, is_dependency_surface_compat_kind,
    is_executable_compat_kind, is_network_compat_kind, is_no_panic_allowlist_compat_kind,
    is_panic_compat_kind, is_process_compat_kind, is_unsafe_compat_kind, is_workflow_compat_kind,
    parse_kind_filter, parse_kind_filter_arg, reject_compat_only_kind_filter,
};
pub(crate) use crate::mutation_lock::MutationLock;
pub(crate) use crate::policy_config::{
    EvidenceValidationMode, assert_path_within_root, config_path, git_relative_config_path,
    portable_relative_under_root, root_relative_path, select_policy_path,
};
pub(crate) use allow_core::CargoAllowResult;
pub(crate) use effortless_repo_edit::{write_file, write_file_no_overwrite};
use effortless_repo_snapshot::{SnapshotError, SnapshotErrorKind};
pub(crate) use std::path::Path;

pub(crate) use crate::reporting::{
    EvidenceReportSummary, ReportRenderArgs, SourceTreeReportContext, report_config,
};
pub(crate) use crate::selector::selector_from_finding;
#[cfg(test)]
pub(crate) use crate::world::load_world;
pub(crate) use crate::world::{
    load_read_only_world, load_read_only_world_and_cache,
    load_read_only_world_with_selected_policy, load_staged_world, load_world_for_path,
    load_world_from_resolved_policy_with_options, load_world_with_evidence_mode,
    load_world_without_policy_after_selection,
};
pub(crate) use allow_inventory::resolve_source_tree_root;
pub(crate) use allow_report::policy_baseline_debt_entries;

/// Select a mutation policy once for commands that share the same read/evaluate
/// lifecycle. Mutation authorization remains a separate step at each call site.
pub(crate) fn select_mutation_policy(
    root: &Path,
    config: Option<&Path>,
) -> CargoAllowResult<(
    std::path::PathBuf,
    allow_policy::federation::FederationEvaluation,
)> {
    // Joining a relative override to a verbatim Windows root can drop a
    // missing directory followed by ".." before the writer ever sees it.
    if let Some(path) = config {
        crate::report_outputs::check_parent_traversals(root, path, "--config")?;
    }
    let (policy_path, federation) = select_policy_path(root, config)?;
    assert_path_within_root(root, &policy_path)?;
    Ok((policy_path, federation))
}

pub(crate) fn load_selected_mutation_policy(
    policy_path: &Path,
) -> CargoAllowResult<(allow_core::AllowConfig, String)> {
    let (cfg, policy_digest) = crate::policy_config::load_policy_at_path_with_digest(
        policy_path.to_path_buf(),
        EvidenceValidationMode::ReportOnly,
    )?;
    Ok((cfg, policy_digest))
}

pub(crate) fn snapshot_error(error: SnapshotError) -> allow_core::CargoAllowError {
    let kind = match error.kind() {
        SnapshotErrorKind::Internal => allow_core::CargoAllowErrorKind::Internal,
        SnapshotErrorKind::InvalidConfig => allow_core::CargoAllowErrorKind::InvalidConfig,
        SnapshotErrorKind::Inventory => allow_core::CargoAllowErrorKind::Inventory,
        SnapshotErrorKind::Artifact => allow_core::CargoAllowErrorKind::Artifact,
        SnapshotErrorKind::Unknown => allow_core::CargoAllowErrorKind::Unknown,
        SnapshotErrorKind::Scan => allow_core::CargoAllowErrorKind::Scan,
    };
    allow_core::CargoAllowError::with_kind(kind, error.to_string())
}

pub(crate) fn snapshot_result<T>(
    result: effortless_repo_snapshot::SnapshotResult<T>,
) -> allow_core::CargoAllowResult<T> {
    result.map_err(snapshot_error)
}

/// A query can be replayed from another checkout. Preserve its original path
/// spelling here. Normalized matching keys may name different files on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(test, derive(Default))]
pub(crate) struct QueryScope {
    args: Vec<String>,
    include_untracked: bool,
    compat: bool,
}

impl QueryScope {
    pub(crate) fn new(root: &Path, config: Option<&Path>, include_untracked: bool) -> Option<Self> {
        // Never publish a lossy path as executable guidance.
        root.to_str()?;
        let mut args = vec![
            "--root".to_string(),
            allow_report::source_tree_path_text(root),
        ];
        if let Some(config) = config {
            args.extend(["--config".to_string(), path_argument(config.to_str()?)]);
        }
        Some(Self {
            args,
            include_untracked,
            compat: false,
        })
    }

    pub(crate) fn for_report(
        root: &Path,
        config: Option<&Path>,
        include_untracked: bool,
        compat: bool,
        kind: Option<&str>,
    ) -> Option<Self> {
        if !compat {
            return Self::new(root, config, include_untracked);
        }
        // Explicit legacy paths are relative to the invocation directory.
        // Bind the adapter and its actual input before the caller changes cwd.
        let selected = crate::compat::compat_selected_policy_path(config, root, kind)?;
        let path = if selected.is_absolute() {
            selected
        } else {
            current_dir().ok()?.join(selected)
        };
        if !path.is_absolute() {
            return None;
        }
        let mut scope = Self::new(root, Some(&path), include_untracked)?;
        scope.compat = true;
        scope.args.extend([
            "--compat".to_string(),
            "--kind".to_string(),
            kind.unwrap_or("non-rust").to_string(),
        ]);
        Some(scope)
    }

    pub(crate) fn supports_canonical_queries(&self) -> bool {
        !self.compat
    }

    pub(crate) fn apply(&self, args: &mut Vec<String>) {
        // Place positional IDs that resemble options after all selectors.
        let positional =
            matches!(args.as_slice(), [verb, id, ..] if verb == "explain" && id.starts_with('-'))
                .then(|| args.remove(1));
        let already_untracked = args.iter().any(|arg| arg == "--include-untracked");
        let doctor = args.first().is_some_and(|verb| verb == "doctor");
        args.extend(self.args.iter().cloned());
        if self.include_untracked && !already_untracked && !doctor {
            args.push("--include-untracked".to_string());
        }
        if let Some(id) = positional {
            args.extend(["--".to_string(), id]);
        }
    }

    /// Legacy worklists expose only command text. Omit commands that cannot
    /// round-trip through the current shell instead of emitting a partial hint.
    pub(crate) fn display(&self, fields: &[&str]) -> Option<String> {
        allow_report::try_render_argv_for_display("cargo-allow", &self.command_args(fields)).ok()
    }

    pub(crate) fn command_args(&self, fields: &[&str]) -> Vec<String> {
        let mut args: Vec<_> = match fields {
            [
                verb @ ("list" | "worklist" | "refresh"),
                "--allow-id",
                id,
                tail @ ..,
            ] if id.starts_with('-') => {
                let mut args = vec![verb.to_string(), format!("--allow-id={id}")];
                args.extend(tail.iter().map(|arg| (*arg).to_string()));
                args
            }
            _ => fields.iter().map(|arg| (*arg).to_string()).collect(),
        };
        self.apply(&mut args);
        args
    }
}

/// A leading dash still selects a Clap option after shell quoting.
pub(crate) fn path_argument(path: &str) -> String {
    if path.starts_with('-') {
        format!("./{path}")
    } else {
        path.to_string()
    }
}

/// Centralized current-dir reader (#2824). Replaces 20+ copy-pasted
/// `env::current_dir().map_err(|e| CargoAllowError::new(...))` sites.
pub(crate) fn current_dir() -> CargoAllowResult<std::path::PathBuf> {
    current_dir_with_prefix("failed to read cwd: ")
}

pub(crate) fn current_dir_with_prefix(prefix: &str) -> CargoAllowResult<std::path::PathBuf> {
    std::env::current_dir().map_err(|error| current_dir_error(error, prefix))
}

fn current_dir_error(error: std::io::Error, prefix: &str) -> allow_core::CargoAllowError {
    allow_core::CargoAllowError::from(error).with_message_prefix(prefix)
}

pub(crate) fn emit_scan_status(
    command: &str,
    format: OutputFormat,
    output: Option<&Path>,
    receipt: Option<&Path>,
) {
    let quiet = std::env::var_os("CARGO_ALLOW_QUIET").is_some();
    if should_emit_scan_status(format, output, receipt, quiet) {
        eprintln!("cargo-allow {command}: scanning...");
    }
}

fn should_emit_scan_status(
    format: OutputFormat,
    output: Option<&Path>,
    receipt: Option<&Path>,
    quiet: bool,
) -> bool {
    format == OutputFormat::Human && output.is_none() && receipt.is_none() && !quiet
}

pub(crate) fn emit_text(output: Option<&Path>, contents: &str) -> CargoAllowResult<()> {
    if let Some(path) = output {
        crate::report_outputs::write(path, contents)?;
    } else {
        use std::io::Write;

        // A downstream reader can exit before a large report finishes. Keep
        // the trailing newline and report the failed write through the CLI.
        let mut stdout = std::io::stdout().lock();
        writeln!(stdout, "{contents}")
            .and_then(|()| stdout.flush())
            .map_err(|error| {
                allow_core::CargoAllowError::with_kind(
                    allow_core::CargoAllowErrorKind::Artifact,
                    "failed to write stdout",
                )
                .with_cause(&error)
                .with_next_step(
                    "check the receiving process or redirected file and confirm any changes before retrying.",
                )
            })?;
    }
    Ok(())
}

/// Reject a legacy per-command summary path that aliases a file the command
/// is about to mutate. These summaries are emitted after the mutation, so the
/// check must use the same canonical target identity as the mutation lock.
pub(crate) fn reject_legacy_summary_output_collision(
    repository_root: &Path,
    summary_output: Option<&Path>,
    mutation_targets: &[&Path],
) -> CargoAllowResult<()> {
    reject_output_collision(
        repository_root,
        summary_output,
        mutation_targets,
        "--summary-output must differ from the candidate or live policy output",
    )
}

pub(crate) fn reject_output_collision(
    repository_root: &Path,
    output: Option<&Path>,
    mutation_targets: &[&Path],
    message: &'static str,
) -> CargoAllowResult<()> {
    let Some(output) = output else {
        return Ok(());
    };
    let current = current_dir()?;
    let output_absolute = if output.is_absolute() {
        output.to_path_buf()
    } else {
        current.join(output)
    };
    let output_target =
        effortless_repo_edit::resolve_mutation_target(&output_absolute, repository_root)
            .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    for mutation_target in mutation_targets {
        let target =
            effortless_repo_edit::resolve_mutation_target(mutation_target, repository_root)
                .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
        if crate::report_outputs::overlaps(
            target.normalized_absolute(),
            output_target.normalized_absolute(),
        ) {
            return Err(allow_core::CargoAllowError::with_kind(
                allow_core::CargoAllowErrorKind::Usage,
                message,
            ));
        }
    }
    Ok(())
}

pub(crate) fn emit_stderr_text(output: Option<&Path>, contents: &str) -> CargoAllowResult<()> {
    if let Some(path) = output {
        crate::report_outputs::write(path, contents)?;
    } else {
        eprintln!("{contents}");
    }
    Ok(())
}

/// Keep machine-readable summaries out of a mixed stderr stream. Commands
/// such as `add` and `migrate` may also emit human policy or warning text, so
/// a JSON summary without an explicit file target cannot be consumed safely.
pub(crate) fn require_json_summary_output(
    format: HumanJsonFormat,
    output: Option<&Path>,
) -> CargoAllowResult<()> {
    if format == HumanJsonFormat::Json && output.is_none() {
        return Err(allow_core::CargoAllowError::with_kind(
            allow_core::CargoAllowErrorKind::Usage,
            "--summary-format json requires --summary-output <path> to keep machine-readable output separate",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod io_tests {
    use super::*;
    use effortless_repo_snapshot::SnapshotErrorKind;
    use std::fs;
    use std::path::{Path, PathBuf};

    #[test]
    fn emit_text_writes_to_output_path() -> Result<(), Box<dyn std::error::Error>> {
        let root = TempRoot::new("emit-text")?;
        let output = root.path().join("nested/report.txt");

        let result = emit_text(Some(&output), "hello report\n");

        assert!(result.is_ok());
        assert_eq!(fs::read_to_string(&output)?, "hello report\n");
        Ok(())
    }

    #[test]
    fn current_dir_error_preserves_io_kind_and_source() -> Result<(), Box<dyn std::error::Error>> {
        let error = current_dir_error(
            std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "directory access denied",
            ),
            "failed to read cwd: ",
        );

        assert_eq!(error.kind(), allow_core::CargoAllowErrorKind::Inventory);
        assert!(error.to_string().contains("failed to read cwd"));
        use std::error::Error as _;
        assert!(error.source().is_some());
        Ok(())
    }

    #[test]
    fn snapshot_result_projects_neutral_error() {
        let result = snapshot_result::<()>(Err(SnapshotError::with_kind(
            SnapshotErrorKind::Inventory,
            "staged snapshot unavailable",
        )));
        assert_eq!(
            result.expect_err("snapshot error should project").kind(),
            allow_core::CargoAllowErrorKind::Inventory
        );
    }

    #[test]
    fn current_dir_error_preserves_custom_prefix() -> Result<(), Box<dyn std::error::Error>> {
        let error = current_dir_error(
            std::io::Error::new(std::io::ErrorKind::NotFound, "directory disappeared"),
            "failed to read current directory: ",
        );

        assert_eq!(error.kind(), allow_core::CargoAllowErrorKind::InvalidConfig);
        assert!(
            error
                .to_string()
                .starts_with("failed to read current directory:")
        );
        use std::error::Error as _;
        assert!(error.source().is_some());
        Ok(())
    }

    #[test]
    fn emit_stderr_text_writes_to_output_path() -> Result<(), Box<dyn std::error::Error>> {
        let root = TempRoot::new("emit-stderr-text")?;
        let output = root.path().join("nested/summary.txt");

        let result = emit_stderr_text(Some(&output), "summary\n");

        assert!(result.is_ok());
        assert_eq!(fs::read_to_string(&output)?, "summary\n");
        Ok(())
    }

    #[test]
    fn legacy_summary_collision_rejects_canonical_alias_before_write() -> Result<(), String> {
        let root = TempRoot::new("legacy-summary-collision").map_err(|error| error.to_string())?;
        let policy_dir = root.path().join("policy");
        fs::create_dir_all(&policy_dir).map_err(|error| error.to_string())?;
        let policy = policy_dir.join("allow.toml");
        fs::write(&policy, "original policy\n").map_err(|error| error.to_string())?;
        let summary_alias = policy_dir.join(".").join("allow.toml");

        let result = reject_legacy_summary_output_collision(
            root.path(),
            Some(&summary_alias),
            &[policy.as_path()],
        );
        let error = match result {
            Ok(()) => return Err("canonical summary collision was accepted".to_string()),
            Err(error) => error,
        };
        if error.kind() != allow_core::CargoAllowErrorKind::Usage {
            return Err(format!("unexpected collision error kind: {}", error.code()));
        }
        let contents = fs::read_to_string(&policy).map_err(|error| error.to_string())?;
        if contents != "original policy\n" {
            return Err("collision preflight changed the policy sentinel".to_string());
        }
        Ok(())
    }

    #[test]
    fn generic_output_collision_rejects_direct_and_alias_paths() -> Result<(), String> {
        let root = TempRoot::new("generic-output-collision").map_err(|error| error.to_string())?;
        let policy_dir = root.path().join("policy");
        fs::create_dir_all(&policy_dir).map_err(|error| error.to_string())?;
        let policy = policy_dir.join("allow.toml");
        fs::write(&policy, "original policy\n").map_err(|error| error.to_string())?;
        let message = "--output must differ from the selected policy output";

        for output in [policy.clone(), policy_dir.join(".").join("allow.toml")] {
            let result =
                reject_output_collision(root.path(), Some(&output), &[policy.as_path()], message);
            let error = match result {
                Ok(()) => return Err(format!("accepted output collision: {}", output.display())),
                Err(error) => error,
            };
            if error.kind() != allow_core::CargoAllowErrorKind::Usage
                || error.to_string() != message
            {
                return Err(format!("unexpected collision error: {}", error.code()));
            }
        }
        if fs::read_to_string(&policy).map_err(|error| error.to_string())? != "original policy\n" {
            return Err("collision preflight changed the policy sentinel".to_string());
        }
        Ok(())
    }

    #[test]
    fn json_summary_requires_an_explicit_output_path() -> Result<(), Box<dyn std::error::Error>> {
        let error = require_json_summary_output(HumanJsonFormat::Json, None)
            .expect_err("JSON summaries must not share a human stderr stream");
        assert_eq!(
            error.to_string(),
            "--summary-format json requires --summary-output <path> to keep machine-readable output separate"
        );
        require_json_summary_output(HumanJsonFormat::Json, Some(Path::new("summary.json")))?;
        require_json_summary_output(HumanJsonFormat::Human, None)?;
        Ok(())
    }

    #[test]
    fn scan_status_is_limited_to_human_terminal_output() -> Result<(), String> {
        let output = Path::new("target/report.txt");
        emit_scan_status("test", OutputFormat::Human, None, None);
        if !should_emit_scan_status(OutputFormat::Human, None, None, false) {
            return Err("human terminal output should emit scan status".to_string());
        }
        if should_emit_scan_status(OutputFormat::Human, Some(output), None, false) {
            return Err("file-backed output should stay free of scan status".to_string());
        }
        if should_emit_scan_status(OutputFormat::Human, None, Some(output), false) {
            return Err("receipt-backed output should stay free of scan status".to_string());
        }
        if should_emit_scan_status(OutputFormat::Json, None, None, false) {
            return Err("JSON output should stay free of scan status".to_string());
        }
        if should_emit_scan_status(OutputFormat::Human, None, None, true) {
            return Err("quiet output should stay free of scan status".to_string());
        }
        Ok(())
    }

    struct TempRoot {
        path: PathBuf,
    }

    impl TempRoot {
        fn new(label: &str) -> std::io::Result<Self> {
            let unique = format!(
                "cargo-allow-io-{label}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_else(|err| {
                        std::panic::panic_any(format!("system time before epoch: {err}"))
                    })
                    .as_nanos()
            );
            let path = std::env::temp_dir().join(unique);
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path)?;
            Ok(Self { path })
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
