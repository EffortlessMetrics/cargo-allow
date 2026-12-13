use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::atomic_write::sibling_tmp_path;
use crate::mutation_lock::{MutationLock, lock_path};
use crate::{
    assert_path_within_root, canonicalize_lexically, write_file, write_file_create_new_atomic,
    write_file_no_overwrite,
};

#[cfg(unix)]
use crate::write_file_create_new_atomic_with_permissions;

#[test]
fn alias_convergent_paths_acquire_the_same_lock() {
    let root = TempRoot::new("alias-lock")
        .unwrap_or_else(|err| std::panic::panic_any(format!("temp dir: {err}")));
    let direct = root.path().join("policy/allow.toml");
    let aliased = root.path().join("policy/../policy/allow.toml");
    assert_eq!(
        lock_path(&direct),
        lock_path(&aliased),
        "alias-convergent paths must produce the same lock file"
    );
}

#[test]
fn dot_slash_normalization_produces_same_lock() {
    let root = TempRoot::new("dot-lock")
        .unwrap_or_else(|err| std::panic::panic_any(format!("temp dir: {err}")));
    let direct = root.path().join("policy/allow.toml");
    let dotted = root.path().join("./policy/./allow.toml");
    assert_eq!(
        lock_path(&direct),
        lock_path(&dotted),
        "./ normalization must produce the same lock file"
    );
}

#[test]
fn lock_is_released_when_guard_drops() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("mutation-lock")?;
    let target = root.path().join("policy/allow.toml");
    let first = MutationLock::acquire(&target)?;
    let (ready_tx, ready_rx) = mpsc::channel();
    let (retry_tx, retry_rx) = mpsc::channel();
    let (acquired_tx, acquired_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let target_for_thread = target.clone();
    let worker = thread::spawn(move || -> Result<(), String> {
        let second = MutationLock::acquire_at_path(
            lock_path(&target_for_thread),
            Duration::from_secs(5),
            |_| {
                let _ = ready_tx.send(());
                let _ = retry_rx.recv_timeout(Duration::from_secs(2));
            },
        )
        .map_err(|error| error.to_string())?;
        acquired_tx.send(()).map_err(|error| error.to_string())?;
        release_rx.recv().map_err(|error| error.to_string())?;
        drop(second);
        Ok(())
    });
    ready_rx.recv_timeout(Duration::from_secs(2))?;
    drop(first);
    retry_tx.send(())?;
    acquired_rx.recv_timeout(Duration::from_secs(2))?;
    let visible = lock_path(&target).is_file();
    let third = MutationLock::acquire_with_timeout(&target, Duration::from_millis(20));
    release_tx.send(())?;
    worker
        .join()
        .map_err(|_| "lock worker panicked")?
        .map_err(Box::<dyn std::error::Error>::from)?;
    if !visible || third.is_ok() {
        return Err("a waiter must hold the same visible lock as the next contender".into());
    }
    let _lock = MutationLock::acquire(&target)?;
    if !lock_path(&target).exists() {
        return Err("lock path was not created".into());
    }
    Ok(())
}

#[test]
fn acquire_with_timeout_returns_descriptive_error_on_timeout() {
    let root = TempRoot::new("lock-timeout")
        .unwrap_or_else(|err| std::panic::panic_any(format!("temp dir: {err}")));
    let target = root.path().join("policy/allow.toml");
    let _first = MutationLock::acquire(&target)
        .unwrap_or_else(|err| std::panic::panic_any(format!("acquire first: {err}")));

    let result = MutationLock::acquire_with_timeout(&target, Duration::from_millis(300));

    let err = result.expect_err("should timeout when lock is held");
    let message = err.to_string();
    assert!(
        message.contains("held by another process"),
        "timeout error should mention held lock: {message}"
    );
    assert!(
        message.contains("stale processes"),
        "timeout error should suggest checking for stale processes: {message}"
    );
    let lock_file_name = lock_path(&target)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    assert!(
        message.contains(&lock_file_name),
        "timeout error should name the actual lock file: {message}"
    );
    assert!(
        !lock_file_name.contains(':'),
        "diagnostic lock file name must be openable with standard tools \
         (no NTFS alternate data stream): {lock_file_name}"
    );
}

