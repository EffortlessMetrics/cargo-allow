use allow_core::{CargoAllowError, CargoAllowResult};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Return whether `root` is inside a conventional Git worktree.
///
/// This is a structured filesystem fact used before optional Git queries. It
/// recognizes ordinary repositories, linked worktrees, and submodules by
/// accepting either a `.git` directory or a `.git` file in `root` or one of
/// its ancestors. A present marker does not mean a later Git command must
/// succeed; permission, ownership, corruption, and process failures remain
/// typed inventory errors.
pub fn git_worktree_metadata_present(root: impl AsRef<Path>) -> bool {
    root.as_ref().ancestors().any(|candidate| {
        let marker = candidate.join(".git");
        marker.is_dir() || marker.is_file()
    })
}

pub fn git_ls_files(root: impl AsRef<Path>) -> CargoAllowResult<Vec<PathBuf>> {
    tracked_paths(root.as_ref())
}

const REPOSITORY_OVERRIDES: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
];

/// A scanner can select a temporary index. An export into another
/// checkout must consult only that checkout's own Git configuration.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GitOutputScope {
    Selected { include_untracked: bool },
    Destination,
}

pub(super) fn checkout_git() -> Command {
    let mut git = Command::new("git");
    for key in REPOSITORY_OVERRIDES {
        git.env_remove(key);
    }
    git
}

fn has_overrides() -> bool {
    REPOSITORY_OVERRIDES
        .iter()
        .any(|key| std::env::var_os(key).is_some())
}

fn explicit_worktree() -> bool {
    ["GIT_DIR", "GIT_WORK_TREE"]
        .iter()
        .any(|key| std::env::var_os(key).is_some_and(|value| !value.is_empty()))
}

/// Check both the index selected by the caller and each physical checkout's
/// own index. Absolute paths keep a separate worktree anchored at its true
/// root. `destinations` are the normalized absolute paths the caller will
/// check against every enclosing checkout. None means no Git inventory.
pub fn git_paths_for_output_guard(
    root: &Path,
    scope: GitOutputScope,
    destinations: &[&Path],
) -> CargoAllowResult<Option<Vec<PathBuf>>> {
    let physical = git_worktree_metadata_present(root);
    let mut files = Vec::new();
    if let GitOutputScope::Selected { include_untracked } = scope
        && (physical || explicit_worktree())
    {
        let explicit = explicit_worktree();
        let base = if explicit {
            metadata_path(root, Command::new("git"), &["--show-toplevel"])?.canonicalize()?
        } else {
            root.canonicalize()?
        };
        append_index_paths(
            root,
            &base,
            false,
            explicit,
            false,
            destinations,
            &mut files,
        )?;
        if include_untracked {
            append_index_paths(root, &base, false, explicit, true, destinations, &mut files)?;
        }
        if !physical || !has_overrides() {
            return Ok(Some(files));
        }
    }
    if !physical {
        return Ok(None);
    }
    append_index_paths(
        root,
        &root.canonicalize()?,
        true,
        false,
        false,
        destinations,
        &mut files,
    )?;
    Ok(Some(files))
}

