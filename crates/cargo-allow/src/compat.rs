use allow_core::{
    AllowConfig, CargoAllowError, CargoAllowErrorKind, CargoAllowResult, Finding, FindingKind,
};
use allow_inventory::{InventoryOptions, InventorySource, inventory, resolve_source_tree_root};
use allow_policy_legacy::{CompatKind, CompatRead, legacy_lane_descriptor, load_compat_read};
use std::path::{Path, PathBuf};

#[path = "compat_paths.rs"]
mod compat_paths;
#[path = "compat_scan.rs"]
mod compat_scan;

use crate::{
    FamilyFilter, InventoryFacts, KindFilter, current_dir, is_clippy_compat_kind,
    is_dependency_surface_compat_kind, is_executable_compat_kind, is_network_compat_kind,
    is_no_panic_allowlist_compat_kind, is_panic_compat_kind, is_process_compat_kind,
    is_unsafe_compat_kind, is_workflow_compat_kind, parse_kind_filter,
};
use compat_paths::compat_policy_path;
use compat_scan::{scan_legacy_rust_compat, scan_non_rust_compat};

/// Whether a compat surface ignores `--include-untracked`.
///
/// The rust compat kinds, the dependency-surface kind, and the default
/// non-rust surface all scan the file inventory, so the flag is meaningful
/// there. The executable/workflow/generated surfaces read a fixed git or
/// `.gitattributes` source, and the process/network surfaces derive findings
/// from policy config, so the flag has no effect for them (#1948).
fn compat_kind_ignores_include_untracked(compat_kind: &str, parsed_filter: &KindFilter) -> bool {
    is_executable_compat_kind(compat_kind)
        || is_workflow_compat_kind(compat_kind)
        || is_process_compat_kind(compat_kind)
        || is_network_compat_kind(compat_kind)
        || parsed_filter.kind == FindingKind::GeneratedCode
}

/// Resolve the dialect once for both evaluation and the output collision
/// guard. A custom filename never changes the dialect selected by --kind.
fn compat_lane(kind: &str, parsed: FindingKind) -> Option<CompatKind> {
    Some(if is_no_panic_allowlist_compat_kind(kind) {
        CompatKind::NoPanicAllowlist
    } else if is_panic_compat_kind(kind) {
        CompatKind::PanicBaseline
    } else if is_clippy_compat_kind(kind) {
        CompatKind::LintException
    } else if is_unsafe_compat_kind(kind) {
        CompatKind::Unsafe
    } else if is_executable_compat_kind(kind) {
        CompatKind::Executable
    } else if is_workflow_compat_kind(kind) {
        CompatKind::Workflow
    } else if is_dependency_surface_compat_kind(kind) {
        CompatKind::DependencySurface
    } else if is_process_compat_kind(kind) {
        CompatKind::Process
    } else if is_network_compat_kind(kind) {
        CompatKind::Network
    } else if parsed == FindingKind::GeneratedCode {
        CompatKind::Generated
    } else if parsed == FindingKind::NonRustFile {
        CompatKind::NonRust
    } else {
        return None;
    })
}

fn lane_path(config: Option<&Path>, root: &Path, lane: CompatKind) -> Option<PathBuf> {
    let name = legacy_lane_descriptor(lane)?.legacy_filename;
    Some(compat_policy_path(config, root, &format!("policy/{name}")))
}

pub(crate) fn compat_selected_policy_path(
    config: Option<&Path>,
    root: &Path,
    kind_filter: Option<&str>,
) -> Option<PathBuf> {
    let kind = kind_filter
        .unwrap_or("non-rust")
        .trim()
        .to_ascii_lowercase();
    lane_path(
        config,
        root,
        compat_lane(&kind, parse_kind_filter(&kind).ok()?.kind)?,
    )
}

#[derive(Debug)]
pub(crate) struct CompatWorld {
    root: PathBuf,
    pub(crate) cfg: AllowConfig,
    pub(crate) findings: Vec<Finding>,
    pub(crate) inventory_facts: InventoryFacts,
    legacy_compatibility: Option<allow_report::LegacyCompatibility>,
}

impl CompatWorld {
    fn new(
        root: PathBuf,
        read: CompatRead,
        findings: Vec<Finding>,
        inventory_facts: InventoryFacts,
    ) -> Self {
        Self {
            root,
            cfg: read.config,
            findings,
            inventory_facts: inventory_facts.with_policy_digest(read.policy_digest),
            legacy_compatibility: allow_report::LegacyCompatibility::from_unmapped_fields(
                read.unmapped_fields
                    .into_iter()
                    .map(|row| (row.entry_id, row.field)),
            ),
        }
    }

    /// Keep read-only mapping diagnostics separate from policy evaluation.
    pub(crate) fn into_report_parts(
        self,
    ) -> (
        crate::world::CoreWorldContext,
        Option<allow_report::LegacyCompatibility>,
    ) {
        (
            crate::world::CoreWorldContext {
                root: self.root,
                cfg: self.cfg,
                findings: self.findings,
                inventory_facts: self.inventory_facts,
                federation: crate::world::default_federation_evaluation(),
            },
            self.legacy_compatibility,
        )
    }
}

