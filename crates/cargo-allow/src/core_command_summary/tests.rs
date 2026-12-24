use allow_core::{CargoAllowError, CargoAllowErrorKind, MatchStatus};
use effortless_repo_protocol::{ClaimBoundaryV1, CompletenessV1, CurrentnessV1, ResultClassV1};

use super::*;

fn ensure(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

fn base_input(operation: &str) -> CoreCommandSummaryInputV1 {
    CoreCommandSummaryInputV1 {
        tool_version: "0.2.0".to_string(),
        operation: operation.to_string(),
        mode: None,
        profile: None,
        subject: CoreSourceSubjectV1::worktree("repo:test", "repo:test:worktree"),
        result_class: ResultClassV1::Completed,
        posture: CoreCommandPostureV1::Satisfied,
        completeness: CompletenessV1::Complete,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: "test.complete".to_string(),
            message: "operation completed".to_string(),
        },
        primary_action: None,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: CoreCommandEffectsV1::read_only(vec![
            "does not execute repository code".to_string(),
        ]),
        next_proof: None,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new("source syntax only"),
    }
}

fn adoption_plan() -> allow_report::CoreAdoptionPlanV1 {
    allow_report::CoreAdoptionPlanV1 {
        schema_id: allow_report::CORE_ADOPTION_PLAN_SCHEMA_ID.to_string(),
        schema_version: allow_report::CORE_ADOPTION_PLAN_SCHEMA_VERSION,
        tool_version: "0.2.0".to_string(),
        repository_identity: "repo:test".to_string(),
        selected_root: "<repository-root>".to_string(),
        channel: "candidate".to_string(),
        executable_identity: "sha256:test".to_string(),
        inventory: allow_report::AdoptionInventoryFacts {
            mode: allow_report::InventoryMode::GitTracked,
            completeness: allow_report::InventoryCompleteness::Complete,
            limitations: Vec::new(),
        },
        policy: allow_report::AdoptionPolicyFacts {
            state: allow_report::PolicyState::Absent,
            path: None,
            schema_version: None,
            digest: None,
            total_findings: 2,
            new_unreceipted_findings: 0,
            stale_entries: 0,
            location_drift_entries: 0,
            broken_evidence_entries: 0,
            review_due_entries: 0,
            expired_entries: 0,
            occurrence_headroom_entries: 0,
            mirror_divergence: false,
        },
        bootstrap_disposition: allow_report::BootstrapDisposition::FindingsNoPolicy,
        primary_action: allow_report::AdoptionAction {
            kind: allow_report::AdoptionActionKind::PreviewPropose,
            argv: strings(&["cargo-allow", "propose"]),
            reason: "preview before retaining debt".to_string(),
            write_posture: allow_report::WritePosture::PreviewOnly,
            expected_result: "candidate entries are reviewable".to_string(),
        },
        follow_up_actions: vec![allow_report::AdoptionAction {
            kind: allow_report::AdoptionActionKind::RunNoNewCheck,
            argv: strings(&["cargo-allow", "check", "--mode", "no-new"]),
            reason: "verify the selected policy".to_string(),
            write_posture: allow_report::WritePosture::ReadOnly,
            expected_result: "the full source-tree posture is evaluated".to_string(),
        }],
        may_write_paths: Vec::new(),
        explicit_non_effects: vec!["does not write policy".to_string()],
        expected_result_markers: vec!["preview".to_string()],
        ci_example_path: "docs/how-to/adopt-cargo-allow.md".to_string(),
        rollback_guide_path: "docs/how-to/rollback-cargo-allow-adoption.md".to_string(),
        limitations: vec!["source syntax only".to_string()],
        claim_boundary: "adoption recommendation only".to_string(),
    }
}

#[test]
fn completed_summary_rejects_partial_coverage() -> Result<(), String> {
    let mut input = base_input("check");
    input.completeness = CompletenessV1::Partial;
    match build_core_command_summary(input) {
        Ok(_) => Err("partial coverage must not build as completed".to_string()),
        Err(error) => ensure(
            error.contains("complete coverage"),
            format!("unexpected validation error: {error}"),
        ),
    }
}

#[test]
fn core_command_summary_init_distinguishes_preview_and_live_write() -> Result<(), String> {
    let scope = CommandScope {
        root: std::path::Path::new("F:/fixture-root"),
        config: Some(std::path::Path::new("policy/allow.toml")),
        include_untracked: false,
    };
    let preview = core_command_summary_from_init(InitSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:init:policy/allow.toml".to_string(),
        scope,
        strict: false,
        config_path: "policy/allow.toml".to_string(),
        dry_run: true,
        force: true,
        path_existed: true,
    })?;
    ensure(
        preview.posture == CoreCommandPostureV1::Advisory
            && !preview.operation_effects.writes_repository
            && preview.primary_action.as_ref().is_some_and(|action| {
                action.write_posture == CoreCommandWritePostureV1::LiveMutation
                    && action.may_write_paths == vec!["policy/allow.toml"]
                    && action.args
                        == vec![
                            "init",
                            "--force",
                            "--config",
                            "policy/allow.toml",
                            "--root",
                            "F:/fixture-root",
                        ]
            }),
        "init preview must be advisory and keep the possible write explicit",
    )?;

    let applied = core_command_summary_from_init(InitSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:init:policy/allow.toml".to_string(),
        scope,
        strict: false,
        config_path: "policy/allow.toml".to_string(),
        dry_run: false,
        force: false,
        path_existed: false,
    })?;
    ensure(
        applied.operation_effects.writes_repository
            && applied.operation_effects.write_paths == vec!["policy/allow.toml"]
            && applied.primary_action.as_ref().is_some_and(|action| {
                action.args
                    == vec![
                        "check",
                        "--mode",
                        "no-new",
                        "--config",
                        "policy/allow.toml",
                        "--root",
                        "F:/fixture-root",
                    ]
            }),
        "init apply must name the written path and enforcing follow-up",
    )
}

#[test]
fn core_command_summary_propose_distinguishes_candidate_output_and_write() -> Result<(), String> {
    let stdout_candidate = core_command_summary_from_propose(ProposeSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:propose:stdout".to_string(),
        root: std::path::Path::new("F:/fixture-root"),
        include_untracked: false,
        write_path: None,
        force: false,
        completeness: CompletenessV1::Complete,
        proposed_entries: 2,
        unsafe_proposed_entries: 1,
        truncated_new_findings: 0,
        unreceiptable_new_findings: 0,
    })?;
    ensure(
        stdout_candidate.posture == CoreCommandPostureV1::Advisory
            && !stdout_candidate.operation_effects.writes_repository
            && stdout_candidate
                .primary_action
                .as_ref()
                .is_some_and(|action| {
                    action.write_posture == CoreCommandWritePostureV1::ReadOnly
                        && action.title.contains("Review")
                })
            && stdout_candidate.next_proof.is_none(),
        "stdout proposal must remain candidate-only and require review",
    )?;

    let written_candidate = core_command_summary_from_propose(ProposeSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:propose:policy/allow.proposed.toml".to_string(),
        root: std::path::Path::new("F:/fixture-root"),
        include_untracked: false,
        write_path: Some("policy/allow.proposed.toml".to_string()),
        force: true,
        completeness: CompletenessV1::Complete,
        proposed_entries: 1,
        unsafe_proposed_entries: 0,
        truncated_new_findings: 1,
        unreceiptable_new_findings: 0,
    })?;
    ensure(
        written_candidate.operation_effects.writes_repository
            && written_candidate.operation_effects.write_paths
                == vec!["policy/allow.proposed.toml"]
            && written_candidate.next_proof.as_ref().is_some_and(|action| {
                action.args
                    == vec![
                        "check",
                        "--mode",
                        "no-new",
                        "--config",
                        "policy/allow.proposed.toml",
                        "--root",
                        "F:/fixture-root",
                    ]
            }),
        "written proposal must name its target and targeted proof",
    )
}

fn retained_policy(root: &'static str, path: &'static str) -> CommandScope<'static> {
    CommandScope {
        root: std::path::Path::new(root),
        config: Some(std::path::Path::new(path)),
        include_untracked: false,
    }
}

#[test]
fn core_command_summary_add_distinguishes_preview_candidate_and_live_entry() -> Result<(), String> {
    let candidate = core_command_summary_from_add(AddSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:add:policy/allow.proposed.toml".to_string(),
        selection: retained_policy("F:/fixture-root", "policy/allow.proposed.toml"),
        write_path: Some("policy/allow.proposed.toml".to_string()),
        live_update: false,
        candidate_write: true,
        dry_run: false,
        completeness: CompletenessV1::Complete,
        entry_id: "allow-0001".to_string(),
        kind: "panic".to_string(),
        scope: "src/lib.rs:1".to_string(),
    })?;
    ensure(
        candidate.posture == CoreCommandPostureV1::Advisory
            && candidate.operation_effects.writes_repository
            && candidate.operation_effects.write_paths == vec!["policy/allow.proposed.toml"]
            && candidate.next_proof.is_some(),
        "candidate add must remain advisory and name its written policy target",
    )?;

    let live = core_command_summary_from_add(AddSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:add:policy/allow.toml".to_string(),
        selection: CommandScope::for_test(std::path::Path::new("F:/fixture-root")),
        write_path: Some("policy/allow.toml".to_string()),
        live_update: true,
        candidate_write: false,
        dry_run: false,
        completeness: CompletenessV1::Complete,
        entry_id: "allow-0001".to_string(),
        kind: "panic".to_string(),
        scope: "src/lib.rs:1".to_string(),
    })?;
    ensure(
        live.posture == CoreCommandPostureV1::Satisfied
            && live.operation_effects.writes_repository
            && live.primary_action.as_ref().is_some_and(|action| {
                action.args == vec!["explain", "allow-0001", "--root", "F:/fixture-root"]
            })
            && live.next_proof.as_ref().is_some_and(|action| {
                action.args == vec!["check", "--mode", "no-new", "--root", "F:/fixture-root"]
            }),
        "live add must separate targeted entry inspection from full proof",
    )
}

