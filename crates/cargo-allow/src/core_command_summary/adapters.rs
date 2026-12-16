use std::path::Path;

use allow_core::{CargoAllowError, CargoAllowErrorKind};
use effortless_repo_protocol::{ClaimBoundaryV1, CompletenessV1, CurrentnessV1, ResultClassV1};

use super::{
    CoreCommandActionV1, CoreCommandEffectsV1, CoreCommandPostureV1, CoreCommandReasonV1,
    CoreCommandSummaryInputV1, CoreCommandSummaryV1, CoreCommandWritePostureV1,
    CoreSourceSubjectKindV1, CoreSourceSubjectV1, build_core_command_summary,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitSummaryFactsV1 {
    pub repository_identity: String,
    pub portable_identity: String,
    /// Source-tree root in portable display form, so suggested argv can name
    /// `--root` and stay executable from any working directory (#4393).
    pub root_path: String,
    pub config_path: String,
    pub dry_run: bool,
    pub force: bool,
    pub path_existed: bool,
}

pub fn core_command_summary_from_init(
    facts: InitSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let InitSummaryFactsV1 {
        repository_identity,
        portable_identity,
        root_path,
        config_path,
        dry_run,
        force,
        path_existed,
    } = facts;
    let action = if dry_run {
        if path_existed && !force {
            "keep"
        } else if path_existed {
            "overwrite"
        } else {
            "create"
        }
    } else if path_existed {
        "overwrote"
    } else {
        "created"
    };
    let mut apply_args = vec![
        "init".to_string(),
        "--config".to_string(),
        config_path.clone(),
    ];
    if force {
        apply_args.push("--force".to_string());
    }
    let apply_args = super::rooted_command_args(&root_path, &apply_args);
    let (result_class, posture, effects, primary_action) = if dry_run {
        (
            ResultClassV1::Completed,
            CoreCommandPostureV1::Advisory,
            CoreCommandEffectsV1::read_only(vec![
                "does not create, overwrite, or modify the policy file".to_string(),
                "does not execute repository code or external evidence tools".to_string(),
            ]),
            Some(
                CoreCommandActionV1::command(
                    "init.apply",
                    "Apply the starter policy plan",
                    "cargo-allow",
                    apply_args,
                )
                .with_write_posture(
                    CoreCommandWritePostureV1::LiveMutation,
                    vec![config_path.clone()],
                )
                .with_contract(
                    "the dry run is only a preview of the selected policy target",
                    "the starter source-exception policy is written to the named target",
                    "writing a starter policy does not approve any exception or prove the repository clean",
                ),
            ),
        )
    } else {
        (
            ResultClassV1::Completed,
            CoreCommandPostureV1::Satisfied,
            CoreCommandEffectsV1 {
                reads_repository: true,
                writes_repository: true,
                executes_repository_code: false,
                invokes_network: false,
                write_paths: vec![config_path.clone()],
                explicit_non_effects: vec![
                    "does not approve or receipt individual findings".to_string(),
                    "does not execute repository code or external evidence tools".to_string(),
                ],
            },
            Some(
                CoreCommandActionV1::command(
                    "init.full_no_new_check",
                    "Run the enforcing no-new check",
                    "cargo-allow",
                    super::rooted_command_args(
                        &root_path,
                        &[
                            "check".to_string(),
                            "--mode".to_string(),
                            "no-new".to_string(),
                        ],
                    ),
                )
                .with_contract(
                    "initialization changes policy bytes but does not establish repository posture",
                    "the current source tree is evaluated under the no-new gate",
                    "source-syntax evaluation does not prove compiled or runtime correctness",
                ),
            ),
        )
    };
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "init".to_string(),
        mode: None,
        profile: None,
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::Worktree,
            repository_identity,
            portable_identity,
            base: None,
            head: None,
            paths: vec![config_path.clone()],
            limitations: vec![
                "initialization describes the selected policy target, not the full repository posture"
                    .to_string(),
            ],
        },
        result_class,
        posture,
        completeness: CompletenessV1::Complete,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: if dry_run {
                format!("init.preview_{action}")
            } else {
                format!("init.{action}")
            },
            message: if dry_run {
                format!("would {action} {config_path}")
            } else {
                format!("{action} {config_path}")
            },
        },
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: effects,
        next_proof: None,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(
            "starter source-exception policy target and write posture only",
        )
        .with_limitations(vec![
            "the summary does not approve exceptions or establish compiled/runtime correctness"
                .to_string(),
        ]),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProposeSummaryFactsV1 {
    pub repository_identity: String,
    pub portable_identity: String,
    /// Source-tree root in portable display form, so suggested argv can name
    /// `--root` and stay executable from any working directory (#4393).
    pub root_path: String,
    pub write_path: Option<String>,
    pub force: bool,
    pub completeness: CompletenessV1,
    pub proposed_entries: usize,
    pub unsafe_proposed_entries: usize,
    pub truncated_new_findings: usize,
    pub unreceiptable_new_findings: usize,
}

pub fn core_command_summary_from_propose(
    facts: ProposeSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let ProposeSummaryFactsV1 {
        repository_identity,
        portable_identity,
        root_path,
        write_path,
        force,
        completeness,
        proposed_entries,
        unsafe_proposed_entries,
        truncated_new_findings,
        unreceiptable_new_findings,
    } = facts;
    let complete = completeness == CompletenessV1::Complete;
    let write_path_for_action = write_path.clone();
    let primary_action = Some(
        CoreCommandActionV1::decision(
            "propose.review_candidate",
            "Review the generated candidate policy before relying on it",
        )
        .with_contract(
            "generated baseline entries are candidate policy, not human approval",
            "a maintainer reviews ownership, expiry, evidence, and scope before adoption",
            "the summary does not establish that any generated exception is justified",
        ),
    );
    let next_proof = write_path_for_action.map(|path| {
        CoreCommandActionV1::command(
            "propose.targeted_no_new_check",
            "Run the no-new check against the candidate policy",
            "cargo-allow",
            super::rooted_command_args(
                &root_path,
                &[
                    "check".to_string(),
                    "--mode".to_string(),
                    "no-new".to_string(),
                    "--config".to_string(),
                    path,
                ],
            ),
        )
        .with_contract(
            "proposal generation and candidate review do not prove policy posture",
            "the source tree is evaluated against the written candidate policy",
            "this remains source-syntax proof and does not establish compiled or runtime correctness",
        )
    });
    let (result_class, posture) = if complete {
        (ResultClassV1::Completed, CoreCommandPostureV1::Advisory)
    } else {
        (ResultClassV1::PartialData, CoreCommandPostureV1::Blocking)
    };
    let write_effect = write_path.clone();
    let operation_effects = match write_effect {
        Some(path) => CoreCommandEffectsV1 {
            reads_repository: true,
            writes_repository: true,
            executes_repository_code: false,
            invokes_network: false,
            write_paths: vec![path],
            explicit_non_effects: vec![
                "does not approve or justify generated baseline entries".to_string(),
                "does not execute repository code or external evidence tools".to_string(),
            ],
        },
        None => CoreCommandEffectsV1::read_only(vec![
            "does not write a policy file when --write is absent".to_string(),
            "does not approve or justify generated baseline entries".to_string(),
            "does not execute repository code or external evidence tools".to_string(),
        ]),
    };
    let write_mode = if force {
        "overwrite allowed"
    } else {
        "create-only"
    };
    let message = if let Some(path) = write_path.as_deref() {
        format!(
            "wrote a candidate policy with {proposed_entries} baseline_debt entr{} at {path} ({write_mode})",
            if proposed_entries == 1 { "y" } else { "ies" }
        )
    } else {
        format!(
            "generated {proposed_entries} candidate baseline_debt entr{} for review",
            if proposed_entries == 1 { "y" } else { "ies" }
        )
    };
    let mut limitations = vec![
        "generated entries remain subject to human ownership, evidence, expiry, and scope review"
            .to_string(),
        "the proposal does not approve exceptions or prove compiled/runtime correctness"
            .to_string(),
    ];
    if truncated_new_findings > 0 {
        limitations.push(format!(
            "{truncated_new_findings} new finding(s) were outside the proposal limit"
        ));
    }
    if unreceiptable_new_findings > 0 {
        limitations.push(format!(
            "{unreceiptable_new_findings} new finding(s) were not eligible for generated entries"
        ));
    }
    if unsafe_proposed_entries > 0 {
        limitations.push(format!(
            "{unsafe_proposed_entries} generated entr{} concern unsafe findings and require explicit review",
            if unsafe_proposed_entries == 1 { "y" } else { "ies" }
        ));
    }
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "propose".to_string(),
        mode: None,
        profile: None,
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::Worktree,
            repository_identity,
            portable_identity,
            base: None,
            head: None,
            paths: write_path.into_iter().collect(),
            limitations: vec![
                "the current worktree result is not bound to a commit, tree, or Git-index identity"
                    .to_string(),
            ],
        },
        result_class,
        posture,
        completeness,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: if complete {
                "propose.candidate_generated".to_string()
            } else {
                "propose.partial_coverage".to_string()
            },
            message,
        },
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects,
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(
            "generated baseline candidate and policy write posture only",
        )
        .with_limitations(limitations),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddSummaryFactsV1 {
    pub repository_identity: String,
    pub portable_identity: String,
    /// Source-tree root in portable display form, so suggested argv can name
    /// `--root` and stay executable from any working directory (#4393).
    pub root_path: String,
    pub write_path: Option<String>,
    pub live_update: bool,
    pub candidate_write: bool,
    pub dry_run: bool,
    pub completeness: CompletenessV1,
    pub entry_id: String,
    pub kind: String,
    pub scope: String,
}

