//! Single-target atomic create/replace for repository mutation (#2602-B).

use crate::error::{RepoEditError, RepoEditResult};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Replace a file with a synced sibling. A parent sync error following the
/// rename means the new bytes are visible but durability is unconfirmed.
pub fn write_file(path: impl AsRef<Path>, contents: &str) -> RepoEditResult<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            RepoEditError::new(format!("failed to create {}: {e}", parent.display()))
        })?;
    }
    let permissions = match fs::metadata(path) {
        Ok(meta) => Some(meta.permissions()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(inspect_error(path, error)),
    };
    let tmp = stage_file(path, contents.as_bytes(), permissions.as_ref())?;
    tmp.install(path)
}

fn inspect_error(path: &Path, error: std::io::Error) -> RepoEditError {
    RepoEditError::new(format!("failed to inspect {}: {error}", path.display()))
}

fn regular_file(path: &Path) -> RepoEditResult<fs::Metadata> {
    let meta = fs::symlink_metadata(path).map_err(|e| inspect_error(path, e))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.permissions().readonly() || meta.file_attributes() & 0x400 != 0 {
            return Err(RepoEditError::new(format!(
                "cannot replace a read-only file or reparse point {}",
                path.display()
            )));
        }
    }
    if !meta.is_file() {
        return Err(RepoEditError::new(format!(
            "cannot back up a non-regular file {}",
            path.display()
        )));
    }
    Ok(meta)
}

fn file_digest(path: &Path) -> RepoEditResult<String> {
    let file = fs::File::open(path).map_err(|e| inspect_error(path, e))?;
    crate::digest::sha256_v1_reader(file).map_err(|e| inspect_error(path, e))
}

fn verify_original(
    path: &Path,
    original: &fs::File,
    before: &fs::Metadata,
    digest: &str,
) -> RepoEditResult<()> {
    let now = regular_file(path)?;
    if !same_object(original, path).map_err(|e| inspect_error(path, e))? {
        return Err(RepoEditError::new(
            "target identity changed before replacement",
        ));
    }
    if before.len() != now.len()
        || before.permissions() != now.permissions()
        || file_digest(path)? != digest
    {
        return Err(RepoEditError::new(
            "target bytes or permissions changed before replacement",
        ));
    }
    Ok(())
}