pub(crate) fn load_compat_world(
    explicit_root: Option<&Path>,
    config: Option<&Path>,
    kind_filter: Option<&str>,
    include_untracked: bool,
) -> CargoAllowResult<CompatWorld> {
    // #4589: normalize once so every per-kind arm (and the collision
    // guard's helper) sees the same case-insensitive spelling the parser
    // accepts; the raw value previously leaked into the dispatch.
    let compat_kind = kind_filter
        .unwrap_or("non-rust")
        .trim()
        .to_ascii_lowercase();
    let parsed_filter = kind_filter
        .map(parse_kind_filter)
        .transpose()?
        .unwrap_or(KindFilter {
            kind: FindingKind::NonRustFile,
            family: FamilyFilter::Any,
        });
    // The executable/workflow/generated compat surfaces read a fixed git or
    // .gitattributes source, and the process/network surfaces derive findings
    // from policy config, so `--include-untracked` would be silently ignored.
    // Fail closed rather than accept a flag that does nothing (#1948).
    if include_untracked && compat_kind_ignores_include_untracked(&compat_kind, &parsed_filter) {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!(
                "--include-untracked has no effect for --compat --kind {compat_kind}: this compat surface scans a fixed source (git-tracked files, .gitattributes, or policy config), so untracked files are never inventoried; re-run without --include-untracked"
            ),
        ));
    }
    let cwd = current_dir()?;
    let root = resolve_source_tree_root(explicit_root, cwd)?;
    let Some(lane) = compat_lane(&compat_kind, parsed_filter.kind) else {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            "--compat currently supports only --kind non-rust, --kind generated, --kind panic, --kind no-panic-allowlist, --kind lint-exception, --kind unsafe, --kind executable, --kind workflow, --kind dependency-surface, --kind process, or --kind network",
        ));
    };
    let path = lane_path(config, &root, lane)
        .ok_or_else(|| CargoAllowError::new("missing legacy policy descriptor"))?;
    // Only the non-Rust adapter expands selectors against discovered files.
    let load = |files: &[Finding]| load_compat_read(&path, lane, files);
    let fallback = || InventoryFacts::source_only(InventorySource::FilesystemFallback);
    let (read, findings, facts) = match lane {
        CompatKind::NonRust => {
            let (findings, facts) = scan_non_rust_compat(&root, include_untracked)?;
            (load(&findings)?, findings, facts)
        }
        CompatKind::PanicBaseline
        | CompatKind::NoPanicAllowlist
        | CompatKind::LintException
        | CompatKind::Unsafe => {
            let read = load(&[])?;
            let (findings, facts) = scan_legacy_rust_compat(
                &root,
                &read.config,
                include_untracked,
                parsed_filter.kind,
            )?;
            (read, findings, facts)
        }
        CompatKind::Executable => (
            load(&[])?,
            allow_policy_legacy::executable_findings_from_git(&root)?,
            fallback(),
        ),
        CompatKind::Workflow => (
            load(&[])?,
            allow_policy_legacy::workflow_findings_from_files(&root)?,
            InventoryFacts::source_only(InventorySource::GitTracked),
        ),
        CompatKind::Generated => (
            load(&[])?,
            allow_policy_legacy::generated_findings_from_gitattributes(&root)?,
            fallback(),
        ),
        CompatKind::DependencySurface => {
            let read = load(&[])?;
            let inventory = inventory(
                &root,
                &InventoryOptions {
                    include_untracked,
                    ..InventoryOptions::default()
                },
            )?;
            let findings = allow_policy_legacy::dependency_surface_findings_from_paths(
                &inventory.files,
                &read.config,
            );
            (
                read,
                findings,
                InventoryFacts::scanned_inventory(&inventory),
            )
        }
        CompatKind::Process | CompatKind::Network => {
            let read = load(&[])?;
            let findings = if lane == CompatKind::Process {
                allow_policy_legacy::process_findings_from_config(&read.config)
            } else {
                allow_policy_legacy::network_findings_from_config(&read.config)
            };
            (read, findings, fallback())
        }
    };
    Ok(CompatWorld::new(root, read, findings, facts))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_compat_world_rejects_no_effect_include_untracked() {
        // #1948: compat surfaces that never inventory untracked files must
        // reject --include-untracked instead of silently ignoring it. The
        // rejection happens before any filesystem access, so no fixture repo is
        // needed.
        for kind in ["executable", "workflow", "process", "network", "generated"] {
            let err = load_compat_world(None, None, Some(kind), true)
                .expect_err("compat kind should reject a no-op --include-untracked");
            assert!(
                err.to_string()
                    .contains("--include-untracked has no effect"),
                "{kind}: unexpected error: {err}"
            );
        }
    }

    #[test]
    fn compat_kind_ignores_include_untracked_discriminates_surfaces() {
        let non_rust = KindFilter {
            kind: FindingKind::NonRustFile,
            family: FamilyFilter::Any,
        };
        let generated = KindFilter {
            kind: FindingKind::GeneratedCode,
            family: FamilyFilter::Any,
        };
        // Fixed-source / config-only surfaces ignore the flag.
        assert!(compat_kind_ignores_include_untracked(
            "executable",
            &non_rust
        ));
        assert!(compat_kind_ignores_include_untracked("workflow", &non_rust));
        assert!(compat_kind_ignores_include_untracked("process", &non_rust));
        assert!(compat_kind_ignores_include_untracked("network", &non_rust));
        assert!(compat_kind_ignores_include_untracked(
            "generated",
            &generated
        ));
        // Inventory-scanning surfaces honor it.
        assert!(!compat_kind_ignores_include_untracked(
            "non-rust", &non_rust
        ));
        assert!(!compat_kind_ignores_include_untracked("unsafe", &non_rust));
        assert!(!compat_kind_ignores_include_untracked(
            "dependency-surface",
            &non_rust
        ));
    }
}

#[cfg(test)]
#[path = "compat_selected_policy_path_tests.rs"]
mod compat_selected_policy_path_tests;
