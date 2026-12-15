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
use crate::scan_rust_source_with_completeness;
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
        self.scan_evaluated_text(root, rel, None)
    }

    /// Scan a single Rust file through the in-memory cache and the durable
    /// content-addressed store (#2571).
    ///
    /// The file is always read (the digest is the invalidation authority), but
    /// a digest match — in memory or on disk — skips the tree-sitter parse.
    /// Durable entries are additionally keyed by the identity-redaction mode
    /// so a warm cache never replays findings produced under the other mode's
    /// redaction contract (#1920).
    /// Returns `(findings, has_parse_error, skipped)` with the same skipped
    /// semantics as [`ScanCache::scan_file`].
    #[cfg(feature = "syntax")]
    pub fn scan_file_with_store(
        &mut self,
        root: &Path,
        rel: &Path,
        store: &mut ScanCacheStore,
    ) -> CargoAllowResult<(Vec<Finding>, bool, bool)> {
        self.scan_evaluated_text(root, rel, Some(store))
    }

    #[cfg(feature = "syntax")]
    fn scan_evaluated_text(
        &mut self,
        root: &Path,
        rel: &Path,
        store: Option<&mut ScanCacheStore>,
    ) -> CargoAllowResult<(Vec<Finding>, bool, bool)> {
        let text = match allow_core::read_text_file_capped(&root.join(rel)) {
            Ok(text) => text,
            Err(_) => {
                self.entries.remove(rel);
                if let Some(store) = store {
                    store.remove(rel);
                }
                return Ok((Vec::new(), false, true));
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
            return Ok((entry.findings.clone(), entry.has_parse_error, false));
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
        Ok((findings, has_parse_error, false))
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