#[test]
fn lock_path_file_name_is_windows_safe() {
    let root = TempRoot::new("safe-lock-name")
        .unwrap_or_else(|err| std::panic::panic_any(format!("temp dir: {err}")));
    let target = root.path().join("policy/allow.toml");

    let name = lock_path(&target)
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();

    assert!(
        !name.contains(':'),
        "lock file name must not contain ':' (an NTFS alternate data stream on Windows): {name}"
    );
    assert!(
        name.starts_with("fnv1a64-") && name.ends_with(".lock"),
        "lock file name should keep the sanitized fingerprint visible: {name}"
    );
}

#[test]
fn dropped_lock_removes_its_lock_file() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("drop-removes")?;
    let target = root.path().join("policy/allow.toml");

    let lock = MutationLock::acquire(&target)?;
    assert!(
        lock_path(&target).exists(),
        "acquire must create the lock file"
    );
    drop(lock);

    assert!(
        !lock_path(&target).exists(),
        "Drop must remove the lock file so temp does not accumulate (#2781)"
    );
    Ok(())
}

#[test]
fn stale_lock_file_does_not_block_acquisition() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("stale-lock-recovery")?;
    let target = root.path().join("policy/allow.toml");
    let path = lock_path(&target);
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    // Residue of a kill -9'd run: the lock file persists on disk but no live
    // process holds the advisory lock, so acquisition must still succeed.
    fs::write(&path, b"stale")?;

    let _recovered = MutationLock::acquire(&target)?;
    Ok(())
}

#[test]
fn lexical_canonicalization_matches_lock_identity() {
    let root = TempRoot::new("canonicalize")
        .unwrap_or_else(|err| std::panic::panic_any(format!("temp dir: {err}")));
    let direct = root.path().join("policy/allow.toml");
    let aliased = root.path().join("policy/../policy/allow.toml");
    assert_eq!(
        canonicalize_lexically(&direct),
        canonicalize_lexically(&aliased)
    );
}

#[test]
fn rejects_parent_escape_outside_root() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("containment")?;
    if assert_path_within_root(root.path(), Path::new("../outside.txt")).is_ok() {
        return Err("parent escape should fail".into());
    }
    Ok(())
}

#[test]
fn write_file_reports_parent_creation_errors() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("write-parent-error")?;
    let file_parent = root.path().join("not-a-directory");
    fs::write(&file_parent, "already a file")?;
    let output = file_parent.join("report.txt");
    fs::create_dir_all(&file_parent).expect_err("creating a directory over a file should fail");

    let err = write_file(&output, "contents").expect_err("parent creation should fail");
    let message = err.to_string();

    assert!(message.contains("failed to create"));
    assert!(message.contains(&file_parent.display().to_string()));
    Ok(())
}

#[test]
fn write_file_no_overwrite_rejects_existing_path_without_force()
-> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("no-overwrite")?;
    let output = root.path().join("policy/allow.toml");
    write_file(&output, "original")?;

    let err = write_file_no_overwrite(&output, "replacement", false)
        .expect_err("existing file should require force");

    assert!(err.to_string().contains("already exists"));
    assert_eq!(fs::read_to_string(&output)?, "original");
    Ok(())
}

#[test]
fn write_file_create_new_atomic_never_replaces_existing_path()
-> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("atomic-create-only")?;
    let output = root.path().join("hooks/pre-commit");

    write_file_create_new_atomic(&output, "first\n")?;
    let err = write_file_create_new_atomic(&output, "replacement\n")
        .expect_err("atomic create-only write should reject an existing target");

    assert!(err.to_string().contains("refusing to overwrite"));
    assert_eq!(fs::read_to_string(&output)?, "first\n");
    Ok(())
}

#[test]
fn write_file_create_new_atomic_reports_parent_creation_failure()
-> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("atomic-create-parent-error")?;
    let parent = root.path().join("not-a-directory");
    fs::write(&parent, "already a file")?;
    let output = parent.join("pre-commit");

    let error = write_file_create_new_atomic(&output, "hook\n")
        .expect_err("atomic create should reject a file as the parent directory");
    if !error
        .to_string()
        .contains("failed to create parent directory")
    {
        return Err("parent creation error omitted its operation".into());
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn write_file_create_new_atomic_applies_requested_permissions()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;

    let root = TempRoot::new("atomic-create-only-mode")?;
    let output = root.path().join("hooks/pre-commit");

    write_file_create_new_atomic_with_permissions(
        &output,
        "#!/bin/sh\nexit 0\n",
        Some(fs::Permissions::from_mode(0o755)),
    )?;

    let mode = fs::metadata(&output)?.permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);
    Ok(())
}

