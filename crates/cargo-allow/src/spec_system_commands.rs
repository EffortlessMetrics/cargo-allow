use super::spec_system_bootstrap::legacy_bootstrap_conflicts;
use super::spec_system_render::{
    filter_spec_system_report_for_artifact, render_spec_system_explain_markdown,
    render_spec_system_json, render_spec_system_markdown, render_spec_system_report,
};
use super::spec_system_report::build_spec_system_report;
use super::{
    parse_spec_system_mode_override, render_self_hosted_explain, root_relative_display,
    spec_system_blocking_finding_count, spec_system_bootstrap_files, spec_system_command_failed,
    spec_system_legacy_compatibility,
};
use crate::extraction_repo_edit_runtime::map_repo_edit_error;
use crate::report_outputs::overlaps;
use crate::{OutputFormat, RootArgs, current_dir, emit_text, root_relative_path};
use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_inventory::resolve_source_tree_root;
use effortless_repo_edit::{
    MutationLock, MutationTarget, MutationTargetOwnership, SingleTargetApplyMode,
    SingleTargetApplyRequest, apply_single_target_preserving_backups, assert_target_matches_held,
    resolve_mutation_target,
};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) struct SpecSystemCommandArgs<'a> {
    pub(crate) command: &'a str,
    pub(crate) root: &'a RootArgs,
    pub(crate) config: Option<&'a Path>,
    pub(crate) format: OutputFormat,
    pub(crate) output: Option<&'a Path>,
    pub(crate) receipt: Option<&'a Path>,
    /// Explicit `--mode` value, if the operator passed one. Overrides the
    /// config mode; an unrecognized value fails closed (#1941).
    pub(crate) mode: Option<&'a str>,
}

fn reject_cutover_embedded_authority(root: &RootArgs, surface: &str) -> CargoAllowResult<()> {
    let cwd = current_dir()?;
    let resolved = resolve_source_tree_root(root.root.as_deref(), cwd)?;
    crate::intent_delegate::reject_embedded_spec_system_authority(&resolved, surface)
}

pub(crate) fn cmd_spec_system(args: SpecSystemCommandArgs<'_>) -> CargoAllowResult<()> {
    reject_cutover_embedded_authority(args.root, args.command)?;
    let mode_override = args.mode.map(parse_spec_system_mode_override).transpose()?;
    let report = build_spec_system_report(
        args.command,
        args.root,
        args.config,
        false,
        false,
        mode_override,
    )?;
    let rendered = render_spec_system_report(&report, args.format);
    emit_text(args.output, &rendered)?;
    if let Some(path) = args.receipt {
        crate::report_outputs::write(path, &render_spec_system_json(&report))?;
    }
    if spec_system_command_failed(&report) {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!(
                "spec-system blocking findings found: {}",
                spec_system_blocking_finding_count(&report)
            ),
        ));
    }
    Ok(())
}

pub(crate) struct SpecSystemWorklistCommandArgs<'a> {
    pub(crate) root: &'a RootArgs,
    pub(crate) config: Option<&'a Path>,
    pub(crate) format_json: bool,
    pub(crate) output: Option<&'a Path>,
}

pub(crate) fn cmd_spec_system_worklist(
    args: SpecSystemWorklistCommandArgs<'_>,
) -> CargoAllowResult<()> {
    reject_cutover_embedded_authority(args.root, "worklist")?;
    let report = build_spec_system_report("worklist", args.root, args.config, true, false, None)?;
    let rendered = if args.format_json {
        render_spec_system_json(&report)
    } else {
        render_spec_system_markdown(&report)
    };
    emit_text(args.output, &rendered)
}

pub(crate) struct SpecSystemDoctorCommandArgs<'a> {
    pub(crate) root: &'a RootArgs,
    pub(crate) config: Option<&'a Path>,
    pub(crate) format_json: bool,
    pub(crate) output: Option<&'a Path>,
}

