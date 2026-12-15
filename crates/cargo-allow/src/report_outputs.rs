//! Resolve the public CLI's file outputs as one set before dispatch (#3720).
//! A report may be replaced, but never at the expense of an input or another
//! output. Reuse the same held identity for error receipts and stale cleanup.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult};
use allow_inventory::GitOutputScope;
use allow_report::{EvaluationArtifactSetV1, RendererFormatV1};
use clap::ArgMatches;
use effortless_repo_edit::{
    MutationTarget, MutationTargetOwnership, SingleTargetApplyMode, SingleTargetApplyRequest,
    apply_single_target_with_target_and_expected_digest, assert_target_matches_held,
    resolve_mutation_target, sha256_v1_bytes,
};

use crate::artifact_emit::{best_effort_canonical, parse_emit_formats};
use crate::extraction_repo_edit_runtime::map_repo_edit_error;

static OUTPUTS: OnceLock<Vec<Destination>> = OnceLock::new();

fn usage(message: impl Into<String>) -> CargoAllowError {
    CargoAllowError::with_kind(CargoAllowErrorKind::Usage, message)
}

fn artifact(message: impl Into<String>) -> CargoAllowError {
    CargoAllowError::with_kind(CargoAllowErrorKind::Artifact, message)
}

fn path_arg<'a>(args: &'a ArgMatches, id: &str) -> Option<&'a Path> {
    args.try_get_one::<PathBuf>(id)
        .ok()
        .flatten()
        .map(PathBuf::as_path)
}

fn text_arg<'a>(args: &'a ArgMatches, id: &str) -> Option<&'a str> {
    args.try_get_one::<String>(id)
        .ok()
        .flatten()
        .map(String::as_str)
}

