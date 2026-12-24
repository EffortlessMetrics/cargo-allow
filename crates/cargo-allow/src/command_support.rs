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
    let (policy_path, federation) = select_policy_path(root, config)?;
    assert_path_within_root(root, &policy_path)?;
    Ok((policy_path, federation))
}

pub(crate) fn load_selected_mutation_policy(
    root: &Path,
    policy_path: &Path,
) -> CargoAllowResult<(allow_core::AllowConfig, String)> {
    let (cfg, policy_digest) = crate::policy_config::load_policy_at_path_with_digest(
        root,
        policy_path,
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
        write_to_stream(&mut std::io::stdout().lock(), contents)?;
    }
    Ok(())
}

/// Single output funnel for user-visible report bodies, prose, and summary
/// text.
///
/// Write report text without panicking when the reader closes the pipe
/// (`check --format json | head`). A broken pipe means the consumer is done,
/// so it is not an error; other I/O failures stay typed errors and keep the
/// documented 0/1/2 exit contract instead of a 101 panic. Every stdout/stderr
/// report or summary emitter in this binary (`emit_text`,
/// `emit_stderr_text`, and the `write_bytes_to_stream` callers that already
/// carry their own trailing newline) routes through this one policy so no
/// report path can own a different pipe policy. Diagnostic lines that exist
/// only to explain an imminent failure still write directly.
fn write_to_stream(stream: &mut impl std::io::Write, contents: &str) -> CargoAllowResult<()> {
    write_bytes_to_stream(stream, contents.as_bytes())?;
    write_bytes_to_stream(stream, b"\n")
}

thread_local! {
    static SILENCE_FIXTURE_REPORTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Nested parity commands run synchronously. Keep their terminal reports
/// about disposable repositories out of the JSON evidence stream and
/// restore the caller's output even if a nested operation fails.
pub(crate) fn without_fixture_reports<T>(run: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            SILENCE_FIXTURE_REPORTS.set(self.0);
        }
    }

    let _restore = Restore(SILENCE_FIXTURE_REPORTS.replace(true));
    run()
}