fn append_index_paths(
    root: &Path,
    base: &Path,
    physical: bool,
    full_tree: bool,
    untracked: bool,
    destinations: &[&Path],
    files: &mut Vec<PathBuf>,
) -> CargoAllowResult<()> {
    let mut git = if physical {
        checkout_git()
    } else {
        Command::new("git")
    };
    git.arg("-C").arg(root).args(["ls-files", "-z"]);
    if untracked {
        git.args(["--others", "--exclude-standard"]);
    } else {
        git.arg("--stage");
    }
    if full_tree {
        git.args(["--full-name", "--", ":/"]);
    }
    let output = git.output().map_err(|error| {
        CargoAllowError::new(format!(
            "failed to invoke git ls-files for output guard: {error}"
        ))
    })?;
    if !output.status.success() {
        return Err(CargoAllowError::new(format!(
            "git ls-files failed for output guard: {}",
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    for entry in output.stdout.split(|&c| c == 0).filter(|v| !v.is_empty()) {
        let (name, gitlink) = if untracked {
            (entry, false)
        } else {
            let name = entry
                .splitn(2, |&c| c == b'\t')
                .nth(1)
                .ok_or_else(|| CargoAllowError::new("git ls-files omitted the stage separator"))?;
            (name, entry.starts_with(b"160000 "))
        };
        let path = base.join(bytes_to_path(name));
        // An uninitialized submodule may be an empty directory. Writing a
        // report below it obstructs the first checkout. Only defer to an
        // independent worktree that the caller will check separately.
        if !gitlink || !checked_out_gitlink(&path, destinations) {
            files.push(path);
        }
    }
    Ok(())
}

fn checked_out_gitlink(path: &Path, destinations: &[&Path]) -> bool {
    let marker = path.join(".git");
    if !(marker.is_dir() || marker.is_file()) {
        return false;
    }
    let Ok(root) = path.canonicalize() else {
        return false;
    };
    // Avoid running Git in unrelated submodules. A marker alone is not
    // enough: Git can discover the superproject past an empty .git directory.
    destinations
        .iter()
        .any(|dest| dest.starts_with(&root) && *dest != root)
        && metadata_path(&root, checkout_git(), &["--show-toplevel"])
            .ok()
            .and_then(|top| top.canonicalize().ok())
            .is_some_and(|top| top == root)
}

// One path per query: valid worktree and index names can contain newlines.
// rev-parse can return a path relative to the directory selected by -C.
fn metadata_path(root: &Path, mut git: Command, args: &[&str]) -> CargoAllowResult<PathBuf> {
    let output = git
        .arg("-C")
        .arg(root)
        .arg("rev-parse")
        .args(args)
        .output()
        .map_err(|error| CargoAllowError::new(format!("git rev-parse: {error}")))?;
    let bytes = output.stdout.strip_suffix(b"\n").unwrap_or(&output.stdout);
    if !output.status.success() || bytes.is_empty() {
        return Err(CargoAllowError::new(format!(
            "cannot resolve Git metadata under {}",
            root.display()
        )));
    }
    #[cfg(unix)]
    let path = bytes_to_path(bytes);
    #[cfg(not(unix))]
    let path = PathBuf::from(
        std::str::from_utf8(bytes.strip_suffix(b"\r").unwrap_or(bytes))
            .map_err(|_| CargoAllowError::new("Git returned a non-UTF-8 metadata path"))?,
    );
    Ok(root.join(path))
}

/// Reserve administrative paths outside literal .git components, including
/// the lock next to an alternate index. Ordinary checkouts do not need any
/// extra metadata queries unless Git redirects the common directory.
pub fn git_metadata_for_output_guard(
    root: &Path,
    scope: GitOutputScope,
) -> CargoAllowResult<Vec<PathBuf>> {
    let mut protected = Vec::new();
    let marker = root
        .ancestors()
        .map(|p| p.join(".git"))
        .find(|p| p.is_dir() || p.is_file());
    let selected = matches!(scope, GitOutputScope::Selected { .. });
    if selected {
        // Reserve an explicit index even outside a worktree or before it
        // exists. A relative override belongs to the Git invocation's -C.
        if let Some(path) = std::env::var_os("GIT_INDEX_FILE").filter(|s| !s.is_empty()) {
            let index = if marker.is_some() {
                metadata_path(root, Command::new("git"), &["--git-path", "index"])?
            } else {
                root.join(path)
            };
            let mut lock = index.as_os_str().to_os_string();
            lock.push(".lock");
            protected.extend([index, PathBuf::from(lock)]);
        }
        for key in ["GIT_DIR", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY"] {
            if let Some(path) = std::env::var_os(key).filter(|s| !s.is_empty()) {
                protected.push(root.join(path));
            }
        }
        if explicit_worktree() {
            protected.push(metadata_path(root, Command::new("git"), &["--git-dir"])?);
            protected.push(metadata_path(
                root,
                Command::new("git"),
                &["--git-common-dir"],
            )?);
        }
    }
    // An ordinary .git directory may send shared metadata elsewhere
    // through commondir, just as a gitfile can redirect the whole gitdir.
    if let Some(marker) = marker
        && (marker.is_file() || marker.is_symlink() || marker.join("commondir").try_exists()?)
    {
        protected.push(metadata_path(root, checkout_git(), &["--git-dir"])?);
        protected.push(metadata_path(root, checkout_git(), &["--git-common-dir"])?);
    }
    Ok(protected)
}

fn tracked_paths(root: &Path) -> CargoAllowResult<Vec<PathBuf>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .map_err(|e| CargoAllowError::new(format!("failed to invoke git ls-files: {e}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let code = output.status.code().unwrap_or(-1);
        return Err(CargoAllowError::new(format!(
            "git ls-files failed (exit {code}): {stderr}{}",
            if stderr.contains("not a git repository") || stderr.contains("fatal: not a git") {
                "; this directory may not be a git repository — run `git init` or use `--inventory filesystem` to scan without git"
            } else {
                ""
            }
        )));
    }
    Ok(parse_git_ls_files_z(&output.stdout))
}

/// Like `git_ls_files` but also includes untracked files while respecting
/// `.gitignore`, `.git/info/exclude`, and the global excludesfile. Uses
/// `git ls-files --others --exclude-standard --cached -z` so build artifacts
/// listed in `.gitignore` are excluded (#1843).
pub fn git_ls_files_include_untracked(root: impl AsRef<Path>) -> CargoAllowResult<Vec<PathBuf>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root.as_ref())
        .arg("ls-files")
        .arg("--others")
        .arg("--exclude-standard")
        .arg("--cached")
        .arg("-z")
        .output()
        .map_err(|e| {
            CargoAllowError::new(format!("failed to invoke git ls-files --others: {e}"))
        })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let code = output.status.code().unwrap_or(-1);
        return Err(CargoAllowError::new(format!(
            "git ls-files --others --exclude-standard failed (exit {code}): {stderr}"
        )));
    }
    Ok(parse_git_ls_files_z(&output.stdout))
}

pub(crate) fn parse_git_ls_files_z(stdout: &[u8]) -> Vec<PathBuf> {
    stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(bytes_to_path)
        .collect()
}

/// Convert raw bytes from `git ls-files -z` to a `PathBuf`.
///
/// On Unix, paths are arbitrary bytes (`OsStr`), so we construct the path
/// directly from the raw bytes without UTF-8 validation. This preserves
/// non-UTF-8 filenames (Latin-1, mojibake, etc.) that `from_utf8_lossy`
/// would corrupt with `U+FFFD` replacements (#1841).
///
/// On Windows, git emits WTF-8/UTF-8 encoded paths, so the lossy conversion
/// is the correct fallback.
#[cfg(unix)]
fn bytes_to_path(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

#[cfg(not(unix))]
fn bytes_to_path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use super::git_worktree_metadata_present;
    use std::fs;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn metadata_presence_distinguishes_plain_and_nested_worktrees() -> std::io::Result<()> {
        let root = temp_root("metadata-directory")?;
        let nested = root.join("nested/source");
        fs::create_dir_all(&nested)?;
        if git_worktree_metadata_present(&nested) {
            return Err(std::io::Error::other(
                "plain directory must not report Git metadata",
            ));
        }
        fs::create_dir(root.join(".git"))?;
        if !git_worktree_metadata_present(&nested) {
            return Err(std::io::Error::other(
                "nested path must discover an ancestor .git directory",
            ));
        }
        fs::remove_dir_all(root)
    }

    #[test]
    fn metadata_presence_accepts_worktree_git_files() -> std::io::Result<()> {
        let root = temp_root("metadata-file")?;
        fs::write(root.join(".git"), "gitdir: ../metadata\n")?;
        if !git_worktree_metadata_present(&root) {
            return Err(std::io::Error::other(
                "linked worktree .git file must be recognized",
            ));
        }
        fs::remove_dir_all(root)
    }

    static NEXT_TEMP_ROOT: AtomicUsize = AtomicUsize::new(0);

    fn temp_root(label: &str) -> std::io::Result<PathBuf> {
        let id = NEXT_TEMP_ROOT.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "allow-inventory-git-{label}-{}-{stamp}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&root)?;
        Ok(root)
    }
}