/// Read paths from the same parsed OS-native arguments used for dispatch.
/// Subcommands share their flag contracts. Only the resolution bases and
/// input/output roles that differ by command need special cases here.
pub(crate) fn configure(matches: &ArgMatches, has_root: bool) -> CargoAllowResult<()> {
    let Some((name, command)) = matches.subcommand() else {
        return Ok(());
    };
    let (sub, args) = command.subcommand().unwrap_or(("", command));
    // These two operations also have implicit destinations derived from a
    // validated plan. Hold them in the hook transaction instead.
    if name == "hooks" && matches!(sub, "apply" | "remove" | "run") {
        return Ok(());
    }
    let mut files = Vec::new();
    for (id, flag) in [
        ("output", "--output"),
        ("receipt", "--receipt"),
        ("support_bundle", "--support-bundle"),
        ("summary_output", "--summary-output"),
        ("write_change_note_template", "--write-change-note-template"),
        ("command_summary_output", "--command-summary-output"),
    ] {
        if let Some(path) = path_arg(args, id) {
            files.push((flag, path.to_path_buf()));
        }
    }
    if name == "why"
        && let Some(plan) = path_arg(args, "plan")
    {
        files.push(("--plan", plan.to_path_buf()));
    }
    if let (Some(dir), Some(raw)) = (path_arg(args, "artifact_dir"), text_arg(args, "emit"))
        && let Ok(formats) = parse_emit_formats(raw)
    {
        check_parent_traversals(&crate::current_dir()?, dir, "--artifact-dir")?;
        for format in formats
            .into_iter()
            .chain([RendererFormatV1::ArtifactSetManifest])
        {
            let member = EvaluationArtifactSetV1::artifact_file_name(name, format);
            files.push(("--artifact-dir", dir.join(member)));
        }
    }
    if files.is_empty() {
        return Ok(());
    }
    let cwd = crate::current_dir()?;
    let explicit_root = path_arg(command, "root").or_else(|| path_arg(args, "root"));
    // Repository-independent utilities must continue to work without Git.
    let repository_command = has_root || name == "hooks" && sub == "status";
    let root = if name == "migrate" {
        crate::migrate::migration_root(
            explicit_root,
            path_arg(args, "from"),
            path_arg(args, "repo_policy"),
        )?
    } else if repository_command {
        crate::resolve_source_tree_root(explicit_root, &cwd)?
    } else {
        cwd.ancestors()
            .find(|dir| dir.join(".git").exists())
            .unwrap_or(&cwd)
            .to_path_buf()
    };
    let mut inputs = policy_inputs(&root);
    // Export paths can be caller-relative even when --root or an import
    // selects another checkout. Protect the invoking checkout as well.
    let caller = cwd
        .ancestors()
        .find(|dir| dir.join(".git").exists())
        .unwrap_or(&cwd);
    let distinct_caller = !same_target(&best_effort_canonical(caller), &root);
    if distinct_caller {
        inputs.extend(policy_inputs(caller));
    }
    let config = path_arg(args, "config");
    let compat = args.try_get_one::<bool>("compat").ok().flatten() == Some(&true);
    if compat {
        if let Some(legacy) =
            crate::compat::compat_selected_policy_path(config, &root, text_arg(args, "kind"))
        {
            inputs.extend(crate::policy_config::policy_and_backups(cwd.join(legacy)));
        }
    } else if let Some(config) = config {
        inputs.extend(crate::policy_config::policy_and_backups(root.join(config)));
    }
    if name == "changie" {
        inputs.extend([".changie.yaml", ".changie.yml"].map(|file| root.join(file)));
        if let Some(config) = text_arg(args, "config") {
            inputs.push(root.join(config));
        }
    }
    if config.is_some()
        && args
            .try_get_one::<crate::ProfileArg>("profile")
            .ok()
            .flatten()
            .is_some()
    {
        inputs.extend(crate::spec_system::protected_report_inputs(&root, config));
    }
    for id in ["from", "write", "out"] {
        if let Some(path) = path_arg(args, id) {
            inputs.extend(crate::policy_config::policy_and_backups(cwd.join(path)));
        }
    }
    for id in ["from_plan", "binary"] {
        if let Some(path) = path_arg(args, id) {
            inputs.push(cwd.join(path));
        }
    }
    if name == "migrate"
        && let Some(dir) = path_arg(args, "repo_policy")
    {
        for policy in crate::migrate::policy_directory_inputs(explicit_root, dir)? {
            inputs.extend(crate::policy_config::policy_and_backups(policy));
        }
    }
    if name == "hooks"
        && let Some(path) = path_arg(args, "plan")
    {
        inputs.push(cwd.join(path));
    }
    if let Some(path) = path_arg(args, "path") {
        inputs.push(if explicit_root.is_some() {
            root.join(path)
        } else {
            cwd.join(path)
        });
    }

    // These commands can commit a policy, candidate or template before
    // emitting a sidecar. Refuse an unusable destination before dispatch.
    // Read-only checks retain the report-error and error-receipt routes.
    let preflight_writes = matches!(
        name,
        "add" | "init" | "migrate" | "propose" | "prune" | "refresh"
    ) || path_arg(args, "write_change_note_template").is_some();
    let mut outputs = Vec::new();
    for (flag, file) in files {
        let under_root =
            flag == "--write-change-note-template" || (name == "adopt" && flag == "--output");
        let contained = under_root
            || matches!(
                flag,
                "--receipt" | "--support-bundle" | "--command-summary-output"
            )
            || (name == "check" && flag == "--output");
        let base = if under_root { &root } else { &cwd };
        check_parent_traversals(base, &file, flag)?;
        let absolute = base.join(file);
        let dest = Destination::hold(&root, flag, absolute, contained, &inputs)?;
        for prior in &outputs {
            dest.ensure_distinct(prior)?;
        }
        if preflight_writes {
            dest.checked_digest()?;
        }
        outputs.push(dest);
    }
    // A utility such as reference needs no repository, but writing its
    // generated text inside a checkout must still preserve tracked paths.
    if repository_command || allow_inventory::git_worktree_metadata_present(&root) {
        let include_untracked =
            args.try_get_one::<bool>("include_untracked").ok().flatten() == Some(&true);
        reject_inventory_inputs(
            &root,
            &outputs,
            GitOutputScope::Selected { include_untracked },
        )?;
        if distinct_caller
            && outputs.iter().any(|output| {
                output.target.ownership() != MutationTargetOwnership::SourceTreeOwned
                    && output.target.normalized_absolute().starts_with(caller)
            })
        {
            reject_inventory_inputs(caller, &outputs, GitOutputScope::Destination)?;
        }
    }
    protect_destination_checkouts(&root, &outputs)?;
    OUTPUTS
        .set(outputs)
        .map_err(|_| artifact("report outputs already configured"))
}

// A nested checkout has its own index. A utility can also be run outside
// Git with an absolute output in a different checkout. In both cases the
// selected root's inventory says nothing about the destination's files.
fn protect_destination_checkouts(root: &Path, outputs: &[Destination]) -> CargoAllowResult<()> {
    let root = best_effort_canonical(root);
    let mut checked = std::collections::BTreeSet::new();
    for dest in outputs {
        let path = dest.target.normalized_absolute();
        let Some(checkout) = path.ancestors().skip(1).find(|dir| {
            let marker = dir.join(".git");
            marker.is_dir() || marker.is_file()
        }) else {
            continue;
        };
        if same_target(checkout, &root) {
            continue;
        }
        if checked.insert(checkout) {
            reject_inventory_inputs(checkout, outputs, GitOutputScope::Destination)?;
        }
        for input in policy_inputs(checkout) {
            reject_input_collision(checkout, dest.flag, path, &input)?;
        }
    }
    Ok(())
}