pub fn core_command_summary_from_add(
    facts: AddSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let AddSummaryFactsV1 {
        repository_identity,
        portable_identity,
        root_path,
        write_path,
        live_update,
        candidate_write,
        dry_run,
        completeness,
        entry_id,
        kind,
        scope,
    } = facts;
    let complete = completeness == CompletenessV1::Complete;
    let mut primary_action = if live_update && !dry_run {
        CoreCommandActionV1::command(
            "add.explain_entry",
            "Inspect the newly retained entry",
            "cargo-allow",
            super::rooted_command_args(&root_path, &["explain".to_string(), entry_id.clone()]),
        )
        .with_contract(
            "add records the selected typed finding as one policy entry",
            "the entry's selector, evidence, ownership, and lifecycle fields are shown",
            "entry inspection does not prove the repository passes the no-new gate",
        )
    } else if dry_run && live_update {
        // #4571: the live-update preview's old primary kept the explain
        // argv, which fails verbatim until the entry is persisted; the
        // preview's actual next action is to persist it.
        CoreCommandActionV1::decision(
            "add.persist_live_entry",
            "rerun add without --dry-run to write this entry into the live ledger, then inspect it with explain",
        )
        .with_contract(
            "add records the selected typed finding as one policy entry",
            "the preview must be persisted before explain can inspect the entry",
            "entry inspection does not prove the repository passes the no-new gate",
        )
    } else {
        CoreCommandActionV1::decision(
            "add.review_candidate",
            "Review the generated policy entry before relying on it",
        )
        .with_contract(
            "candidate or preview output is not human approval",
            "a maintainer reviews ownership, reason, evidence, and scope",
            "the summary does not establish that the exception is justified",
        )
    };
    if dry_run {
        let write_posture = if live_update {
            CoreCommandWritePostureV1::LiveMutation
        } else {
            CoreCommandWritePostureV1::CandidateWrite
        };
        if let Some(path) = write_path.clone() {
            primary_action = primary_action.with_write_posture(write_posture, vec![path]);
        }
    }
    let next_proof = if dry_run && !(live_update || candidate_write) {
        // A bare preview persists nothing, and rerunning without --dry-run
        // would still print the candidate to stdout, so no verbatim proof
        // command applies (#4550/#4554 review).
        None
    } else if dry_run && candidate_write {
        // #4550: --dry-run guarantees the candidate path does not exist, so
        // the targeted-check argv would fail E0002 if executed verbatim;
        // the honest follow-up is to persist the candidate first.
        write_path.clone().map(|_| {
            CoreCommandActionV1::decision(
                "add.persist_candidate",
                "rerun add without --dry-run to write the candidate, then run the targeted no-new check against it",
            )
            .with_contract(
                "candidate generation and review do not prove policy posture",
                "the preview must be persisted before any check can evaluate it",
                "source-syntax evaluation does not prove compiled or runtime correctness",
            )
        })
    } else if live_update {
        // Reached for both a real live update and its #4571 dry-run preview:
        // the preview's Next: names the persist step, after which the
        // enforcing check is verbatim-runnable and proves the retained
        // entry.
        Some(
            CoreCommandActionV1::command(
                "add.full_no_new_check",
                "Run the enforcing no-new check",
                "cargo-allow",
                super::rooted_command_args(
                    &root_path,
                    &[
                        "check".to_string(),
                        "--mode".to_string(),
                        "no-new".to_string(),
                    ],
                ),
            )
            .with_contract(
                "entry inspection is targeted confirmation, not full repository proof",
                "the current source tree is evaluated under the no-new gate",
                "source-syntax evaluation does not prove compiled or runtime correctness",
            ),
        )
    } else if candidate_write {
        write_path.clone().map(|path| {
            CoreCommandActionV1::command(
                "add.targeted_no_new_check",
                "Run the no-new check against the candidate policy",
                "cargo-allow",
                super::rooted_command_args(
                    &root_path,
                    &[
                        "check".to_string(),
                        "--mode".to_string(),
                        "no-new".to_string(),
                        "--config".to_string(),
                        path,
                    ],
                ),
            )
            .with_contract(
                "candidate generation and review do not prove policy posture",
                "the source tree is evaluated against the written candidate policy",
                "source-syntax evaluation does not prove compiled or runtime correctness",
            )
        })
    } else {
        // Nothing was persisted and no write target was requested; the
        // candidate lives only on stdout, so there is nothing a proof
        // command could evaluate.
        None
    };
    let (result_class, posture) = if !complete {
        (ResultClassV1::PartialData, CoreCommandPostureV1::Blocking)
    } else if live_update && !dry_run {
        (ResultClassV1::Completed, CoreCommandPostureV1::Satisfied)
    } else {
        (ResultClassV1::Completed, CoreCommandPostureV1::Advisory)
    };
    let operation_effects = if live_update && !dry_run {
        CoreCommandEffectsV1 {
            reads_repository: true,
            writes_repository: true,
            executes_repository_code: false,
            invokes_network: false,
            write_paths: write_path.clone().into_iter().collect(),
            explicit_non_effects: vec![
                "does not execute repository code or external evidence tools".to_string(),
            ],
        }
    } else if candidate_write && !dry_run {
        CoreCommandEffectsV1 {
            reads_repository: true,
            writes_repository: true,
            executes_repository_code: false,
            invokes_network: false,
            write_paths: write_path.clone().into_iter().collect(),
            explicit_non_effects: vec![
                "does not update the discovered live policy unless --update is used".to_string(),
                "does not execute repository code or external evidence tools".to_string(),
            ],
        }
    } else {
        CoreCommandEffectsV1::read_only(vec![
            "does not persist a policy entry in this operation".to_string(),
            "does not execute repository code or external evidence tools".to_string(),
        ])
    };
    let message = if dry_run {
        format!("would add {kind} entry {entry_id} for {scope}")
    } else if live_update {
        format!("added {kind} entry {entry_id} for {scope}")
    } else if candidate_write {
        format!("wrote candidate {kind} entry {entry_id} for {scope}")
    } else {
        format!("generated candidate {kind} entry {entry_id} for {scope}")
    };
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "add".to_string(),
        mode: None,
        profile: None,
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::Worktree,
            repository_identity,
            portable_identity,
            base: None,
            head: None,
            paths: write_path.into_iter().collect(),
            limitations: vec![
                "the current worktree result is not bound to a commit, tree, or Git-index identity"
                    .to_string(),
            ],
        },
        result_class,
        posture,
        completeness,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: if dry_run {
                "add.preview".to_string()
            } else if live_update {
                "add.live_entry".to_string()
            } else {
                "add.candidate_entry".to_string()
            },
            message,
        },
        primary_action: Some(primary_action),
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects,
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new("selected policy entry and write posture only")
            .with_limitations(vec![
                "human ownership, reason, evidence, and scope remain operator claims".to_string(),
                "the summary does not prove compiled or runtime correctness".to_string(),
            ]),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AddPlanSummaryFactsV1 {
    pub repository_identity: String,
    pub portable_identity: String,
    pub policy_path: String,
    pub added_allow_id: String,
    pub targeted_recheck: String,
    pub full_check_argv: Vec<String>,
    pub completeness: CompletenessV1,
}

