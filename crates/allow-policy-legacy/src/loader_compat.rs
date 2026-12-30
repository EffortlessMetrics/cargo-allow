pub use crate::loader_policy_compat::{
    load_dependency_surface_compat_config, load_executable_compat_config,
    load_network_compat_config, load_process_compat_config, load_workflow_compat_config,
};
pub use crate::loader_source_compat::{
    load_clippy_exceptions_compat_config, load_generated_compat_config,
    load_no_panic_allowlist_compat_config, load_no_panic_baseline_compat_config,
    load_non_rust_compat_config, load_non_rust_compat_config_relaxed,
    load_unsafe_allowlist_compat_config,
};

/// Load one explicitly selected dialect and bind its parsed configuration to
/// the bytes read. A later read of the path could see a different policy.
/// Only the read-only non-Rust adapter may tolerate unmapped fields.
pub fn load_compat_read(
    path: impl AsRef<std::path::Path>,
    lane: crate::CompatKind,
    findings: &[allow_core::Finding],
) -> allow_core::CargoAllowResult<crate::CompatRead> {
    use allow_core::{CargoAllowError, CargoAllowErrorKind};
    if lane == crate::CompatKind::NonRust {
        return crate::load_non_rust_compat_read(path, findings);
    }
    crate::source_context::with_legacy_source(path, |path, text| {
        let table = crate::io::legacy_table_at(Some(path), text)?.unwrap_or_default();
        let expected = crate::legacy_lane_descriptor(lane)
            .ok_or_else(|| CargoAllowError::new("missing legacy policy descriptor"))?
            .legacy_policy_key;
        let selected = if lane == crate::CompatKind::LintException {
            crate::parsers::is_clippy_exceptions_policy(&table)
        } else {
            table.get("policy").and_then(toml::Value::as_str) == Some(expected)
        };
        let mismatch = || {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::InvalidPolicy,
                format!("expected a {expected} policy in {}", path.display()),
            )
        };
        if !selected {
            return Err(mismatch());
        }
        let config = crate::loader_legacy_dispatch::config_from_legacy_table(&table)?
            .ok_or_else(mismatch)?;
        Ok(crate::CompatRead {
            config,
            unmapped_fields: Vec::new(),
            policy_digest: allow_core::sha256_v1_bytes(text.as_bytes()),
        })
    })
}