pub(crate) fn cmd_spec_system_doctor(
    args: SpecSystemDoctorCommandArgs<'_>,
) -> CargoAllowResult<()> {
    reject_cutover_embedded_authority(args.root, "doctor")?;
    let report = build_spec_system_report("doctor", args.root, args.config, true, true, None)?;
    let rendered = if args.format_json {
        render_spec_system_json(&report)
    } else {
        render_spec_system_markdown(&report)
    };
    emit_text(args.output, &rendered)
}

pub(crate) struct SpecSystemExplainCommandArgs<'a> {
    pub(crate) artifact_id: &'a str,
    pub(crate) root: &'a RootArgs,
    pub(crate) config: Option<&'a Path>,
    pub(crate) format_json: bool,
    pub(crate) output: Option<&'a Path>,
}

pub(crate) fn cmd_spec_system_explain(
    args: SpecSystemExplainCommandArgs<'_>,
) -> CargoAllowResult<()> {
    reject_cutover_embedded_authority(args.root, "explain")?;
    let report = build_spec_system_report("explain", args.root, args.config, true, false, None)?;
    if let Some(rendered) =
        render_self_hosted_explain(&report.root, args.artifact_id, args.format_json)?
    {
        emit_text(args.output, &rendered)?;
        return Ok(());
    }
    let report = filter_spec_system_report_for_artifact(&report, args.artifact_id)?;
    let rendered = if args.format_json {
        render_spec_system_json(&report)
    } else {
        render_spec_system_explain_markdown(&report)
    };
    emit_text(args.output, &rendered)
}

pub(crate) struct SpecSystemInitCommandArgs<'a> {
    pub(crate) root: &'a RootArgs,
    pub(crate) config: Option<&'a Path>,
    pub(crate) force: bool,
    pub(crate) dry_run: bool,
    pub(crate) held_target: Option<&'a MutationTarget>,
}

fn bootstrap_error(message: impl Into<String>) -> CargoAllowError {
    CargoAllowError::with_kind(CargoAllowErrorKind::Artifact, message)
}

// Check components before folding "..". Otherwise a symlink followed by ".."
// can make the lexical read path differ from the target held by the writer.
fn validate_file_path(path: &Path) -> CargoAllowResult<()> {
    crate::report_outputs::validate_destination_name(path, "spec-system bootstrap")?;
    for component in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let metadata = match fs::symlink_metadata(component) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => {
                return Err(bootstrap_error(format!(
                    "cannot inspect spec-system bootstrap path {}: {error}",
                    component.display()
                )));
            }
        };
        let leaf = component == path;
        let mut valid = if leaf {
            metadata.is_file()
        } else {
            metadata.is_dir()
        };
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            valid &= !leaf || metadata.nlink() == 1;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
            valid &= metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0;
            if valid && leaf {
                let file = fs::File::open(component)
                    .map_err(|error| bootstrap_error(error.to_string()))?;
                valid = winapi_util::file::information(&file)
                    .map_err(|error| bootstrap_error(error.to_string()))?
                    .number_of_links()
                    == 1;
            }
        }
        if !valid || metadata.file_type().is_symlink() {
            return Err(bootstrap_error(format!(
                "invalid spec-system bootstrap path {}: expected plain directories and a single-owner regular file",
                component.display()
            )));
        }
    }
    Ok(())
}

struct BootstrapTarget {
    path: PathBuf,
    held: MutationTarget,
    existed: bool,
}

impl BootstrapTarget {
    fn resolve(root: &Path, requested: &Path) -> CargoAllowResult<Self> {
        crate::assert_path_within_root(root, requested)?;
        validate_file_path(requested)?;
        let path = effortless_repo_edit::canonicalize_lexically(requested);
        if path != requested {
            validate_file_path(&path)?;
        }
        let held = resolve_mutation_target(&path, root).map_err(map_repo_edit_error)?;
        if held.ownership() != MutationTargetOwnership::SourceTreeOwned {
            return Err(bootstrap_error(
                "spec-system bootstrap target must resolve inside the source-tree root",
            ));
        }
        crate::report_outputs::protect_git_metadata(
            root,
            held.normalized_absolute(),
            "spec-system bootstrap target",
        )?;
        let existed = path
            .try_exists()
            .map_err(|error| bootstrap_error(error.to_string()))?;
        Ok(Self {
            path,
            held,
            existed,
        })
    }