pub fn core_command_summary_from_add_plan(
    facts: AddPlanSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let AddPlanSummaryFactsV1 {
        repository_identity,
        portable_identity,
        policy_path,
        added_allow_id,
        targeted_recheck,
        full_check_argv,
        completeness,
    } = facts;
    let matched = targeted_recheck == "matched";
    let (result_class, posture) = if matched && completeness == CompletenessV1::Complete {
        (ResultClassV1::Completed, CoreCommandPostureV1::Satisfied)
    } else if matched {
        (ResultClassV1::PartialData, CoreCommandPostureV1::Blocking)
    } else {
        (ResultClassV1::Findings, CoreCommandPostureV1::Blocking)
    };
    let next_proof = CoreCommandActionV1::command(
        "add_from_plan.full_no_new_check",
        "Run the full no-new check from the application receipt",
        "cargo-allow",
        full_check_argv,
    )
    .with_contract(
        "the targeted recheck covers only the planned finding",
        "the current source tree is evaluated under the exact receipt check argv",
        "source-syntax evaluation does not prove compiled or runtime correctness",
    );
    let message = if matched {
        format!("applied plan for {added_allow_id}; targeted recheck matched the selected finding")
    } else {
        format!(
            "applied plan for {added_allow_id}, but targeted recheck reported {targeted_recheck}"
        )
    };
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "add_from_plan".to_string(),
        mode: Some("update".to_string()),
        profile: None,
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::Worktree,
            repository_identity,
            portable_identity,
            base: None,
            head: None,
            paths: vec![policy_path.clone()],
            limitations: vec![
                "the plan and source bindings were checked for this application, not for future replays"
                    .to_string(),
            ],
        },
        result_class,
        posture,
        completeness,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: if matched {
                "add_from_plan.applied".to_string()
            } else {
                "add_from_plan.targeted_recheck_failed".to_string()
            },
            message,
        },
        primary_action: None,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: CoreCommandEffectsV1 {
            reads_repository: true,
            writes_repository: true,
            executes_repository_code: false,
            invokes_network: false,
            write_paths: vec![policy_path],
            explicit_non_effects: vec![
                "does not approve human ownership, reason, or evidence claims".to_string(),
                "does not execute repository code or external evidence tools".to_string(),
            ],
        },
        next_proof: Some(next_proof),
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(
            "one exact plan-bound policy mutation and targeted recheck only",
        )
        .with_limitations(vec![
            "stale or conflicting plans are rejected without mutation before this success projection"
                .to_string(),
            "the full no-new check remains required for repository-wide proof".to_string(),
        ]),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefreshSummaryFactsV1 {
    pub repository_identity: String,
    pub portable_identity: String,
    /// Source-tree root in portable display form, so suggested argv can name
    /// `--root` and stay executable from any working directory (#4393).
    pub root_path: String,
    pub policy_path: String,
    pub allow_id: String,
    pub write_requested: bool,
    pub dry_run: bool,
    pub completeness: CompletenessV1,
}

pub fn core_command_summary_from_refresh(
    facts: RefreshSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let RefreshSummaryFactsV1 {
        repository_identity,
        portable_identity,
        root_path,
        policy_path,
        allow_id,
        write_requested,
        dry_run: _,
        completeness,
    } = facts;
    let apply_action = CoreCommandActionV1::command(
        "refresh.apply",
        "Apply the reviewed location refresh",
        "cargo-allow",
        super::rooted_command_args(
            &root_path,
            &[
                "refresh".to_string(),
                "--allow-id".to_string(),
                allow_id.clone(),
                "--config".to_string(),
                policy_path.clone(),
                "--write".to_string(),
            ],
        ),
    )
    .with_write_posture(
        CoreCommandWritePostureV1::LiveMutation,
        vec![policy_path.clone()],
    )
    .with_contract(
        "the preview records the selected location-drift refresh only",
        "the selected entry's last_seen location is updated in the named policy",
        "refresh does not approve human ownership or prove repository-wide posture",
    );
    let complete = completeness == CompletenessV1::Complete;
    let (result_class, posture, primary_action, effects, next_proof) = if write_requested {
        (
            if complete {
                ResultClassV1::Completed
            } else {
                ResultClassV1::PartialData
            },
            if complete {
                CoreCommandPostureV1::Satisfied
            } else {
                CoreCommandPostureV1::Blocking
            },
            Some(
                CoreCommandActionV1::command(
                    "refresh.inspect_entry",
                    "Inspect the refreshed entry",
                    "cargo-allow",
                    super::rooted_command_args(
                        &root_path,
                        &["explain".to_string(), allow_id.clone()],
                    ),
                )
                .with_contract(
                    "refresh confirms one selected location-drift update",
                    "the entry's retained metadata and refreshed location are shown",
                    "entry inspection does not prove the repository passes no-new",
                ),
            ),
            CoreCommandEffectsV1 {
                reads_repository: true,
                writes_repository: true,
                executes_repository_code: false,
                invokes_network: false,
                write_paths: vec![policy_path.clone()],
                explicit_non_effects: vec![
                    "does not execute repository code or external evidence tools".to_string(),
                ],
            },
            Some(
                CoreCommandActionV1::command(
                    "refresh.full_no_new_check",
                    "Run the enforcing no-new check",
                    "cargo-allow",
                    super::rooted_command_args(
                        &root_path,
                        &[
                            "check".to_string(),
                            "--mode".to_string(),
                            "no-new".to_string(),
                        ],
                    ),
                )
                .with_contract(
                    "targeted entry inspection is not full repository proof",
                    "the current source tree is evaluated under the no-new gate",
                    "source-syntax evaluation does not prove compiled or runtime correctness",
                ),
            ),
        )
    } else {
        (
            if complete {
                ResultClassV1::Completed
            } else {
                ResultClassV1::PartialData
            },
            if completeness == CompletenessV1::Complete {
                CoreCommandPostureV1::Advisory
            } else {
                CoreCommandPostureV1::Blocking
            },
            Some(apply_action),
            CoreCommandEffectsV1::read_only(vec![
                "does not update the policy until --write is used".to_string(),
                "does not execute repository code or external evidence tools".to_string(),
            ]),
            None,
        )
    };
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "refresh".to_string(),
        mode: Some(if write_requested {
            "write".to_string()
        } else {
            "preview".to_string()
        }),
        profile: None,
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::Worktree,
            repository_identity,
            portable_identity,
            base: None,
            head: None,
            paths: vec![policy_path.clone()],
            limitations: vec![
                "the summary is scoped to the selected location-drift entry and current worktree"
                    .to_string(),
            ],
        },
        result_class,
        posture,
        completeness,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: if write_requested {
                "refresh.written".to_string()
            } else {
                "refresh.preview".to_string()
            },
            message: if write_requested {
                format!("refreshed location for {allow_id} in {policy_path}")
            } else {
                format!("previewed location refresh for {allow_id} in {policy_path}")
            },
        },
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: effects,
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(
            "one selected location-drift last_seen update and its write posture only",
        )
        .with_limitations(vec![
            "human ownership, reason, and evidence remain operator claims".to_string(),
            "refresh does not prove compiled or runtime correctness".to_string(),
        ]),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PruneSummaryFactsV1 {
    pub repository_identity: String,
    pub portable_identity: String,
    /// Source-tree root in portable display form, so suggested argv can name
    /// `--root` (or `git -C`) and stay executable from any working directory
    /// (#4393).
    pub root_path: String,
    pub policy_path: String,
    pub candidate_count: usize,
    pub allow_id: Option<String>,
    pub include_untracked: bool,
    pub write_requested: bool,
    pub dry_run: bool,
    pub completeness: CompletenessV1,
}

