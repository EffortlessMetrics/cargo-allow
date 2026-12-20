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
fn rejects_symlinked_parent_that_resolves_outside_root() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("containment-symlink-parent")?;
    let outside = TempRoot::new("containment-outside")?;
    fs::write(outside.path().join("sentinel.txt"), "sentinel")?;
    let link = root.path().join("escape");
    if create_dir_link(outside.path(), &link).is_err() {
        // Symlink creation needs privilege on some Windows hosts; the
        // canonical-containment code path cannot be exercised there.
        return Ok(());
    }
    if assert_path_within_root(root.path(), Path::new("escape/report.md")).is_ok() {
        return Err("symlinked parent escaping the root should fail".into());
    }
    // A not-yet-created nested path under a real in-root parent stays valid.
    assert_path_within_root(root.path(), Path::new("nested/report.md"))?;
    Ok(())
}

#[test]
fn rejects_symlink_leaf_that_resolves_outside_root() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("containment-symlink-leaf")?;
    let outside = TempRoot::new("containment-leaf-outside")?;
    let target = outside.path().join("sentinel.txt");
    fs::write(&target, "sentinel")?;
    let link = root.path().join("report.md");
    if create_file_link(&target, &link).is_err() {
        return Ok(());
    }
    if assert_path_within_root(root.path(), Path::new("report.md")).is_ok() {
        return Err("symlink leaf escaping the root should fail".into());
    }
    Ok(())
}

#[cfg(unix)]
fn create_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn create_dir_link(target: &Path, link: &Path) -> std::io::Result<()> {
    // Directory symlinks need privilege on Windows; a junction resolves the
    // same way through canonicalize and needs none, so fall back to it.
    std::os::windows::fs::symlink_dir(target, link).or_else(|_| {
        let status = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(link)
            .arg(target)
            .status()?;
        if status.success() {
            Ok(())
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "mklink /J failed",
            ))
        }
    })
}

#[cfg(not(any(unix, windows)))]
fn create_dir_link(_target: &Path, _link: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "symlinks unsupported",
    ))
}

#[cfg(unix)]
fn create_file_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn create_file_link(target: &Path, link: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(target, link)
}

#[cfg(not(any(unix, windows)))]
fn create_file_link(_target: &Path, _link: &Path) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "symlinks unsupported",
    ))
}

#[test]
fn rejects_missing_segment_parent_traversal() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("containment-missing-dotdot")?;
    if assert_path_within_root(root.path(), Path::new("missing/../../outside.txt")).is_ok() {
        return Err("missing segment followed by .. should fail".into());
    }
    assert_path_within_root(root.path(), Path::new("missing/../inside.txt"))?;
    Ok(())
}

#[test]
fn rejects_missing_dotdot_before_symlinked_parent() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("containment-missing-dotdot-link")?;
    let outside = TempRoot::new("containment-missing-dotdot-outside")?;
    fs::write(outside.path().join("sentinel.txt"), "sentinel")?;
    let link = root.path().join("escape");
    if create_dir_link(outside.path(), &link).is_err() {
        return Ok(());
    }
    // On Unix, resolving missing/../escape/report.md fails stepwise at the
    // missing segment; the folded escape component must still be judged by
    // its link target.
    if assert_path_within_root(root.path(), Path::new("missing/../escape/report.md")).is_ok() {
        return Err("missing/../ before a symlinked parent should fail".into());
    }
    assert_path_within_root(root.path(), Path::new("missing/../inside.txt"))?;
    Ok(())
}

#[test]
fn rejects_dangling_symlink_leaf_pointing_outside_root() -> Result<(), Box<dyn std::error::Error>> {
    let root = TempRoot::new("containment-dangling-leaf")?;
    let outside = TempRoot::new("containment-dangling-outside")?;
    // The target does not exist: canonicalize fails on the link itself, so
    // the containment check must resolve the link target explicitly.
    let target = outside.path().join("not-created-yet.txt");
    let link = root.path().join("report.md");
    if create_file_link(&target, &link).is_err() {
        return Ok(());
    }
    if assert_path_within_root(root.path(), Path::new("report.md")).is_ok() {
        return Err("dangling symlink leaf escaping the root should fail".into());
    }
    Ok(())
}

