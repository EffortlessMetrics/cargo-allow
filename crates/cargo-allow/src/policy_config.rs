use allow_core::{AllowConfig, CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_policy::federation::{FederationLoadOutcome, load_federation_config};
#[cfg(test)]
use allow_policy::load_policy;
use allow_policy::{
    PrecedenceTier, SkippedPolicyCandidate, discover_config, evaluate_source_exception_policy,
    parse_policy_at, parse_policy_with_reportable_evidence_at,
};
#[cfg(test)]
use allow_policy::{
    SOURCE_CONVENTIONAL_PATH, SOURCE_PACKAGE_METADATA, SOURCE_WORKSPACE_METADATA,
    load_policy_with_reportable_evidence,
};
use std::path::{Path, PathBuf};

/// Apply the same metadata and executable exclusions to policy writers as
/// to reports. Check the requested spelling and the target used for locking.
pub(crate) fn policy_mutation_target(
    path: &Path,
    root: &Path,
) -> CargoAllowResult<effortless_repo_edit::MutationTarget> {
    crate::report_outputs::validate_destination_name(path, "policy destination")?;
    let target = effortless_repo_edit::resolve_mutation_target(path, root)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    crate::report_outputs::validate_destination_name(
        target.normalized_absolute(),
        "policy destination",
    )?;
    crate::report_outputs::protect_git_metadata(
        root,
        target.normalized_absolute(),
        "policy destination",
    )?;
    Ok(target)
}

/// A forced write uses the resolved policy's sibling. Protect both it and
/// the backup suggested by the requested spelling, including for a symlink.
fn backup_paths(requested: &Path, resolved: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let requested = requested.with_extension("toml.bak");
    let resolved = resolved.with_extension("toml.bak");
    let distinct = resolved != requested;
    std::iter::once(requested).chain(distinct.then_some(resolved))
}

pub(crate) fn policy_and_backups(path: PathBuf) -> impl Iterator<Item = PathBuf> {
    let resolved = crate::artifact_emit::best_effort_canonical(&path);
    backup_paths(&path, &resolved).chain([path])
}

/// A missing backup has no canonical leaf spelling yet. Serialize its
/// reservation under the actual directory so case variants converge too.
pub(crate) fn lock_backup_directory(
    root: &Path,
    target: &effortless_repo_edit::MutationTarget,
) -> CargoAllowResult<crate::mutation_lock::MutationLock> {
    let parent = target.normalized_absolute().parent().ok_or_else(|| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "backup requires a parent directory",
        )
    })?;
    let directory = effortless_repo_edit::resolve_mutation_target(parent, root)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    crate::mutation_lock::MutationLock::acquire_for_target(&directory)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)
}

pub(crate) struct BackupLocks {
    _backup: crate::mutation_lock::MutationLock,
    _directory: crate::mutation_lock::MutationLock,
}

/// Resolve and check the backup destination without creating a file or taking a lock.
/// Retain the requested path for the writer's final identity check.
pub(crate) fn policy_backup_target(
    root: &Path,
    target: &effortless_repo_edit::MutationTarget,
) -> CargoAllowResult<(PathBuf, effortless_repo_edit::MutationTarget)> {
    let path = target.normalized_absolute().with_extension("toml.bak");
    let backup = policy_mutation_target(&path, root)?;
    crate::report_outputs::protect_new_paths(root, &[backup.normalized_absolute()])?;
    if path.is_symlink() || backup.target_fingerprint() == target.target_fingerprint() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!("backup {} aliases another target", path.display()),
        ));
    }
    Ok((path, backup))
}

/// Two different policy names can share the same .toml.bak sibling. Hold
/// its lock through the write, including when init explicitly rotates it.
pub(crate) fn lock_policy_backup(
    root: &Path,
    target: &effortless_repo_edit::MutationTarget,
) -> CargoAllowResult<BackupLocks> {
    let directory = lock_backup_directory(root, target)?;
    let (path, backup) = policy_backup_target(root, target)?;
    let lock = crate::mutation_lock::MutationLock::acquire_for_target(&backup)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    effortless_repo_edit::assert_target_matches_held(&backup, &path, root)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)?;
    Ok(BackupLocks {
        _backup: lock,
        _directory: directory,
    })
}

/// Called under the primary writer lock for a separate --write candidate.
pub(crate) fn reserve_fresh_backup(
    root: &Path,
    path: &Path,
    target: &effortless_repo_edit::MutationTarget,
) -> CargoAllowResult<Option<BackupLocks>> {
    let resolved = target.normalized_absolute();
    if resolved.try_exists()? {
        let lock = lock_policy_backup(root, target)?;
        for backup in backup_paths(path, resolved) {
            if backup.try_exists()? || backup.is_symlink() {
                return Err(CargoAllowError::with_kind(
                    CargoAllowErrorKind::Usage,
                    format!(
                        "backup {} already exists. Preserve it and choose a new output path",
                        backup.display()
                    ),
                ));
            }
        }
        return Ok(Some(lock));
    }
    Ok(None)
}

