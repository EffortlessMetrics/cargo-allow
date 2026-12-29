//! Process isolation for unit fixtures that invoke the inventory or CLI directly.

use crate::isolated_command::selection_variables;
use crate::repository_environment::{Canary, require_isolated_fixture_test, run_fixture_test};
use std::fs;
use std::io;
use std::sync::Barrier;
use std::sync::atomic::AtomicUsize;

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

#[test]
fn concurrent_canaries_keep_separate_owners_and_cleanup() -> io::Result<()> {
    let parent = Canary::new()?;
    let prior = Canary::reserve(parent.path(), &AtomicUsize::new(0))?;
    let marker = prior.path().join("owner");
    fs::write(&marker, b"prior")?;

    // Both contenders start at the occupied name and compete for the next one.
    let start = Barrier::new(2);
    let reserve = || {
        start.wait();
        Canary::reserve(parent.path(), &AtomicUsize::new(0))
    };
    let (left, right) = std::thread::scope(|scope| {
        let peer = scope.spawn(reserve);
        let here = reserve();
        let there = peer
            .join()
            .map_err(|_| io::Error::other("canary worker panicked"))?;
        Ok::<_, io::Error>((here?, there?))
    })?;
    let a = left.path().to_owned();
    let b = right.path().to_owned();
    if a == b || a == prior.path() || b == prior.path() {
        return Err(io::Error::other("canaries shared an occupied path"));
    }
    fs::write(a.join("owner"), b"left")?;
    fs::write(b.join("owner"), b"right")?;
    drop(left);
    if a.try_exists()? || fs::read(b.join("owner"))? != b"right" {
        return Err(io::Error::other(
            "first cleanup must remove only its own directory",
        ));
    }
    drop(right);
    if b.try_exists()? || fs::read(marker)? != b"prior" {
        return Err(io::Error::other(
            "second cleanup must preserve the prior owner",
        ));
    }
    Ok(())
}

#[test]
fn canaries_skip_files_and_propagate_other_io_errors_immediately() -> io::Result<()> {
    let parent = Canary::new()?;
    let first = Canary::reserve(parent.path(), &AtomicUsize::new(0))?;
    let file = first.path().to_owned();
    drop(first);
    fs::write(&file, b"occupied")?;
    let sequence = AtomicUsize::new(0);
    let fresh = Canary::reserve(parent.path(), &sequence)?;
    if sequence.into_inner() != 2 || fresh.path() == file || !fresh.path().is_dir() {
        return Err(io::Error::other(
            "file collision must select the next directory",
        ));
    }
    drop(fresh);

    let blocked = AtomicUsize::new(0);
    let Err(expected) = fs::create_dir(file.join("child")) else {
        return Err(io::Error::other("expected a non-directory parent"));
    };
    let Err(error) = Canary::reserve(&file, &blocked) else {
        return Err(io::Error::other("claimed a directory under a file"));
    };
    if blocked.into_inner() != 1 || error.raw_os_error() != expected.raw_os_error() {
        return Err(io::Error::other(
            "a non-collision error was retried or replaced",
        ));
    }
    if fs::read(file)? != b"occupied" {
        return Err(io::Error::other("allocation changed the existing file"));
    }
    Ok(())
}

#[test]
fn canary_exhaustion_leaves_every_occupied_directory_intact() -> io::Result<()> {
    let parent = Canary::new()?;
    let sequence = AtomicUsize::new(0);
    let mut owners = Vec::new();
    for _ in 0..Canary::ATTEMPTS {
        let owner = Canary::reserve(parent.path(), &sequence)?;
        fs::write(owner.path().join("owner"), b"held")?;
        owners.push(owner);
    }
    let retry = AtomicUsize::new(0);
    let Err(error) = Canary::reserve(parent.path(), &retry) else {
        return Err(io::Error::other("allocation exceeded its collision budget"));
    };
    if error.kind() != io::ErrorKind::AlreadyExists || retry.into_inner() != Canary::ATTEMPTS {
        return Err(io::Error::other("unexpected canary exhaustion result"));
    }
    for owner in owners {
        if fs::read(owner.path().join("owner"))? != b"held" {
            return Err(io::Error::other("exhaustion changed an existing owner"));
        }
    }
    Ok(())
}