#[test]
fn core_command_summary_add_from_plan_separates_targeted_and_full_proof() -> Result<(), String> {
    let summary = core_command_summary_from_add_plan(AddPlanSummaryFactsV1 {
        repository_identity: "sha256:v1:repo".to_string(),
        portable_identity: "worktree:add-from-plan:policy/allow.toml".to_string(),
        policy_path: "policy/allow.toml".to_string(),
        added_allow_id: "allow-0001".to_string(),
        targeted_recheck: "matched".to_string(),
        full_check_argv: strings(&[
            "check",
            "--mode",
            "no-new",
            "--root",
            "<root>",
            "--config",
            "policy/allow.toml",
        ]),
        completeness: CompletenessV1::Complete,
    })?;
    ensure(
        summary.operation == "add_from_plan"
            && summary.posture == CoreCommandPostureV1::Satisfied
            && summary.operation_effects.writes_repository
            && summary.operation_effects.write_paths == vec!["policy/allow.toml"]
            && summary.next_proof.as_ref().is_some_and(|action| {
                action.args
                    == strings(&[
                        "check",
                        "--mode",
                        "no-new",
                        "--root",
                        "<root>",
                        "--config",
                        "policy/allow.toml",
                    ])
            }),
        "add-from-plan must retain the exact full-check argv after targeted confirmation",
    )
}

#[test]
fn core_command_summary_refresh_separates_preview_and_live_write() -> Result<(), String> {
    let preview = core_command_summary_from_refresh(RefreshSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:refresh:policy/allow.toml:allow-0001".to_string(),
        selection: retained_policy("F:/fixture-root", "policy/allow.toml"),
        policy_path: "policy/allow.toml".to_string(),
        allow_id: "allow-0001".to_string(),
        write_requested: false,
        dry_run: true,
        completeness: CompletenessV1::Complete,
    })?;
    ensure(
        preview.posture == CoreCommandPostureV1::Advisory
            && !preview.operation_effects.writes_repository
            && preview.primary_action.as_ref().is_some_and(|action| {
                action.args
                    == strings(&[
                        "refresh",
                        "--allow-id",
                        "allow-0001",
                        "--write",
                        "--config",
                        "policy/allow.toml",
                        "--root",
                        "F:/fixture-root",
                    ])
            }),
        "refresh preview must remain advisory and name the live write target",
    )?;
    let live = core_command_summary_from_refresh(RefreshSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:refresh:policy/allow.toml:allow-0001".to_string(),
        selection: retained_policy("F:/fixture-root", "policy/allow.toml"),
        policy_path: "policy/allow.toml".to_string(),
        allow_id: "allow-0001".to_string(),
        write_requested: true,
        dry_run: false,
        completeness: CompletenessV1::Complete,
    })?;
    ensure(
        live.posture == CoreCommandPostureV1::Satisfied
            && live.operation_effects.writes_repository
            && live.operation_effects.write_paths == vec!["policy/allow.toml"]
            && live.next_proof.as_ref().is_some_and(|action| {
                action.args
                    == strings(&[
                        "check",
                        "--mode",
                        "no-new",
                        "--config",
                        "policy/allow.toml",
                        "--root",
                        "F:/fixture-root",
                    ])
            }),
        "live refresh must name its policy write and full proof",
    )
}

#[test]
fn core_command_summary_prune_distinguishes_preview_write_and_noop() -> Result<(), String> {
    let preview = core_command_summary_from_prune(PruneSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:prune:policy/allow.toml:1".to_string(),
        selection: retained_policy("F:/fixture-root", "policy/allow.toml"),
        policy_path: "policy/allow.toml".to_string(),
        candidate_count: 1,
        allow_id: None,
        write_requested: false,
        dry_run: true,
        completeness: CompletenessV1::Complete,
    })?;
    ensure(
        preview.posture == CoreCommandPostureV1::Advisory
            && !preview.operation_effects.writes_repository
            && preview.primary_action.as_ref().is_some_and(|action| {
                action.args
                    == strings(&[
                        "prune",
                        "--stale",
                        "--write",
                        "--config",
                        "policy/allow.toml",
                        "--root",
                        "F:/fixture-root",
                    ])
            }),
        "prune preview must remain advisory and name the live write target",
    )?;
    let live = core_command_summary_from_prune(PruneSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:prune:policy/allow.toml:1".to_string(),
        selection: retained_policy("F:/fixture-root", "policy/allow.toml"),
        policy_path: "policy/allow.toml".to_string(),
        candidate_count: 1,
        allow_id: None,
        write_requested: true,
        dry_run: false,
        completeness: CompletenessV1::Complete,
    })?;
    ensure(
        live.posture == CoreCommandPostureV1::Satisfied
            && live.operation_effects.writes_repository
            && live.next_proof.as_ref().is_some_and(|action| {
                action.args
                    == strings(&[
                        "check",
                        "--mode",
                        "no-new",
                        "--config",
                        "policy/allow.toml",
                        "--root",
                        "F:/fixture-root",
                    ])
            }),
        "prune write must name its policy mutation and full proof",
    )?;
    let noop = core_command_summary_from_prune(PruneSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:prune:policy/allow.toml:0".to_string(),
        selection: retained_policy("F:/fixture-root", "policy/allow.toml"),
        policy_path: "policy/allow.toml".to_string(),
        candidate_count: 0,
        allow_id: None,
        write_requested: true,
        dry_run: false,
        completeness: CompletenessV1::Complete,
    })?;
    ensure(
        noop.posture == CoreCommandPostureV1::Satisfied
            && !noop.operation_effects.writes_repository
            && noop.next_proof.is_none(),
        "prune with no candidates must report a satisfied no-op",
    )
}

#[test]
fn core_command_summary_migrate_distinguishes_candidate_and_update() -> Result<(), String> {
    let candidate = core_command_summary_from_migrate(MigrateSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:migrate:policy/allow.toml".to_string(),
        selection: retained_policy("/repo", "policy/allow.toml"),
        output_path: "policy/allow.toml".to_string(),
        input_path: "legacy/allow.toml".to_string(),
        entry_count: 2,
        update: false,
        force: false,
        complete_inventory: true,
    })?;
    ensure(
        candidate.mode.as_deref() == Some("candidate")
            && candidate.posture == CoreCommandPostureV1::Advisory
            && candidate.primary_action.as_ref().is_some_and(|action| {
                action.args
                    == strings(&["list", "--config", "policy/allow.toml", "--root", "/repo"])
            })
            && candidate.next_proof.is_none(),
        "migrate candidate must remain advisory and reviewable",
    )?;
    let update = core_command_summary_from_migrate(MigrateSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:migrate:policy/allow.toml".to_string(),
        selection: retained_policy("/repo", "policy/allow.toml"),
        output_path: "policy/allow.toml".to_string(),
        input_path: "legacy/allow.toml".to_string(),
        entry_count: 2,
        update: true,
        force: false,
        complete_inventory: true,
    })?;
    ensure(
        update.mode.as_deref() == Some("update")
            && update.posture == CoreCommandPostureV1::Satisfied
            && update.operation_effects.writes_repository
            && update.next_proof.as_ref().is_some_and(|action| {
                action.args
                    == strings(&[
                        "check",
                        "--mode",
                        "no-new",
                        "--config",
                        "policy/allow.toml",
                        "--root",
                        "/repo",
                    ])
            }),
        "migrate update must name its write and full proof",
    )
}

#[test]
fn core_command_summary_migrate_blocks_on_partial_inventory() -> Result<(), String> {
    let summary = core_command_summary_from_migrate(MigrateSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:migrate:policy/allow.toml".to_string(),
        selection: retained_policy("/repo", "policy/allow.toml"),
        output_path: "policy/allow.toml".to_string(),
        input_path: "legacy/allow.toml".to_string(),
        entry_count: 2,
        update: true,
        force: false,
        complete_inventory: false,
    })?;
    ensure(
        summary.result_class == ResultClassV1::PartialData
            && summary.posture == CoreCommandPostureV1::Blocking
            && summary.next_proof.is_none(),
        "partial migrate inventory must block and avoid a clean-proof claim",
    )
}