pub fn core_command_summary_from_prune(
    facts: PruneSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let PruneSummaryFactsV1 {
        repository_identity,
        portable_identity,
        root_path,
        policy_path,
        candidate_count,
        allow_id,
        include_untracked,
        write_requested,
        dry_run: _,
        completeness,
    } = facts;
    let complete = completeness == CompletenessV1::Complete;
    let changed = write_requested && candidate_count > 0;
    let primary_action = if changed {
        Some(
            CoreCommandActionV1::command(
                "prune.recover_diff",
                "Inspect the policy diff for recovery",
                "git",
                vec![
                    "-C".to_string(),
                    root_path.clone(),
                    "diff".to_string(),
                    "--".to_string(),
                    policy_path.clone(),
                ],
            )
            .with_contract(
                "prune removed only the selected stale policy entries",
                "the exact policy diff shows the recoverable removal",
                "the diff does not prove the repository passes no-new",
            ),
        )
    } else if candidate_count > 0 {
        let mut args = vec![
            "prune".to_string(),
            "--stale".to_string(),
            "--config".to_string(),
            policy_path.clone(),
        ];
        if let Some(id) = allow_id {
            args.push(format!("--allow-id={id}"));
        }
        if include_untracked {
            args.push("--include-untracked".to_string());
        }
        args.push("--write".to_string());
        let args = super::rooted_command_args(&root_path, &args);
        Some(
            CoreCommandActionV1::command(
                "prune.apply",
                "Apply the reviewed stale-entry removal",
                "cargo-allow",
                args,
            )
            .with_write_posture(
                CoreCommandWritePostureV1::LiveMutation,
                vec![policy_path.clone()],
            )
            .with_contract(
                "the preview identifies stale entries without changing policy bytes",
                "the selected stale entries are removed from the named policy",
                "prune does not approve human ownership or prove repository-wide posture",
            ),
        )
    } else {
        None
    };
    let (result_class, posture) = if !complete {
        (ResultClassV1::PartialData, CoreCommandPostureV1::Blocking)
    } else if candidate_count == 0 || changed {
        (ResultClassV1::Completed, CoreCommandPostureV1::Satisfied)
    } else {
        (ResultClassV1::Completed, CoreCommandPostureV1::Advisory)
    };
    let effects = if changed {
        CoreCommandEffectsV1 {
            reads_repository: true,
            writes_repository: true,
            executes_repository_code: false,
            invokes_network: false,
            write_paths: vec![policy_path.clone()],
            explicit_non_effects: vec![
                "does not execute repository code or external evidence tools".to_string(),
            ],
        }
    } else {
        CoreCommandEffectsV1::read_only(vec![
            if candidate_count == 0 {
                "no stale entries required removal; policy bytes were unchanged".to_string()
            } else {
                "does not update the policy until --write is used".to_string()
            },
            "does not execute repository code or external evidence tools".to_string(),
        ])
    };
    let next_proof = if changed {
        Some(
            CoreCommandActionV1::command(
                "prune.full_no_new_check",
                "Run the enforcing no-new check",
                "cargo-allow",
                super::rooted_command_args(
                    &root_path,
                    &[
                        "check".to_string(),
                        "--mode".to_string(),
                        "no-new".to_string(),
                    ],
                ),
            )
            .with_contract(
                "policy diff inspection is not full repository proof",
                "the current source tree is evaluated under the no-new gate",
                "source-syntax evaluation does not prove compiled or runtime correctness",
            ),
        )
    } else {
        None
    };
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "prune".to_string(),
        mode: Some(if changed {
            "write".to_string()
        } else {
            "preview".to_string()
        }),
        profile: None,
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::Worktree,
            repository_identity,
            portable_identity,
            base: None,
            head: None,
            paths: vec![policy_path.clone()],
            limitations: vec![
                "the summary is scoped to stale-entry selection and the current worktree"
                    .to_string(),
            ],
        },
        result_class,
        posture,
        completeness,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: if candidate_count == 0 {
                "prune.no_candidates".to_string()
            } else if changed {
                "prune.written".to_string()
            } else {
                "prune.preview".to_string()
            },
            message: if candidate_count == 0 {
                "no stale entries required removal".to_string()
            } else if changed {
                format!(
                    "removed {candidate_count} stale entr{} from {policy_path}",
                    if candidate_count == 1 { "y" } else { "ies" }
                )
            } else {
                format!(
                    "previewed removal of {candidate_count} stale entr{} from {policy_path}",
                    if candidate_count == 1 { "y" } else { "ies" }
                )
            },
        },
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: effects,
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(
            "stale-entry selection and policy removal posture only",
        )
        .with_limitations(vec![
            "human ownership, reason, and evidence remain operator claims".to_string(),
            "prune does not prove compiled or runtime correctness".to_string(),
        ]),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrateSummaryFactsV1 {
    pub repository_identity: String,
    pub portable_identity: String,
    pub root_path: String,
    pub output_path: String,
    pub portable_output: bool,
    pub input_path: String,
    pub entry_count: usize,
    pub update: bool,
    pub force: bool,
    pub complete_inventory: bool,
}

