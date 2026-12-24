//! Positive display tests need a root the platform shell can represent.
//! Unsafe-path tests append their own control bytes to that known base.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

fn pasteable(path: &Path) -> bool {
    path.to_str()
        .is_some_and(|s| allow_report::try_render_argv_for_display(s, &[]).is_ok())
}

fn base() -> PathBuf {
    let temp = std::env::temp_dir();
    if pasteable(&temp) {
        return temp;
    }
    #[cfg(windows)]
    {
        // Prefer another user temp directory outside the checkout.
        std::env::var_os("LOCALAPPDATA")
            .map(|dir| PathBuf::from(dir).join("Temp"))
            .filter(|path| path.is_dir() && pasteable(path))
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_TARGET_TMPDIR")))
    }
    #[cfg(not(windows))]
    {
        // Keep no-Git fixtures outside the checkout even under a hostile TMPDIR.
        PathBuf::from("/tmp")
    }
}

pub(super) fn create(label: &str) -> io::Result<PathBuf> {
    create_at(label, SystemTime::now())
}

pub(super) fn create_at(label: &str, now: SystemTime) -> io::Result<PathBuf> {
    // Parallel tests with the same label can observe the same clock tick.
    // Only uniqueness within this process matters for the counter.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let nonce = now
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let root = base().join(format!(
        "cargo-allow-{label}-{}-{nonce}-{sequence}",
        std::process::id()
    ));
    // Claim a new directory, never reuse an existing path in a shared temp area.
    let dir = &mut fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        dir.mode(0o700);
    }
    dir.create(&root)?;
    Ok(root)
}