#[test]
fn core_command_summary_migrate_omits_external_output_from_portable_actions() -> Result<(), String>
{
    let summary = core_command_summary_from_migrate(MigrateSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "worktree:migrate:external-output".to_string(),
        selection: CommandScope::for_test(std::path::Path::new("C:/repo")),
        output_path: "external-output".to_string(),
        input_path: "legacy/allow.toml".to_string(),
        entry_count: 2,
        update: true,
        force: false,
        complete_inventory: true,
    })?;
    ensure(
        summary.primary_action.is_none()
            && summary.next_proof.is_none()
            && !summary.operation_effects.writes_repository
            && summary.operation_effects.write_paths.is_empty(),
        "external migrate output must not claim portable repository actions",
    )
}

#[test]
fn diff_summary_distinguishes_note_failures_from_current_findings() -> Result<(), String> {
    use std::path::Path;

    let mut facts = DiffSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "diff:base:current-worktree".to_string(),
        root_path: Path::new("F:/fixture-root"),
        selection: DiffSelection {
            config: Some(Path::new("custom policy.toml")),
            kind: Some("panic"),
            include_untracked: true,
            revisions_dir: Some(Path::new(".allow/revisions")),
            missing_change_notes: 2,
        },
        base: "base".to_string(),
        head: None,
        result_class: ResultClassV1::Completed,
        completeness: CompletenessV1::Complete,
        currentness: CurrentnessV1::Current,
        current_failures: 1,
        failed: true,
    };
    let mixed = core_command_summary_from_diff(facts.clone())?;
    ensure(
        mixed.reason.message.contains("2 policy changes")
            && mixed.reason.message.contains("1 current failure")
            && mixed
                .primary_action
                .is_some_and(|action| action.args.iter().any(|arg| arg == "--require-change-note")),
        "the note count cannot erase current failures or the default note check",
    )?;
    facts.current_failures = 3;
    let multiple = core_command_summary_from_diff(facts.clone())?;
    ensure(
        multiple.reason.message.contains("2 policy changes")
            && multiple
                .reason
                .message
                .contains("3 current failures remain"),
        "separate note obligations from multiple current failures",
    )?;

    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let mut local = facts.clone();
        local.selection.revisions_dir = Some(Path::new(std::ffi::OsStr::from_bytes(b"notes-\xff")));
        let summary = core_command_summary_from_diff(local)?;
        ensure(
            summary
                .primary_action
                .is_some_and(|action| action.program.is_none() && action.args.is_empty()),
            "a lossy path must not produce a replay for a different directory",
        )?;
    }

    facts.current_failures = 0;
    facts.selection.missing_change_notes = 0;
    facts.selection.revisions_dir = None;
    let policy = core_command_summary_from_diff(facts.clone())?;
    ensure(
        policy.reason.message.contains("policy changes")
            && !policy.reason.message.contains("0 finding"),
        "a policy-only failure must name the blocker",
    )?;
    facts.failed = false;
    let passed = core_command_summary_from_diff(facts)?;
    ensure(
        passed.next_proof.is_some_and(|action| {
            action.args
                == strings(&[
                    "check",
                    "--mode",
                    "no-new",
                    "--config=custom policy.toml",
                    "--include-untracked",
                    "--root",
                    "F:/fixture-root",
                ])
        }),
        "the separate worktree gate must use the selected policy and cover all kinds",
    )
}

#[test]
fn core_command_summary_diff_preserves_revision_and_completeness_posture() -> Result<(), String> {
    let complete = core_command_summary_from_diff(DiffSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "diff:base:head".to_string(),
        root_path: std::path::Path::new("F:/fixture-root"),
        selection: DiffSelection::default(),
        base: "base".to_string(),
        head: Some("head".to_string()),
        result_class: ResultClassV1::Completed,
        completeness: CompletenessV1::Complete,
        currentness: CurrentnessV1::Current,
        current_failures: 0,
        failed: false,
    })?;
    ensure(
        complete.subject.base.as_deref() == Some("base")
            && complete.subject.head.as_deref() == Some("head"),
        "diff summary must retain the exact revision pair",
    )?;
    ensure(
        complete.next_proof.is_some(),
        "a complete diff must name the enforcing follow-up proof",
    )?;

    let partial = core_command_summary_from_diff(DiffSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "diff:base:current-worktree".to_string(),
        root_path: std::path::Path::new("F:/fixture-root"),
        selection: DiffSelection::default(),
        base: "base".to_string(),
        head: None,
        result_class: ResultClassV1::PartialData,
        completeness: CompletenessV1::Partial,
        currentness: CurrentnessV1::PartialOrUnavailable,
        current_failures: 1,
        failed: true,
    })?;
    ensure(
        partial.posture == CoreCommandPostureV1::Blocking
            && partial.primary_action.is_some()
            && partial.next_proof.is_none(),
        "partial diff must block and avoid a clean-proof claim",
    )?;
    let scanner_action = partial
        .primary_action
        .as_ref()
        .ok_or_else(|| "partial diff missing scanner-repair action".to_string())?;
    ensure(
        scanner_action.id == "diff.inspect_scanner_repair"
            && scanner_action.args
                == [
                    "diff",
                    "--base",
                    "base",
                    "--format",
                    "json",
                    "--root",
                    "F:/fixture-root",
                ],
        "partial diff must route scanner repair inspection with deterministic revision-relative argv",
    )?;

    let policy = core_command_summary_from_diff(DiffSummaryFactsV1 {
        repository_identity: "local-repository:test".to_string(),
        portable_identity: "diff:base:head".to_string(),
        root_path: std::path::Path::new("F:/fixture-root"),
        selection: DiffSelection::default(),
        base: "base".to_string(),
        head: Some("head".to_string()),
        result_class: ResultClassV1::Completed,
        completeness: CompletenessV1::Complete,
        currentness: CurrentnessV1::Current,
        current_failures: 1,
        failed: true,
    })?;
    let policy_action = policy
        .primary_action
        .as_ref()
        .ok_or_else(|| "blocking complete diff missing policy-repair action".to_string())?;
    ensure(
        policy_action.id == "diff.inspect_policy_repairs"
            && policy_action.args
                == [
                    "diff",
                    "--base",
                    "base",
                    "--head",
                    "head",
                    "--format",
                    "json",
                    "--root",
                    "F:/fixture-root",
                ],
        "complete blocking diff must route policy repair separately and preserve the exact pair",
    )
}

#[test]
fn summary_survives_a_json_round_trip() -> Result<(), String> {
    let summary = build_core_command_summary(base_input("check"))?;
    let json = render_core_command_summary_json(&summary)?;
    let parsed: CoreCommandSummaryV1 =
        serde_json::from_str(&json).map_err(|error| error.to_string())?;
    ensure(parsed == summary, "round trip changed the summary")?;
    validate_core_command_summary(&parsed)
}

#[test]
fn check_summary_keeps_human_and_json_result_semantics_equal() -> Result<(), String> {
    let mut input = base_input("check");
    input.mode = Some("no-new".to_string());
    input.result_class = ResultClassV1::Findings;
    input.posture = CoreCommandPostureV1::Blocking;
    input.reason = CoreCommandReasonV1 {
        code: "check.new_unreceipted_findings".to_string(),
        message: "one new unreceipted finding".to_string(),
    };
    input.primary_action = Some(
        CoreCommandActionV1::command(
            "check.inspect_finding",
            "Inspect the new finding",
            "cargo-allow",
            strings(&[
                "why",
                "--kind",
                "panic",
                "--path",
                "src/lib.rs",
                "--line",
                "42",
            ]),
        )
        .with_contract(
            "the blocking finding needs an exact explanation",
            "a bounded finding explanation is produced",
            "the explanation is not a policy mutation",
        ),
    );
    let summary = build_core_command_summary(input)?;
    let human = render_core_command_summary_human(&summary);
    let json = render_core_command_summary_json(&summary)?;
    let value: serde_json::Value =
        serde_json::from_str(&json).map_err(|error| error.to_string())?;
    ensure(
        human.contains("Outcome: findings (blocking)"),
        format!("human result missing: {human}"),
    )?;
    ensure(
        value
            .pointer("/result_class")
            .and_then(serde_json::Value::as_str)
            == Some("findings"),
        format!("JSON result mismatch: {json}"),
    )?;
    ensure(
        value
            .pointer("/primary_action/args/0")
            .and_then(serde_json::Value::as_str)
            == Some("why"),
        format!("structured argv missing: {json}"),
    )?;
    ensure(
        value.pointer("/primary_action/display").is_none(),
        format!("host-dependent display leaked into JSON: {json}"),
    )
}

#[test]
fn why_summary_routes_repository_judgment_without_false_preference() -> Result<(), String> {
    let mut input = base_input("why");
    input.result_class = ResultClassV1::Findings;
    input.posture = CoreCommandPostureV1::DecisionRequired;
    input.reason = CoreCommandReasonV1 {
        code: "why.ambiguous".to_string(),
        message: "multiple allow entries compete".to_string(),
    };
    input.additional_action_count = 2;
    input.additional_actions_ref = Some("cargo-allow.why.v1.proof_plans".to_string());
    let summary = build_core_command_summary(input)?;
    let human = render_core_command_summary_human(&summary);
    ensure(
        summary.primary_action.is_none(),
        "ambiguous why must not select one candidate",
    )?;
    ensure(
        human.contains("Next: repository decision required"),
        format!("decision route missing: {human}"),
    )
}

