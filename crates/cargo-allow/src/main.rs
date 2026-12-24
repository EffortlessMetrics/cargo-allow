//! `cargo-allow` — source-tree exception ledger and policy scanner for
//! Rust repositories.
//!
//! This binary is the complete CLI product of the cargo-allow package: it
//! scans repository files without executing project code and checks the
//! findings against `policy/allow.toml`, the durable source-tree exception
//! ledger. Library crates in this workspace (allow-core, allow-policy,
//! allow-inventory, allow-files, allow-rust, allow-match, allow-report,
//! allow-diff, allow-policy-legacy) are internal implementation crates of
//! the same product; cargo-intent and cargo-proof are separate optional
//! sibling products and are not part of this CLI.
//!
//! cargo-allow 0.2 requires Rust 1.95. Increasing that minimum requires a
//! minor release and explicit notice. See the [support policy](https://github.com/EffortlessMetrics/cargo-allow/blob/main/SUPPORT.md)
//! for maintenance, platform evidence and private security reporting.

use std::process;

mod add;
mod adoption;
mod artifact_emit;
mod audit;
mod cadence;
mod capabilities;
mod check;
mod cli;
mod cli_types;
mod command_support;
mod companion;
mod compat;
mod completions;
mod core_command_migration;
mod core_command_router;
pub mod core_command_summary;
mod diff;
#[cfg(test)]
mod diff_json_test_support;
mod doctor;
mod error_report;
mod evidence_inventory;
mod evidence_render;
mod exit_code;
mod explain;
mod extraction_parity_command;
mod extraction_parity_runtime;
mod extraction_repo_edit_runtime;
#[cfg(test)]
mod extraction_repo_edit_runtime_tests;
mod federation_doctor;
mod federation_report;
mod hooks;
#[cfg(test)]
mod hooks_tests;
mod init;
mod intent_delegate;
mod intent_provider;
mod isolated_command;
mod kind_filter;
mod list;
mod migrate;
mod minimum_version_selection;
mod mutation_apply;
mod mutation_lock;
mod plan_bindings;
mod policy_config;
pub mod precommit_tool;
mod propose;
mod provider_contract;
mod prune;
mod redaction_disclosure;
mod reference;
mod refresh;
mod report_outputs;
#[cfg(test)]
mod report_outputs_tests;
mod reporting;
mod selector;
mod spec_precommit;
mod spec_system;
pub mod spec_system_graph_movement;
pub mod spec_system_parity_corpus;
mod spec_system_view;
pub mod spec_system_workspace;
pub mod spec_system_workspace_composition;
mod support_bundle;
mod vocabulary;
mod why;
mod worklist;
mod world;

pub(crate) use crate::command_support::*;

fn main() {
    if let Err(err) = cli::run() {
        error_report::report_cli_error(&err);
        // Clap usage errors exit 2 before reaching here. Structured
        // `CargoAllowErrorKind::Usage` errors use the same exit code via
        // `exit_code::exit_code_for_error`. Policy-gate failures in check/diff
        // still call `process::exit(1)` directly in their handlers.
        process::exit(exit_code::exit_code_for_error(&err));
    }
}