pub fn core_command_summary_from_migrate(
    facts: MigrateSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let MigrateSummaryFactsV1 {
        repository_identity,
        portable_identity,
        root_path,
        output_path,
        portable_output,
        input_path,
        entry_count,
        update,
        force,
        complete_inventory,
    } = facts;
    let live = update || force;
    let repository_write = live && portable_output;
    let completeness = if complete_inventory {
        CompletenessV1::Complete
    } else {
        CompletenessV1::Partial
    };
    let primary_action = if repository_write {
        Some(
            CoreCommandActionV1::command(
                "migrate.recover_diff",
                "Inspect the migrated policy diff",
                "git",
                vec![
                    "-C".to_string(),
                    root_path.clone(),
                    "diff".to_string(),
                    "--".to_string(),
                    output_path.clone(),
                ],
            )
            .with_contract(
                "migration wrote the named policy target",
                "the exact diff shows the recoverable migration change",
                "the diff does not prove migrated entries are correct or owned",
            ),
        )
    } else if portable_output {
        Some(
            CoreCommandActionV1::command(
                "migrate.review_candidate",
                "Review the generated candidate policy",
                "cargo-allow",
                vec![
                    "list".to_string(),
                    "--config".to_string(),
                    output_path.clone(),
                    "--root".to_string(),
                    root_path.clone(),
                ],
            )
            .with_contract(
                "migration created a candidate policy without live replacement",
                "the candidate is reviewed before adoption",
                "candidate review does not authorize or update the live ledger",
            ),
        )
    } else {
        None
    };
    let next_proof = (repository_write && complete_inventory).then(|| {
        CoreCommandActionV1::command(
            "migrate.full_no_new_check",
            "Run the enforcing no-new check",
            "cargo-allow",
            vec![
                "check".to_string(),
                "--mode".to_string(),
                "no-new".to_string(),
                "--config".to_string(),
                output_path.clone(),
                "--root".to_string(),
                root_path.clone(),
            ],
        )
        .with_contract(
            "migration summary and diff inspection are not full repository proof",
            "the current source tree is evaluated under the no-new gate",
            "source-syntax evaluation does not prove compiled or runtime correctness",
        )
    });
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "migrate".to_string(),
        mode: Some(if update {
            "update".to_string()
        } else if force {
            "force".to_string()
        } else {
            "candidate".to_string()
        }),
        profile: None,
        subject: CoreSourceSubjectV1 {
            kind: CoreSourceSubjectKindV1::Worktree,
            repository_identity,
            portable_identity,
            base: None,
            head: None,
            paths: vec![output_path.clone(), input_path],
            limitations: vec![
                "migration compatibility and entry ownership remain operator claims".to_string(),
            ],
        },
        result_class: if complete_inventory {
            ResultClassV1::Completed
        } else {
            ResultClassV1::PartialData
        },
        posture: if complete_inventory {
            if repository_write {
                CoreCommandPostureV1::Satisfied
            } else {
                CoreCommandPostureV1::Advisory
            }
        } else {
            CoreCommandPostureV1::Blocking
        },
        completeness,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: if live {
                "migrate.written".to_string()
            } else {
                "migrate.candidate".to_string()
            },
            message: format!(
                "{} {entry_count} migrated entr{} to {output_path}",
                if live {
                    "wrote"
                } else {
                    "created candidate with"
                },
                if entry_count == 1 { "y" } else { "ies" }
            ),
        },
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: CoreCommandEffectsV1 {
            reads_repository: true,
            writes_repository: portable_output,
            executes_repository_code: false,
            invokes_network: false,
            write_paths: if portable_output {
                vec![output_path]
            } else {
                Vec::new()
            },
            explicit_non_effects: if portable_output {
                vec!["does not execute repository code or external evidence tools".to_string()]
            } else {
                vec![
                    "the external candidate output path is intentionally omitted from portable summary paths"
                        .to_string(),
                    "does not execute repository code or external evidence tools".to_string(),
                ]
            },
        },
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new("migration output and replacement posture only")
            .with_limitations(vec![
                "migration does not prove human ownership or evidence quality".to_string(),
                "migration does not prove compiled or runtime correctness".to_string(),
            ]),
    })
}

/// Read-only inputs of a diff. Output destinations and draft writes never
/// belong in a suggested command. A selected note directory enables the gate.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiffSelection<'a> {
    pub config: Option<&'a Path>,
    pub kind: Option<&'a str>,
    pub include_untracked: bool,
    pub revisions_dir: Option<&'a Path>,
    pub missing_change_notes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffSummaryFactsV1<'a> {
    pub repository_identity: String,
    pub portable_identity: String,
    pub root_path: &'a Path,
    pub selection: DiffSelection<'a>,
    pub base: String,
    pub head: Option<String>,
    pub result_class: ResultClassV1,
    pub completeness: CompletenessV1,
    pub currentness: CurrentnessV1,
    pub current_failures: usize,
    pub failed: bool,
}

pub fn core_command_summary_from_diff(
    facts: DiffSummaryFactsV1<'_>,
) -> Result<CoreCommandSummaryV1, String> {
    let DiffSummaryFactsV1 {
        repository_identity,
        portable_identity,
        root_path,
        selection,
        base,
        head,
        result_class,
        completeness,
        currentness,
        current_failures,
        failed,
    } = facts;
    let comparison_complete = result_class == ResultClassV1::Completed;
    let scanner_partial = result_class == ResultClassV1::PartialData;
    let result_class = if failed && comparison_complete {
        ResultClassV1::Findings
    } else {
        result_class
    };
    let posture = if failed {
        CoreCommandPostureV1::Blocking
    } else {
        CoreCommandPostureV1::Satisfied
    };
    let reason = if comparison_complete && failed && selection.missing_change_notes > 0 {
        let mut message = match selection.missing_change_notes {
            1 => "1 policy change needs a matching revision note".to_string(),
            count => format!("{count} policy changes need matching revision notes"),
        };
        match current_failures {
            0 => {}
            1 => message.push_str(" and 1 current failure remains"),
            count => message.push_str(&format!(" and {count} current failures remain")),
        }
        CoreCommandReasonV1 {
            code: "diff.missing_change_notes".to_string(),
            message,
        }
    } else if comparison_complete && failed {
        CoreCommandReasonV1 {
            code: "diff.blocking_findings".to_string(),
            message: if current_failures == 0 {
                "policy changes block the revision comparison".to_string()
            } else if current_failures == 1 {
                "1 current finding requires attention".to_string()
            } else {
                format!("{current_failures} current findings require attention")
            },
        }
    } else if result_class == ResultClassV1::Completed {
        CoreCommandReasonV1 {
            code: "diff.satisfied".to_string(),
            message: "the selected revisions have a complete diff posture".to_string(),
        }
    } else {
        CoreCommandReasonV1 {
            code: format!("diff.{}", result_class.as_str()),
            message: format!(
                "the selected revision comparison is not complete ({} failure(s) remain)",
                current_failures
            ),
        }
    };
    let primary_action = failed.then(|| {
        let Some(args) = selection.diff_args(root_path, &base, head.as_deref()) else {
            return CoreCommandActionV1::decision(
                "diff.review_selection",
                "Review the comparison locally with the original paths",
            ).with_contract(
                "one of the selected paths cannot be represented in the suggested command",
                "the operator can inspect the original report without changing the selection",
                "manual review alone does not satisfy the gate",
            );
        };
        if comparison_complete {
            CoreCommandActionV1::command(
                "diff.inspect_policy_repairs",
                "Inspect the exact policy and finding repairs",
                "cargo-allow",
                args,
            )
            .with_contract(
                "the complete diff found policy or source-exception posture that blocks the gate",
                "the exact revision report exposes the policy and finding repairs to review",
                "the report does not apply policy changes or prove compiled/runtime behavior",
            )
        } else if scanner_partial {
            CoreCommandActionV1::command(
                "diff.inspect_scanner_repair",
                "Inspect revision scanner coverage before policy repair",
                "cargo-allow",
                args,
            )
            .with_contract(
                "one or both revision scans are partial, so apparent movement is not policy-repair evidence",
                "the exact revision report identifies which side lacks complete scanner coverage",
                "rerunning a partial scan does not convert indeterminate movement into an improvement",
            )
        } else {
            CoreCommandActionV1::command(
                "diff.inspect_incomplete_report",
                "Inspect the incomplete revision comparison",
                "cargo-allow",
                args,
            )
            .with_contract(
                "the revision comparison did not produce complete posture evidence",
                "the exact revision report preserves the incomplete result classification",
                "an incomplete report does not establish policy movement or repository cleanliness",
            )
        }
    });
    // The independent worktree proof covers all kinds. A selected policy
    // and untracked inputs must still carry over to that proof.
    let next_proof = if !failed && result_class == ResultClassV1::Completed {
        let check = vec![
            "check".to_string(),
            "--mode".to_string(),
            "no-new".to_string(),
        ];
        selection.scan_args(root_path, check).map(|args| {
            CoreCommandActionV1::command(
                "diff.rerun_no_new",
                "Run the enforcing no-new check",
                "cargo-allow",
                args,
            )
            .with_contract(
                "diff is comparative evidence, not the repository enforcement gate",
                "the current repository posture is evaluated under no-new",
                "source-syntax evaluation does not prove compiled or runtime correctness",
            )
        })
    } else {
        None
    };
    let mut subject = CoreSourceSubjectV1 {
        kind: CoreSourceSubjectKindV1::CommittedRange,
        repository_identity,
        portable_identity,
        base: Some(base),
        head,
        paths: Vec::new(),
        limitations: Vec::new(),
    };
    if subject.head.is_none() {
        subject.limitations.push(
            "the comparison head is the current worktree rather than an explicitly pinned revision"
                .to_string(),
        );
    }
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: env!("CARGO_PKG_VERSION").to_string(),
        operation: "diff".to_string(),
        mode: None,
        profile: None,
        subject,
        result_class,
        posture,
        completeness,
        currentness,
        reason,
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: CoreCommandEffectsV1::read_only(vec![
            "does not modify source, policy, Git, hooks, workflows, or GitHub settings".to_string(),
            "does not execute repository code or external evidence tools".to_string(),
        ]),
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(
            "revision comparison and source-exception posture only",
        )
        .with_limitations(vec![
            "macro expansion, type information, MIR, control flow, and data flow were not analyzed"
                .to_string(),
            "a complete diff does not establish release readiness or runtime correctness"
                .to_string(),
        ]),
    })
}