/// The same broken-pipe policy for callers that already own their exact
/// bytes, including their trailing newline. It exists so a `print!` site can
/// stop panicking on a closed pipe without gaining an extra newline; the
/// policy itself is still owned in one place.
pub(crate) fn write_bytes_to_stream(
    stream: &mut impl std::io::Write,
    bytes: &[u8],
) -> CargoAllowResult<()> {
    if SILENCE_FIXTURE_REPORTS.get() {
        return Ok(());
    }
    match stream.write_all(bytes).and_then(|()| stream.flush()) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(allow_core::CargoAllowError::from(error)),
    }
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
        if target.target_fingerprint() == output_target.target_fingerprint() {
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
        write_to_stream(&mut std::io::stderr().lock(), contents)?;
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

    /// A writer that accepts `accepted_bytes` bytes and then reports a closed
    /// reader, modelling a pipeline consumer that exits mid-report.
    struct ClosedAfter {
        remaining: usize,
    }

    impl std::io::Write for ClosedAfter {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.remaining == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    "reader closed",
                ));
            }
            let written = buf.len().min(self.remaining);
            self.remaining -= written;
            Ok(written)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct AlwaysBrokenPipe;

    impl std::io::Write for AlwaysBrokenPipe {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "reader closed",
            ))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Accepts the whole write and only reports the closed reader on flush,
    /// which is how a buffered stdout sink reports an exited consumer.
    struct BrokenPipeOnFlush {
        bytes: Vec<u8>,
    }

    impl std::io::Write for BrokenPipeOnFlush {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.bytes.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "reader closed",
            ))
        }
    }

    struct FailingWriter;

    impl std::io::Write for FailingWriter {
        fn write(&mut self, _buf: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("disk quota exceeded"))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn nested_fixture_reports_restore_the_callers_stream_on_error() -> CargoAllowResult<()> {
        let mut sink = Vec::new();
        write_bytes_to_stream(&mut sink, b"before")?;
        let result = without_fixture_reports(|| {
            without_fixture_reports(|| write_to_stream(&mut sink, "inner"))?;
            write_bytes_to_stream(&mut sink, b"outer")?;
            Err::<(), _>(allow_core::CargoAllowError::new("fixture error"))
        });
        if !result.is_err_and(|error| error.message() == "fixture error") {
            return Err(allow_core::CargoAllowError::new(
                "suppressing fixture reports must preserve the original error",
            ));
        }
        write_bytes_to_stream(&mut sink, b" after")?;
        if sink != b"before after" {
            return Err(allow_core::CargoAllowError::new(format!(
                "nested reports leaked or caller output was lost: {sink:?}"
            )));
        }
        Ok(())
    }

    #[test]
    fn write_bytes_to_stream_writes_exactly_the_given_bytes() -> Result<(), String> {
        // The byte funnel exists so summary sites that already own their
        // trailing newline stop panicking without gaining another one. If a
        // future refactor delegated this to `write_to_stream`, every converted
        // summary would silently grow a blank line; this pins the contract.
        let mut sink: Vec<u8> = Vec::new();
        write_bytes_to_stream(&mut sink, b"summary line\n")
            .map_err(|error| format!("exact bytes must write: {error}"))?;
        if sink != b"summary line\n" {
            return Err(format!(
                "byte funnel altered the output: {:?}",
                String::from_utf8_lossy(&sink)
            ));
        }
        let mut writer = AlwaysBrokenPipe;
        write_bytes_to_stream(&mut writer, b"summary line\n")
            .map_err(|error| format!("a closed consumer must be consumer-done: {error}"))?;
        Ok(())
    }

    #[test]
    fn write_to_stream_treats_broken_pipe_as_done() -> Result<(), String> {
        let writers: [(&str, Box<dyn std::io::Write>); 4] = [
            ("closed before the first byte", Box::new(AlwaysBrokenPipe)),
            ("closed mid-report", Box::new(ClosedAfter { remaining: 0 })),
            (
                "closed after a partial write",
                Box::new(ClosedAfter { remaining: 7 }),
            ),
            (
                "closed at flush",
                Box::new(BrokenPipeOnFlush { bytes: Vec::new() }),
            ),
        ];
        for (label, mut writer) in writers {
            write_to_stream(&mut writer, "report").map_err(|error| {
                format!("{label}: broken pipe must be consumer-done, got {error}")
            })?;
        }
        Ok(())
    }

    #[test]
    fn write_to_stream_keeps_a_large_report_and_other_errors_typed() -> Result<(), String> {
        // A large report (bigger than a typical pipe buffer) is written whole
        // plus exactly one trailing newline when the consumer stays attached.
        let report = "row\n".repeat(64 * 1024);
        let mut sink: Vec<u8> = Vec::new();
        write_to_stream(&mut sink, report.trim_end_matches('\n'))
            .map_err(|error| format!("large report write failed: {error}"))?;
        if sink.len() != report.len() {
            return Err(format!(
                "expected {} bytes including the trailing newline, wrote {}",
                report.len(),
                sink.len()
            ));
        }
        if !sink.ends_with(b"\n") {
            return Err("report write must end in exactly one newline".to_string());
        }

        // The same large report against a consumer that closes mid-stream is
        // consumer-done, not an error: no 101 panic class reaches the caller.
        let mut closing = ClosedAfter { remaining: 1024 };
        write_to_stream(&mut closing, report.trim_end_matches('\n'))
            .map_err(|error| format!("mid-stream close must stay Ok, got {error}"))?;

        // A real write failure keeps its typed error and message.
        let error = match write_to_stream(&mut FailingWriter, "report") {
            Ok(()) => {
                return Err("a non-pipe write failure must not be treated as done".to_string());
            }
            Err(error) => error,
        };
        if !error.to_string().contains("disk quota exceeded") {
            return Err(format!("write failure lost its message: {error}"));
        }
        if error.kind() != allow_core::CargoAllowErrorKind::Unknown {
            return Err(format!(
                "write failure kind should stay the IO projection, got {:?}",
                error.kind()
            ));
        }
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