#[test]
fn mutation_summary_names_live_target_and_full_check() -> Result<(), String> {
    let mut input = base_input("add");
    input.operation_effects = CoreCommandEffectsV1 {
        reads_repository: true,
        writes_repository: true,
        executes_repository_code: false,
        invokes_network: false,
        write_paths: vec!["policy/allow.toml".to_string()],
        explicit_non_effects: vec!["does not approve the exception".to_string()],
    };
    input.reason = CoreCommandReasonV1 {
        code: "add.applied".to_string(),
        message: "one reviewed allow entry was written".to_string(),
    };
    input.next_proof = Some(
        CoreCommandActionV1::command(
            "add.full_check",
            "Run the full no-new check",
            "cargo-allow",
            strings(&["check", "--mode", "no-new"]),
        )
        .with_contract(
            "targeted confirmation is not full repository proof",
            "the complete current repository posture is evaluated",
            "source-syntax evaluation does not prove compiled or runtime correctness",
        ),
    );
    let summary = build_core_command_summary(input)?;
    let human = render_core_command_summary_human(&summary);
    ensure(
        human.contains("Writes: policy/allow.toml"),
        format!("write target missing: {human}"),
    )?;
    ensure(
        human.contains("Then: cargo-allow check --mode no-new"),
        format!("full-check route missing: {human}"),
    )
}

fn adoption_scope() -> CommandScope<'static> {
    CommandScope::for_test(std::path::Path::new("/repo"))
}