impl DiffSelection<'_> {
    fn diff_args(&self, root: &Path, base: &str, head: Option<&str>) -> Option<Vec<String>> {
        let mut args = vec!["diff".to_string(), "--base".to_string(), base.to_string()];
        if let Some(head) = head {
            args.extend(["--head".to_string(), head.to_string()]);
        }
        if let Some(kind) = self.kind {
            args.extend(["--kind".to_string(), kind.to_string()]);
        }
        if let Some(directory) = self.revisions_dir {
            args.push("--require-change-note".to_string());
            if directory != Path::new(".allow/revisions") {
                args.push(format!("--revisions-dir={}", directory.to_str()?));
            }
        }
        args.extend(["--format".to_string(), "json".to_string()]);
        self.scan_args(root, args)
    }

    fn scan_args(&self, root: &Path, mut args: Vec<String>) -> Option<Vec<String>> {
        if let Some(path) = self.config {
            // Joined spelling also accepts a path with a leading dash.
            args.push(format!("--config={}", path.to_str()?));
        }
        if self.include_untracked {
            args.push("--include-untracked".to_string());
        }
        let root = root.to_str()?;
        #[cfg(windows)]
        let root = &allow_report::source_tree_path_text(Path::new(root));
        Some(super::rooted_command_args(root, &args))
    }
}

pub fn core_command_summary_from_adoption_plan(
    plan: &allow_report::CoreAdoptionPlanV1,
) -> Result<CoreCommandSummaryV1, String> {
    let (result_class, posture) = adoption_result(plan.bootstrap_disposition);
    let completeness = match plan.inventory.completeness {
        allow_report::InventoryCompleteness::Complete => CompletenessV1::Complete,
        allow_report::InventoryCompleteness::Partial => CompletenessV1::Partial,
        allow_report::InventoryCompleteness::Unknown => CompletenessV1::Unknown,
    };
    let primary_action = action_from_adoption(&plan.primary_action, &plan.may_write_paths)?;
    let (next_proof_index, next_proof) = match plan
        .follow_up_actions
        .iter()
        .enumerate()
        .find(|(_, action)| action.kind == allow_report::AdoptionActionKind::RunNoNewCheck)
    {
        Some((index, action)) => (Some(index), Some(action_from_adoption(action, &[])?)),
        None => (None, None),
    };
    let additional_action_count = plan
        .follow_up_actions
        .len()
        .saturating_sub(usize::from(next_proof_index.is_some()));

    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: plan.tool_version.clone(),
        operation: "adopt".to_string(),
        mode: None,
        profile: None,
        subject: adoption_subject(plan),
        result_class,
        posture,
        completeness,
        currentness: CurrentnessV1::Current,
        reason: CoreCommandReasonV1 {
            code: format!(
                "adoption.{}",
                bootstrap_disposition_code(plan.bootstrap_disposition)
            ),
            message: plan.primary_action.reason.clone(),
        },
        primary_action: Some(primary_action),
        additional_action_count,
        additional_actions_ref: (additional_action_count > 0).then_some(format!(
            "core_adoption_plan.follow_up_actions?exclude_index={}",
            next_proof_index
                .map(|index| index.to_string())
                .unwrap_or_else(|| "none".to_string())
        )),
        operation_effects: CoreCommandEffectsV1::read_only(plan.explicit_non_effects.clone()),
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: ClaimBoundaryV1::new(plan.claim_boundary.clone())
            .with_limitations(plan.limitations.clone()),
    })
}

/// Describe the adoption subject in the same grammar `audit`, `check`, and
/// `doctor` use: the content-addressed repository identity stays in
/// `repository_identity`, while `portable_identity` names the evaluated subject
/// kind and inventory mode.
fn adoption_subject(plan: &allow_report::CoreAdoptionPlanV1) -> CoreSourceSubjectV1 {
    let mode = match plan.inventory.mode {
        allow_report::InventoryMode::GitTracked => "git_tracked",
        allow_report::InventoryMode::Filesystem => "filesystem",
        allow_report::InventoryMode::Unknown => "unknown",
    };
    let mut subject = CoreSourceSubjectV1::worktree(
        plan.repository_identity.clone(),
        format!("worktree:{mode}:current-unpinned"),
    );
    subject.limitations.push(
        "the current worktree result is not bound to a commit, tree, or Git-index identity"
            .to_string(),
    );
    subject
        .limitations
        .extend(plan.inventory.limitations.iter().cloned());
    subject
}

fn adoption_result(
    disposition: allow_report::BootstrapDisposition,
) -> (ResultClassV1, CoreCommandPostureV1) {
    match disposition {
        allow_report::BootstrapDisposition::CleanNoPolicy
        | allow_report::BootstrapDisposition::ExistingPolicyHealthy => {
            (ResultClassV1::Completed, CoreCommandPostureV1::Satisfied)
        }
        allow_report::BootstrapDisposition::FindingsNoPolicy
        | allow_report::BootstrapDisposition::ExistingPolicyHasNewFindings
        | allow_report::BootstrapDisposition::ExistingPolicyNeedsRepair => {
            (ResultClassV1::Findings, CoreCommandPostureV1::Advisory)
        }
        allow_report::BootstrapDisposition::PartialInventory => {
            (ResultClassV1::PartialData, CoreCommandPostureV1::Blocking)
        }
        allow_report::BootstrapDisposition::InvalidPolicy => (
            ResultClassV1::MalformedInput,
            CoreCommandPostureV1::Blocking,
        ),
        allow_report::BootstrapDisposition::UnsupportedRepositoryState => {
            (ResultClassV1::Unsupported, CoreCommandPostureV1::Blocking)
        }
        allow_report::BootstrapDisposition::InstrumentFailure => (
            ResultClassV1::InstrumentFailure,
            CoreCommandPostureV1::Blocking,
        ),
    }
}