/// Whether `path` names the default `policy/allow.toml` under `root`,
/// compared spelling-insensitively: an explicit `--config
/// "$PWD/policy/allow.toml"` resolves to the same missing file as the
/// relative default spelling, and both deserve the init remedy (#4558).
/// The file is confirmed missing, so canonicalization cannot run on it
/// directly; the deepest existing ancestor is canonicalized instead, which
/// also resolves symlinked temp ancestors (macOS `/var` → `/private/var`)
/// and Windows verbatim prefixes, then separators are normalized and the
/// comparison case-folds on Windows, where path case is not significant.
fn is_default_policy_path(path: &Path, root: &Path) -> bool {
    /// Fold `.` and `..` lexically before canonicalization: canonicalize
    /// resolves parent segments on the EXISTING prefix, so a missing file
    /// under `policy/..` would otherwise reconstruct against the wrong
    /// base (#4574 review).
    fn lexically_normalized(path: &Path) -> PathBuf {
        let mut result = PathBuf::new();
        for component in path.components() {
            match component {
                std::path::Component::CurDir => {}
                std::path::Component::ParentDir => {
                    if !result.pop() {
                        result.push(component);
                    }
                }
                other => result.push(other.as_os_str()),
            }
        }
        result
    }
    fn best_effort_canonical(path: &Path) -> PathBuf {
        let mut missing: Vec<std::ffi::OsString> = Vec::new();
        let mut cursor = lexically_normalized(path);
        loop {
            if let Ok(resolved) = cursor.canonicalize() {
                let mut result = resolved;
                for component in missing.iter().rev() {
                    result.push(component);
                }
                return result;
            }
            match cursor.file_name() {
                Some(name) => {
                    missing.push(name.to_os_string());
                    if !cursor.pop() {
                        return path.to_path_buf();
                    }
                }
                None => return path.to_path_buf(),
            }
        }
    }
    fn normalized(path: &Path) -> String {
        let text = allow_core::strip_win32_verbatim_prefix(&path.display().to_string());
        let text = text.replace(std::path::MAIN_SEPARATOR, "/");
        // A canonicalized Windows UNC root collapses to one leading slash
        // while a user-spelled UNC path keeps two; compare past the
        // leading slashes (#4573 review).
        let text = text.trim_start_matches('/');
        if cfg!(windows) {
            text.to_ascii_lowercase()
        } else {
            text.to_string()
        }
    }
    normalized(&best_effort_canonical(path))
        == normalized(&best_effort_canonical(
            &root.join("policy").join("allow.toml"),
        ))
}

#[cfg(test)]
#[path = "capabilities_default_policy_path_tests.rs"]
mod default_policy_path_tests;

/// Only an absent ledger warrants creation advice. A dangling symlink
/// already occupies the path, and stat errors cannot prove it is vacant.
pub(crate) fn with_policy_path_hint(
    root: &Path,
    path: &Path,
    error: CargoAllowError,
) -> CargoAllowError {
    let absent = |candidate: &Path| {
        candidate
            .symlink_metadata()
            .is_err_and(|cause| cause.kind() == std::io::ErrorKind::NotFound)
    };
    if error.next_step().is_some() || !absent(path) {
        return error;
    }
    if is_default_policy_path(path, root) && absent(&root.join("policy/allow.toml")) {
        error.with_next_step(starter_policy_guidance(root))
    } else {
        error.with_next_step(
            "create a cargo-allow policy at the reported path, or rerun with --config pointing at an existing policy, then retry.",
        )
    }
}

/// Offer a preview only when discovery really found no policy. An arbitrary
/// E0002 can also mean a bad option, an unreadable file or an invalid registry.
pub(crate) fn starter_policy_guidance(root: &Path) -> String {
    let scope = crate::core_command_summary::CommandScope {
        root,
        config: None,
        include_untracked: false,
    };
    scope
        .display_command(vec!["init".into(), "--dry-run".into()])
        .map_or_else(
            || "check the selected root and policy path before creating a policy.".to_string(),
            |cmd| {
                format!(
                    "select an existing policy with --config or preview a starter with `{cmd}`."
                )
            },
        )
}

pub(crate) fn with_policy_hint(root: &Path, error: CargoAllowError) -> CargoAllowError {
    if error.next_step().is_none() && is_missing_policy_config_error(&error) {
        error.with_next_step(starter_policy_guidance(root))
    } else {
        error
    }
}

pub(crate) fn missing_policy_config_error() -> CargoAllowError {
    CargoAllowError::with_kind(CargoAllowErrorKind::InvalidConfig, "no policy config found")
}

pub(crate) fn is_missing_policy_config_error(error: &CargoAllowError) -> bool {
    error.kind() == CargoAllowErrorKind::InvalidConfig
        && (error.message().starts_with("no policy config found")
            || error
                .message()
                .starts_with("no cargo-allow policy config found"))
}

pub(crate) fn missing_plan_policy_config_error() -> CargoAllowError {
    CargoAllowError::with_kind(
        CargoAllowErrorKind::InvalidConfig,
        "no policy config found for add-finding plan",
    )
    .with_next_step("select a policy with --config before preparing the plan.")
}