/// Keep the primary visible until the final rename. A backup error never
/// authorizes moving an unverified sibling back over the primary.
pub(crate) fn replace_with_backup(
    path: &Path,
    contents: &str,
    expected: Option<&str>,
) -> RepoEditResult<()> {
    let meta = regular_file(path)?;
    let original = fs::File::open(path).map_err(|e| inspect_error(path, e))?;
    let permissions = meta.permissions();
    let bak = path.with_extension("toml.bak");
    let rotate = match fs::symlink_metadata(&bak) {
        Ok(_) => {
            regular_file(&bak)?;
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => return Err(inspect_error(&bak, error)),
    };
    let tmp = stage_file(path, contents.as_bytes(), Some(&permissions))?;
    let result = (|| -> RepoEditResult<()> {
        let staged = stage_file(&bak, &original, Some(&permissions))?;
        staged.check()?;
        let digest = file_digest(&staged.path)?;
        if expected.is_some_and(|value| value != digest) {
            return Err(RepoEditError::new(
                "target bytes changed after policy observation",
            ));
        }
        verify_original(path, &original, &meta, &digest)?;
        if rotate {
            staged.install(&bak)?;
        } else {
            staged.install_new(&bak)?;
        }
        verify_original(path, &original, &meta, &digest)
    })();
    if let Err(error) = result {
        return Err(RepoEditError::new(format!(
            "failed to back up {} -> {}: {error}; inspect both files before retrying",
            path.display(),
            bak.display()
        )));
    }
    // Some Windows filesystems cannot replace a destination with an
    // outstanding handle. Keep it open through the last comparison only.
    drop(original);
    tmp.install(path).map_err(|error| {
        RepoEditError::new(format!(
            "{error}; backup retained at {}; inspect both files before retrying",
            bak.display()
        ))
    })
}

// Keep the creating handle until installation or cleanup. If the temporary
// name no longer identifies our file, leave the replacement alone.
struct StagedFile {
    path: PathBuf,
    file: fs::File,
    installed: bool,
}

fn same_object(held: &fs::File, path: &Path) -> std::io::Result<bool> {
    let named = fs::symlink_metadata(path)?;
    if !named.is_file() {
        return Ok(false);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let original = held.metadata()?;
        Ok((original.dev(), original.ino()) == (named.dev(), named.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if named.file_attributes() & 0x400 != 0 {
            return Ok(false);
        }
        let current = fs::File::open(path)?;
        let original = winapi_util::file::information(held)?;
        let named = winapi_util::file::information(&current)?;
        Ok(
            original.volume_serial_number() == named.volume_serial_number()
                && original.file_index() == named.file_index(),
        )
    }
    #[cfg(not(any(unix, windows)))]
    {
        let meta = held.metadata()?;
        Ok(meta.created().ok() == named.created().ok() && meta.len() == named.len())
    }
}

impl StagedFile {
    fn owned(&self) -> bool {
        same_object(&self.file, &self.path).unwrap_or(false)
    }

    fn check(&self) -> RepoEditResult<()> {
        if !self.owned() {
            return Err(RepoEditError::new(format!(
                "temporary file identity changed at {}",
                self.path.display()
            )));
        }
        Ok(())
    }

    fn install_new(self, path: &Path) -> RepoEditResult<()> {
        self.check()?;
        fs::hard_link(&self.path, path).map_err(|error| {
            RepoEditError::new(format!(
                "failed to save {} without overwrite: {error}; create-only mode requires hard-link support on this filesystem",
                path.display()
            ))
        })?;
        drop(self);
        sync_parent_directory(path)
    }

    fn install(mut self, path: &Path) -> RepoEditResult<()> {
        self.check()?;
        fs::rename(&self.path, path).map_err(|error| {
            RepoEditError::new(format!("failed to save {}: {error}", path.display()))
        })?;
        self.installed = true;
        sync_parent_directory(path).map_err(|error| {
            RepoEditError::new(format!(
                "installed {} but durability is unconfirmed: {error}",
                path.display()
            ))
        })
    }
}

impl Drop for StagedFile {
    fn drop(&mut self) {
        if !self.installed && self.owned() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn stage_file(
    path: &Path,
    mut source: impl std::io::Read,
    permissions: Option<&fs::Permissions>,
) -> RepoEditResult<StagedFile> {
    let (tmp, file) = create_unique_temp(path, permissions.is_some())?;
    let mut stage = StagedFile {
        path: tmp,
        file,
        installed: false,
    };
    let prepared = (|| -> std::io::Result<()> {
        std::io::copy(&mut source, &mut stage.file)?;
        stage.file.flush()?;
        if let Some(permissions) = permissions {
            stage.file.set_permissions(permissions.clone())?;
        }
        stage.file.sync_all()
    })();
    prepared.map_err(|error| {
        RepoEditError::new(format!("failed to prepare {}: {error}", path.display()))
    })?;
    Ok(stage)
}

/// Write `contents` to `path` only if it does not already exist (unless
/// `force` is set). Force rotates the existing file's `.toml.bak` before
/// replacing the primary. Each rename is atomic. The pair is not a transaction.
pub fn write_file_no_overwrite(
    path: impl AsRef<Path>,
    contents: &str,
    force: bool,
) -> RepoEditResult<()> {
    let path = path.as_ref();
    if force {
        return match fs::symlink_metadata(path) {
            Ok(_) => replace_with_backup(path, contents, None),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                write_file_create_new_atomic(path, contents)
            }
            Err(e) => Err(inspect_error(path, e)),
        };
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            RepoEditError::new(format!("failed to create {}: {e}", parent.display()))
        })?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .truncate(true)
        .open(path)
        .map_err(|e| {
            let _ = e;
            RepoEditError::new(format!(
                "{} already exists; use --force to overwrite",
                path.display()
            ))
        })?;
    if let Err(e) = file.write_all(contents.as_bytes()) {
        let _ = fs::remove_file(path);
        return Err(RepoEditError::new(format!(
            "failed to write {}: {e}",
            path.display()
        )));
    }
    file.flush().map_err(|error| {
        let _ = fs::remove_file(path);
        RepoEditError::new(format!("failed to flush {}: {error}", path.display()))
    })?;
    file.sync_all().map_err(|error| {
        let _ = fs::remove_file(path);
        RepoEditError::new(format!("failed to sync {}: {error}", path.display()))
    })?;
    sync_parent_directory(path)
}

/// Atomically create `contents` at `path`, failing if the destination already
/// exists. The sibling temporary file is flushed and synced before an atomic
/// hard-link install, so an interrupted write cannot expose partial hook or
/// configuration contents.
pub fn write_file_create_new_atomic(path: impl AsRef<Path>, contents: &str) -> RepoEditResult<()> {
    write_file_create_new_atomic_with_permissions(path, contents, None)
}

/// Atomic create-only write with optional destination permissions applied to
/// the temporary file before it is installed.
pub fn write_file_create_new_atomic_with_permissions(
    path: impl AsRef<Path>,
    contents: &str,
    permissions: Option<std::fs::Permissions>,
) -> RepoEditResult<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            RepoEditError::new(format!(
                "failed to create parent directory {}: {error}",
                parent.display()
            ))
        })?;
    }
    if fs::metadata(path).is_ok() {
        return Err(RepoEditError::new(format!(
            "{} already exists; refusing to overwrite",
            path.display()
        )));
    }

    let stage = stage_file(path, contents.as_bytes(), permissions.as_ref())?;
    stage.install_new(path)
}