fn reject_inventory_inputs(
    root: &Path,
    outputs: &[Destination],
    scope: GitOutputScope,
) -> CargoAllowResult<()> {
    let canonical_root = root.canonicalize()?;
    // Canonical companion families and legacy adapters can read these
    // paths without going through Git inventory. Reserve them before even
    // loading policy, so an error receipt cannot overwrite a scanner input.
    let workflow_paths = allow_files::workflow_input_paths(root)?;
    for input in std::iter::once(root.join(".gitattributes"))
        .chain(workflow_paths.iter().map(|path| root.join(path)))
    {
        for dest in outputs {
            reject_input_collision(root, dest.flag, dest.target.normalized_absolute(), &input)?;
        }
    }
    if !allow_inventory::git_worktree_metadata_present(root) {
        // Filesystem fallback selects every regular file outside the default
        // exclusions. Check only these leaves, without walking a second time
        // or assuming that a truncated walk made a path safe to replace.
        let options = allow_inventory::InventoryOptions::default();
        for output in outputs {
            if let Ok(relative) = output
                .target
                .normalized_absolute()
                .strip_prefix(&canonical_root)
                && !allow_core::source_tree_path_is_ignored(relative, &options.ignored)
                && output.target.normalized_absolute().is_file()
            {
                return Err(usage(format!(
                    "{} may not overwrite a filesystem inventory input. Choose a new path or write reports under target/",
                    output.flag
                )));
            }
        }
        return Ok(());
    }
    let files = allow_inventory::git_paths_for_output_guard(root, scope).map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Inventory,
            format!("cannot verify output against repository inputs: {error}"),
        )
    })?;
    for dest in outputs {
        if let Ok(relative) = dest
            .target
            .normalized_absolute()
            .strip_prefix(&canonical_root)
            // A deleted tracked file still reserves its place in the tree.
            // A file at its parent, or a directory at its leaf, prevents
            // restoring the tracked path even without overwriting bytes.
            && files.iter().any(|path| overlaps(relative, path))
        {
            return Err(usage(format!(
                "{} may not overwrite a file in the selected Git inventory",
                dest.flag
            )));
        }
    }
    Ok(())
}

fn policy_inputs(root: &Path) -> Vec<PathBuf> {
    let mut inputs: Vec<_> = crate::policy_config::reserved_policy_paths(root).collect();
    for path in [
        root.join(allow_policy::spec_system::legacy_profile_rel_path(
            "spec-system",
        )),
        root.join(allow_policy::spec_system::allow_profile_rel_path(
            "spec-system",
        )),
    ] {
        inputs.extend(crate::policy_config::policy_and_backups(path));
    }
    // A normal command can be run between bootstrap and git add, or from
    // another checkout. These files are still inputs without --profile.
    inputs.extend(crate::spec_system::protected_report_inputs(root, None));
    inputs
}

pub(crate) fn validate_destination_name(requested: &Path, flag: &str) -> CargoAllowResult<()> {
    #[cfg(windows)]
    for component in requested.components() {
        if let std::path::Component::Normal(name) = component {
            let name = name.to_string_lossy();
            if name.contains(':') || name.ends_with([' ', '.']) {
                return Err(usage(format!(
                    "{flag} may not use alternate data streams or ambiguous Windows names"
                )));
            }
        }
    }
    if git_metadata_path(requested) {
        return Err(usage(format!("{flag} may not overwrite Git metadata")));
    }
    if same_target(
        &best_effort_canonical(requested),
        &best_effort_canonical(&std::env::current_exe()?),
    ) {
        return Err(usage(format!(
            "{flag} may not replace the running executable"
        )));
    }
    Ok(())
}

/// Protect the selected repository and the actual destination checkout.
/// A gitfile can redirect metadata to a directory with any name. Only
/// the selected checkout inherits index and worktree overrides.
pub(crate) fn protect_git_metadata(
    root: &Path,
    canonical: &Path,
    flag: &str,
) -> CargoAllowResult<()> {
    let mut protected = allow_inventory::git_metadata_for_output_guard(
        root,
        GitOutputScope::Selected {
            include_untracked: false,
        },
    )?;
    if let Some(checkout) = canonical
        .ancestors()
        .skip(1)
        .find(|p| p.join(".git").exists())
        && !same_target(checkout, &best_effort_canonical(root))
    {
        protected.extend(allow_inventory::git_metadata_for_output_guard(
            checkout,
            GitOutputScope::Destination,
        )?);
    }
    if protected
        .iter()
        .any(|p| overlaps(canonical, &best_effort_canonical(p)))
    {
        return Err(usage(format!("{flag} may not overwrite Git metadata")));
    }
    Ok(())
}