#[cfg(test)]
pub(crate) fn missing_plan_update_policy_config_error() -> CargoAllowError {
    CargoAllowError::with_kind(
        CargoAllowErrorKind::InvalidConfig,
        "no policy config found to update",
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ConfigDiscovery {
    pub path: Option<PathBuf>,
    pub skipped: Vec<SkippedPolicyCandidate>,
    pub source: Option<&'static str>,
    pub precedence: Option<PrecedenceTier>,
    pub federation: Option<allow_policy::federation::FederationEvaluation>,
    /// True when federation evaluation failed before conventional fallback.
    /// This is distinct from a successful evaluation with no federation.
    pub federation_evaluation_failed: bool,
    /// True when the federation was parsed but failed validation during the
    /// same initial observation used to choose the policy fallback.
    pub federation_invalid_observed: bool,
}

/// The selected policy observation used by read-only diagnostics.
///
/// Keeping discovery metadata and the policy load together prevents callers
/// from selecting a path once and then independently reloading a potentially
/// different policy while constructing their report.
pub(crate) struct ResolvedPolicyObservation {
    pub discovery: ConfigDiscovery,
    pub policy: Option<CargoAllowResult<AllowConfig>>,
    /// Digest of the exact policy bytes consumed for the selected observation.
    /// Keeping this beside the parsed policy prevents projections from
    /// re-reading the source merely to recover its identity.
    pub policy_digest: Option<String>,
}

pub(crate) fn observe_policy_for_diagnostics(
    root: &Path,
    config: Option<&Path>,
) -> ResolvedPolicyObservation {
    let mut discovery = discover_config_path(root, config);
    // An explicit CLI path remains authoritative even when unrelated
    // federation diagnostics prevent the normal evaluator from producing a
    // selected path. Preserve that fail-closed selection while keeping this
    // helper the single policy observation boundary for diagnostics.
    let explicit_path = config.map(|explicit| root.join(explicit));
    let policy_path = explicit_path.clone().or_else(|| discovery.path.clone());
    if let Some(explicit_path) = explicit_path {
        discovery.path = Some(explicit_path);
        discovery.source = Some("cli_override");
        discovery.precedence = Some(PrecedenceTier::CliOverride);
    }
    let (policy, policy_digest) = policy_path.map_or((None, None), |path| {
        match allow_policy::load_policy_with_reportable_evidence_and_digest(path) {
            Ok((config, digest)) => (Some(Ok(config)), Some(digest)),
            Err(error) => (Some(Err(error)), None),
        }
    });
    ResolvedPolicyObservation {
        discovery,
        policy,
        policy_digest,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EvidenceValidationMode {
    Abort,
    ReportOnly,
}

impl EvidenceValidationMode {
    pub(crate) fn aborts_on_broken_local_evidence(self) -> bool {
        matches!(self, Self::Abort)
    }

    fn permits_reportable_policy_evidence(self) -> bool {
        matches!(self, Self::ReportOnly)
    }
}

#[cfg(test)]
pub(crate) fn load_config_required_with_evidence_mode(
    root: &Path,
    config: Option<&Path>,
    evidence_validation: EvidenceValidationMode,
) -> CargoAllowResult<AllowConfig> {
    let discovery = discover_config_path(root, config);
    let path = discovery
        .path
        .ok_or_else(|| missing_config_error(&discovery.skipped))?;
    load_policy_for_root(path, evidence_validation)
}

#[cfg(test)]
pub(crate) fn load_config_optional_with_evidence_mode(
    root: &Path,
    config: Option<&Path>,
    evidence_validation: EvidenceValidationMode,
) -> CargoAllowResult<Option<AllowConfig>> {
    let discovery = discover_config_path(root, config);
    match discovery.path {
        Some(path) => Ok(Some(load_policy_for_root(path, evidence_validation)?)),
        None if discovery.skipped.is_empty() => Ok(None),
        None => Err(missing_config_error(&discovery.skipped)),
    }
}

#[cfg(test)]
fn load_policy_for_root(
    path: PathBuf,
    evidence_validation: EvidenceValidationMode,
) -> CargoAllowResult<AllowConfig> {
    if evidence_validation.permits_reportable_policy_evidence() {
        load_policy_with_reportable_evidence(path)
    } else {
        load_policy(path)
    }
}

pub(crate) fn load_policy_at_path_with_digest(
    root: &Path,
    path: &Path,
    evidence_validation: EvidenceValidationMode,
) -> CargoAllowResult<(AllowConfig, String)> {
    let bytes = allow_core::read_file_capped(path).map_err(|error| {
        let failure = CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!("could not read policy {}: {error}", path.display()),
        );
        match error {
            allow_core::CappedReadError::Io(cause)
                if cause.kind() == std::io::ErrorKind::NotFound =>
            {
                with_policy_path_hint(root, path, failure)
            }
            _ => failure,
        }
    })?;
    let text = std::str::from_utf8(&bytes).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!("policy {} is not UTF-8: {error}", path.display()),
        )
    })?;
    let config = if evidence_validation.permits_reportable_policy_evidence() {
        parse_policy_with_reportable_evidence_at(path, text)?
    } else {
        parse_policy_at(path, text)?
    };
    Ok((config, allow_core::sha256_v1_bytes(&bytes)))
}

pub(crate) fn config_path(root: &Path, config: Option<&Path>) -> Option<PathBuf> {
    discover_config_path(root, config).path
}

fn registered_ledger_paths(root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    let ledgers = match load_federation_config(root).map(|loaded| loaded.outcome) {
        Ok(FederationLoadOutcome::Parsed(registry)) => registry.config.ledgers,
        _ => Vec::new(),
    };
    ledgers.into_iter().map(|ledger| root.join(ledger.path))
}

/// Reserve both the selected ledger and conventional locations, even before
/// they exist. A sidecar must never become a policy on the next invocation
/// or replace the recovery copy created by a forced mutation.
pub(crate) fn reserved_policy_paths(root: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    allow_policy::DISCOVERY_REL_PATHS
        .into_iter()
        .map(|path| root.join(path))
        .chain(config_path(root, None))
        .chain(registered_ledger_paths(root))
        .flat_map(policy_and_backups)
        .chain([
            root.join("Cargo.toml"),
            root.join(allow_policy::federation::FEDERATION_CONFIG_REL_PATH),
            root.join(crate::intent_provider::DEFAULT_INTENT_DELEGATION_CONFIG),
        ])
}

/// Select one policy using the canonical precedence evaluator without the
/// report-oriented fallback behavior of [`discover_config_path`].
pub(crate) fn select_policy_path(
    root: &Path,
    config: Option<&Path>,
) -> CargoAllowResult<(PathBuf, allow_policy::federation::FederationEvaluation)> {
    evaluate_source_exception_policy(root, config).map_err(|error| with_policy_hint(root, error))
}

