use crate::adoption::render_human;
use crate::core_command_summary::{CommandScope, core_command_summary_from_adoption_plan};
use std::path::Path;

pub(super) fn require(condition: bool, message: &str) -> Result<(), String> {
    condition.then_some(()).ok_or_else(|| message.to_string())
}

pub(super) fn sample_plan() -> allow_report::CoreAdoptionPlanV1 {
    let facts = allow_report::AdoptionFacts {
        tool_version: "0.1.11".to_string(),
        repository_identity: "sha256:v1:test-repository".to_string(),
        selected_root: "C:\\repo".to_string(),
        channel: "source-preview".to_string(),
        executable_identity: "sha256:v1:test-executable".to_string(),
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
            total_findings: 0,
            new_unreceipted_findings: 0,
            stale_entries: 0,
            location_drift_entries: 0,
            broken_evidence_entries: 0,
            review_due_entries: 0,
            expired_entries: 0,
            occurrence_headroom_entries: 0,
            mirror_divergence: false,
        },
        policy_config_diagnostic: None,
        unsupported_repository_state: false,
        instrument_failure: None,
        strict_gate_requested: false,
        ci_guidance_completed: false,
    };
    allow_report::recommend_core_adoption_plan(&facts)
}

#[test]
fn adoption_suppresses_unpasteable_paths_without_corrupting_argv() -> Result<(), String> {
    let scope = CommandScope {
        root: Path::new("/project\nmisleading"),
        config: None,
        include_untracked: false,
    };
    let plan = sample_plan();
    let summary = core_command_summary_from_adoption_plan(&plan, scope)?;
    let human = render_human(&plan, &summary, scope, allow_report::Style::PLAIN);
    require(
        human.contains("Input needed:")
            && human.contains("--command-summary-output")
            && !human.contains("Run: ")
            && !human.contains("misleading"),
        "control characters must not become pasteable or create a new report line",
    )?;
    require(
        summary.primary_action.is_some_and(|action| {
            action
                .args
                .last()
                .is_some_and(|root| root == "/project\nmisleading")
        }),
        "structured argv must retain the exact path",
    )
}
