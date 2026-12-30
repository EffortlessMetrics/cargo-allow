//! Cache parsed Rust syntax facts in memory and, optionally, on disk (#2571).
//!
//! [`ScanCache::scan_file`] uses the current process only. The CLI can also
//! open a root-bound [`ScanCacheStore`] to reuse facts across invocations.
//! Both routes read the bounded source and compare a digest of the exact text
//! passed to the parser, keyed by relative path and identity-redaction mode.
//! Equal size and modification time do not establish identical input.
//!
//! The durable store additionally checks [`crate::scan_cache_generation`].
//! A miss costs a parse. Skipped inputs evict old facts. Matching, policy
//! and lifecycle decisions are evaluated separately on every scan.

#[cfg(feature = "syntax")]
use crate::{FileScanOutcome, RustSourceScan, scan_rust_source_with_completeness};
use allow_core::{CargoAllowResult, Finding, sha256_v1_bytes};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::finding_builder::identity_redaction_enabled;
use crate::scan_cache_store::ScanCacheStore;

/// In-memory cache of parsed Rust findings keyed by file identity.
pub struct ScanCache {
    entries: HashMap<PathBuf, CacheEntry>,
    #[cfg(test)]
    pub(crate) reuse: ReuseCounts,
}

// Count actual branches in tests. Timings alone cannot distinguish a
// durable parser hit from a warm operating-system file cache.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct ReuseCounts {
    pub(crate) memory: usize,
    pub(crate) durable: usize,
    pub(crate) parsed: usize,
}

struct CacheEntry {
    content_digest: String,
    redacted: bool,
    findings: Vec<Finding>,
    has_parse_error: bool,
}

// The public single-file methods expose a skip bit for compatibility.
// Batch scans use the full outcome so the original read error survives.
impl FileScanOutcome {
    fn into_cache_result(self) -> (Vec<Finding>, bool, bool) {
        match self {
            Self::Scanned(scan) => (scan.findings, scan.has_parse_error, false),
            Self::Skipped(_) => (Vec::new(), false, true),
        }
    }
}

impl ScanCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            #[cfg(test)]
            reuse: ReuseCounts::default(),
        }
    }

    /// Scan a single Rust file, using the cache if the file hasn't changed.
    /// Falls through to a full re-parse on any cache miss.
    ///
    /// Returns `(findings, has_parse_error, skipped)`. When `skipped` is true,
    /// the file could not be read (oversized, binary, permission-denied) and
    /// the caller should count it as a skipped file (#2801).
    #[cfg(feature = "syntax")]
    pub fn scan_file(
        &mut self,
        root: &Path,
        rel: &Path,
    ) -> CargoAllowResult<(Vec<Finding>, bool, bool)> {
        Ok(self
            .scan_evaluated_text(root, rel, None)
            .into_cache_result())
    }

    /// Scan a single Rust file through the in-memory cache and the durable
    /// content-addressed store (#2571).
    ///
    /// Both caches check the digest of the parser input and the current
    /// identity-redaction mode before reusing findings (#1920). A hit saves
    /// the tree-sitter parse. The initial read still checks the file limit.
    /// Returns `(findings, has_parse_error, skipped)` with the same skipped
    /// semantics as [`ScanCache::scan_file`].
    #[cfg(feature = "syntax")]
    pub fn scan_file_with_store(
        &mut self,
        root: &Path,
        rel: &Path,
        store: &mut ScanCacheStore,
    ) -> CargoAllowResult<(Vec<Finding>, bool, bool)> {
        Ok(self
            .scan_evaluated_text(root, rel, Some(store))
            .into_cache_result())
    }

    #[cfg(feature = "syntax")]
    pub(super) fn scan_evaluated_text(
        &mut self,
        root: &Path,
        rel: &Path,
        store: Option<&mut ScanCacheStore>,
    ) -> FileScanOutcome {
        let text = match allow_core::read_text_file_capped(&root.join(rel)) {
            Ok(text) => text,
            Err(error) => {
                self.entries.remove(rel);
                if let Some(store) = store {
                    store.remove(rel);
                }
                return FileScanOutcome::Skipped(error.to_string());
            }
        };
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let content_digest = sha256_v1_bytes(text.as_bytes());
        let redacted = identity_redaction_enabled();

        if let Some(entry) = self.entries.get(rel)
            && entry.content_digest == content_digest
            && entry.redacted == redacted
        {
            #[cfg(test)]
            {
                self.reuse.memory += 1;
            }
            // A caller can attach a store after warming only the memory cache.
            if let Some(store) = store {
                store.put(
                    rel,
                    content_digest,
                    redacted,
                    entry.has_parse_error,
                    entry.findings.clone(),
                );
            }
            return FileScanOutcome::Scanned(RustSourceScan {
                findings: entry.findings.clone(),
                has_parse_error: entry.has_parse_error,
            });
        }

        let hit = store
            .as_deref()
            .and_then(|s| s.get(rel, &content_digest, redacted));
        let (findings, has_parse_error) = if let Some(hit) = hit {
            #[cfg(test)]
            {
                self.reuse.durable += 1;
            }
            hit
        } else {
            #[cfg(test)]
            {
                self.reuse.parsed += 1;
            }
            let scan = scan_rust_source_with_completeness(rel, text);
            if let Some(store) = store {
                store.put(
                    rel,
                    content_digest.clone(),
                    redacted,
                    scan.has_parse_error,
                    scan.findings.clone(),
                );
            }
            (scan.findings, scan.has_parse_error)
        };
        self.entries.insert(
            rel.to_path_buf(),
            CacheEntry {
                content_digest,
                redacted,
                findings: findings.clone(),
                has_parse_error,
            },
        );
        FileScanOutcome::Scanned(RustSourceScan {
            findings,
            has_parse_error,
        })
    }

    /// Scan multiple files, using the cache for unchanged files.
    /// Returns findings for all `.rs` files in the list.
    #[cfg(feature = "syntax")]
    pub fn scan_files(&mut self, root: &Path, files: &[PathBuf]) -> CargoAllowResult<Vec<Finding>> {
        let mut out = Vec::new();
        for rel in files {
            if rel.extension().and_then(|e| e.to_str()) != Some("rs") {
                continue;
            }
            let (findings, _has_parse_error, _skipped) = self.scan_file(root, rel)?;
            out.extend(findings);
        }
        Ok(out)
    }

    /// Clear the cache (e.g. when the policy changes and all files need
    /// re-evaluation).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Number of cached entries.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether the cache is empty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl Default for ScanCache {
    fn default() -> Self {
        Self::new()
    }
}