pub(crate) fn git_metadata_path(path: &Path) -> bool {
    path.components()
        .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
}

pub(crate) fn same_target(left: &Path, right: &Path) -> bool {
    left == right || (cfg!(windows) && left.as_os_str().eq_ignore_ascii_case(right.as_os_str()))
}

/// Reserve possible aliases on platforms commonly using case-insensitive
/// volumes, including paths which do not exist yet. This comparison only
/// rejects collisions. It never establishes identity for a pending write.
fn possible_alias(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    if !cfg!(any(windows, target_os = "macos")) {
        return false;
    }
    if left.as_os_str().eq_ignore_ascii_case(right.as_os_str()) {
        return true;
    }
    matches!((left.to_str(), right.to_str()), (Some(a), Some(b))
        if (!a.is_ascii() || !b.is_ascii()) && a.to_lowercase() == b.to_lowercase())
}

pub(crate) fn overlaps(left: &Path, right: &Path) -> bool {
    left.ancestors().any(|path| possible_alias(path, right))
        || right
            .ancestors()
            .skip(1)
            .any(|path| possible_alias(path, left))
}

// Detect replacement by another regular file as well as symlink redirection.
// An existing directory is left to the writer's normal I/O failure path, so
// the caller can still retain its classified diagnostic receipt.
#[derive(Debug, PartialEq, Eq)]
enum Leaf {
    Absent,
    Regular(u64, u64, String),
    Directory,
    BlockedParent,
}

// An output may be a large report. Never read an arbitrary destination
// into memory to decide whether the CLI is allowed to write it.
fn file_digest(path: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::{BufRead, BufReader};
    let mut reader = BufReader::new(fs::File::open(path)?);
    let mut digest = Sha256::new();
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            break;
        }
        digest.update(chunk);
        let count = chunk.len();
        reader.consume(count);
    }
    let hex = digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(format!("sha256:v1:{hex}"))
}

// Windows can report NotFound for a child of an ordinary file. Distinguish
// a missing directory we can create from a blocked parent before dispatch.
fn missing_leaf(path: &Path) -> CargoAllowResult<Leaf> {
    for parent in path.ancestors().skip(1) {
        match fs::symlink_metadata(parent) {
            Ok(metadata) if metadata.is_dir() || parent.is_dir() => return Ok(Leaf::Absent),
            Ok(_) => return Ok(Leaf::BlockedParent),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => {
                return Ok(Leaf::BlockedParent);
            }
            Err(error) => {
                return Err(artifact(format!(
                    "cannot inspect output parent {}: {error}",
                    parent.display()
                )));
            }
        }
    }
    Ok(Leaf::Absent)
}

fn leaf(path: &Path) -> CargoAllowResult<Leaf> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return missing_leaf(path),
        Err(error) if error.kind() == std::io::ErrorKind::NotADirectory => {
            return Ok(Leaf::BlockedParent);
        }
        Err(error) => {
            return Err(artifact(format!(
                "cannot inspect output {}: {error}",
                path.display()
            )));
        }
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return Err(usage("output cannot be a reparse point"));
        }
    }
    if metadata.is_dir() {
        return Ok(Leaf::Directory);
    }
    if metadata.is_file() {
        let digest = || file_digest(path);
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if metadata.nlink() == 1 {
                return Ok(Leaf::Regular(metadata.dev(), metadata.ino(), digest()?));
            }
        }
        #[cfg(windows)]
        {
            let file = fs::File::open(path)?;
            let info = winapi_util::file::information(&file)?;
            if info.number_of_links() == 1 {
                return Ok(Leaf::Regular(
                    info.volume_serial_number(),
                    info.file_index(),
                    digest()?,
                ));
            }
        }
        #[cfg(not(any(unix, windows)))]
        return Ok(Leaf::Regular(metadata.len(), 0, digest()?));
    }
    Err(usage(format!(
        "output {} must be a single-owner regular file, not a link or special file",
        path.display()
    )))
}

fn reject_input_collision(
    root: &Path,
    flag: &str,
    canonical: &Path,
    input: &Path,
) -> CargoAllowResult<()> {
    // A dangling input may acquire meaning when a report creates
    // its target. An unresolved link cannot establish disjointness.
    if input
        .ancestors()
        .any(|path| path.is_symlink() && !path.exists())
    {
        return Err(usage(format!(
            "{flag} cannot resolve a linked command input"
        )));
    }
    if overlaps(canonical, &best_effort_canonical(input)) {
        let message = match flag {
            "--command-summary-output" => {
                "--command-summary-output must differ from --output, --receipt, and --config and may not overwrite the policy ledger or another input"
            }
            "--summary-output" => {
                "--summary-output must differ from the candidate or live policy output"
            }
            _ => "may not overwrite the selected policy config or another command input",
        };
        let prefix = if message.starts_with("--") {
            String::new()
        } else {
            format!("{flag} ")
        };
        let protected = input.strip_prefix(root).unwrap_or(input);
        return Err(usage(format!("{prefix}{message}: {}", protected.display())));
    }
    Ok(())
}