#[cfg(test)]
mod adoption_tests;
#[cfg(test)]
mod artifact_command_contract_tests;
#[cfg(test)]
mod artifact_contract_samples;
#[cfg(test)]
mod artifact_contract_support;
#[cfg(test)]
mod artifact_contract_support_tests;
#[cfg(test)]
mod artifact_contract_tests;
#[cfg(test)]
mod artifact_sample_schema_patterns;
#[cfg(test)]
mod artifact_sample_schema_support;
#[cfg(test)]
mod artifact_schema_add_tests;
#[cfg(test)]
mod artifact_schema_diff_tests;
#[cfg(test)]
mod artifact_schema_doctor_tests;
#[cfg(test)]
mod artifact_schema_evidence_reference_tests;
#[cfg(test)]
mod artifact_schema_expectations;
#[cfg(test)]
mod artifact_schema_explain_tests;
#[cfg(test)]
mod artifact_schema_identity_tests;
#[cfg(test)]
mod artifact_schema_index_tests;
#[cfg(test)]
mod artifact_schema_list_tests;
#[cfg(test)]
mod artifact_schema_migrate_tests;
#[cfg(test)]
mod artifact_schema_policy_metadata_tests;
#[cfg(test)]
mod artifact_schema_propose_tests;
#[cfg(test)]
mod artifact_schema_prune_tests;
#[cfg(test)]
mod artifact_schema_receipt_tests;
#[cfg(test)]
mod artifact_schema_refresh_tests;
#[cfg(test)]
mod artifact_schema_report_diff_identity_tests;
#[cfg(test)]
mod artifact_schema_report_diff_policy_detail_tests;
#[cfg(test)]
mod artifact_schema_report_diff_tests;
#[cfg(test)]
mod artifact_schema_report_tests;
#[cfg(test)]
mod artifact_schema_selector_lifecycle_tests;
#[cfg(test)]
mod artifact_schema_shared_fragment_tests;
#[cfg(test)]
mod artifact_schema_shared_tests;
#[cfg(test)]
mod artifact_schema_source_location_tests;
#[cfg(test)]
mod artifact_schema_spec_system_tests;
#[cfg(test)]
mod artifact_schema_strictness_tests;
#[cfg(test)]
mod artifact_schema_summary_tests;
#[cfg(test)]
mod artifact_schema_support;
#[cfg(test)]
mod artifact_schema_why_tests;
#[cfg(test)]
mod artifact_schema_worklist_tests;
#[cfg(test)]
mod artifact_top_level_contract_tests;
#[cfg(test)]
mod cargo_proof_parity_tests;
mod changie;

#[path = "changie_source_view.rs"]
mod changie_source_view;

#[cfg(test)]
#[path = "changie_compat_matrix_tests.rs"]
mod changie_compat_matrix_tests;

#[cfg(test)]
#[path = "allow_files_changie_admission_tests.rs"]
mod allow_files_changie_admission_tests;
#[cfg(test)]
mod campaign_issue_closeout_workflow_tests;
#[cfg(test)]
mod campaign_membership_projection_tests;
#[cfg(test)]
mod candidate_preparation_plan_tests;
#[cfg(test)]
mod ci_cache_fallback_parity_tests;
#[cfg(test)]
mod ci_cache_trust_boundary_tests;
#[cfg(test)]
#[path = "ci_lane_topology_tests.rs"]
mod ci_lane_topology_tests;
#[cfg(test)]
mod ci_linux_cache_contract_tests;
#[cfg(test)]
mod ci_performance_receipt_tests;
#[cfg(test)]
mod ci_pregate_result_tests;
#[cfg(test)]
mod ci_pregate_workflow_tests;
#[cfg(test)]
mod compat_companion_tests;
#[cfg(test)]
mod compat_dependency_tests;
#[cfg(test)]
mod compat_integration_tests;
#[cfg(test)]
mod compat_panic_integration_tests;
#[cfg(test)]
mod compat_test_support;
#[cfg(test)]
mod dependency_graph_delta_tests;
#[cfg(test)]
mod effortless_repo_edit_parity_tests;
#[cfg(test)]
mod effortless_repo_snapshot_parity_tests;
#[cfg(test)]
mod effortless_rust_source_index_parity_tests;
#[cfg(test)]
mod evidence_sufficiency_gate_tests;
#[cfg(test)]
mod extraction_shim_registry_tests;
#[cfg(test)]
mod intent_edit_parity_tests;
#[cfg(test)]
mod intent_engine_parity_tests;
#[cfg(test)]
mod intent_model_parity_tests;
#[cfg(test)]
mod intent_protocol_parity_tests;
#[cfg(test)]
mod minimum_direct_version_contract_tests;
#[cfg(test)]
mod minimum_direct_version_drift_tests;
#[cfg(test)]
mod minimum_direct_version_fixtures_tests;
#[cfg(test)]
mod minimum_direct_version_products_tests;
#[cfg(test)]
mod repository_release_controls_tests;
#[cfg(test)]
mod review_disposition_contract_tests;
#[cfg(test)]
mod review_disposition_currentness_tests;
#[cfg(test)]
mod review_packet_compiler_parity_tests;
#[cfg(test)]
mod review_readiness_check_tests;
#[cfg(test)]
mod review_readiness_events_tests;
#[cfg(test)]
mod review_readiness_transition_tests;
#[cfg(test)]
mod workflow_construction_aggregate_tests;
#[cfg(test)]
mod workflow_construction_inventory_tests;
#[cfg(test)]
mod workflow_security_fixtures_tests;
#[cfg(test)]
mod workflow_security_lane_tests;
#[cfg(test)]
mod workflow_syntax_lane_tests;
#[cfg(test)]
mod workspace_lint_drift_guard_tests;
#[cfg(test)]
mod workspace_lint_inheritance_tests;
#[cfg(test)]
mod workspace_lint_policy_tests;
#[cfg(test)]
mod workspace_lint_ratchets_tests;