#[test]
fn rejects_double_dotdot_collapse_back_inside_root() -> Result<(), Box<dyn std::error::Error>> {
    // Two `..` segments must not cancel each other while the missing
    // suffix is folded: root/n1/../../../evil.txt is
    // parent(parent(root))/evil.txt and must fail, even though folding
    // the first `..` against n1 leaves more `..` segments behind.
    let root = TempRoot::new("containment-double-dotdot")?;
    if assert_path_within_root(root.path(), Path::new("n1/../../../evil.txt")).is_ok() {
        return Err("a second .. must not cancel a literal .. escape".into());
    }
    // A single fold against a missing segment stays valid when the
    // result remains inside the root.
    assert_path_within_root(root.path(), Path::new("n1/../inside.txt"))?;
    Ok(())
}

#[test]
fn rejects_dotdot_climb_above_root_from_deep_parent() -> Result<(), Box<dyn std::error::Error>> {
    // The walk resolves the deepest existing ancestor (root/sub), so the
    // remaining `..` segments must keep folding against it: truthfully
    // root/sub/nonexistent/../../../evil.txt is parent(root)/evil.txt.
    // A `..` with nothing left to fold against must stay literal instead
    // of cancelling a sibling `..` back inside the root.
    let root = TempRoot::new("containment-deep-dotdot")?;
    fs::create_dir_all(root.path().join("sub"))?;
    if assert_path_within_root(root.path(), Path::new("sub/nonexistent/../../../evil.txt")).is_ok()
    {
        return Err(".. climb above the root from a deep parent should fail".into());
    }
    // The genuinely in-root sibling fold still passes.
    assert_path_within_root(root.path(), Path::new("sub/nonexistent/../../inside.txt"))?;
    Ok(())
}

#[test]
fn rejects_dangling_symlink_dir_with_missing_suffix() -> Result<(), Box<dyn std::error::Error>> {
    // A dangling directory link with a missing leaf below it must be
    // judged by the link target, and re-resolving the rebuilt path must
    // not flip the verdict back to inside-root.
    let root = TempRoot::new("containment-dangling-suffix")?;
    let outside = TempRoot::new("containment-dangling-suffix-outside")?;
    let target = outside.path().join("not-created-yet");
    let link = root.path().join("dangling");
    if create_dir_link(&target, &link).is_err() {
        return Ok(());
    }
    if assert_path_within_root(root.path(), Path::new("dangling/report.md")).is_ok() {
        return Err("a dangling link target outside the root should fail".into());
    }
    Ok(())
}

#[test]
fn rejects_chained_link_targets_outside_root() -> Result<(), Box<dyn std::error::Error>> {
    // Nested link folds converge in a single re-resolution round: the
    // suppressed inner walk still chases the whole link chain, and the one
    // outer re-resolve judges the final target. A two-link chain to the
    // outside must therefore fail without fixpoint iteration.
    let root = TempRoot::new("containment-chained-links")?;
    let outside = TempRoot::new("containment-chained-outside")?;
    fs::write(outside.path().join("sentinel.txt"), "sentinel")?;
    let inner = root.path().join("inner");
    let outer = root.path().join("outer");
    if create_dir_link(outside.path(), &inner).is_err() {
        return Ok(());
    }
    if create_dir_link(&inner, &outer).is_err() {
        return Ok(());
    }
    if assert_path_within_root(root.path(), Path::new("outer/report.md")).is_ok() {
        return Err("a chained link target outside the root should fail".into());
    }
    // The intermediate single link resolves outside too, not just the full chain.
    if assert_path_within_root(root.path(), Path::new("inner/report.md")).is_ok() {
        return Err("a single link target outside the root should fail".into());
    }
    Ok(())
}