/// Bind an input discovered only after parsing a plan to the original held
/// output. Never replace that output plan with a later, weaker observation.
pub(crate) fn protect_plan_input(output: &Path, input: &Path) -> CargoAllowResult<()> {
    let held = selected(output)?.ok_or_else(|| artifact("missing output reservation for plan"))?;
    reject_input_collision(
        &held.root,
        held.flag,
        held.target.normalized_absolute(),
        input,
    )
}

pub(crate) struct Destination {
    flag: &'static str,
    root: PathBuf,
    requested: PathBuf,
    target: MutationTarget,
    state: Mutex<Leaf>,
}

// Inspect each directory *before* the ".." that would remove it. On Windows
// metadata("missing/..") can succeed, and joining to a verbatim base can
// discard the component before any filesystem lookup. Keep valid traversals.
fn check_parent_traversals(base: &Path, path: &Path, flag: &str) -> CargoAllowResult<()> {
    for prefix in path.ancestors().filter(|p| p.ends_with("..")) {
        if !prefix.parent().is_some_and(|dir| base.join(dir).is_dir())
            || !base.join(prefix).is_dir()
        {
            return Err(usage(format!("{flag} has an unresolved parent traversal")));
        }
    }
    Ok(())
}

impl Destination {
    pub(crate) fn hold(
        root: &Path,
        flag: &'static str,
        requested: PathBuf,
        contained: bool,
        inputs: &[PathBuf],
    ) -> CargoAllowResult<Self> {
        if contained {
            crate::assert_path_within_root(root, &requested)?;
        }
        validate_destination_name(&requested, flag)?;
        // Direct callers, including migration, can supply an absolute path.
        check_parent_traversals(root, &requested, flag)?;
        let target = resolve_mutation_target(&requested, root).map_err(map_repo_edit_error)?;
        let canonical = target.normalized_absolute();
        if target.ownership() != MutationTargetOwnership::SourceTreeOwned
            && (contained || crate::assert_path_within_root(root, &requested).is_ok())
        {
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::InvalidConfig,
                format!("{flag} resolves outside the source-tree root"),
            )
            .with_next_step(crate::policy_config::CONTAINED_PATH_ACTION));
        }
        if !same_target(&best_effort_canonical(&requested), canonical) {
            return Err(usage(format!("{flag} crosses an ambiguous path alias")));
        }
        if git_metadata_path(canonical) {
            return Err(usage(format!("{flag} may not overwrite Git metadata")));
        }
        protect_git_metadata(root, canonical, flag)?;
        for input in inputs {
            reject_input_collision(root, flag, canonical, input)?;
        }
        let state = Mutex::new(leaf(&requested)?);
        Ok(Self {
            flag,
            root: root.to_owned(),
            requested,
            target,
            state,
        })
    }

    pub(crate) fn hook_receipt(
        root: &Path,
        path: &Path,
        inputs: &[&Path],
    ) -> CargoAllowResult<Self> {
        let cwd = crate::current_dir()?;
        let mut protected = policy_inputs(root);
        protected.extend(inputs.iter().map(|input| cwd.join(input)));
        check_parent_traversals(&cwd, path, "--receipt")?;
        let dest = Self::hold(root, "--receipt", cwd.join(path), true, &protected)?;
        reject_inventory_inputs(
            root,
            std::slice::from_ref(&dest),
            GitOutputScope::Selected {
                include_untracked: false,
            },
        )?;
        protect_destination_checkouts(root, std::slice::from_ref(&dest))?;
        if matches!(
            *dest
                .state
                .lock()
                .map_err(|_| artifact("cannot verify hook receipt"))?,
            Leaf::BlockedParent | Leaf::Directory
        ) {
            return Err(artifact(
                "hook receipt requires a writable file destination",
            ));
        }
        Ok(dest)
    }

    fn ensure_distinct(&self, other: &Self) -> CargoAllowResult<()> {
        if !overlaps(
            self.target.normalized_absolute(),
            other.target.normalized_absolute(),
        ) {
            return Ok(());
        }
        if matches!(
            (self.flag, other.flag),
            ("--plan", "--output") | ("--output", "--plan")
        ) {
            return Err(usage("--plan and --output must name different files"));
        }
        if self.flag == "--command-summary-output" || other.flag == "--command-summary-output" {
            return Err(usage(
                "--command-summary-output must differ from all other output files and must not contain or be beneath their file targets",
            ));
        }
        Err(usage(format!(
            "{} and {} must name different files and neither may contain the other",
            self.flag, other.flag
        )))
    }

    fn recheck(&self, state: &Leaf) -> CargoAllowResult<()> {
        let current = assert_target_matches_held(&self.target, &self.requested, &self.root)
            .map_err(map_repo_edit_error)?;
        if !same_target(
            &best_effort_canonical(&self.requested),
            current.normalized_absolute(),
        ) || &leaf(&self.requested)? != state
        {
            return Err(artifact(format!(
                "{} target changed after preflight",
                self.flag
            )));
        }
        Ok(())
    }

    pub(crate) fn target(&self) -> &MutationTarget {
        &self.target
    }

    /// A mutating caller also binds its own apply receipt to the observed
    /// preimage. Never convert an absent destination into a replace target.
    pub(crate) fn checked_digest(&self) -> CargoAllowResult<Option<String>> {
        let state = self
            .state
            .lock()
            .map_err(|_| artifact("cannot verify output state"))?;
        self.recheck(&state)?;
        match &*state {
            Leaf::Regular(_, _, digest) => Ok(Some(digest.clone())),
            Leaf::Absent => Ok(None),
            _ => Err(artifact(format!(
                "{} requires a regular file destination",
                self.flag
            ))),
        }
    }

    pub(crate) fn write(
        &self,
        contents: &str,
        mode: SingleTargetApplyMode,
    ) -> CargoAllowResult<()> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| artifact("cannot verify report output state"))?;
        self.recheck(&state)?;
        if *state == Leaf::BlockedParent {
            return Err(artifact(format!(
                "parent of {} is not a directory",
                self.requested.display()
            )));
        }
        if *state == Leaf::Absent || mode == SingleTargetApplyMode::CreateNewOnly {
            // A file installed after a successful absence check must never
            // be overwritten. The atomic link installs complete bytes only.
            install(
                self.target.normalized_absolute(),
                contents,
                SingleTargetApplyMode::CreateNewOnly,
            )?;
        } else if *state == Leaf::Directory {
            return Err(artifact(format!(
                "{} is a directory",
                self.requested.display()
            )));
        } else if self.target.ownership() == MutationTargetOwnership::SourceTreeOwned {
            let Leaf::Regular(_, _, expected) = &*state else {
                return Err(artifact("report requires a regular file"));
            };
            apply_single_target_with_target_and_expected_digest(
                SingleTargetApplyRequest {
                    repository_root: &self.root,
                    target: &self.requested,
                    contents,
                    caller_reference: Some("cargo-allow:report"),
                    lock_identity: Some(self.target.target_fingerprint().to_string()),
                    mode,
                },
                &self.target,
                expected,
            )
            .into_result()
            .map_err(map_repo_edit_error)?;
        } else {
            // Only explicitly selected legacy export destinations may be external.
            install(self.target.normalized_absolute(), contents, mode)?;
        }
        let installed = leaf(&self.requested)?;
        if !matches!(&installed, Leaf::Regular(_, _, actual) if *actual == sha256_v1_bytes(contents.as_bytes()))
        {
            return Err(artifact("output changed during installation"));
        }
        *state = installed;
        Ok(())
    }

    fn remove_stale(&self) {
        if self.flag == "--output"
            && self.target.ownership() == MutationTargetOwnership::SourceTreeOwned
            && let Ok(state) = self.state.lock()
            && matches!(*state, Leaf::Regular(..))
            && self.recheck(&state).is_ok()
            && is_check_report(&self.requested)
            && self.recheck(&state).is_ok()
        {
            let _ = fs::remove_file(self.target.normalized_absolute());
        }
    }
}