#[cfg(unix)]
#[test]
fn write_file_create_new_atomic_reports_hard_link_install_failure()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::symlink;

    let root = TempRoot::new("atomic-create-hard-link-error")?;
    let output = root.path().join("hooks/pre-commit");
    let missing_target = root.path().join("missing-target");
    fs::create_dir_all(output.parent().ok_or("hook output has no parent")?)?;
    symlink(&missing_target, &output)?;

    let error = write_file_create_new_atomic(&output, "hook\n")
        .expect_err("dangling target should prevent hard-link installation");
    if !error.to_string().contains("hard-link support") {
        return Err("hard-link failure did not name the filesystem requirement".into());
    }
    Ok(())
}

#[test]
fn write_file_no_overwrite_replaces_existing_path_with_force()
-> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("force-overwrite")?;
    let output = root.path().join("policy/allow.toml");
    write_file(&output, "original")?;

    let result = write_file_no_overwrite(&output, "replacement", true);

    assert!(result.is_ok());
    assert_eq!(fs::read_to_string(&output)?, "replacement");
    let backup = output.with_extension("toml.bak");
    assert_eq!(fs::read(&backup)?, b"original");
    write_file_no_overwrite(&output, "next", true)?;
    assert_eq!(fs::read(&backup)?, b"replacement");
    assert_eq!(fs::read(&output)?, b"next");
    Ok(())
}

#[cfg(unix)]
#[test]
fn forced_replacement_preserves_restricted_permissions() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::PermissionsExt;
    let root = TempRoot::new("force-private")?;
    let output = root.path().join("allow.toml");
    fs::write(&output, [0xff, 0, 1])?;
    fs::set_permissions(&output, fs::Permissions::from_mode(0o600))?;
    write_file_no_overwrite(&output, "replacement", true)?;
    let backup = output.with_extension("toml.bak");
    assert_eq!(fs::read(&backup)?, [0xff, 0, 1]);
    for path in [output, backup] {
        assert_eq!(fs::metadata(path)?.permissions().mode() & 0o777, 0o600);
    }
    Ok(())
}

#[test]
fn backup_refusal_preserves_the_primary_and_leaves_no_stages()
-> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("force-blocked-backup")?;
    let path = root.path().join("allow.toml");
    let backup = path.with_extension("toml.bak");
    fs::write(&path, "original")?;
    fs::create_dir(&backup)?;
    fs::write(backup.join("keep"), "sentinel")?;
    let result = write_file_no_overwrite(&path, "candidate", true);
    assert!(result.is_err());
    assert_eq!(fs::read(&path)?, b"original");
    assert_eq!(fs::read(backup.join("keep"))?, b"sentinel");
    assert_eq!(fs::read_dir(root.path())?.count(), 2);
    Ok(())
}

#[cfg(windows)]
#[test]
fn read_only_force_is_rejected_before_staging() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("force-readonly")?;
    let path = root.path().join("allow.toml");
    fs::write(&path, "original")?;
    let writable = fs::metadata(&path)?.permissions();
    let mut readonly = writable.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&path, readonly)?;
    let result = write_file_no_overwrite(&path, "candidate", true);
    fs::set_permissions(&path, writable)?;
    assert!(result.is_err_and(|error| error.as_str().contains("read-only")));
    assert_eq!(fs::read(&path)?, b"original");
    assert!(!path.with_extension("toml.bak").try_exists()?);
    assert_eq!(fs::read_dir(root.path())?.count(), 1);
    Ok(())
}

#[test]
fn write_file_recoverable_after_stale_temp_from_prior_crash()
-> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("stale-temp-recover")?;
    let target = root.path().join("policy/allow.toml");
    let tmp = sibling_tmp_path(&target);

    let parent = target
        .parent()
        .unwrap_or_else(|| std::panic::panic_any("test target must have a parent directory"));
    fs::create_dir_all(parent)?;
    fs::write(&tmp, "leftover from a crashed write")?;

    write_file(&target, "the real content")?;

    assert_eq!(fs::read_to_string(&target)?, "the real content");
    assert!(
        tmp.exists(),
        "an abandoned temp must not be removed blindly"
    );
    Ok(())
}

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let path = std::env::temp_dir().join(format!("repo-edit-{label}-{}", std::process::id()));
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