fn bootstrap_disposition_code(disposition: allow_report::BootstrapDisposition) -> &'static str {
    match disposition {
        allow_report::BootstrapDisposition::CleanNoPolicy => "clean_no_policy",
        allow_report::BootstrapDisposition::FindingsNoPolicy => "findings_no_policy",
        allow_report::BootstrapDisposition::ExistingPolicyHealthy => "existing_policy_healthy",
        allow_report::BootstrapDisposition::ExistingPolicyHasNewFindings => {
            "existing_policy_has_new_findings"
        }
        allow_report::BootstrapDisposition::ExistingPolicyNeedsRepair => {
            "existing_policy_needs_repair"
        }
        allow_report::BootstrapDisposition::PartialInventory => "partial_inventory",
        allow_report::BootstrapDisposition::InvalidPolicy => "invalid_policy",
        allow_report::BootstrapDisposition::UnsupportedRepositoryState => {
            "unsupported_repository_state"
        }
        allow_report::BootstrapDisposition::InstrumentFailure => "instrument_failure",
    }
}

fn action_from_adoption(
    action: &allow_report::AdoptionAction,
    may_write_paths: &[String],
) -> Result<CoreCommandActionV1, String> {
    let mut argv = action.argv.iter();
    let Some(program) = argv.next() else {
        return Err("adoption action argv must include a program".to_string());
    };
    let (write_posture, write_paths) = match action.write_posture {
        allow_report::WritePosture::ReadOnly => (CoreCommandWritePostureV1::ReadOnly, Vec::new()),
        allow_report::WritePosture::PreviewOnly => {
            (CoreCommandWritePostureV1::PreviewOnly, Vec::new())
        }
        allow_report::WritePosture::MayWrite if may_write_paths.is_empty() => {
            return Err(
                "adoption MayWrite action requires policy.path-derived may_write_paths".to_string(),
            );
        }
        allow_report::WritePosture::MayWrite => (
            CoreCommandWritePostureV1::LiveMutation,
            may_write_paths.to_vec(),
        ),
    };

    let args: Vec<String> = argv.cloned().collect();
    if let Some(placeholder) = args
        .iter()
        .find(|argument| is_unsubstituted_placeholder(argument))
    {
        // #4393: a template argv is not executable as printed (`why "<finding>"
        // --plan` exits with a usage error), and the plan's facts carry counts,
        // not the finding/plan/id reference the placeholder stands for, so the
        // projection cannot substitute it either. The step is therefore the
        // decision route the operator grammar already defines: the template and
        // its named input move into `expected_effect`, `args` stays empty, and
        // no consumer mistakes the Next line for a copyable command.
        return Ok(CoreCommandActionV1::decision(
            format!("adoption.{}", action.kind.as_str()),
            format!(
                "Choose the concrete input for the {} step",
                action.kind.as_str()
            ),
        )
        .with_write_posture(write_posture, write_paths)
        .with_contract(
            action.reason.clone(),
            format!(
                "the step is not executable as printed: {} — substitute a concrete value for {} from this command's detailed artifact to run it; the summary does not choose the input",
                super::render::render_argv_for_display(program, &args),
                placeholder
            ),
            "The action must be re-evaluated against current command-specific inputs; this summary does not execute it.",
        ));
    }

    Ok(CoreCommandActionV1::command(
        format!("adoption.{}", action.kind.as_str()),
        format!("Run {}", action.kind.as_str()),
        program.clone(),
        args,
    )
    .with_write_posture(write_posture, write_paths)
    .with_contract(
        action.reason.clone(),
        action.expected_result.clone(),
        "The action must be re-evaluated against current command-specific inputs; this summary does not execute it.",
    ))
}

/// An adoption argv argument that names an input rather than carrying one.
///
/// The adoption plan spells unresolved inputs as angle-bracket tokens
/// (`<finding>`, `<plan>`, `<allow-id>`); the same syntax is what the
/// regression test asserts can never reach a summary `args` element (#4393).
/// The token may also be embedded in a larger argument (`--from-plan=<plan>`,
/// #4406), so an opening bracket followed by a closing bracket anywhere in
/// the word is enough; a bare `<` or `>` alone stays executable.
fn is_unsubstituted_placeholder(argument: &str) -> bool {
    let trimmed = argument.trim();
    // True exactly when a `>` follows some `<`: every `split('<')` segment
    // after the first is the remainder of the word past an opening bracket.
    trimmed.split('<').skip(1).any(|rest| rest.contains('>'))
}

/// Doctor facts required to project the common operator summary.
///
/// These are read from the already-built [`allow_report::DoctorReport`] inputs.
/// The adapter does not rescan source, reload policy, or re-evaluate evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DoctorSummaryFactsV1 {
    pub tool_version: String,
    pub subject: CoreSourceSubjectV1,
    /// Source-tree root in portable display form, so suggested argv can name
    /// `--root` and stay executable from any working directory (#4393).
    pub root_path: String,
    pub completeness: CompletenessV1,
    pub coverage_limitation: Option<String>,
    pub config_present: bool,
    pub config_valid: Option<bool>,
    pub config_diagnostic: Option<String>,
    /// `None` means evidence health was not probed, which is never the same as
    /// zero defects and must not render as a satisfied result.
    pub broken_evidence_links: Option<usize>,
    pub weak_evidence_references: Option<usize>,
    pub claim_boundary: ClaimBoundaryV1,
}

/// Project `doctor` onto the common operator summary.
///
/// Doctor is a read-only diagnosis. It never repairs policy, so a non-green
/// posture selects the smallest safe *diagnostic or repair-planning* route
/// rather than a mutation. Where the repair is a repository judgment (invalid
/// or absent policy), the summary emits a decision action instead of guessing
/// a preferred command.
pub fn core_command_summary_from_doctor(
    facts: DoctorSummaryFactsV1,
) -> Result<CoreCommandSummaryV1, String> {
    let (result_class, posture, reason, primary_action) = doctor_disposition(&facts);
    // The enforcing gate is only a meaningful next step when the diagnosis
    // actually covered the repository. A partial, malformed, unprobed, or
    // otherwise inconclusive world must not imply that running `check` would
    // prove anything.
    let next_proof = (facts.completeness == CompletenessV1::Complete
        && matches!(
            result_class,
            ResultClassV1::Completed | ResultClassV1::Findings
        ))
    .then(|| {
        CoreCommandActionV1::command(
            "doctor.full_no_new_check",
            "Run the enforcing no-new check",
            "cargo-allow",
            super::rooted_command_args(
                &facts.root_path,
                &[
                    "check".to_string(),
                    "--mode".to_string(),
                    "no-new".to_string(),
                ],
            ),
        )
        .with_contract(
            "doctor diagnoses setup health and never enforces the source-exception gate",
            "the current repository is evaluated under the no-new gate",
            "the source-syntax gate does not prove compiled or runtime correctness",
        )
    });

    let mut subject = facts.subject;
    if let Some(limitation) = facts.coverage_limitation {
        subject.limitations.push(limitation);
    }

    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: facts.tool_version,
        operation: "doctor".to_string(),
        mode: None,
        profile: None,
        subject,
        result_class,
        posture,
        completeness: facts.completeness,
        currentness: CurrentnessV1::Current,
        reason,
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects: CoreCommandEffectsV1::read_only(vec![
            "does not modify source, policy, Git, hooks, workflows, or GitHub settings".to_string(),
            "does not repair, extend, or authorize any source exception".to_string(),
            "does not execute repository code or external evidence tools".to_string(),
        ]),
        next_proof,
        artifacts: Vec::new(),
        claim_boundary: facts.claim_boundary,
    })
}