// Error cleanup is different from a requested successful replacement.
// Only remove recognizable cargo-allow check reports (#2663). An unrelated
// untracked file must survive a mistyped --output and a failed evaluation.
fn is_check_report(path: &Path) -> bool {
    use std::io::{BufRead, BufReader};
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut reader = BufReader::new(file);
    let Ok(header) = reader.fill_buf() else {
        return false;
    };
    if header.starts_with(b"{") {
        return is_check_json(reader);
    }
    let text = String::from_utf8_lossy(header);
    if text.starts_with("# cargo-allow check\n\n**Result:**") {
        return text.contains("\n\nFindings scanned: `")
            && text.contains("\n\nInventory: `source_tree` / `source_syntax` via `");
    }
    if text.starts_with("<!doctype html>\n<html lang=\"en\">") {
        return text.contains("\n  <title>cargo-allow check</title>\n")
            && text.contains("\n<h1>cargo-allow check</h1>\n")
            && text.contains("\n<p>Findings scanned: <code>");
    }
    let human = "cargo-allow check\n\nFindings scanned:";
    (text.starts_with(human) || (text.starts_with("Outcome: ") && text.contains(human)))
        && text.contains("\nInventory: source_tree/source_syntax via ")
}

/// Read just the identifying fields. Never allocate an entire result array,
/// or use a string found inside a different command's report as ownership.
fn is_check_json(reader: impl std::io::Read) -> bool {
    use serde::Deserialize;

    #[derive(Deserialize)]
    struct Report {
        schema_version: Option<u32>,
        schema_id: Option<String>,
        tool: Option<String>,
        command: Option<String>,
        summary: Option<serde::de::IgnoredAny>,
        outcomes: Option<serde::de::IgnoredAny>,
        findings: Option<serde::de::IgnoredAny>,
        #[serde(rename = "$schema")]
        schema: Option<String>,
        version: Option<String>,
        runs: Option<[Run; 1]>,
    }
    #[derive(Deserialize)]
    struct Run {
        tool: Tool,
        #[serde(rename = "automationDetails")]
        automation: Automation,
        properties: Properties,
    }
    #[derive(Deserialize)]
    struct Tool {
        driver: Driver,
    }
    #[derive(Deserialize)]
    struct Driver {
        name: String,
    }
    #[derive(Deserialize)]
    struct Automation {
        id: String,
    }
    #[derive(Deserialize)]
    struct Properties {
        command: String,
    }

    let Ok(report) = serde_json::from_reader::<_, Report>(reader) else {
        return false;
    };
    if let Some([run]) = report.runs {
        return report.schema.as_deref() == Some("https://json.schemastore.org/sarif-2.1.0.json")
            && report.version.as_deref() == Some("2.1.0")
            && run.tool.driver.name == "cargo-allow"
            && run.automation.id == "cargo-allow/check"
            && run.properties.command == "check";
    }
    report.schema_version == Some(allow_report::REPORT_SCHEMA_VERSION)
        && report.schema_id.as_deref() == Some(allow_report::REPORT_SCHEMA_ID)
        && report.tool.as_deref() == Some("cargo-allow")
        && report.command.as_deref() == Some("check")
        && report.summary.is_some()
        && report.outcomes.is_some()
        && report.findings.is_some()
}