#[test]
fn scan_and_git_follow_ups_preserve_native_roots() -> Result<(), String> {
    use std::path::Path;

    for (native, windows) in [
        (".", "."),
        (r"C:\", "C:/"),
        (r"\\server\share", "//server/share"),
        (r"\\?\UNC\server\share\dir", "//server/share/dir"),
        (r"\\?\C:\my project", "C:/my project"),
        ("cafe\u{301}", "cafe\u{301}"),
    ] {
        let expected = if cfg!(windows) { windows } else { native };
        let scope = CommandScope {
            root: Path::new(native),
            config: Some(Path::new("ledger.toml")),
            include_untracked: false,
        };
        let scan = scope.command_args(strings(&["check"])).ok_or("scan argv")?;
        let git = scope.git_diff_args().ok_or("git argv")?;
        ensure(
            scan.ends_with(&strings(&["--root", expected]))
                && git.starts_with(&strings(&["-C", expected])),
            format!("follow-ups changed root {native:?}: {scan:?}, {git:?}"),
        )?;
    }
    Ok(())
}

#[test]
fn adoption_scope_preserves_explicit_selection_for_supported_commands() -> Result<(), String> {
    let scope = CommandScope {
        config: Some(std::path::Path::new("-custom.toml")),
        include_untracked: true,
        ..adoption_scope()
    };
    let summary = core_command_summary_from_adoption_plan(&adoption_plan(), scope)?;
    let proof = summary.next_proof.ok_or("missing check proof")?;
    ensure(
        proof.args
            == [
                "check",
                "--mode",
                "no-new",
                "--config=-custom.toml",
                "--include-untracked",
                "--root",
                "/repo",
            ],
        "the proof must keep the same selection and a hyphen-leading config as a single argument",
    )?;
    for command in ["init", "doctor"] {
        ensure(
            scope.command_args(strings(&[command]))
                == Some(strings(&[
                    command,
                    "--config=-custom.toml",
                    "--root",
                    "/repo",
                ])),
            format!("{command} does not accept --include-untracked"),
        )?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn adoption_scope_never_retargets_non_utf8_paths() -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/bad-\xff"));
    for scope in [
        CommandScope {
            root: path,
            ..adoption_scope()
        },
        CommandScope {
            config: Some(path),
            ..adoption_scope()
        },
    ] {
        let summary = core_command_summary_from_adoption_plan(&adoption_plan(), scope)?;
        for action in [summary.primary_action, summary.next_proof] {
            let action = action.ok_or("missing adoption action")?;
            ensure(
                action.kind == CoreCommandActionKindV1::Decision
                    && action.program.is_none()
                    && action.args.is_empty(),
                "an unrepresentable path must never become lossy executable argv",
            )?;
        }
    }
    Ok(())
}

#[test]
fn adoption_adapter_reuses_typed_primary_action() -> Result<(), String> {
    let summary = core_command_summary_from_adoption_plan(&adoption_plan(), adoption_scope())?;
    ensure(
        summary.result_class == ResultClassV1::Findings,
        "findings/no-policy must remain a findings result",
    )?;
    ensure(
        summary
            .primary_action
            .as_ref()
            .and_then(|action| action.program.as_deref())
            == Some("cargo-allow"),
        "adoption primary action must keep structured program identity",
    )?;
    ensure(
        summary.next_proof.as_ref().is_some_and(|action| {
            action
                .args
                .iter()
                .map(String::as_str)
                .eq(["check", "--mode", "no-new", "--root", "/repo"])
        }),
        "adoption follow-up should expose the full check",
    )?;
    ensure(
        summary.additional_action_count == 0 && summary.additional_actions_ref.is_none(),
        "promoted next proof must not be counted again as an additional action",
    )
}

#[test]
fn adoption_adapter_counts_only_unpromoted_follow_ups() -> Result<(), String> {
    let mut plan = adoption_plan();
    plan.follow_up_actions.push(allow_report::AdoptionAction {
        kind: allow_report::AdoptionActionKind::ConfigureCi,
        argv: strings(&["cargo-allow", "reference", "--format", "markdown"]),
        reason: "inspect the supported CI reference".to_string(),
        write_posture: allow_report::WritePosture::ReadOnly,
        expected_result: "the checked CI contract is available".to_string(),
    });
    let summary = core_command_summary_from_adoption_plan(&plan, adoption_scope())?;
    ensure(
        summary.additional_action_count == 1,
        format!(
            "expected one unpromoted follow-up, got {}",
            summary.additional_action_count
        ),
    )?;
    ensure(
        summary
            .additional_actions_ref
            .as_deref()
            .is_some_and(|reference| reference.contains("exclude_index=0")),
        "additional action reference must exclude the promoted next proof",
    )
}

/// #4393: an adoption action whose argv still carries an unsubstituted
/// `<placeholder>` is not executable as printed, so the summary projects it
/// as a decision carrying the template in `expected_effect`, and the write
/// posture the plan already established survives the demotion.
#[test]
fn adoption_adapter_demotes_placeholder_argv_to_a_decision() -> Result<(), String> {
    let mut plan = adoption_plan();
    plan.bootstrap_disposition = allow_report::BootstrapDisposition::ExistingPolicyNeedsRepair;
    plan.primary_action = allow_report::AdoptionAction {
        kind: allow_report::AdoptionActionKind::ApplyStaleSafeFindingPlan,
        argv: strings(&["cargo-allow", "add", "--from-plan", "<plan>", "--update"]),
        reason: "a stale finding has an exact safe plan".to_string(),
        write_posture: allow_report::WritePosture::MayWrite,
        expected_result: "only the selected policy entry may change".to_string(),
    };
    plan.may_write_paths = vec!["policy/allow.toml".to_string()];
    let summary = core_command_summary_from_adoption_plan(&plan, adoption_scope())?;
    let primary = summary
        .primary_action
        .as_ref()
        .ok_or("placeholder primary action must survive projection")?;
    ensure(
        primary.kind == super::CoreCommandActionKindV1::Decision,
        "a template argv must be projected as a decision",
    )?;
    ensure(
        primary.program.is_none() && primary.args.is_empty(),
        "a decision must not carry the template as executable argv",
    )?;
    ensure(
        primary.expected_effect.contains("add") && primary.expected_effect.contains("<plan>"),
        format!(
            "the decision must carry the template and its named input: {}",
            primary.expected_effect
        ),
    )?;
    ensure(
        primary.write_posture == super::CoreCommandWritePostureV1::LiveMutation
            && primary.may_write_paths == vec!["policy/allow.toml".to_string()],
        "the MayWrite template demotes with its write posture intact",
    )?;
    ensure(
        summary.next_proof.as_ref().is_some_and(|proof| {
            proof.kind == super::CoreCommandActionKindV1::Command
                && proof
                    .args
                    .iter()
                    .map(String::as_str)
                    .eq(["check", "--mode", "no-new", "--root", "/repo"])
        }),
        "the placeholder-free follow-up stays an executable next proof",
    )
}

/// #4406: an adoption plan can compose the placeholder into a larger argv
/// word (`--from-plan=<plan>`); the token still names an input the summary
/// cannot substitute, so the step must demote to a decision exactly like a
/// fully bracketed `<plan>` argument.
#[test]
fn adoption_adapter_demotes_a_placeholder_embedded_in_a_larger_arg() -> Result<(), String> {
    let mut plan = adoption_plan();
    plan.bootstrap_disposition = allow_report::BootstrapDisposition::ExistingPolicyNeedsRepair;
    plan.primary_action = allow_report::AdoptionAction {
        kind: allow_report::AdoptionActionKind::ApplyStaleSafeFindingPlan,
        argv: strings(&["cargo-allow", "add", "--from-plan=<plan>", "--update"]),
        reason: "a stale finding has an exact safe plan".to_string(),
        write_posture: allow_report::WritePosture::MayWrite,
        expected_result: "only the selected policy entry may change".to_string(),
    };
    plan.may_write_paths = vec!["policy/allow.toml".to_string()];
    let summary = core_command_summary_from_adoption_plan(&plan, adoption_scope())?;
    let primary = summary
        .primary_action
        .as_ref()
        .ok_or("embedded-placeholder primary action must survive projection")?;
    ensure(
        primary.kind == super::CoreCommandActionKindV1::Decision,
        "an argv word carrying an embedded <plan> token must demote to a decision",
    )?;
    ensure(
        primary.program.is_none() && primary.args.is_empty(),
        "a decision must not carry the composed template as executable argv",
    )?;
    ensure(
        primary.expected_effect.contains("--from-plan=<plan>")
            && primary.expected_effect.contains("<plan>"),
        format!(
            "the decision must carry the composed template: {}",
            primary.expected_effect
        ),
    )?;
    ensure(
        primary.write_posture == super::CoreCommandWritePostureV1::LiveMutation
            && primary.may_write_paths == vec!["policy/allow.toml".to_string()],
        "the embedded-placeholder template demotes with its write posture intact",
    )
}

#[test]
fn adoption_adapter_keeps_concrete_composed_args_executable() -> Result<(), String> {
    let mut plan = adoption_plan();
    plan.bootstrap_disposition = allow_report::BootstrapDisposition::ExistingPolicyNeedsRepair;
    plan.primary_action = allow_report::AdoptionAction {
        kind: allow_report::AdoptionActionKind::ApplyStaleSafeFindingPlan,
        argv: strings(&["cargo-allow", "add", "--from-plan=plan.json", "--update"]),
        reason: "a stale finding has an exact safe plan".to_string(),
        write_posture: allow_report::WritePosture::MayWrite,
        expected_result: "only the selected policy entry may change".to_string(),
    };
    plan.may_write_paths = vec!["policy/allow.toml".to_string()];
    let summary = core_command_summary_from_adoption_plan(&plan, adoption_scope())?;
    let primary = summary
        .primary_action
        .as_ref()
        .ok_or("concrete primary action must survive projection")?;
    ensure(
        primary.kind == super::CoreCommandActionKindV1::Command,
        "a concrete composed value must stay an executable command",
    )?;
    ensure(
        primary.program.as_deref() == Some("cargo-allow")
            && primary.args.iter().map(String::as_str).eq([
                "add",
                "--from-plan=plan.json",
                "--update",
                "--root",
                "/repo",
            ]),
        format!(
            "the concrete argv must survive projection: {} {:?}",
            primary.program.as_deref().unwrap_or_default(),
            primary.args
        ),
    )
}

#[test]
fn adoption_adapter_rejects_unknown_live_mutation_target() -> Result<(), String> {
    let mut plan = adoption_plan();
    plan.primary_action = allow_report::AdoptionAction {
        kind: allow_report::AdoptionActionKind::ApplyStaleSafeFindingPlan,
        argv: strings(&["cargo-allow", "add", "--from-plan", "plan.json", "--update"]),
        reason: "apply a reviewed finding plan".to_string(),
        write_posture: allow_report::WritePosture::MayWrite,
        expected_result: "the selected ledger entry is updated".to_string(),
    };
    plan.may_write_paths.clear();
    match core_command_summary_from_adoption_plan(&plan, adoption_scope()) {
        Ok(_) => Err("MayWrite without a target must fail".to_string()),
        Err(error) => ensure(
            error.contains("policy.path-derived may_write_paths"),
            format!("unexpected missing-target error: {error}"),
        ),
    }
}

#[test]
fn error_adapter_maps_typed_kind_without_parsing_message_text() -> Result<(), String> {
    let error = CargoAllowError::with_kind(
        CargoAllowErrorKind::InvalidPolicy,
        "policy contains an unknown field",
    );
    let summary = core_command_summary_from_error(
        "0.2.0",
        "check",
        CoreSourceSubjectV1::worktree("repo:test", "repo:test:worktree"),
        &error,
        CoreCommandEffectsV1::read_only(Vec::new()),
        None,
        ClaimBoundaryV1::new("source syntax only"),
    )?;
    ensure(
        summary.result_class == ResultClassV1::MalformedInput,
        "invalid policy should map to malformed input",
    )?;
    // A policy error has no evaluated gate decision. Neither value of the
    // enforcement flag should turn that error into a verdict on the source.
    for failed in [false, true] {
        let human = render_enforcing_check_summary_human(&summary, failed);
        ensure(
            human.starts_with("Outcome: malformed_input (")
                && human == render_core_command_summary_human(&summary),
            format!("enforcement hid the policy error: {human}"),
        )?;
    }
    ensure(
        summary.reason.code == "E0003_INVALID_POLICY",
        format!("typed code was not preserved: {}", summary.reason.code),
    )
}

#[test]
fn error_adapter_classifies_a_usage_hard_error_as_malformed_input() -> Result<(), String> {
    // The `why` hard-error route (#4393): no finding near the queried line
    // exits with a typed usage error, and the sidecar must classify it.
    let error = CargoAllowError::with_kind(
        CargoAllowErrorKind::Usage,
        "no current panic finding found near src/lib.rs:999",
    );
    let summary = core_command_summary_from_error(
        "0.2.0",
        "why",
        CoreSourceSubjectV1::worktree(
            "local-repository:current",
            "worktree:git_tracked:current-unpinned",
        ),
        &error,
        CoreCommandEffectsV1::read_only(Vec::new()),
        None,
        ClaimBoundaryV1::new("failure classification only"),
    )?;
    ensure(
        summary.result_class == ResultClassV1::MalformedInput
            && summary.posture == CoreCommandPostureV1::Blocking,
        "a usage hard error must not render as a clean result",
    )?;
    ensure(
        summary.reason.code == "E0001_USAGE" && summary.reason.message.contains("src/lib.rs:999"),
        "the typed E000x code and reason must survive verbatim",
    )?;
    ensure(
        summary.primary_action.is_none() && !summary.operation_effects.writes_repository,
        "a failed run must not invent an action or claim a repository write",
    )
}

#[test]
fn human_renderer_sanitizes_repository_control_text() -> Result<(), String> {
    let mut input = base_input("check");
    input.subject.portable_identity = "repo:test\nforged".to_string();
    input.reason.message = "bad\u{1b}[31m reason".to_string();
    let summary = build_core_command_summary(input)?;
    let human = render_core_command_summary_human(&summary);
    ensure(
        !human.contains("repo:test\nforged"),
        format!("subject injected a new line: {human}"),
    )?;
    ensure(
        !human.contains('\u{1b}'),
        format!("terminal escape survived rendering: {human}"),
    )
}

#[test]
fn command_display_falls_back_for_control_text() -> Result<(), String> {
    let mut input = base_input("why");
    input.result_class = ResultClassV1::Findings;
    input.posture = CoreCommandPostureV1::Advisory;
    input.primary_action = Some(
        CoreCommandActionV1::command(
            "why.inspect",
            "Inspect finding",
            "cargo-allow",
            vec!["why".to_string(), "src/\u{1b}[31m.rs".to_string()],
        )
        .with_contract(
            "inspect the finding",
            "a bounded explanation is produced",
            "the command remains read-only",
        ),
    );
    let summary = build_core_command_summary(input)?;
    let human = render_core_command_summary_human(&summary);
    ensure(
        human.contains("use structured argv; command contains non-pasteable control text"),
        format!("structured-argv fallback missing: {human}"),
    )?;
    ensure(
        !human.contains('\u{1b}'),
        format!("control character survived command rendering: {human}"),
    )
}

fn doctor_facts() -> DoctorSummaryFactsV1<'static> {
    DoctorSummaryFactsV1 {
        tool_version: "0.2.0".to_string(),
        subject: CoreSourceSubjectV1::worktree(
            "local-repository:sha256:v1:test",
            "worktree:git_tracked:current-unpinned",
        ),
        scope: CommandScope::for_test(std::path::Path::new("F:/fixture-root")),
        completeness: CompletenessV1::Complete,
        coverage_limitation: None,
        config_present: true,
        config_valid: Some(true),
        config_diagnostic: None,
        broken_evidence_links: Some(0),
        weak_evidence_references: Some(0),
        claim_boundary: ClaimBoundaryV1::new("setup health only"),
    }
}

#[test]
fn adoption_adapter_describes_its_subject_in_the_shared_grammar() -> Result<(), String> {
    let summary = core_command_summary_from_adoption_plan(&adoption_plan(), adoption_scope())?;
    // `audit`, `check`, and `doctor` all name the evaluated subject as
    // `worktree:<inventory mode>:current-unpinned`. Adoption must not invent a
    // second spelling for the same concept (#3149).
    ensure(
        summary.subject.portable_identity == "worktree:git_tracked:current-unpinned",
        format!(
            "adoption subject must use the shared grammar, got {}",
            summary.subject.portable_identity
        ),
    )?;
    ensure(
        summary.subject.repository_identity == "repo:test",
        "content-addressed repository identity must be preserved",
    )?;
    ensure(
        summary
            .subject
            .limitations
            .iter()
            .any(|limitation| limitation.contains("not bound to a commit")),
        "an unpinned worktree subject must say so",
    )
}

#[test]
fn doctor_adapter_reports_healthy_setup_without_claiming_the_gate() -> Result<(), String> {
    let summary = core_command_summary_from_doctor(doctor_facts())?;
    ensure(
        summary.result_class == ResultClassV1::Completed
            && summary.posture == CoreCommandPostureV1::Satisfied,
        "a healthy, complete, fully probed setup is a satisfied result",
    )?;
    ensure(
        summary.primary_action.is_none(),
        "a healthy setup must not invent a repair action",
    )?;
    ensure(
        summary.next_proof.as_ref().is_some_and(|action| {
            action.args.iter().map(String::as_str).eq([
                "check",
                "--mode",
                "no-new",
                "--root",
                "F:/fixture-root",
            ])
        }),
        "doctor must route to the enforcing gate rather than imply it already passed",
    )?;
    ensure(
        !summary.operation_effects.writes_repository,
        "doctor is read-only",
    )
}

#[test]
fn doctor_adapter_never_reads_unprobed_evidence_as_zero_defects() -> Result<(), String> {
    let mut facts = doctor_facts();
    facts.broken_evidence_links = None;
    facts.weak_evidence_references = None;
    let summary = core_command_summary_from_doctor(facts)?;
    ensure(
        summary.result_class == ResultClassV1::NotProven,
        "unprobed evidence health is not proof of health",
    )?;
    ensure(
        summary.posture != CoreCommandPostureV1::Satisfied,
        "an unprobed diagnosis must not render as satisfied",
    )?;
    ensure(
        summary.next_proof.is_none(),
        "an inconclusive diagnosis must not promise the gate proves anything",
    )
}

#[test]
fn doctor_adapter_defers_invalid_policy_to_repository_judgment() -> Result<(), String> {
    let mut facts = doctor_facts();
    facts.config_valid = Some(false);
    facts.config_diagnostic = Some("policy/allow.toml: expected table".to_string());
    let summary = core_command_summary_from_doctor(facts)?;
    ensure(
        summary.result_class == ResultClassV1::MalformedInput
            && summary.posture == CoreCommandPostureV1::DecisionRequired,
        "an invalid policy is malformed input requiring repository judgment",
    )?;
    ensure(
        summary
            .primary_action
            .as_ref()
            .is_some_and(|action| action.kind == CoreCommandActionKindV1::Decision),
        "cargo-allow must not guess a command that repairs a malformed policy",
    )?;
    ensure(
        summary.reason.message.contains("expected table"),
        "the typed diagnostic must survive into the summary reason",
    )?;
    ensure(
        summary.next_proof.is_none(),
        "a malformed policy cannot promise a meaningful gate run",
    )
}

#[test]
fn doctor_adapter_keeps_partial_coverage_non_green() -> Result<(), String> {
    let mut facts = doctor_facts();
    facts.completeness = CompletenessV1::Partial;
    facts.coverage_limitation = Some("3 path(s) were skipped".to_string());
    let summary = core_command_summary_from_doctor(facts)?;
    ensure(
        summary.result_class == ResultClassV1::PartialData
            && summary.posture == CoreCommandPostureV1::Blocking,
        "partial coverage must not be green",
    )?;
    ensure(
        summary.next_proof.is_none(),
        "partial coverage must not imply the gate would prove anything",
    )?;
    ensure(
        summary
            .subject
            .limitations
            .iter()
            .any(|limitation| limitation.contains("3 path(s) were skipped")),
        "the exact coverage limitation must reach the operator",
    )
}

#[test]
fn doctor_adapter_routes_an_absent_policy_to_adoption() -> Result<(), String> {
    let mut facts = doctor_facts();
    facts.config_present = false;
    facts.config_valid = None;
    facts.broken_evidence_links = None;
    facts.weak_evidence_references = None;
    let summary = core_command_summary_from_doctor(facts)?;
    ensure(
        summary.result_class == ResultClassV1::Findings
            && summary.posture == CoreCommandPostureV1::Advisory,
        "an unadopted repository is an advisory finding, not a failure",
    )?;
    ensure(
        summary.primary_action.as_ref().is_some_and(|action| {
            action
                .args
                .iter()
                .map(String::as_str)
                .eq(["adopt", "--root", "F:/fixture-root"])
                && action.may_write_paths.is_empty()
        }),
        "the first-hour route from doctor is read-only adopt",
    )
}

#[test]
fn doctor_adapter_separates_broken_from_weak_evidence_posture() -> Result<(), String> {
    let mut blocking = doctor_facts();
    blocking.broken_evidence_links = Some(2);
    let blocking = core_command_summary_from_doctor(blocking)?;
    ensure(
        blocking.posture == CoreCommandPostureV1::Blocking,
        "unresolved evidence references block",
    )?;
    ensure(
        blocking
            .primary_action
            .as_ref()
            .is_some_and(|action| action.args.contains(&"--broken-evidence".to_string())),
        "broken evidence must route to the broken-evidence worklist",
    )?;

    let mut advisory = doctor_facts();
    advisory.weak_evidence_references = Some(5);
    let advisory = core_command_summary_from_doctor(advisory)?;
    ensure(
        advisory.posture == CoreCommandPostureV1::Advisory,
        "weak evidence is advisory rather than blocking",
    )?;
    ensure(
        advisory
            .primary_action
            .as_ref()
            .is_some_and(|action| action.args.contains(&"--weak-evidence".to_string())),
        "weak evidence must route to the weak-evidence worklist",
    )
}

fn explain_facts() -> ExplainSummaryFactsV1<'static> {
    ExplainSummaryFactsV1 {
        tool_version: "0.2.0".to_string(),
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::ScopedPath,
            repository_identity: "local-repository:sha256:v1:test".to_string(),
            portable_identity: "scoped:allow-entry:allow-0001:git_tracked:current-unpinned"
                .to_string(),
            base: None,
            head: None,
            paths: strings(&["src/lib.rs"]),
            limitations: Vec::new(),
        },
        scope: CommandScope::for_test(std::path::Path::new("F:/fixture-root")),
        completeness: CompletenessV1::Complete,
        coverage_limitation: None,
        allow_id: "allow-0001".to_string(),
        current_status: MatchStatus::Matched,
        outcome_statuses: Vec::new(),
        matching_finding_count: 2,
        suggested_actions: Vec::new(),
        gate: Default::default(),
        claim_boundary: ClaimBoundaryV1::new("one ledger entry only"),
    }
}