    fn recheck(&self, root: &Path) -> CargoAllowResult<()> {
        assert_target_matches_held(&self.held, &self.path, root).map_err(map_repo_edit_error)?;
        validate_file_path(&self.path)?;
        if self
            .path
            .try_exists()
            .map_err(|error| bootstrap_error(error.to_string()))?
            != self.existed
        {
            return Err(bootstrap_error(format!(
                "spec-system bootstrap target {} appeared or disappeared after preflight",
                self.held.repo_relative_display()
            )));
        }
        Ok(())
    }
}

struct BootstrapFile {
    target: BootstrapTarget,
    contents: String,
    replace_digest: Option<String>,
}

impl BootstrapFile {
    fn apply(&self, root: &Path, backup: Option<&BootstrapTarget>) -> CargoAllowResult<()> {
        self.target.recheck(root)?;
        if let Some(backup) = backup {
            backup.recheck(root)?;
        }
        let held = &self.target.held;
        let request = SingleTargetApplyRequest {
            repository_root: root,
            target: &self.target.path,
            contents: &self.contents,
            caller_reference: Some("cargo-allow:init:spec-system"),
            lock_identity: Some(held.repo_relative_display().to_string()),
            // Force only replaces files observed during preflight. A late file
            // at a previously absent path must never become a force target.
            mode: if backup.is_some() {
                SingleTargetApplyMode::ReplaceWithBackup
            } else if self.replace_digest.is_some() {
                SingleTargetApplyMode::AtomicReplace
            } else {
                SingleTargetApplyMode::CreateNewOnly
            },
        };
        let response =
            apply_single_target_preserving_backups(request, held, self.replace_digest.as_deref());
        response.into_result().map_err(map_repo_edit_error)?;
        Ok(())
    }
}

// Protect both directions of file ancestry even before creation. This also
// reserves repository control data and the recovery path of the live policy.
fn preflight_bootstrap(
    root: &Path,
    files: &[BootstrapFile],
    backup: Option<&BootstrapTarget>,
    dry_run: bool,
) -> CargoAllowResult<Vec<MutationLock>> {
    let mut reserved = crate::policy_config::reserved_policy_paths(root)
        .chain([root.join(".git")])
        .map(|path| {
            // The nearest-existing-parent resolver cannot identify a dangling
            // input link. Creating its referent could turn it into a live policy.
            if path.is_symlink() && !path.exists() {
                return Err(bootstrap_error(format!(
                    "cannot resolve protected bootstrap input {}",
                    root_relative_display(root, &path)
                )));
            }
            resolve_mutation_target(&path, root).map_err(map_repo_edit_error)
        })
        .collect::<CargoAllowResult<Vec<_>>>()?;
    let targets = files.iter().map(|file| &file.target).chain(backup);
    // Existing profiles must parse before replacement. Every new target,
    // including a backup or a template, must be free in every owning index.
    let new_paths = targets
        .clone()
        .filter(|target| !target.existed)
        .map(|target| target.held.normalized_absolute())
        .collect::<Vec<_>>();
    crate::report_outputs::protect_new_paths(root, &new_paths)?;
    for target in targets.clone() {
        if let Some(other) = reserved.iter().find(|other| {
            other.target_fingerprint() == target.held.target_fingerprint()
                || overlaps(
                    other.normalized_absolute(),
                    target.held.normalized_absolute(),
                )
        }) {
            return Err(bootstrap_error(format!(
                "spec-system bootstrap target {} conflicts with {}",
                target.held.repo_relative_display(),
                other.repo_relative_display()
            )));
        }
        reserved.push(target.held.clone());
    }

    let mut locks = Vec::new();
    if !dry_run {
        // The caller holds the first (primary) target before loading its profile.
        for target in targets.clone().skip(1) {
            locks
                .push(MutationLock::acquire_for_target(&target.held).map_err(map_repo_edit_error)?);
        }
        // A lock may have blocked. Refuse a stale plan before the first write,
        // then check each held identity again at its individual install.
        for target in targets {
            target.recheck(root)?;
        }
    }
    Ok(locks)
}