#[cfg(test)]
#[path = "cli/discovery_tests.rs"]
mod cli_discovery_tests;
#[cfg(test)]
mod config_authority_denominator_tests;
#[cfg(test)]
mod fixture_test_support;
#[cfg(test)]
#[path = "package_topology_enforcement_tests.rs"]
mod package_topology_enforcement_tests;
#[cfg(test)]
mod product_crate_architecture_tests;
#[cfg(test)]
mod product_move_ledger_tests;
#[cfg(test)]
mod product_package_topology_tests;
#[cfg(test)]
mod proof_adapter_cargo_allow_parity_tests;
#[cfg(test)]
mod proof_adapter_command_parity_tests;
#[cfg(test)]
mod proof_adapter_hawk_parity_tests;
#[cfg(test)]
mod proof_adapter_ripr_parity_tests;
#[cfg(test)]
mod proof_engine_parity_tests;
#[cfg(test)]
mod proof_protocol_parity_tests;
#[cfg(test)]
mod proof_provider_api_parity_tests;
#[cfg(test)]
mod readme_tests;
#[cfg(test)]
#[path = "cli/release_freeze_command_tests.rs"]
mod release_freeze_command_tests;
#[cfg(test)]
mod release_identity_denominator_tests;
#[cfg(test)]
mod release_prep_tests;
#[cfg(test)]
mod report_config_tests;
#[cfg(test)]
#[path = "../tests/support/repository_environment.rs"]
mod repository_environment;
#[cfg(test)]
mod root_cli_compat_tests;
#[cfg(test)]
mod root_cli_tests;
#[cfg(test)]
mod spec_design_artifact_links_tests;
#[cfg(test)]
mod spec_system_profile_tests;

#[cfg(test)]
#[path = "no_new_marker_guard_tests.rs"]
mod no_new_marker_guard_tests;

#[cfg(test)]
#[path = "delegation_results.rs"]
mod delegation_results;

#[cfg(test)]
#[path = "feature_policy_guard_tests.rs"]
mod feature_policy_guard_tests;

#[cfg(test)]
#[path = "publish_order_validation_tests.rs"]
mod publish_order_validation_tests;

#[cfg(test)]
#[path = "removal_window_policy_tests.rs"]
mod removal_window_policy_tests;

#[cfg(test)]
#[path = "product_support_matrix_tests.rs"]
mod product_support_matrix_tests;

#[cfg(test)]
#[path = "governance_authority_guard_tests.rs"]
mod governance_authority_guard_tests;

#[cfg(test)]
#[path = "governance_adapter_window_tests.rs"]
mod governance_adapter_window_tests;

#[cfg(test)]
#[path = "governance_return_guard_tests.rs"]
mod governance_return_guard_tests;

#[cfg(test)]
#[path = "shared_crate_neutrality_tests.rs"]
mod shared_crate_neutrality_tests;

#[cfg(test)]
#[path = "scoped_text_rule_tests.rs"]
mod scoped_text_rule_tests;