#[test]
fn rejects_two_folded_link_targets_outside_root() -> Result<(), Box<dyn std::error::Error>> {
    // Two folded link targets in one path. The top walk folds m1 away and
    // rebuilds root/inner/report.md; the single re-resolution folds m2
    // away inside the link target and judges the outside escape-target
    // directory by its own location. Both links dangle through missing
    // segments, so no write could land; the check still rejects the
    // outside resolution instead of certifying what it cannot resolve.
    let root = TempRoot::new("containment-two-fold-links")?;
    let outside = TempRoot::new("containment-two-fold-outside")?;
    let escape_target = outside.path().join("escape-target");
    fs::create_dir_all(&escape_target)?;
    let outside_name = outside
        .path()
        .file_name()
        .ok_or("outside root has no final component")?;
    // inner -> root/m2/../../<outside>/escape-target (m2 missing): the
    // folded target is the existing outside directory.
    let inner_target = root
        .path()
        .join("m2")
        .join("..")
        .join("..")
        .join(outside_name)
        .join("escape-target");
    let inner = root.path().join("inner");
    if create_dir_link(&inner_target, &inner).is_err() {
        return Ok(());
    }
    if assert_path_within_root(root.path(), Path::new("m1/../inner/report.md")).is_ok() {
        return Err("two folded link targets outside the root should fail".into());
    }
    Ok(())
}

#[test]
fn rejects_symlink_chain_beyond_resolution_depth() -> Result<(), Box<dyn std::error::Error>> {
    // A link chain deeper than the resolution bound must fail closed: the
    // exhausted walk must reject rather than fall back to the lexical
    // in-root spelling. The tail stays missing inside the root, so the old
    // fallback would certify the chain while resolving nothing; the check
    // refuses to certify what it cannot resolve. Directory links keep this
    // portable: Unix symlinks take the link-target branch directly, and
    // Windows junctions report as symlinks through symlink_metadata the
    // same way.
    let root = TempRoot::new("containment-deep-chain")?;
    let final_target = root.path().join("nowhere-missing");
    let mut next = final_target;
    for index in (1..=41).rev() {
        let link = root.path().join(format!("chain-{index:02}"));
        if create_dir_link(&next, &link).is_err() {
            return Ok(());
        }
        next = link;
    }
    if assert_path_within_root(root.path(), Path::new("chain-01/evil.txt")).is_ok() {
        return Err("an unresolvable link chain must fail closed".into());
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

    write_file_no_overwrite(&output, "replacement", true)?;
    assert_eq!(fs::read_to_string(&output)?, "replacement");
    let backup = output.with_extension("toml.bak");
    if fs::read(&backup)? != b"original" {
        return Err("first force lost the original bytes".into());
    }
    write_file_no_overwrite(&output, "next", true)?;
    if fs::read(&backup)? != b"replacement" || fs::read(&output)? != b"next" {
        return Err("second force did not retain the immediately preceding version".into());
    }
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
    if fs::read(&backup)? != [0xff, 0, 1] {
        return Err("backup changed the non-UTF-8 contents".into());
    }
    for path in [output, backup] {
        let mode = fs::metadata(&path)?.permissions().mode() & 0o777;
        if mode != 0o600 {
            return Err(format!("{} has mode {mode:o}, expected 600", path.display()).into());
        }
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
    if result.is_ok()
        || fs::read(&path)? != b"original"
        || fs::read(backup.join("keep"))? != b"sentinel"
        || fs::read_dir(root.path())?.count() != 2
    {
        return Err("a refused backup must retain the original and leave no staging files".into());
    }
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
    if !result.is_err_and(|error| error.as_str().contains("read-only"))
        || fs::read(&path)? != b"original"
        || path.with_extension("toml.bak").try_exists()?
        || fs::read_dir(root.path())?.count() != 1
    {
        return Err("read-only target was changed or left a backup or staging file".into());
    }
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