pub(crate) fn discover_config_path(root: &Path, config: Option<&Path>) -> ConfigDiscovery {
    let federation_invalid_observed = federation_config_invalid_observed(root);
    match evaluate_source_exception_policy(root, config) {
        Ok((path, evaluation)) => {
            let skipped = if evaluation.precedence_applied == PrecedenceTier::DiscoveryFallback {
                discover_config(root).skipped
            } else {
                Vec::new()
            };
            let source = match evaluation.precedence_applied {
                PrecedenceTier::CliOverride => Some("cli_override"),
                PrecedenceTier::FederationRegistry => Some("federation_registry"),
                PrecedenceTier::DiscoveryFallback => discover_config(root).selected_source,
            };
            ConfigDiscovery {
                path: Some(path),
                skipped,
                source,
                precedence: Some(evaluation.precedence_applied),
                federation: Some(evaluation),
                federation_evaluation_failed: false,
                federation_invalid_observed,
            }
        }
        Err(_) => {
            let discovery = discover_config(root);
            ConfigDiscovery {
                path: discovery.selected,
                skipped: discovery.skipped,
                source: discovery.selected_source,
                precedence: None,
                federation: None,
                federation_evaluation_failed: federation_config_observed(root),
                federation_invalid_observed,
            }
        }
    }
}

fn federation_config_invalid_observed(root: &Path) -> bool {
    matches!(
        load_federation_config(root).ok().map(|loaded| loaded.outcome),
        Some(FederationLoadOutcome::Parsed(validated)) if !validated.valid
    )
}

fn federation_config_observed(root: &Path) -> bool {
    let config_path = root.join(allow_policy::federation::FEDERATION_CONFIG_REL_PATH);
    if std::fs::symlink_metadata(&config_path).is_ok() {
        return true;
    }
    let parent = root.join(".allow");
    std::fs::symlink_metadata(&parent)
        .map(|metadata| {
            metadata.file_type().is_symlink()
                && parent
                    .canonicalize()
                    .map(|target| {
                        root.canonicalize()
                            .map(|root| !target.starts_with(root) || !target.is_dir())
                            .unwrap_or(true)
                    })
                    .unwrap_or(true)
        })
        .unwrap_or(false)
}

fn missing_config_error(skipped: &[SkippedPolicyCandidate]) -> CargoAllowError {
    if skipped.is_empty() {
        return missing_policy_config_error();
    }
    let details = skipped
        .iter()
        .map(|candidate| format!("{} ({})", candidate.path.display(), candidate.reason))
        .collect::<Vec<_>>()
        .join("; ");
    CargoAllowError::with_kind(
        CargoAllowErrorKind::InvalidConfig,
        format!(
            "no cargo-allow policy config found; skipped {} foreign-dialect candidate(s): {}",
            skipped.len(),
            details
        ),
    )
    .with_next_step("inspect the skipped files and select a cargo-allow policy with --config.")
}

pub(crate) fn root_relative_path(root: &Path, path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

/// Assert that a write/output path stays within the source-tree root.
///
/// The shared editor resolves existing ancestors, including symlinks, before
/// checking containment. The leaf and parent directories may be missing,
/// as on the first write to `target/`. Writers also revalidate the held
/// destination at commit time.
pub(crate) fn assert_path_within_root(root: &Path, path: &Path) -> CargoAllowResult<()> {
    effortless_repo_edit::assert_path_within_root(root, path)
        .map_err(crate::extraction_repo_edit_runtime::map_repo_edit_error)
        .map_err(|error| error.with_next_step(CONTAINED_PATH_ACTION))
}

pub(crate) const CONTAINED_PATH_ACTION: &str =
    "choose an absolute destination inside the selected source-tree root and retry.";

pub(crate) fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    effortless_repo_edit::strip_verbatim_prefix(path)
}

/// Check the original option before profile selection or joining it to
/// a canonical root. A Windows verbatim root can normalize away a final dot.
pub(crate) fn require_ledger_filename(path: &Path, flag: &str) -> CargoAllowResult<()> {
    // Path::file_name alone also accepts "ledger/" and "ledger/.".
    if !path.file_name().is_some_and(|name| {
        path.as_os_str()
            .as_encoded_bytes()
            .ends_with(name.as_encoded_bytes())
    }) {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!("{flag} must end with a filename, such as policy/team.toml"),
        ));
    }
    Ok(())
}

/// Inspect the original leaf before following links. This preflight does
/// not replace the writer's lock and final checks.
pub(crate) fn ledger_file_exists(path: &Path, flag: &str) -> CargoAllowResult<bool> {
    let invalid = |message: String| {
        CargoAllowError::with_kind(CargoAllowErrorKind::Artifact, message).with_next_step(format!(
            "choose a regular file for {flag} under a writable directory."
        ))
    };
    // A missing file is fine if its closest existing parent is a directory.
    // A directory link inside the root is usable, but a file link is not.
    for candidate in path.ancestors() {
        match std::fs::symlink_metadata(candidate) {
            Ok(metadata) if candidate == path && metadata.is_file() => return Ok(true),
            Ok(_) if candidate != path && candidate.is_dir() => return Ok(false),
            Ok(metadata) if metadata.is_symlink() => {
                return Err(invalid(format!(
                    "{flag} cannot write through the symbolic link {}",
                    candidate.display()
                )));
            }
            Ok(_) => {
                return Err(invalid(format!(
                    "{flag} requires a regular file and usable parent directories. Check {}",
                    candidate.display()
                )));
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(invalid(format!(
                    "failed to read {flag} destination {}: {error}",
                    candidate.display()
                )));
            }
        }
    }
    Err(invalid(format!("no existing parent directory for {flag}")))
}

