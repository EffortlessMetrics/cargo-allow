//! Process isolation for unit fixtures that invoke the inventory or CLI directly.

use crate::isolated_command::selection_variables;
use crate::repository_environment::{require_isolated_fixture_test, run_fixture_test};

/// Call before any fixture setup. A child command can clear its environment,
/// but an in-process reader inherits its test process. Re-run just the current
/// test under libtest when necessary, without changing a parallel test's inputs.
pub(crate) fn reran_isolated() -> bool {
    if !selection_variables().any(|key| std::env::var_os(key).is_some()) {
        return false;
    }
    // Libtest names the worker after the full test path. The child helper
    // verifies that this exact test actually ran and passed.
    let worker = std::thread::current();
    let name = worker.name().unwrap_or_default();
    assert!(
        name.contains("::"),
        "missing libtest fixture name: {name:?}"
    );
    let replay = run_fixture_test(name, |_| {});
    assert!(replay.is_ok(), "isolated fixture {name}: {replay:?}");
    true
}

#[test]
fn inventory_readers_use_the_index_populated_by_fixture_setup() -> Result<(), String> {
    for name in [
        "add::tests::cmd_add_update_writes_entry_into_live_policy",
        "prune::tests::cmd_prune_write_removes_only_stale_entries_from_policy_file",
        "root_cli_tests::tests::clap_leaves_check_mode_unset_when_not_provided",
        "workflow_security_lane_tests::workflow_security_lane_clean_run_is_clean",
        "why::why_tests::why_command_uses_the_retained_scoped_context",
        "why::why_tests::why_correct_case_target_still_loads_the_scoped_context",
        "world::tests::scoped_and_full_scans_agree_on_in_package_finding_identity",
        "world::tests::staged_world_rejects_worktree_derived_companion_families",
        // A redirected clean diff can exit the entire libtest process on a false regression.
        "diff::config_tests::cmd_diff_writes_receipt_for_clean_in_process_run",
        "changie_source_view::changie_source_view_tests::staged_view_reads_staged_bytes_not_worktree",
        "changie_source_view::changie_source_view_tests::committed_view_ignores_dirty_worktree_bytes",
    ] {
        require_isolated_fixture_test(name)?;
    }
    Ok(())
}

#[test]
fn hook_probes_and_in_process_writes_leave_the_callers_git_directory_alone() -> Result<(), String> {
    for name in [
        "hooks::tests::apply_and_remove_resolved_drive_the_fixture_repo_in_process",
        "hooks::tests::run_executes_the_verified_closed_command",
        "hooks::tests::repo_scoped_hooks_commands_ignore_cargo_allow_root",
    ] {
        require_isolated_fixture_test(name)?;
    }
    Ok(())
}

#[test]
fn serial_replay_accepts_git_output_and_rejects_a_stale_name() -> Result<(), String> {
    let replay = |name| {
        run_fixture_test(name, |command| {
            command.env("RUST_TEST_THREADS", "1");
        })
    };
    replay("why::why_tests::why_correct_case_target_still_loads_the_scoped_context")?;
    if replay("why::why_tests::missing_fixture").is_ok() {
        return Err("a filter matching zero tests counted as a pass".to_string());
    }
    Ok(())
}

#[test]
fn parity_fixtures_run_in_their_own_repositories() -> Result<(), String> {
    for name in [
        "extraction_repo_edit_runtime::tests::repo_edit_runtime_covers_current_policy_cases",
        "extraction_repo_edit_runtime_tests::repo_edit_authorities_are_parity_equivalent",
        "extraction_parity_command::tests::parity_command_emits_complete_repo_edit_runtime_evidence",
        "spec_system_workspace::tests::staged_graph_compilation_uses_one_candidate_for_spec_and_subject_inputs",
    ] {
        require_isolated_fixture_test(name)?;
    }
    Ok(())
}