pub(crate) fn cmd_spec_system_init(args: SpecSystemInitCommandArgs<'_>) -> CargoAllowResult<()> {
    reject_cutover_embedded_authority(args.root, "init")?;
    let cwd = current_dir()?;
    let root = resolve_source_tree_root(args.root.root.as_deref(), cwd)?;
    if !args.dry_run && args.held_target.is_none() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            "spec-system primary init requires a held mutation target authority",
        ));
    }
    let config_path = args
        .config
        .unwrap_or_else(|| Path::new(super::DEFAULT_PROFILE_CONFIG));
    let mut profile = BootstrapTarget::resolve(&root, &root_relative_path(&root, config_path))?;
    if let Some(held) = args.held_target {
        assert_target_matches_held(held, &profile.path, &root).map_err(map_repo_edit_error)?;
        profile.held = held.clone();
    }
    let legacy_compatibility = spec_system_legacy_compatibility(&root, &profile.path)?;
    if !legacy_compatibility {
        if overlaps(
            profile.held.normalized_absolute(),
            &root.join(".allow/goals"),
        ) {
            return Err(bootstrap_error(
                "current spec-system bootstrap cannot place its profile inside legacy active-goal state",
            ));
        }
        let conflicts = legacy_bootstrap_conflicts(&root);
        if args.dry_run {
            for conflict in &conflicts {
                crate::emit_text(
                    None,
                    &format!(
                        "conflict {}: current bootstrap leaves legacy active-goal state untouched",
                        root_relative_display(&root, conflict)
                    ),
                )?;
            }
        } else if let Some(conflict) = conflicts.first() {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Artifact,
                format!(
                    "current spec-system bootstrap will not overwrite legacy active-goal state at {}; choose an explicit legacy-v1 profile or migrate it first",
                    root_relative_display(&root, conflict)
                ),
            ));
        }
    }
    let _backup_directory = if args.force && profile.existed && !args.dry_run {
        Some(crate::policy_config::lock_backup_directory(
            &root,
            &profile.held,
        )?)
    } else {
        None
    };
    let backup = if args.force && profile.existed {
        let path = profile
            .held
            .normalized_absolute()
            .with_extension("toml.bak");
        let backup = BootstrapTarget::resolve(&root, &path)?;
        if backup.existed {
            return Err(bootstrap_error(format!(
                "backup {} already exists. Preserve it before forcing spec-system initialization",
                backup.held.repo_relative_display()
            )));
        }
        Some(backup)
    } else {
        None
    };
    let mut templates = spec_system_bootstrap_files(config_path, legacy_compatibility).into_iter();
    let primary = templates
        .next()
        .filter(|file| file.path == config_path)
        .ok_or_else(|| bootstrap_error("missing spec-system bootstrap primary"))?;
    let mut files = vec![BootstrapFile {
        target: profile,
        contents: primary.contents,
        replace_digest: None,
    }];
    for template in templates {
        let path = root_relative_path(&root, &template.path);
        files.push(BootstrapFile {
            target: BootstrapTarget::resolve(&root, &path)?,
            contents: template.contents,
            replace_digest: None,
        });
    }
    let _locks = preflight_bootstrap(&root, &files, backup.as_ref(), args.dry_run)?;
    // Snapshot replacements under the full set of locks, before installing
    // anything. The shared writer rechecks these bytes at each replacement.
    if args.force && !args.dry_run {
        for file in files.iter_mut().filter(|file| file.target.existed) {
            let bytes = allow_core::read_file_capped(&file.target.path).map_err(|error| {
                bootstrap_error(format!(
                    "cannot read {} before spec-system replacement: {error}",
                    file.target.held.repo_relative_display()
                ))
            })?;
            file.replace_digest = Some(allow_core::sha256_v1_bytes(&bytes));
        }
    }
    apply_bootstrap(&root, &files, backup.as_ref(), args.force, args.dry_run)?;

    // The profile has its own setup check. A source-exception check would
    // ignore the profile we just selected and look for a different ledger.
    let scope = crate::core_command_summary::CommandScope {
        root: &root,
        config: args.config,
        include_untracked: false,
    };
    let next = match scope.display_command(vec![
        "doctor".into(),
        "--profile".into(),
        "spec-system".into(),
    ]) {
        Some(command) => format!("After writing the profile, check setup with\n  {command}"),
        None => "Select the same root and profile manually. The path is unsafe to paste.".into(),
    };
    crate::emit_text(None, &format!("\nnext steps:\n  {next}"))?;

    Ok(())
}