fn install(path: &Path, contents: &str, mode: SingleTargetApplyMode) -> CargoAllowResult<()> {
    if mode == SingleTargetApplyMode::CreateNewOnly {
        effortless_repo_edit::write_file_create_new_atomic(path, contents)
    } else {
        effortless_repo_edit::write_file(path, contents)
    }
    .map_err(map_repo_edit_error)
}

fn selected(path: &Path) -> CargoAllowResult<Option<&'static Destination>> {
    let Some(outputs) = OUTPUTS.get() else {
        return Ok(None);
    };
    let absolute = crate::current_dir()?.join(path);
    outputs
        .iter()
        .find(|dest| dest.requested == absolute)
        .map(Some)
        .ok_or_else(|| {
            artifact(format!(
                "unregistered report destination {}",
                path.display()
            ))
        })
}

pub(crate) fn write(path: &Path, contents: &str) -> CargoAllowResult<()> {
    write_with_mode(path, contents, SingleTargetApplyMode::AtomicReplace)
}

pub(crate) fn create(path: &Path, contents: &str) -> CargoAllowResult<()> {
    write_with_mode(path, contents, SingleTargetApplyMode::CreateNewOnly)
}

fn write_with_mode(
    path: &Path,
    contents: &str,
    mode: SingleTargetApplyMode,
) -> CargoAllowResult<()> {
    match selected(path)? {
        Some(destination) => destination.write(contents, mode),
        // Standalone library-level tests and internal plumbing have no CLI plan.
        None => install(path, contents, mode),
    }
}