/// A new ledger records its own name as UTF-8 with forward slashes.
/// Lossy conversion or a literal Unix backslash would name another file.
pub(crate) fn ledger_receipt_path(
    root: &Path,
    path: &Path,
    flag: &str,
) -> CargoAllowResult<String> {
    let relative = portable_relative_under_root(root, path)?;
    let name = relative
        .to_str()
        .filter(|value| cfg!(windows) || !value.contains('\\'))
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                format!("choose a UTF-8 {flag} path with portable separators so the policy can record its own filename"),
            )
        })?;
    Ok(name.replace(std::path::MAIN_SEPARATOR, "/"))
}

/// Predict the non-Rust finding for a new ledger once it is tracked. A
/// custom filename or directory can change its family. Use the scanner's
/// path rules without probing the contents of a file we have yet to write.
pub(crate) fn tracked_ledger_finding(
    workspace: &allow_core::WorkspaceConfig,
    path: &Path,
) -> Option<allow_core::Finding> {
    if allow_core::source_tree_path_is_ignored(path, &workspace.ignored) {
        return None;
    }
    let options = allow_files::FileScanOptions {
        generated: workspace.generated.clone(),
        file_families: workspace.file_families.clone(),
        content_aware_generated: false,
    };
    allow_files::classify_path_with_options(path, &options)
        .filter(|finding| finding.kind == allow_core::FindingKind::NonRustFile)
}

/// Portable repository-relative path for mutation apply targets.
///
/// Prefers filesystem canonicalization when paths exist so Windows short-path
/// and verbatim-prefix forms still resolve under the root. Falls back to lexical
/// normalization for targets whose parent directories do not exist yet.
pub(crate) fn portable_relative_under_root(root: &Path, path: &Path) -> CargoAllowResult<PathBuf> {
    let root_canonical = root.canonicalize().map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            format!("failed to canonicalize {}: {error}", root.display()),
        )
    })?;
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root_canonical.join(path)
    };
    let resolved_canonical = best_effort_canonical(&resolved);
    resolved_canonical
        .strip_prefix(&root_canonical)
        .map(PathBuf::from)
        .map_err(|_| outside_root_error(path, root))
}

fn best_effort_canonical(path: &Path) -> PathBuf {
    if let Ok(canonical) = path.canonicalize() {
        return canonical;
    }
    let mut current = path.to_path_buf();
    while let Some(parent) = current.parent() {
        if parent.as_os_str().is_empty() {
            break;
        }
        if let Ok(parent_canonical) = parent.canonicalize() {
            if let Ok(suffix) = path.strip_prefix(parent) {
                return parent_canonical.join(suffix);
            }
            break;
        }
        current = parent.to_path_buf();
    }
    path.to_path_buf()
}

fn outside_root_error(path: &Path, root: &Path) -> CargoAllowError {
    CargoAllowError::with_kind(
        CargoAllowErrorKind::InvalidConfig,
        format!(
            "{} is outside source tree {}",
            path.display(),
            root.display()
        ),
    )
}

pub(crate) fn git_relative_config_path(
    root: &Path,
    config: Option<&Path>,
) -> CargoAllowResult<PathBuf> {
    let discovery = discover_config_path(root, config);
    let path = discovery
        .path
        .ok_or_else(|| missing_config_error(&discovery.skipped))?;
    git_relative_selected_config_path(root, &path)
}