fn apply_bootstrap(
    root: &Path,
    files: &[BootstrapFile],
    backup: Option<&BootstrapTarget>,
    force: bool,
    dry_run: bool,
) -> CargoAllowResult<()> {
    let mut written = 0;
    for (index, file) in files.iter().enumerate() {
        let display = file.target.held.repo_relative_display();
        if dry_run {
            let action = if force && file.target.existed {
                "would overwrite"
            } else if file.target.existed {
                "would keep"
            } else {
                "would create"
            };
            crate::emit_text(None, &format!("{action} {display}"))?;
            continue;
        }
        if file.target.existed && !force {
            crate::emit_text(None, &format!("kept {display}"))?;
            continue;
        }
        let backup = backup.filter(|_| index == 0);
        file.apply(root, backup).map_err(|error| bootstrap_error(format!(
            "spec-system bootstrap failed at {display}. Completed writes retained: {written}. {error}"
        )))?;
        written += 1;
        if let Some(backup) = backup {
            crate::emit_text(
                None,
                &format!(
                    "backed up {display} to {}",
                    backup.held.repo_relative_display()
                ),
            )?;
        }
        let action = if force { "wrote" } else { "created" };
        crate::emit_text(None, &format!("{action} {display}"))?;
    }

    Ok(())
}

