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
    tracked_paths(root.as_ref(), false)
}

const REPOSITORY_OVERRIDES: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
];

/// Reserve the selected inventory and, when a caller selects an alternate
/// index or repository, the checkout's own tracked files as well. This does
/// not change which index the scanner or a pre-commit hook evaluates.
pub fn git_paths_for_output_guard(
    root: &Path,
    include_untracked: bool,
) -> CargoAllowResult<Vec<PathBuf>> {
    let mut paths = if include_untracked {
        git_ls_files_include_untracked(root)?
    } else {
        git_ls_files(root)?
    };
    if REPOSITORY_OVERRIDES
        .iter()
        .any(|name| std::env::var_os(name).is_some())
    {
        paths.extend(tracked_paths(root, true)?);
    }
    Ok(paths)
}

fn tracked_paths(root: &Path, checkout_index: bool) -> CargoAllowResult<Vec<PathBuf>> {
    let mut git = Command::new("git");
    if checkout_index {
        for key in REPOSITORY_OVERRIDES {
            git.env_remove(key);
        }
    }
    let output = git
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