fn why_facts() -> WhySummaryFactsV1<'static> {
    WhySummaryFactsV1 {
        tool_version: "0.2.0".to_string(),
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::ScopedPath,
            repository_identity: "local-repository:sha256:v1:test".to_string(),
            portable_identity: "scoped:finding:panic:src/lib.rs:42:git_tracked:current-unpinned"
                .to_string(),
            base: None,
            head: None,
            paths: strings(&["src/lib.rs:42"]),
            limitations: Vec::new(),
        },
        scope: CommandScope::for_test(std::path::Path::new("F:/fixture-root")),
        completeness: CompletenessV1::Complete,
        coverage_limitation: None,
        location: "src/lib.rs:42".to_string(),
        outcome_status: MatchStatus::Matched,
        matched_allow_id: Some("allow-0001".to_string()),
        linked_entry: None,
        near_miss_candidate_count: 0,
        suggested_actions: Vec::new(),
        plan_path: None,
        receipt_ledger_path: None,
        gate: Default::default(),
        claim_boundary: ClaimBoundaryV1::new("one finding only"),
    }
}

fn worklist_facts() -> WorklistSummaryFactsV1<'static> {
    WorklistSummaryFactsV1 {
        tool_version: "0.2.0".to_string(),
        subject: CoreSourceSubjectV1::worktree(
            "local-repository:sha256:v1:test",
            "worktree:git_tracked:current-unpinned",
        ),
        scope: CommandScope::for_test(std::path::Path::new("F:/fixture-root")),
        completeness: CompletenessV1::Complete,
        coverage_limitation: None,
        items: Vec::new(),
        filtered: false,
        claim_boundary: ClaimBoundaryV1::new("queued maintenance work only"),
    }
}

fn work_item(kind: &str, status: MatchStatus, actions: &[&str]) -> WorklistSummaryItemV1 {
    WorklistSummaryItemV1 {
        kind: kind.to_string(),
        blocks_no_new: status.is_failure_in_no_new(),
        allow_id: Some("allow-0001".to_string()),
        path: Some("src/lib.rs".to_string()),
        suggested_actions: strings(actions),
    }
}

#[test]
fn explain_adapter_reports_a_receipted_entry_as_satisfied() -> Result<(), String> {
    let summary = core_command_summary_from_explain(explain_facts())?;
    ensure(
        summary.result_class == ResultClassV1::Completed
            && summary.posture == CoreCommandPostureV1::Satisfied,
        "an entry whose findings are all matched, with no maintenance left, is satisfied",
    )?;
    ensure(
        summary.primary_action.is_none() && summary.additional_action_count == 0,
        "a healthy entry must not carry an invented action",
    )?;
    ensure(
        !summary.operation_effects.writes_repository
            && summary.operation_effects.write_paths.is_empty(),
        "explain is read-only",
    )?;
    ensure(
        summary.next_proof.as_ref().is_some_and(|action| {
            action.args.iter().map(String::as_str).eq([
                "check",
                "--mode",
                "no-new",
                "--root",
                "F:/fixture-root",
            ])
        }),
        "one healthy entry must route to the gate rather than imply it already passed",
    )
}