#[cfg(test)]
mod cutover_tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> Result<PathBuf, String> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "cargo-allow-spec-system-cutover-{label}-{}-{stamp}",
            std::process::id()
        ));
        fs::create_dir_all(root.join(".allow/compatibility")).map_err(|error| error.to_string())?;
        Ok(root)
    }

    #[test]
    fn spec_system_init_rechecks_secondary_before_install() -> Result<(), Box<dyn std::error::Error>>
    {
        let root = temp_root("late-secondary")?.canonicalize()?;
        let first = root.join("primary.toml");
        let last = root.join("secondary.md");
        for case in ["late-file", "late-directory", "changed-bytes"] {
            let expected = if case == "changed-bytes" {
                fs::write(&last, b"original")?;
                Some(allow_core::sha256_v1_bytes(b"original"))
            } else {
                None
            };
            let files = [
                BootstrapFile {
                    target: BootstrapTarget::resolve(&root, &first)?,
                    contents: "complete".to_string(),
                    replace_digest: None,
                },
                BootstrapFile {
                    target: BootstrapTarget::resolve(&root, &last)?,
                    contents: "replacement".to_string(),
                    replace_digest: expected,
                },
            ];
            let _primary_lock = MutationLock::acquire_for_target(
                &files.first().ok_or("missing primary")?.target.held,
            )?;
            let _locks = preflight_bootstrap(&root, &files, None, false)?;
            if case == "late-directory" {
                fs::create_dir(&last)?;
            } else {
                fs::write(&last, b"new owner")?;
            }
            let error = apply_bootstrap(&root, &files, None, true, false)
                .err()
                .ok_or("late secondary substitution accepted")?;
            if !error
                .to_string()
                .contains("secondary.md. Completed writes retained: 1")
                || fs::read(&first)? != b"complete"
                || (case != "late-directory" && fs::read(&last)? != b"new owner")
            {
                return Err(format!("incorrect partial failure for {case}: {error}").into());
            }
            fs::remove_file(&first)?;
            if case == "late-directory" {
                fs::remove_dir(&last)?;
            } else {
                fs::remove_file(&last)?;
            }
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn spec_system_init_rechecks_parent_before_install() -> Result<(), Box<dyn std::error::Error>> {
        let root = temp_root("late-parent")?.canonicalize()?;
        let parent = root.join("docs");
        let foreign = root.join("unrelated");
        fs::create_dir(&parent)?;
        fs::create_dir(&foreign)?;
        let file = BootstrapFile {
            target: BootstrapTarget::resolve(&root, &parent.join("README.md"))?,
            contents: "must not redirect".to_string(),
            replace_digest: None,
        };
        fs::rename(&parent, root.join("previous"))?;
        std::os::unix::fs::symlink(&foreign, &parent)?;
        if file.apply(&root, None).is_ok() || foreign.join("README.md").exists() {
            return Err("redirected bootstrap parent accepted".into());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    fn write_delegation_config(root: &Path, delegate_spec_system: bool) -> Result<(), String> {
        fs::write(
            root.join(".allow/compatibility/intent-delegation.toml"),
            format!(
                "schema_id = \"cargo-allow.intent-delegation.v1\"
delegate_spec_system = {delegate_spec_system}
"
            ),
        )
        .map_err(|error| error.to_string())
    }

    #[test]
    fn embedded_authority_allowed_without_delegation_config() -> Result<(), String> {
        let root = temp_root("absent")?;
        let result = reject_cutover_embedded_authority(
            &RootArgs {
                root: Some(root.clone()),
            },
            "check",
        );
        let _ = fs::remove_dir_all(&root);
        result.map_err(|error| format!("expected embedded authority allowed: {error}"))
    }

    #[test]
    fn embedded_authority_allowed_when_delegation_disabled() -> Result<(), String> {
        let root = temp_root("disabled")?;
        write_delegation_config(&root, false)?;
        let result = reject_cutover_embedded_authority(
            &RootArgs {
                root: Some(root.clone()),
            },
            "worklist",
        );
        let _ = fs::remove_dir_all(&root);
        result.map_err(|error| format!("expected embedded authority allowed: {error}"))
    }

    #[test]
    fn embedded_authority_rejects_under_delegation_for_every_surface() -> Result<(), String> {
        let root = temp_root("active")?;
        write_delegation_config(&root, true)?;
        for surface in ["check", "audit", "doctor", "explain", "init", "worklist"] {
            let error = reject_cutover_embedded_authority(
                &RootArgs {
                    root: Some(root.clone()),
                },
                surface,
            )
            .expect_err("delegated surface must reject embedded authority");
            let message = error.to_string();
            if !message.contains("embedded spec-system") || !message.contains(surface) {
                return Err(format!(
                    "rejection for {surface} lost its surface or authority wording: {message}"
                ));
            }
            if !message.contains("cargo-intent")
                || !error
                    .next_step()
                    .is_some_and(|step| step.contains("cargo-intent"))
            {
                return Err(format!(
                    "rejection for {surface} must name cargo-intent as the owner: {message}"
                ));
            }
            if !message.contains("intent-delegation.toml") {
                return Err(format!(
                    "rejection for {surface} must name the delegation config: {message}"
                ));
            }
        }
        let _ = fs::remove_dir_all(&root);
        Ok(())
    }
}