fn doctor_disposition(
    facts: &DoctorSummaryFactsV1,
) -> (
    ResultClassV1,
    CoreCommandPostureV1,
    CoreCommandReasonV1,
    Option<CoreCommandActionV1>,
) {
    // Ordered most- to least-fundamental. An invalid policy is checked before
    // coverage because every later evidence fact is read through that policy.
    if facts.config_present && facts.config_valid != Some(true) {
        return (
            ResultClassV1::MalformedInput,
            CoreCommandPostureV1::DecisionRequired,
            CoreCommandReasonV1 {
                code: "doctor.invalid_policy_config".to_string(),
                message: facts.config_diagnostic.clone().unwrap_or_else(|| {
                    "the discovered policy configuration is not valid".to_string()
                }),
            },
            Some(
                CoreCommandActionV1::decision(
                    "doctor.repair_policy_config",
                    "Repair the invalid policy configuration",
                )
                .with_contract(
                    "a malformed policy cannot be repaired automatically without inventing repository judgment",
                    "a maintainer corrects the reported configuration defect at its source",
                    "cargo-allow does not validate the repair until doctor is rerun",
                ),
            ),
        );
    }

    if facts.completeness != CompletenessV1::Complete {
        return (
            ResultClassV1::PartialData,
            CoreCommandPostureV1::Blocking,
            CoreCommandReasonV1 {
                code: "doctor.partial_coverage".to_string(),
                message: "source inventory or scanner coverage is incomplete, so the remaining diagnosis is not conclusive"
                    .to_string(),
            },
            None,
        );
    }

    if !facts.config_present {
        return (
            ResultClassV1::Findings,
            CoreCommandPostureV1::Advisory,
            CoreCommandReasonV1 {
                code: "doctor.no_policy_config".to_string(),
                message: "no source-exception policy configuration was discovered".to_string(),
            },
            Some(
                CoreCommandActionV1::command(
                    "doctor.plan_adoption",
                    "Plan repository adoption",
                    "cargo-allow",
                    super::rooted_command_args(&facts.root_path, &["adopt".to_string()]),
                )
                .with_contract(
                    "the repository has no exception ledger to diagnose yet",
                    "the bootstrap disposition and one bounded next adoption step are reported",
                    "adopt is read-only and does not create policy or approve any exception",
                ),
            ),
        );
    }

    // A valid policy is expected to yield probed evidence counts. If it did
    // not, say so rather than reading absent counts as zero defects.
    let (Some(broken_evidence_links), Some(weak_evidence_references)) =
        (facts.broken_evidence_links, facts.weak_evidence_references)
    else {
        return (
            ResultClassV1::NotProven,
            CoreCommandPostureV1::Blocking,
            CoreCommandReasonV1 {
                code: "doctor.evidence_health_not_probed".to_string(),
                message:
                    "policy evidence health was not probed, so setup health cannot be confirmed"
                        .to_string(),
            },
            None,
        );
    };

    if broken_evidence_links > 0 {
        return (
            ResultClassV1::Findings,
            CoreCommandPostureV1::Blocking,
            CoreCommandReasonV1 {
                code: "doctor.broken_evidence_links".to_string(),
                message: format!(
                    "{broken_evidence_links} policy evidence reference(s) do not resolve"
                ),
            },
            Some(evidence_worklist_action(
                "doctor.inspect_broken_evidence",
                "Inspect unresolved evidence references",
                "--broken-evidence",
                "policy entries reference evidence that cannot be resolved in this source tree",
                &facts.root_path,
            )),
        );
    }

    if weak_evidence_references > 0 {
        return (
            ResultClassV1::Findings,
            CoreCommandPostureV1::Advisory,
            CoreCommandReasonV1 {
                code: "doctor.weak_evidence_references".to_string(),
                message: format!(
                    "{weak_evidence_references} policy evidence reference(s) are weak"
                ),
            },
            Some(evidence_worklist_action(
                "doctor.inspect_weak_evidence",
                "Inspect weak evidence references",
                "--weak-evidence",
                "policy entries carry evidence references that do not durably identify their subject",
                &facts.root_path,
            )),
        );
    }

    (
        ResultClassV1::Completed,
        CoreCommandPostureV1::Satisfied,
        CoreCommandReasonV1 {
            code: "doctor.healthy_setup".to_string(),
            message:
                "policy configuration, inventory coverage, and evidence references are healthy"
                    .to_string(),
        },
        None,
    )
}

fn evidence_worklist_action(
    id: &str,
    title: &str,
    filter: &str,
    reason: &str,
    root_path: &str,
) -> CoreCommandActionV1 {
    CoreCommandActionV1::command(
        id,
        title,
        "cargo-allow",
        super::rooted_command_args(
            root_path,
            &[
                "worklist".to_string(),
                filter.to_string(),
                "--format".to_string(),
                "json".to_string(),
            ],
        ),
    )
    .with_contract(
        reason,
        "the affected typed work items and their detailed actions are emitted",
        "the worklist is guidance and does not mutate source or policy",
    )
}

pub fn core_command_summary_from_error(
    tool_version: impl Into<String>,
    operation: impl Into<String>,
    subject: CoreSourceSubjectV1,
    error: &CargoAllowError,
    operation_effects: CoreCommandEffectsV1,
    primary_action: Option<CoreCommandActionV1>,
    claim_boundary: ClaimBoundaryV1,
) -> Result<CoreCommandSummaryV1, String> {
    let (result_class, completeness, currentness) = error_result(error);
    let primary_action = primary_action.or_else(|| {
        (result_class == ResultClassV1::StaleInput).then(|| {
            // Recovery may require human judgment or a fresh, unused output
            // path. Never turn a diagnostic string into executable argv.
            CoreCommandActionV1::decision("review_stale_input", "Review the current inputs")
                .with_contract(
                    "the supplied input no longer matches the live selection",
                    "confirm whether the recorded target is still the intended one",
                    "review alone does not authorize or apply a change",
                )
        })
    });
    build_core_command_summary(CoreCommandSummaryInputV1 {
        tool_version: tool_version.into(),
        operation: operation.into(),
        mode: None,
        profile: None,
        subject,
        result_class,
        posture: CoreCommandPostureV1::Blocking,
        completeness,
        currentness,
        reason: CoreCommandReasonV1 {
            code: error.code().to_string(),
            message: error.message().to_string(),
        },
        primary_action,
        additional_action_count: 0,
        additional_actions_ref: None,
        operation_effects,
        next_proof: None,
        artifacts: Vec::new(),
        claim_boundary,
    })
}

fn error_result(error: &CargoAllowError) -> (ResultClassV1, CompletenessV1, CurrentnessV1) {
    match error.kind() {
        CargoAllowErrorKind::Usage if error.is_stale_input() => (
            ResultClassV1::StaleInput,
            CompletenessV1::Unknown,
            CurrentnessV1::Stale,
        ),
        CargoAllowErrorKind::Usage
        | CargoAllowErrorKind::InvalidConfig
        | CargoAllowErrorKind::InvalidPolicy => (
            ResultClassV1::MalformedInput,
            CompletenessV1::Unknown,
            CurrentnessV1::NotProbed,
        ),
        CargoAllowErrorKind::PolicyViolation => (
            ResultClassV1::Findings,
            CompletenessV1::Complete,
            CurrentnessV1::Current,
        ),
        CargoAllowErrorKind::Unsupported => (
            ResultClassV1::Unsupported,
            CompletenessV1::Unknown,
            CurrentnessV1::NotProbed,
        ),
        _ => (
            ResultClassV1::InstrumentFailure,
            CompletenessV1::Unknown,
            CurrentnessV1::PartialOrUnavailable,
        ),
    }
}