#[test]
fn explain_adapter_keeps_a_gate_failing_entry_blocking() -> Result<(), String> {
    let mut facts = explain_facts();
    facts.current_status = MatchStatus::EvidenceMissing;
    facts.outcome_statuses = vec![MatchStatus::EvidenceMissing];
    facts.suggested_actions = strings(&[
        "add evidence that supports the exception reason",
        "keep the selector scoped to the reviewed boundary",
    ]);
    let summary = core_command_summary_from_explain(facts)?;
    ensure(
        summary.result_class == ResultClassV1::Findings
            && summary.posture == CoreCommandPostureV1::Blocking,
        "an outcome the no-new gate fails on must block",
    )?;
    // The ranked step is reused verbatim; the summary neither rewrites it nor
    // promotes it into a command cargo-allow would run.
    ensure(
        summary.primary_action.as_ref().is_some_and(|action| {
            action.kind == CoreCommandActionKindV1::Decision
                && action.title == "add evidence that supports the exception reason"
                && action.program.is_none()
        }),
        "explain must reuse the typed ranked step as a repository decision",
    )?;
    ensure(
        summary.additional_action_count == 1
            && summary
                .additional_actions_ref
                .as_deref()
                .is_some_and(|reference| reference.contains("explain.v1")),
        "the unpromoted ranked steps must stay retrievable from the detailed artifact",
    )
}

#[test]
fn explain_adapter_defers_a_competing_entry_to_repository_judgment() -> Result<(), String> {
    let mut facts = explain_facts();
    facts.current_status = MatchStatus::Ambiguous;
    facts.outcome_statuses = vec![MatchStatus::Ambiguous];
    facts.suggested_actions =
        strings(&["narrow selectors so each finding matches exactly one allow entry"]);
    let summary = core_command_summary_from_explain(facts)?;
    ensure(
        summary.posture == CoreCommandPostureV1::DecisionRequired,
        "competing entries are a repository decision, not a cargo-allow preference",
    )?;
    ensure(
        summary
            .primary_action
            .as_ref()
            .is_some_and(|action| action.kind == CoreCommandActionKindV1::Decision),
        "an ambiguous entry must not resolve to a guessed command",
    )
}

#[test]
fn explain_adapter_keeps_lifecycle_status_and_all_outcome_postures() -> Result<(), String> {
    for (entry_status, outcomes, calendar_blocks, expected_posture) in [
        (
            MatchStatus::Expired,
            vec![MatchStatus::Ambiguous],
            false,
            CoreCommandPostureV1::DecisionRequired,
        ),
        (
            MatchStatus::ReviewDue,
            vec![MatchStatus::Ambiguous],
            false,
            CoreCommandPostureV1::DecisionRequired,
        ),
        (
            MatchStatus::Expired,
            vec![MatchStatus::Expired, MatchStatus::Ambiguous],
            false,
            CoreCommandPostureV1::DecisionRequired,
        ),
        (
            MatchStatus::ReviewDue,
            vec![MatchStatus::ReviewDue, MatchStatus::Ambiguous],
            false,
            CoreCommandPostureV1::DecisionRequired,
        ),
        (
            MatchStatus::Expired,
            vec![MatchStatus::Expired, MatchStatus::New],
            false,
            CoreCommandPostureV1::Blocking,
        ),
        (
            MatchStatus::Expired,
            vec![MatchStatus::Expired],
            false,
            CoreCommandPostureV1::Advisory,
        ),
        (
            MatchStatus::Expired,
            vec![MatchStatus::Expired],
            true,
            CoreCommandPostureV1::Blocking,
        ),
    ] {
        let mut facts = explain_facts();
        facts.current_status = entry_status;
        facts.outcome_statuses = outcomes;
        let mut cfg = allow_core::AllowConfig::empty();
        cfg.requirements.calendar_expiry_blocks_no_new = calendar_blocks;
        facts.gate =
            crate::check::OutcomeGate::for_kind(&cfg, Some(allow_core::FindingKind::Panic));
        let summary = core_command_summary_from_explain(facts)?;
        ensure(
            summary.reason.code == format!("explain.{}", entry_status.as_str())
                && summary.result_class == ResultClassV1::Findings
                && summary.posture == expected_posture,
            format!("entry lifecycle or finding posture diverged: {summary:?}"),
        )?;
        if expected_posture == CoreCommandPostureV1::DecisionRequired {
            ensure(
                summary.reason.message.contains("ambiguous"),
                "the lifecycle headline must retain the competing finding state",
            )?;
        }
    }
    Ok(())
}

#[test]
fn explain_adapter_never_reports_an_unmatched_entry_as_satisfied() -> Result<(), String> {
    // No current finding matches the entry any more. That is the `stale`
    // outcome, which the no-new gate tolerates but which is still not a clean
    // entry, so it must render as advisory rather than satisfied.
    let mut facts = explain_facts();
    facts.matching_finding_count = 0;
    facts.current_status = MatchStatus::Stale;
    facts.outcome_statuses = vec![MatchStatus::Stale];
    facts.suggested_actions = strings(&["remove the stale allow entry if the exception is gone"]);
    let summary = core_command_summary_from_explain(facts)?;
    ensure(
        summary.result_class == ResultClassV1::Findings
            && summary.posture == CoreCommandPostureV1::Advisory,
        "a stale entry is an advisory finding, not a satisfied result",
    )?;
    ensure(
        summary.reason.code == "explain.stale",
        format!(
            "the typed status must survive into the reason: {}",
            summary.reason.code
        ),
    )
}

#[test]
fn explain_adapter_keeps_partial_coverage_non_green() -> Result<(), String> {
    let mut facts = explain_facts();
    facts.completeness = CompletenessV1::Partial;
    facts.coverage_limitation = Some("2 Rust file(s) were skipped".to_string());
    let summary = core_command_summary_from_explain(facts)?;
    ensure(
        summary.result_class == ResultClassV1::PartialData
            && summary.posture == CoreCommandPostureV1::Blocking,
        "partial coverage must not be green",
    )?;
    ensure(
        summary.next_proof.is_none(),
        "partial coverage must not imply the gate would prove anything",
    )?;
    ensure(
        summary
            .subject
            .limitations
            .iter()
            .any(|limitation| limitation.contains("2 Rust file(s) were skipped")),
        "the exact coverage limitation must reach the operator",
    )
}

#[test]
fn why_adapter_reports_a_receipted_finding_as_satisfied() -> Result<(), String> {
    let summary = core_command_summary_from_why(why_facts())?;
    ensure(
        summary.result_class == ResultClassV1::Completed
            && summary.posture == CoreCommandPostureV1::Satisfied,
        "a finding bound to an allow entry is satisfied",
    )?;
    ensure(
        summary.primary_action.is_none(),
        "a receipted finding must not carry an invented action",
    )?;
    ensure(
        summary.reason.message.contains("allow-0001"),
        format!(
            "the receipting entry must be named: {}",
            summary.reason.message
        ),
    )?;
    ensure(
        !summary.operation_effects.writes_repository,
        "why without --plan is read-only",
    )
}

#[test]
fn why_adapter_never_promotes_a_near_miss_candidate_to_a_winner() -> Result<(), String> {
    let mut facts = why_facts();
    facts.outcome_status = MatchStatus::New;
    facts.matched_allow_id = None;
    facts.near_miss_candidate_count = 3;
    facts.suggested_actions = strings(&[
        "Receipt this occurrence with cargo-allow add.",
        "Or repair the source so the finding disappears.",
    ]);
    let summary = core_command_summary_from_why(facts)?;
    ensure(
        summary.result_class == ResultClassV1::Findings
            && summary.posture == CoreCommandPostureV1::Blocking,
        "an unreceipted finding blocks the no-new gate",
    )?;
    ensure(
        summary.reason.message.contains("no allow entry matches"),
        format!(
            "the absence of a match must be explicit: {}",
            summary.reason.message
        ),
    )?;
    ensure(
        summary
            .primary_action
            .as_ref()
            .is_some_and(|action| action.kind == CoreCommandActionKindV1::Decision),
        "receipting versus repairing is a repository judgment",
    )?;
    ensure(
        !summary.reason.message.contains("allow-0001"),
        "a near-miss candidate must never be reported as the covering entry",
    )
}

