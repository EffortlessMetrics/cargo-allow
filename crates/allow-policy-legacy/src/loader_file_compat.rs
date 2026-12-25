use allow_core::{AllowConfig, CargoAllowError, CargoAllowResult, Finding};
use std::path::Path;
use toml::Value;

use crate::converter_file_configs::{
    config_from_current_non_rust_findings, config_from_generated_rules,
};
use crate::io::legacy_table_at;
use crate::parsers::{parse_generated_rules, parse_non_rust_rules, parse_non_rust_rules_compat};
use crate::source_context::with_legacy_source;
use crate::types_source_entries::UnmappedNonRustField;

/// Load a non-Rust legacy allowlist for a *write* path.
///
/// #4817: this is reached by `migrate --repo-policy` through
/// `import_legacy_policy_dir` -> `load_lane_config`. It must keep #3508 and
/// refuse an entry carrying a field the canonical shape would drop.
pub fn load_non_rust_compat_config(
    path: impl AsRef<Path>,
    findings: &[Finding],
) -> CargoAllowResult<AllowConfig> {
    with_legacy_source(path, |path, text| {
        let table = non_rust_allowlist(path, text)?;
        let rules = parse_non_rust_rules(&table)?;
        config_from_current_non_rust_findings(&table, &rules, findings)
    })
}

/// Load a non-Rust legacy allowlist for a *read* path (`check --compat`,
/// `audit`).
///
/// Fields the parser does not map are tolerated so the lane can read a real
/// legacy file. Report producers should use [`load_non_rust_compat_read`]
/// to keep the unmapped fields from that same read.
pub fn load_non_rust_compat_config_relaxed(
    path: impl AsRef<Path>,
    findings: &[Finding],
) -> CargoAllowResult<AllowConfig> {
    load_non_rust_compat_read(path, findings).map(|read| read.config)
}

/// The configuration, unmapped field names and digest of one legacy read.
#[derive(Debug)]
pub struct CompatRead {
    pub config: AllowConfig,
    pub unmapped_fields: Vec<UnmappedNonRustField>,
    pub policy_digest: String,
}

/// Backward-compatible name for the non-Rust reader's result.
pub use CompatRead as NonRustCompatRead;

/// Read a non-Rust policy once for `check --compat` or `audit --compat`.
/// Unmapped fields belong to the source entries, even if none of their paths
/// appear in the current inventory.
pub fn load_non_rust_compat_read(
    path: impl AsRef<Path>,
    findings: &[Finding],
) -> CargoAllowResult<NonRustCompatRead> {
    with_legacy_source(path, |path, text| {
        let table = non_rust_allowlist(path, text)?;
        let (rules, unmapped_fields) = parse_non_rust_rules_compat(&table)?;
        Ok(NonRustCompatRead {
            config: config_from_current_non_rust_findings(&table, &rules, findings)?,
            unmapped_fields,
            policy_digest: allow_core::sha256_v1_bytes(text.as_bytes()),
        })
    })
}

/// The legacy non-Rust fields the compat read path could not map, keyed by
/// entry id.
///
/// #4817: the read path tolerates unmapped fields so it can read a real legacy
/// file, but it must not pretend those fields were understood. Callers that
/// want to surface them can read them here without changing the canonical
/// config shape.
pub fn non_rust_unmapped_fields(
    path: impl AsRef<Path>,
) -> CargoAllowResult<Vec<UnmappedNonRustField>> {
    with_legacy_source(path, |path, text| {
        let table = non_rust_allowlist(path, text)?;
        let (_rules, unmapped) = parse_non_rust_rules_compat(&table)?;
        Ok(unmapped)
    })
}

fn non_rust_allowlist(path: &Path, text: &str) -> CargoAllowResult<toml::Table> {
    let table = legacy_table_at(Some(path), text)?.unwrap_or_default();
    if table.get("policy").and_then(Value::as_str) != Some("non-rust-allowlist") {
        return Err(CargoAllowError::new(format!(
            "{} is not a non-rust-allowlist policy",
            path.display()
        )));
    }
    Ok(table)
}

pub fn load_generated_compat_config(path: impl AsRef<Path>) -> CargoAllowResult<AllowConfig> {
    with_legacy_source(path, |path, text| {
        let table = legacy_table_at(Some(path), text)?.unwrap_or_default();
        if table.get("policy").and_then(Value::as_str) != Some("generated-allowlist") {
            return Err(CargoAllowError::new(format!(
                "{} is not a generated-allowlist policy",
                path.display()
            )));
        }
        let rules = parse_generated_rules(&table)?;
        config_from_generated_rules(&table, &rules)
    })
}