/// Cleanup is permitted only for the same output held by this invocation.
/// Never unlink a path that was refused, escaped, or has since been replaced.
pub(crate) fn remove_stale_report(path: &Path) {
    if let Ok(Some(dest)) = selected(path) {
        dest.remove_stale();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(label: &str) -> std::io::Result<PathBuf> {
        let root = std::env::temp_dir().join(format!("held-report-{label}-{}", std::process::id()));
        fs::create_dir(&root)?;
        root.canonicalize()
    }

    #[test]
    fn parent_traversals_require_the_directory_that_would_be_removed()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = fixture("traversals")?;
        fs::create_dir(root.join("real"))?;
        fs::write(root.join("file"), b"keep")?;
        for path in ["real/../out", "./real/../out", "../out", "fresh/nested/out"] {
            check_parent_traversals(&root, Path::new(path), "--output")?;
        }
        for path in ["missing/../out", "file/../out", "real/missing/../../out"] {
            let result = check_parent_traversals(&root, Path::new(path), "--output");
            if result.is_ok() {
                return Err(format!("invalid traversal accepted: {path}").into());
            }
        }
        if root.join("missing").exists() || fs::read(root.join("file"))? != b"keep" {
            return Err("validating a parent traversal changed its ancestors".into());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn missing_output_requires_directory_ancestors() -> Result<(), Box<dyn std::error::Error>> {
        let root = fixture("missing-parent")?;
        let blocker = root.join("blocked");
        fs::write(&blocker, b"keep")?;
        for name in ["report", "nested/missing/report"] {
            let path = blocker.join(name);
            // Exercise the Windows NotFound route even on hosts where the
            // original metadata lookup returns NotADirectory.
            if missing_leaf(&path)? != Leaf::BlockedParent
                || leaf(&path)? != Leaf::BlockedParent
                || leaf(&root.join("fresh").join(name))? != Leaf::Absent
            {
                return Err(format!("misclassified missing vs blocked parent for {name}").into());
            }
        }
        if fs::read(&blocker)? != b"keep" || root.join("fresh").exists() {
            return Err("inspection changed an ancestor".into());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn changed_file_blocks_replacement_and_failure_cleanup()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = fixture("changed")?;
        let path = root.join("report");
        let report = "# cargo-allow check\n\n**Result:** passed (enforcing)\n\nFindings scanned: `0`\n\nInventory: `source_tree` / `source_syntax` via `git_tracked`\n";
        let other = report.replace("passed", "failed");
        fs::write(&path, report)?;
        let dest = Destination::hold(&root, "--output", path.clone(), true, &[])?;
        fs::write(&path, &other)?;
        if dest
            .write("new", SingleTargetApplyMode::AtomicReplace)
            .is_ok()
        {
            return Err("replaced a changed destination".into());
        }
        dest.remove_stale();
        if fs::read(&path)? != other.as_bytes() {
            return Err("cleanup changed a concurrent writer's report".into());
        }
        let fresh = Destination::hold(&root, "--output", path.clone(), true, &[])?;
        fresh.write(report, SingleTargetApplyMode::AtomicReplace)?;
        fs::rename(&path, root.join("moved"))?;
        fs::write(&path, report)?;
        fresh.remove_stale();
        if fs::read(&path)? != report.as_bytes() {
            return Err("cleanup removed a replacement with identical contents".into());
        }
        let unchanged = Destination::hold(&root, "--output", path.clone(), true, &[])?;
        unchanged.remove_stale();
        if path.try_exists()? {
            return Err("cleanup failed to remove an unchanged check report".into());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[test]
    fn newly_occupied_paths_are_never_replaced() -> Result<(), Box<dyn std::error::Error>> {
        let root = fixture("occupied")?;
        for name in ["file", "directory"] {
            let path = root.join(name);
            let dest = Destination::hold(&root, "--output", path.clone(), true, &[])?;
            if name == "directory" {
                fs::create_dir(&path)?;
            } else {
                fs::write(&path, b"late")?;
            }
            for mode in [
                SingleTargetApplyMode::CreateNewOnly,
                SingleTargetApplyMode::AtomicReplace,
            ] {
                if dest.write("new", mode).is_ok() {
                    return Err(format!("replaced late {name} in {mode:?}").into());
                }
                dest.remove_stale();
            }
        }
        if !root.join("directory").is_dir() || fs::read(root.join("file"))? != b"late" {
            return Err("cleanup changed a late file or directory".into());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn parent_or_leaf_redirection_cannot_change_the_destination()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::os::unix::fs::symlink;
        let root = fixture("link")?;
        let directory = root.join("out");
        let original = root.join("original");
        fs::create_dir(&directory)?;
        let path = directory.join("report");
        let dest = Destination::hold(&root, "--output", path.clone(), true, &[])?;
        fs::rename(&directory, &original)?;
        symlink(&original, &directory)?;
        if dest
            .write("new", SingleTargetApplyMode::CreateNewOnly)
            .is_ok()
            || original.join("report").exists()
        {
            return Err("created a report under a redirected parent".into());
        }
        fs::remove_file(&directory)?;
        fs::rename(&original, &directory)?;
        let ledger = root.join("policy");
        fs::write(&ledger, "keep")?;
        symlink(&ledger, &path)?;
        if dest
            .write("new", SingleTargetApplyMode::AtomicReplace)
            .is_ok()
        {
            return Err("replaced a symlink at a reserved filename".into());
        }
        dest.remove_stale();
        if fs::read(&ledger)? != b"keep" || !path.is_symlink() {
            return Err("cleanup changed the link or the ledger".into());
        }
        fs::remove_dir_all(root)?;
        Ok(())
    }
}