/// #4393: the promoted add-receipt step directs `cargo-allow add`, a live
/// ledger mutation. A decision that names it must not label itself read_only.
#[test]
fn why_receipt_decision_discloses_the_ledger_write_it_directs() -> Result<(), String> {
    let mut facts = why_facts();
    facts.outcome_status = MatchStatus::New;
    facts.matched_allow_id = None;
    facts.near_miss_candidate_count = 1;
    facts.suggested_actions = strings(&[
        "Receipt this occurrence with cargo-allow add.",
        "Or repair the source so the finding disappears.",
    ]);
    facts.receipt_ledger_path = Some("policy/allow.toml".to_string());
    let summary = core_command_summary_from_why(facts)?;
    let action = summary
        .primary_action
        .as_ref()
        .ok_or("the receipt route must promote a next step")?;
    ensure(
        action.kind == CoreCommandActionKindV1::Decision
            && action.program.is_none()
            && action.args.is_empty(),
        "the receipt step stays a decision, never a chosen command",
    )?;
    ensure(
        action.write_posture == CoreCommandWritePostureV1::LiveMutation
            && action.may_write_paths == vec!["policy/allow.toml"],
        "the receipt decision carries the ledger write posture and path",
    )?;
    // The why operation itself still wrote nothing; only the suggested step's
    // possible write is disclosed.
    ensure(
        !summary.operation_effects.writes_repository,
        "the why operation remains read-only without --plan",
    )?;
    let human = render_core_command_summary_human(&summary);
    ensure(
        human.contains("selected next action may write policy/allow.toml"),
        format!("the human Writes line must disclose the receipt target: {human}"),
    )
}

/// #4393: only the add-receipt route carries a write posture. Inspection and
/// repair-promoting decisions keep the read-only posture their steps describe.
#[test]
fn why_inspection_and_repair_decisions_stay_read_only() -> Result<(), String> {
    let mut ambiguous = why_facts();
    ambiguous.outcome_status = MatchStatus::Ambiguous;
    ambiguous.matched_allow_id = None;
    ambiguous.suggested_actions = strings(&[
        "Multiple allow entries compete for this finding. Inspect every candidate with cargo-allow explain.",
    ]);
    let ambiguous = core_command_summary_from_why(ambiguous)?;
    ensure(
        ambiguous.primary_action.as_ref().is_some_and(|action| {
            action.kind == CoreCommandActionKindV1::Decision
                && action.write_posture == CoreCommandWritePostureV1::ReadOnly
                && action.may_write_paths.is_empty()
        }),
        "an inspection decision never claims a write",
    )?;

    // The skipped-target route promotes repair/re-run steps: a New status
    // without a receipt ledger path must not invent a write posture.
    let mut skipped_target = why_facts();
    skipped_target.outcome_status = MatchStatus::New;
    skipped_target.matched_allow_id = None;
    skipped_target.suggested_actions = strings(&[
        "Repair or reduce the target so the Rust scanner can inspect `src/lib.rs`.",
        "Re-run cargo-allow why after the target scan is complete.",
    ]);
    let skipped_target = core_command_summary_from_why(skipped_target)?;
    ensure(
        skipped_target
            .primary_action
            .as_ref()
            .is_some_and(|action| action.write_posture == CoreCommandWritePostureV1::ReadOnly),
        "the repair-first skipped-target route stays read-only",
    )
}

#[test]
fn why_adapter_reports_an_unattributable_match_as_not_proven() -> Result<(), String> {
    let mut facts = why_facts();
    facts.matched_allow_id = None;
    let summary = core_command_summary_from_why(facts)?;
    ensure(
        summary.result_class == ResultClassV1::NotProven
            && summary.posture == CoreCommandPostureV1::Blocking,
        "a matched outcome with no recorded entry ID is not proof of coverage",
    )?;
    ensure(
        summary.next_proof.is_none(),
        "an unattributable result must not promise the gate proves anything",
    )
}

#[test]
fn why_plan_reports_its_write_even_when_the_finding_is_receipted() -> Result<(), String> {
    // A receipted finding leaves nothing to decide, so there is no primary
    // action — but `--plan` still wrote a file, and the summary must keep
    // disclosing that. Pins the write disclosure on the satisfied path so a
    // later refactor cannot drop it.
    let mut facts = why_facts();
    facts.plan_path = Some("target/cargo-allow/add-finding.plan.json".to_string());
    let summary = core_command_summary_from_why(facts)?;
    ensure(
        summary.result_class == ResultClassV1::Completed && summary.primary_action.is_none(),
        "a receipted finding leaves nothing for the operator to decide",
    )?;
    ensure(
        summary.operation_effects.writes_repository
            && summary
                .operation_effects
                .write_paths
                .iter()
                .map(String::as_str)
                .eq(["target/cargo-allow/add-finding.plan.json"]),
        "the plan write must be disclosed even on a satisfied result",
    )
}

#[test]
fn why_plan_names_its_candidate_write_target() -> Result<(), String> {
    let mut facts = why_facts();
    facts.outcome_status = MatchStatus::New;
    facts.matched_allow_id = None;
    facts.suggested_actions = strings(&[
        "Receipt this occurrence with cargo-allow add.",
        "Or repair the source so the finding disappears.",
    ]);
    facts.plan_path = Some("target/cargo-allow/add-finding.plan.json".to_string());
    let summary = core_command_summary_from_why(facts)?;
    ensure(
        summary.operation_effects.writes_repository,
        "--plan writes a candidate artifact, so the operation is not read-only",
    )?;
    ensure(
        summary
            .operation_effects
            .write_paths
            .iter()
            .map(String::as_str)
            .eq(["target/cargo-allow/add-finding.plan.json"]),
        format!(
            "the exact plan path must be named: {:?}",
            summary.operation_effects.write_paths
        ),
    )?;
    ensure(
        summary
            .operation_effects
            .explicit_non_effects
            .iter()
            .any(|effect| effect.contains("does not retain, approve, or authorize the exception")),
        "a candidate plan must not read as an approved exception",
    )?;
    ensure(
        summary.primary_action.as_ref().is_some_and(|action| {
            action.kind == CoreCommandActionKindV1::Decision
                && action
                    .title
                    .contains("target/cargo-allow/add-finding.plan.json")
        }),
        "the written plan must be routed to human review rather than auto-applied",
    )?;
    let human = render_core_command_summary_human(&summary);
    ensure(
        human.contains("Writes: target/cargo-allow/add-finding.plan.json"),
        format!("the human summary must name the write target: {human}"),
    )
}

#[test]
fn worklist_adapter_reports_an_empty_queue_as_satisfied() -> Result<(), String> {
    let summary = core_command_summary_from_worklist(worklist_facts())?;
    ensure(
        summary.result_class == ResultClassV1::Completed
            && summary.posture == CoreCommandPostureV1::Satisfied,
        "an empty unfiltered queue is a satisfied result",
    )?;
    ensure(
        summary.primary_action.is_none()
            && summary.additional_action_count == 0
            && summary.additional_actions_ref.is_none(),
        "an empty queue must not carry an invented action",
    )?;
    ensure(
        !summary.operation_effects.writes_repository,
        "worklist is read-only",
    )
}

#[test]
fn worklist_adapter_blocks_on_the_highest_severity_queued_item() -> Result<(), String> {
    let mut facts = worklist_facts();
    facts.items = vec![
        work_item(
            "review_due",
            MatchStatus::ReviewDue,
            &["review the retained exception and update evidence or remove it"],
        ),
        work_item(
            "new_unreceipted_finding",
            MatchStatus::New,
            &["remove the new source exception if it is accidental"],
        ),
    ];
    let summary = core_command_summary_from_worklist(facts)?;
    ensure(
        summary.result_class == ResultClassV1::Findings
            && summary.posture == CoreCommandPostureV1::Blocking,
        "a queue containing a gate-failing item blocks even when it is not ranked first",
    )?;
    ensure(
        summary.primary_action.as_ref().is_some_and(|action| {
            action.kind == CoreCommandActionKindV1::Decision
                && action.title == "review the retained exception and update evidence or remove it"
        }),
        "the primary action must reuse the ranked step of the highest-ranked item",
    )?;
    ensure(
        summary.additional_action_count == 1
            && summary.additional_actions_ref.as_deref()
                == Some("cargo-allow.worklist.v1.work_items"),
        "remaining queue items must stay retrievable from the worklist artifact",
    )
}

#[test]
fn worklist_adapter_never_reads_an_empty_filtered_queue_as_a_clean_repository() -> Result<(), String>
{
    let mut facts = worklist_facts();
    facts.filtered = true;
    let summary = core_command_summary_from_worklist(facts)?;
    ensure(
        summary.result_class == ResultClassV1::NotProven
            && summary.posture != CoreCommandPostureV1::Satisfied,
        "an empty filtered queue proves nothing about the repository",
    )?;
    ensure(
        summary.primary_action.as_ref().is_some_and(|action| {
            action.args.iter().map(String::as_str).eq([
                "worklist",
                "--format",
                "json",
                "--root",
                "F:/fixture-root",
            ])
        }),
        "the deterministic safe route is to list the unfiltered queue",
    )?;
    ensure(
        summary
            .subject
            .limitations
            .iter()
            .any(|limitation| limitation.contains("the queue was filtered")),
        "the filter must be stated as a subject limitation",
    )
}

#[test]
fn worklist_adapter_keeps_partial_coverage_non_green() -> Result<(), String> {
    let mut facts = worklist_facts();
    facts.completeness = CompletenessV1::Partial;
    facts.coverage_limitation = Some("Git reported no tracked files".to_string());
    let summary = core_command_summary_from_worklist(facts)?;
    ensure(
        summary.result_class == ResultClassV1::PartialData
            && summary.posture == CoreCommandPostureV1::Blocking,
        "an incomplete scan must not present its queue as the whole story",
    )?;
    ensure(
        summary.next_proof.is_none(),
        "partial coverage must not imply the gate would prove anything",
    )
}