/// Relativize an already selected policy path without performing discovery.
/// Callers that have loaded a world from a specific observation use this form
/// to keep subsequent identity and mutation steps bound to that same path.
pub(crate) fn git_relative_selected_config_path(
    root: &Path,
    path: &Path,
) -> CargoAllowResult<PathBuf> {
    let root = root.canonicalize().map_err(|e| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            format!("failed to canonicalize {}: {e}", root.display()),
        )
    })?;
    let path = path.canonicalize().map_err(|e| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            format!("failed to canonicalize {}: {e}", path.display()),
        )
    })?;
    path.strip_prefix(&root).map(PathBuf::from).map_err(|_| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            format!(
                "policy config {} is not inside source tree {}",
                path.display(),
                root.display()
            ),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use allow_core::{AllowEntry, FindingKind, Lifecycle, Selector};
    use allow_policy::render_policy;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn direct_error_discriminators_match_missing_policy_config_messages() {
        let missing_root = unique_test_dir("policy-config-discriminator-missing");
        let err = load_config_required_with_evidence_mode(
            &missing_root,
            None,
            EvidenceValidationMode::Abort,
        )
        .expect_err("missing required config should fail");
        assert_eq!(err.kind(), allow_core::CargoAllowErrorKind::InvalidConfig);
        assert_eq!(err.code(), "E0002_INVALID_CONFIG");

        let err = git_relative_config_path(&missing_root, None)
            .expect_err("missing config should fail git relativization");
        assert_eq!(err.kind(), allow_core::CargoAllowErrorKind::InvalidConfig);

        let err = missing_config_error(&[SkippedPolicyCandidate {
            path: PathBuf::from("foreign/allow.toml"),
            source: allow_policy::SOURCE_CONVENTIONAL_PATH,
            reason: "foreign policy dialect".to_string(),
        }]);
        assert_eq!(err.kind(), allow_core::CargoAllowErrorKind::InvalidConfig);
        assert_eq!(err.code(), "E0002_INVALID_CONFIG");
        assert!(err.to_string().contains("foreign/allow.toml"));

        remove_test_dir(&missing_root);
    }

    #[test]
    fn missing_policy_classifier_rejects_other_invalid_config_errors() {
        let missing = missing_policy_config_error();
        assert!(is_missing_policy_config_error(&missing));

        let foreign = missing_config_error(&[SkippedPolicyCandidate {
            path: PathBuf::from("foreign/allow.toml"),
            source: allow_policy::SOURCE_CONVENTIONAL_PATH,
            reason: "foreign policy dialect".to_string(),
        }]);
        assert!(is_missing_policy_config_error(&foreign));

        let ambiguous = CargoAllowError::with_kind(
            CargoAllowErrorKind::InvalidConfig,
            "ambiguous policy selection",
        );
        assert!(!is_missing_policy_config_error(&ambiguous));
    }

    #[test]
    fn plan_policy_config_errors_are_invalid_config() {
        for (error, expected) in [
            (
                missing_plan_policy_config_error(),
                "no policy config found for add-finding plan",
            ),
            (
                missing_plan_update_policy_config_error(),
                "no policy config found to update",
            ),
        ] {
            assert_eq!(error.kind(), CargoAllowErrorKind::InvalidConfig);
            assert_eq!(error.code(), "E0002_INVALID_CONFIG");
            assert!(error.to_string().contains(expected));
        }
    }

    #[test]
    fn required_config_loads_explicit_policy_and_reports_missing_config() {
        let root = unique_test_dir("policy-config-required");
        let policy_path = write_policy(&root, valid_policy_config());

        let cfg = load_config_required_with_evidence_mode(
            &root,
            Some(Path::new("policy/allow.toml")),
            EvidenceValidationMode::Abort,
        )
        .unwrap_or_else(|err| std::panic::panic_any(format!("load explicit policy: {err}")));

        assert_eq!(cfg.allow.len(), 1);
        assert_eq!(
            cfg.allow.first().map(|entry| entry.id.as_str()),
            Some("allow-doc")
        );
        assert_eq!(
            root_relative_path(&root, Path::new("policy/allow.toml")),
            policy_path
        );

        let missing_root = unique_test_dir("policy-config-required-missing");
        let err = load_config_required_with_evidence_mode(
            &missing_root,
            None,
            EvidenceValidationMode::Abort,
        )
        .expect_err("missing required config should fail");
        assert_eq!(err.kind(), allow_core::CargoAllowErrorKind::InvalidConfig);
        remove_test_dir(&root);
        remove_test_dir(&missing_root);
    }

    #[test]
    fn diagnostics_bind_explicit_policy_metadata_when_federation_is_malformed() -> Result<(), String>
    {
        let root = unique_test_dir("policy-config-explicit-malformed-federation");
        let policy_dir = root.join("policy");
        fs::create_dir_all(&policy_dir).map_err(|error| error.to_string())?;
        let explicit = policy_dir.join("selected.toml");
        let fallback = policy_dir.join("allow.toml");
        fs::write(&explicit, render_policy(&valid_policy_config()))
            .map_err(|error| error.to_string())?;
        fs::write(&fallback, render_policy(&reportable_link_policy_config()))
            .map_err(|error| error.to_string())?;
        fs::create_dir_all(root.join(".allow")).map_err(|error| error.to_string())?;
        fs::write(root.join(".allow/config.toml"), "not valid federation")
            .map_err(|error| error.to_string())?;

        let observation =
            observe_policy_for_diagnostics(&root, Some(Path::new("policy/selected.toml")));
        let policy = observation
            .policy
            .ok_or_else(|| "explicit policy was not observed".to_string())?
            .map_err(|error| error.to_string())?;
        if observation.discovery.path.as_deref() != Some(explicit.as_path()) {
            return Err(format!(
                "discovery path was {:?}, expected {}",
                observation.discovery.path,
                explicit.display()
            ));
        }
        if observation.discovery.source != Some("cli_override")
            || observation.discovery.precedence != Some(PrecedenceTier::CliOverride)
        {
            return Err("explicit policy provenance was not retained".to_string());
        }
        if policy.allow.len() != valid_policy_config().allow.len() {
            return Err("observation loaded a different policy body".to_string());
        }
        if !observation.discovery.federation_evaluation_failed {
            return Err("malformed federation diagnostic was lost".to_string());
        }
        remove_test_dir(&root);
        Ok(())
    }

    #[test]
    fn diagnostics_keep_cli_provenance_when_explicit_path_matches_fallback() -> Result<(), String> {
        let root = unique_test_dir("policy-config-explicit-same-path-malformed-federation");
        let policy_dir = root.join("policy");
        fs::create_dir_all(&policy_dir).map_err(|error| error.to_string())?;
        fs::write(
            policy_dir.join("allow.toml"),
            render_policy(&valid_policy_config()),
        )
        .map_err(|error| error.to_string())?;
        fs::create_dir_all(root.join(".allow")).map_err(|error| error.to_string())?;
        fs::write(root.join(".allow/config.toml"), "not valid federation")
            .map_err(|error| error.to_string())?;

        let observation =
            observe_policy_for_diagnostics(&root, Some(Path::new("policy/allow.toml")));
        if observation.discovery.source != Some("cli_override")
            || observation.discovery.precedence != Some(PrecedenceTier::CliOverride)
        {
            return Err("same-path explicit policy lost CLI provenance".to_string());
        }
        if observation
            .policy
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .is_none()
        {
            return Err("same-path explicit policy was not loaded".to_string());
        }
        remove_test_dir(&root);
        Ok(())
    }

    #[test]
    fn optional_config_distinguishes_present_and_missing_policy() {
        let root = unique_test_dir("policy-config-optional");
        write_policy(&root, valid_policy_config());

        let present = load_config_optional_with_evidence_mode(
            &root,
            Some(Path::new("policy/allow.toml")),
            EvidenceValidationMode::Abort,
        )
        .unwrap_or_else(|err| std::panic::panic_any(format!("load optional policy: {err}")));
        assert!(present.is_some());

        let missing_root = unique_test_dir("policy-config-optional-missing");
        let discovery = discover_config_path(&missing_root, None);
        if discovery.skipped.is_empty() {
            let missing = load_config_optional_with_evidence_mode(
                &missing_root,
                None,
                EvidenceValidationMode::Abort,
            )
            .unwrap_or_else(|err| {
                std::panic::panic_any(format!("load missing optional policy: {err}"))
            });
            assert!(missing.is_none());
        } else {
            let err = load_config_optional_with_evidence_mode(
                &missing_root,
                None,
                EvidenceValidationMode::Abort,
            )
            .expect_err("skipped foreign policy should remain an explicit config error");
            assert_eq!(err.kind(), allow_core::CargoAllowErrorKind::InvalidConfig);
            assert_eq!(err.code(), "E0002_INVALID_CONFIG");
        }
        remove_test_dir(&root);
        remove_test_dir(&missing_root);
    }

    #[test]
    fn discovery_reports_source_exception_provenance() {
        let root = unique_test_dir("policy-config-provenance");
        write_policy(&root, valid_policy_config());

        let explicit = discover_config_path(&root, Some(Path::new("policy/allow.toml")));
        assert_eq!(explicit.source, Some("cli_override"));
        assert_eq!(
            explicit.precedence.map(PrecedenceTier::as_str),
            Some("cli_override")
        );

        let discovered = discover_config_path(&root, None);
        assert_eq!(discovered.source, Some(SOURCE_CONVENTIONAL_PATH));
        assert_eq!(
            discovered.precedence.map(PrecedenceTier::as_str),
            Some("discovery_fallback")
        );
        remove_test_dir(&root);
    }

    #[test]
    fn discovery_reports_metadata_and_conventional_sources_separately() {
        let package_root = unique_test_dir("policy-config-package-metadata-source");
        let package_config = package_root.join("config/package.toml");
        fs::create_dir_all(package_config.parent().unwrap_or(&package_root)).unwrap_or_else(
            |err| std::panic::panic_any(format!("create package config dir: {err}")),
        );
        fs::write(
            package_root.join("Cargo.toml"),
            "[package]\nname = \"package-source\"\nversion = \"0.1.0\"\n\n[package.metadata.cargo-allow]\nconfig = \"config/package.toml\"\n",
        )
        .unwrap_or_else(|err| std::panic::panic_any(format!("write package manifest: {err}")));
        fs::write(&package_config, render_policy(&valid_policy_config()))
            .unwrap_or_else(|err| std::panic::panic_any(format!("write package config: {err}")));

        let workspace_root = unique_test_dir("policy-config-workspace-metadata-source");
        let workspace_config = workspace_root.join("config/workspace.toml");
        fs::create_dir_all(workspace_config.parent().unwrap_or(&workspace_root)).unwrap_or_else(
            |err| std::panic::panic_any(format!("create workspace config dir: {err}")),
        );
        fs::write(
            workspace_root.join("Cargo.toml"),
            "[workspace]\nmembers = []\n\n[workspace.metadata.cargo-allow]\nconfig = \"config/workspace.toml\"\n",
        )
        .unwrap_or_else(|err| std::panic::panic_any(format!("write workspace manifest: {err}")));
        fs::write(&workspace_config, render_policy(&valid_policy_config()))
            .unwrap_or_else(|err| std::panic::panic_any(format!("write workspace config: {err}")));

        let conventional_root = unique_test_dir("policy-config-conventional-source");
        write_policy(&conventional_root, valid_policy_config());

        assert_eq!(
            discover_config_path(&package_root, None).source,
            Some(SOURCE_PACKAGE_METADATA)
        );
        assert_eq!(
            discover_config_path(&workspace_root, None).source,
            Some(SOURCE_WORKSPACE_METADATA)
        );
        assert_eq!(
            discover_config_path(&conventional_root, None).source,
            Some(SOURCE_CONVENTIONAL_PATH)
        );

        remove_test_dir(&package_root);
        remove_test_dir(&workspace_root);
        remove_test_dir(&conventional_root);
    }

    #[test]
    fn evidence_validation_mode_selects_reportable_or_strict_policy_loading() {
        let root = unique_test_dir("policy-config-evidence-mode");
        write_policy(&root, reportable_link_policy_config());

        let reportable = load_config_required_with_evidence_mode(
            &root,
            Some(Path::new("policy/allow.toml")),
            EvidenceValidationMode::ReportOnly,
        )
        .unwrap_or_else(|err| {
            std::panic::panic_any(format!("report-only evidence mode should load: {err}"))
        });
        assert_eq!(
            reportable
                .allow
                .first()
                .and_then(|entry| entry.links.first())
                .map(String::as_str),
            Some("doc:../outside.md")
        );

        let err = load_config_required_with_evidence_mode(
            &root,
            Some(Path::new("policy/allow.toml")),
            EvidenceValidationMode::Abort,
        )
        .expect_err("abort evidence mode should reject invalid local link scope");
        assert!(
            err.to_string()
                .contains("must not contain parent directory segments"),
            "strict link-scope diagnostic should mention source-tree scope: {err}"
        );
        remove_test_dir(&root);
    }

    #[test]
    fn root_relative_path_keeps_absolute_and_joins_relative_paths() {
        let root = unique_test_dir("policy-config-root-relative");
        let absolute = root.join("policy").join("allow.toml");

        assert_eq!(root_relative_path(&root, &absolute), absolute);
        assert_eq!(
            root_relative_path(&root, Path::new("policy/allow.toml")),
            root.join("policy").join("allow.toml")
        );
        remove_test_dir(&root);
    }

    #[test]
    fn git_relative_config_path_reports_inside_outside_and_missing_paths() {
        let root = unique_test_dir("policy-config-git-relative");
        write_policy(&root, valid_policy_config());

        let relative = git_relative_config_path(&root, Some(Path::new("policy/allow.toml")))
            .unwrap_or_else(|err| {
                std::panic::panic_any(format!("inside config should relativize: {err}"))
            });
        assert_eq!(relative, PathBuf::from("policy").join("allow.toml"));

        let missing_root = unique_test_dir("policy-config-git-relative-missing");
        let err = git_relative_config_path(&missing_root, None)
            .expect_err("missing config should report init/config guidance");
        assert_eq!(err.kind(), allow_core::CargoAllowErrorKind::InvalidConfig);

        let err = git_relative_config_path(&root, Some(Path::new("policy/missing.toml")))
            .expect_err("missing explicit config should report canonicalization failure");
        let missing_config_path = root.join("policy").join("missing.toml");
        let err_text = normalize_slashes(&err.to_string());
        assert!(
            err_text.contains(&normalize_slashes(&format!(
                "failed to canonicalize {}",
                missing_config_path.display()
            ))),
            "missing explicit config diagnostic should mention the config path: {err}"
        );

        let outside_root = unique_test_dir("policy-config-git-relative-outside");
        let outside_policy = write_policy(&outside_root, valid_policy_config());
        let missing_canonical_root = unique_test_dir("policy-config-git-relative-root-gone");
        remove_test_dir(&missing_canonical_root);
        let err = git_relative_config_path(&missing_canonical_root, Some(&outside_policy))
            .expect_err("missing root should report root canonicalization failure");
        let err_text = normalize_slashes(&err.to_string());
        assert!(
            err_text.contains(&normalize_slashes(&format!(
                "failed to canonicalize {}",
                missing_canonical_root.display()
            ))),
            "missing root diagnostic should mention the root path: {err}"
        );

        let err = git_relative_config_path(&root, Some(&outside_policy))
            .expect_err("outside config should be rejected");
        assert!(
            err.to_string().contains("is not inside source tree"),
            "outside config diagnostic should mention source-tree boundary: {err}"
        );
        remove_test_dir(&root);
        remove_test_dir(&missing_root);
        remove_test_dir(&outside_root);
    }

    #[test]
    fn git_relative_config_path_root_canonicalize_error_discriminator() {
        let root = unique_test_dir("policy-config-root-error");
        remove_test_dir(&root);
        let outside_root = unique_test_dir("policy-config-root-error-outside");
        let outside_policy = write_policy(&outside_root, valid_policy_config());

        let err = git_relative_config_path(&root, Some(&outside_policy))
            .expect_err("missing root should fail before config relativization");

        assert!(
            normalize_slashes(&err.to_string()).contains(&normalize_slashes(&format!(
                "failed to canonicalize {}",
                root.display()
            ))),
            "root canonicalization diagnostic should name root: {err}"
        );
        remove_test_dir(&outside_root);
    }

    #[test]
    fn git_relative_config_path_config_canonicalize_error_discriminator() {
        let root = unique_test_dir("policy-config-path-error");
        let missing_config = root.join("policy").join("missing.toml");

        let err = git_relative_config_path(&root, Some(Path::new("policy/missing.toml")))
            .expect_err("missing explicit config should fail during config canonicalization");

        assert!(
            normalize_slashes(&err.to_string()).contains(&normalize_slashes(&format!(
                "failed to canonicalize {}",
                missing_config.display()
            ))),
            "config canonicalization diagnostic should name config path: {err}"
        );
        remove_test_dir(&root);
    }

    fn valid_policy_config() -> AllowConfig {
        let mut cfg = AllowConfig::empty();
        cfg.allow.push(allow_entry(
            "allow-doc",
            FindingKind::NonRustFile,
            Vec::new(),
        ));
        cfg
    }

    fn reportable_link_policy_config() -> AllowConfig {
        let mut cfg = AllowConfig::empty();
        let mut entry = allow_entry(
            "allow-missing-doc",
            FindingKind::NonRustFile,
            vec!["doc:docs/missing.md".to_string()],
        );
        entry.links = vec!["doc:../outside.md".to_string()];
        cfg.allow.push(entry);
        cfg
    }

    fn allow_entry(id: &str, kind: FindingKind, evidence: Vec<String>) -> AllowEntry {
        AllowEntry {
            id: id.to_string(),
            kind,
            family: Some("documentation".to_string()),
            path: Some(PathBuf::from("docs/readme.md")),
            glob: None,
            owner: "docs".to_string(),
            classification: "reviewed".to_string(),
            reason: "fixture".to_string(),
            evidence,
            links: Vec::new(),
            occurrence_limit: None,
            lifecycle: Lifecycle {
                created: Some("2026-06-14".to_string()),
                review_after: Some("2026-12-14".to_string()),
                expires: None,
            },
            selector: Selector {
                ast_kind: Some("tracked_file".to_string()),
                ..Selector::default()
            },
            last_seen: None,
        }
    }

    fn write_policy(root: &Path, cfg: AllowConfig) -> PathBuf {
        let policy_dir = root.join("policy");
        fs::create_dir_all(&policy_dir)
            .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
        let policy_path = policy_dir.join("allow.toml");
        fs::write(&policy_path, render_policy(&cfg))
            .unwrap_or_else(|err| std::panic::panic_any(format!("write policy: {err}")));
        policy_path
    }

    fn unique_test_dir(slug: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir =
            std::env::temp_dir().join(format!("cargo-allow-{slug}-{}-{stamp}", std::process::id()));
        fs::create_dir_all(&dir)
            .unwrap_or_else(|err| std::panic::panic_any(format!("create fixture dir: {err}")));
        dir
    }

    fn remove_test_dir(path: &Path) {
        let _ = fs::remove_dir_all(path);
    }

    fn normalize_slashes(value: &str) -> String {
        value.replace('\\', "/")
    }
}
