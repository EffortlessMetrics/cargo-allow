use crate::error::{RepoEditError, RepoEditResult};
use std::fs::TryLockError;
use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::target_identity::canonicalize_lexically;

/// Default timeout for acquiring a mutation lock (30 seconds).
const DEFAULT_LOCK_TIMEOUT: Duration = Duration::from_secs(30);

/// Polling interval between lock attempts.
const LOCK_POLL_INTERVAL: Duration = Duration::from_millis(100);

/// Cross-process lock for a single repository mutation target.
#[derive(Debug)]
pub struct MutationLock {
    file: Option<File>,
    lock_path: PathBuf,
}

fn try_lock_file(path: &Path) -> Result<File, TryLockError> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(TryLockError::Error)?;
    file.try_lock()?;
    Ok(file)
}

// One permanent file per lock directory serializes only open/try-lock and
// close/unlink. Without it, a waiter can hold an unlinked file while a new
// writer locks a different file at the same name. Never hold this guard
// while waiting for a target, or during the mutation itself.
fn lifecycle_guard(path: &Path, timeout: Duration) -> Result<File, TryLockError> {
    let guard = path.with_file_name("lifecycle.lock");
    let start = Instant::now();
    loop {
        match try_lock_file(&guard) {
            Err(TryLockError::WouldBlock) if start.elapsed() < timeout => {
                std::thread::sleep(Duration::from_millis(1));
            }
            result => return result,
        }
    }
}

impl MutationLock {
    pub fn acquire(target: impl AsRef<Path>) -> RepoEditResult<Self> {
        Self::acquire_with_timeout(target, DEFAULT_LOCK_TIMEOUT)
    }

    /// Acquire the lock with a custom timeout, polling with `try_lock` instead
    /// of blocking indefinitely. On timeout, returns a descriptive error so the
    /// operator knows the lock is held by another process, not stuck (#2831).
    pub fn acquire_with_timeout(
        target: impl AsRef<Path>,
        timeout: Duration,
    ) -> RepoEditResult<Self> {
        let target = target.as_ref();
        let path = lock_path(target);
        Self::acquire_at_path(path, timeout, std::thread::sleep)
    }

    /// Acquire the lock for a resolved MutationTarget, using its canonical
    /// fingerprint for the lock key (#2487/#2489). This ensures that path
    /// aliases (relative/absolute, dot-dot, symlinks) share one lock file.
    pub fn acquire_for_target(
        target: &crate::mutation_target::MutationTarget,
    ) -> RepoEditResult<Self> {
        let path = crate::mutation_target::lock_path_for_target(target);
        Self::acquire_at_path(path, DEFAULT_LOCK_TIMEOUT, std::thread::sleep)
    }

    pub(super) fn acquire_at_path(
        path: PathBuf,
        timeout: Duration,
        mut wait: impl FnMut(Duration),
    ) -> RepoEditResult<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                RepoEditError::new(format!(
                    "failed to create mutation lock directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let start = Instant::now();
        loop {
            let attempt = lifecycle_guard(&path, timeout.saturating_sub(start.elapsed()))
                .and_then(|_guard| try_lock_file(&path));
            match attempt {
                Ok(file) => {
                    return Ok(Self {
                        file: Some(file),
                        lock_path: path,
                    });
                }
                Err(TryLockError::WouldBlock) => {
                    if start.elapsed() >= timeout {
                        return Err(RepoEditError::new(format!(
                            "mutation lock held by another process; waited {}s for {}; \
                             another cargo-allow mutation (add/propose/refresh/prune/migrate/init) \
                             may be running; check for stale processes or rerun after it completes",
                            timeout.as_secs(),
                            path.display()
                        )));
                    }
                    wait(LOCK_POLL_INTERVAL.min(timeout.saturating_sub(start.elapsed())));
                }
                Err(TryLockError::Error(error)) => {
                    return Err(RepoEditError::new(format!(
                        "failed to acquire mutation lock {}: {error}; \
                         ensure the directory is writable and not on a read-only filesystem",
                        path.display()
                    )));
                }
            }
        }
    }
}

impl Drop for MutationLock {
    /// Release the OS advisory lock (via File drop) and clean up the lock file
    /// from temp to prevent unbounded accumulation (#2781).
    fn drop(&mut self) {
        // Close first for Windows. If cleanup cannot be serialized, leave a
        // reusable file and let the OS release our target lock on drop.
        if let Ok(_guard) = lifecycle_guard(&self.lock_path, LOCK_POLL_INTERVAL) {
            self.file.take();
            let _ = fs::remove_file(&self.lock_path);
        }
    }
}

pub(crate) fn lock_path(target: &Path) -> PathBuf {
    let absolute_target = if target.is_absolute() {
        target.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(target))
            .unwrap_or_else(|_| target.to_path_buf())
    };
    let canonical = canonicalize_lexically(&absolute_target);
    std::env::temp_dir().join("cargo-allow-locks").join(format!(
        "{}.lock",
        lock_file_stem(&crate::error::stable_hash_hex(&canonical.to_string_lossy()))
    ))
}

/// Sanitize a fingerprint into a filename-safe lock file stem.
///
/// Fingerprints embed `fnv1a64:<hex>`; on Windows a colon in a filename is an
/// NTFS alternate data stream, which made the lock invisible to `dir`/Explorer
/// and let `Drop`'s `remove_file` delete only the stream instead of the lock
/// file (#4378). Replacing the colon with `-` keeps the same lock directory and
/// a regular, inspectable `fnv1a64-<hex>.lock` file whose name still shows the
/// full fingerprint to operators. POSIX is unchanged: the new name is legal
/// there too. Lock residue left under the old colon-bearing name by earlier
/// versions is orphaned in temp (never re-locked) and harmless.
pub(crate) fn lock_file_stem(fingerprint: &str) -> String {
    fingerprint.replace(':', "-")
}
