//! Bounded text-file reads for source-tree scanners and policy discovery.
//!
//! cargo-allow never executes project code, but it still reads tracked files
//! whole for syntax and policy inspection. Without a byte ceiling, a multi-GB
//! tracked file can OOM CI. These helpers fail closed on oversized files before
//! allocating the full contents. Reject non-regular files before reading.

use std::fs::{self, File};
use std::io::{Read, Take};
use std::path::Path;

/// Maximum bytes cargo-allow will load from one source-tree text file.
///
/// Chosen to keep ordinary Rust sources and policy/docs readable while rejecting
/// pathological tracked files that would force unbounded memory use.
pub const SOURCE_FILE_READ_MAX_BYTES: u64 = 8 * 1024 * 1024;

/// Why a capped text read failed.
#[derive(Debug)]
pub enum CappedReadError {
    Io(std::io::Error),
    Oversized { len: Option<u64>, limit: u64 },
    NotUtf8(std::string::FromUtf8Error),
}

impl std::fmt::Display for CappedReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "{err}"),
            Self::Oversized {
                len: Some(len),
                limit,
            } => {
                write!(
                    f,
                    "file is {len} bytes, which exceeds the {limit}-byte source-read limit"
                )
            }
            Self::Oversized { len: None, limit } => {
                write!(f, "file exceeds the {limit}-byte source-read limit")
            }
            Self::NotUtf8(err) => write!(f, "file is not valid UTF-8: {err}"),
        }
    }
}

impl std::error::Error for CappedReadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(err) => Some(err),
            Self::NotUtf8(err) => Some(err),
            Self::Oversized { .. } => None,
        }
    }
}

impl CappedReadError {
    pub fn is_oversized(&self) -> bool {
        matches!(self, Self::Oversized { .. })
    }
}

/// Read a UTF-8 text file only when its size is within [`SOURCE_FILE_READ_MAX_BYTES`].
pub fn read_text_file_capped(path: &Path) -> Result<String, CappedReadError> {
    read_text_file_capped_with_limit(path, SOURCE_FILE_READ_MAX_BYTES)
}

/// Read arbitrary file bytes within the source-tree per-file limit.
pub fn read_file_capped(path: &Path) -> Result<Vec<u8>, CappedReadError> {
    read_file_capped_with_limit(path, SOURCE_FILE_READ_MAX_BYTES)
}

/// Read a UTF-8 text file only when its size is within `limit` bytes.
///
/// Follow links to regular files and enforce the limit on the open file,
/// including when its contents grow during the read.
pub fn read_text_file_capped_with_limit(
    path: &Path,
    limit: u64,
) -> Result<String, CappedReadError> {
    let bytes = read_file_capped_with_limit(path, limit)?;
    String::from_utf8(bytes).map_err(CappedReadError::NotUtf8)
}

fn check_file(meta: fs::Metadata, limit: u64) -> Result<(), CappedReadError> {
    if !meta.is_file() {
        return Err(CappedReadError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "expected a regular file",
        )));
    }
    if meta.len() > limit {
        return Err(CappedReadError::Oversized {
            len: Some(meta.len()),
            limit,
        });
    }
    Ok(())
}

fn open_regular(path: &Path, limit: u64) -> Result<File, CappedReadError> {
    let mut options = File::options();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // A FIFO can replace the checked path before open. NONBLOCK is
        // ignored by regular files and lets us verify the actual handle.
        options.custom_flags(rustix::fs::OFlags::NONBLOCK.bits() as i32);
    }
    let file = options.open(path).map_err(CappedReadError::Io)?;
    check_file(file.metadata().map_err(CappedReadError::Io)?, limit)?;
    Ok(file)
}

/// Read arbitrary bytes from a regular file only when it stays within `limit`.
pub fn read_file_capped_with_limit(path: &Path, limit: u64) -> Result<Vec<u8>, CappedReadError> {
    check_file(fs::metadata(path).map_err(CappedReadError::Io)?, limit)?;
    let file = open_regular(path, limit)?;
    let mut limited: Take<File> = file.take(limit.saturating_add(1));
    let mut bytes = Vec::new();
    limited
        .read_to_end(&mut bytes)
        .map_err(CappedReadError::Io)?;
    if (bytes.len() as u64) > limit {
        return Err(CappedReadError::Oversized { len: None, limit });
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(label: &str) -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "cargo-allow-capped-read-{label}-{}-{stamp}",
            std::process::id()
        ))
    }

    #[test]
    fn directories_are_not_bounded_file_inputs() -> Result<(), Box<dyn std::error::Error>> {
        let path = std::env::temp_dir();
        for result in [
            read_file_capped(&path),
            read_text_file_capped(&path).map(String::into_bytes),
        ] {
            if !matches!(result, Err(CappedReadError::Io(e)) if e.kind() == std::io::ErrorKind::InvalidInput)
            {
                return Err("expected a regular-file diagnostic before opening a directory".into());
            }
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn regular_links_keep_the_byte_cap_and_nonblocking_open()
    -> Result<(), Box<dyn std::error::Error>> {
        use rustix::fs::{OFlags, fcntl_getfl};
        use std::os::unix::fs::symlink;
        let file = temp_path("target");
        let link = temp_path("link");
        fs::write(&file, "test")?;
        symlink(&file, &link)?;
        let handle = open_regular(&link, 4)?;
        let flags = fcntl_getfl(&handle)?;
        let text = read_text_file_capped_with_limit(&link, 4)?;
        let smaller = read_file_capped_with_limit(&link, 3);
        fs::remove_file(&link)?;
        fs::remove_file(&file)?;
        if !flags.contains(OFlags::NONBLOCK)
            || text != "test"
            || !matches!(
                smaller,
                Err(CappedReadError::Oversized {
                    len: Some(4),
                    limit: 3
                })
            )
        {
            return Err(
                "the opened file must be nonblocking and obey the target size limit".into(),
            );
        }
        Ok(())
    }

    #[test]
    fn reads_small_utf8_files() {
        let path = temp_path("small");
        fs::write(&path, "hello\n")
            .unwrap_or_else(|err| std::panic::panic_any(format!("write small fixture: {err}")));
        let text = read_text_file_capped_with_limit(&path, 64).unwrap_or_else(|err| {
            std::panic::panic_any(format!("small read should succeed: {err}"))
        });
        assert_eq!(text, "hello\n");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn rejects_oversized_files_before_full_allocation() {
        let path = temp_path("oversized");
        let limit = 64u64;
        let mut file = File::create(&path).unwrap_or_else(|err| {
            std::panic::panic_any(format!("create oversized fixture: {err}"))
        });
        file.write_all(&vec![b'a'; (limit as usize) + 1])
            .unwrap_or_else(|err| std::panic::panic_any(format!("write oversized: {err}")));
        drop(file);

        let err = read_text_file_capped_with_limit(&path, limit).unwrap_err();
        assert!(err.is_oversized(), "expected oversized, got {err}");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn accepts_file_exactly_at_limit() {
        let path = temp_path("exact");
        let limit = 32u64;
        fs::write(&path, vec![b'b'; limit as usize])
            .unwrap_or_else(|err| std::panic::panic_any(format!("write exact fixture: {err}")));
        let text = read_text_file_capped_with_limit(&path, limit).unwrap_or_else(|err| {
            std::panic::panic_any(format!("exact-limit read should succeed: {err}"))
        });
        assert_eq!(text.len() as u64, limit);
        let _ = fs::remove_file(&path);
    }
}