fn create_unique_temp(path: &Path, _private: bool) -> RepoEditResult<(PathBuf, std::fs::File)> {
    let base_name = path
        .file_name()
        .map(|value| value.to_os_string())
        .unwrap_or_default();
    for _ in 0..1024 {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let mut name = base_name.clone();
        name.push(format!(".tmp-{}-{id}", std::process::id()));
        let candidate = path.with_file_name(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        if _private {
            // Keep private data private even before the final permissions are applied.
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&candidate) {
            Ok(file) => return Ok((candidate, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                return Err(RepoEditError::new(format!(
                    "failed to open {}: {error}",
                    candidate.display()
                )));
            }
        }
    }
    Err(RepoEditError::new(format!(
        "failed to allocate a unique temporary file beside {}",
        path.display()
    )))
}

#[cfg(unix)]
fn sync_parent_directory(path: &Path) -> RepoEditResult<()> {
    // A bare filename ("plan.json") has parent Some(""), which is not
    // an openable directory on Unix; normalize the empty parent to the
    // current directory.
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let directory = OpenOptions::new()
        .read(true)
        .open(parent)
        .map_err(|error| {
            RepoEditError::new(format!(
                "failed to open parent directory {} for sync: {error}",
                parent.display()
            ))
        })?;
    directory.sync_all().map_err(|error| {
        RepoEditError::new(format!(
            "failed to sync parent directory {}: {error}",
            parent.display()
        ))
    })
}

#[cfg(not(unix))]
fn sync_parent_directory(_path: &Path) -> RepoEditResult<()> {
    Ok(())
}

#[cfg(test)]
pub(crate) fn sibling_tmp_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|s| s.to_os_string())
        .unwrap_or_default();
    name.push(".tmp");
    path.with_file_name(name)
}

#[cfg(test)]
#[test]
fn fresh_backup_does_not_replace_a_late_arrival() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!("repo-edit-late-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let backup = dir.join("allow.toml.bak");
    let stage = stage_file(&backup, "original".as_bytes(), None)?;
    fs::write(&backup, "retained")?;
    let result = stage.install_new(&backup);
    let after = fs::read(&backup)?;
    let entries = fs::read_dir(&dir)?.count();
    fs::remove_dir_all(&dir)?;
    if result.is_ok() || after != b"retained" || entries != 1 {
        return Err("a late backup was replaced or staging residue remained".into());
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn substituted_stage_is_neither_installed_nor_cleaned_up() -> Result<(), Box<dyn std::error::Error>>
{
    let path = std::env::temp_dir().join(format!("repo-edit-swap-{}", std::process::id()));
    fs::create_dir(&path)?;
    let primary = path.join("data.toml");
    fs::write(&primary, "before")?;
    let stage = stage_file(&primary, "after".as_bytes(), None)?;
    let name = stage.path.clone();
    fs::rename(&name, path.join("moved"))?;
    fs::write(&name, "other")?;
    let result = stage.install(&primary);
    let before = fs::read(&primary)?;
    let substitute = fs::read(&name)?;
    fs::remove_dir_all(&path)?;
    if result.is_ok() || before != b"before" || substitute != b"other" {
        return Err("installation or cleanup accepted a substituted stage".into());
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn sync_parent_directory_accepts_a_bare_relative_filename() -> Result<(), Box<dyn std::error::Error>>
{
    // A bare filename has parent Some(""): the exact branch the
    // normalization exists for (#4371). The helper only opens the
    // parent, so no temporary directory is needed.
    sync_parent_directory(Path::new("plan.json")).map_err(|error| error.into())
}

#[cfg(unix)]
#[test]
fn sync_parent_directory_accepts_a_real_parent_directory() -> Result<(), Box<dyn std::error::Error>>
{
    // The non-empty-parent arm: a path with a real directory parent
    // opens that directory directly.
    let temp = std::env::temp_dir().join(format!("repo-edit-parent-sync-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(temp.join("nested"))?;
    let result = sync_parent_directory(&temp.join("nested").join("plan.json"));
    let _ = std::fs::remove_dir_all(&temp);
    result.map_err(|error| error.into())
}
