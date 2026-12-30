use allow_core::{CargoAllowError, CargoAllowErrorKind, CargoAllowResult, read_text_file_capped};
use allow_inventory::resolve_source_tree_root;
use allow_policy::federation::{FederationLoadOutcome, load_federation_config};
use allow_policy::spec_system::{
    ArtifactKind, ArtifactStatus, DocArtifact, DocArtifactLedger, ProfileConfigProvenance,
    ResolvedProfileConfig, SpecSystemConfig, SpecSystemGeneration, SpecSystemMode,
    SpecSystemRequirements, SpecSystemRoots, SupportTierLevel, contains_artifact_id,
    load_doc_artifacts, parse_spec_system_config_at, parse_support_tier_claims,
    profile_config_conflict_message, validate_active_goal_manifest_text_at,
    validate_doc_artifact_files, validate_doc_artifact_links, validate_support_tier_claims,
};
use std::path::{Path, PathBuf};

// Report projection DTOs moved to allow-report (#3522 slice C); the
// allow-policy config types above remain the config-flow authority
// until the parity cutover.
use allow_report::{
    SpecSystemArtifact, SpecSystemFederationSummary, SpecSystemFinding, SpecSystemImportDiagnostic,
    SpecSystemImportEdge, SpecSystemImportGraphSummary, SpecSystemImportNode,
    SpecSystemLedgerContributor, SpecSystemLink, SpecSystemReadiness, SpecSystemReadinessCheck,
    SpecSystemReport, SpecSystemWorkItem,
};
#[cfg(test)]
use allow_report::{spec_system_blocking_reason, spec_system_work_item_blocking_reason};

use crate::spec_system_view::render_self_hosted_explain;
use crate::{OutputFormat, RootArgs, current_dir, root_relative_path};

#[path = "spec_system_render.rs"]
mod spec_system_render;

#[path = "spec_system_bootstrap.rs"]
mod spec_system_bootstrap;
use spec_system_bootstrap::{spec_system_bootstrap_files, spec_system_legacy_compatibility};

#[path = "spec_system_config.rs"]
mod spec_system_config;
use spec_system_config::{load_spec_system_config, profile_config_findings};

/// Reserve the profile, its bootstrap files and the artifact files the
/// profile actually reads, even immediately after init and before git add.
pub(crate) fn protected_report_inputs(root: &Path, config: Option<&Path>) -> Vec<PathBuf> {
    let loaded = load_spec_system_config(root, config);
    let cfg = loaded.cfg;
    let profile = root.join(loaded.path);
    let mut paths = vec![
        profile.with_extension("toml.bak"),
        root.join(&cfg.roots.support_tiers),
        root.join(".allow/goals/active.toml"),
    ];
    paths.extend(
        spec_system_bootstrap_files(&profile, true)
            .into_iter()
            .map(|file| root.join(file.path)),
    );
    if let Some(goal) = active_goal_manifest_source_path(&cfg) {
        paths.push(root.join(goal));
    }
    let ledger_path = root.join(&cfg.roots.artifact_ledger);
    if let Ok(ledger) = load_doc_artifacts(&ledger_path) {
        paths.extend(
            ledger
                .artifact
                .into_iter()
                .map(|entry| root.join(entry.path)),
        );
    }
    paths.push(ledger_path);
    paths
}

#[path = "spec_system_readiness.rs"]
mod spec_system_readiness;
use spec_system_readiness::{
    active_goal_manifest_source_path, collect_spec_system_readiness, validate_active_goal_file,
};

#[path = "spec_system_graph.rs"]
mod spec_system_graph;
use spec_system_graph::{
    discover_spec_system_import_graph, federation_config_findings, import_graph_findings,
    import_graph_summary_from_graph, spec_system_federation_summary, work_items_from_import_graph,
};

#[path = "spec_system_report.rs"]
mod spec_system_report;

#[path = "spec_system_commands.rs"]
mod spec_system_commands;
pub(crate) use spec_system_commands::{
    SpecSystemCommandArgs, SpecSystemDoctorCommandArgs, SpecSystemExplainCommandArgs,
    SpecSystemInitCommandArgs, SpecSystemWorklistCommandArgs, cmd_spec_system,
    cmd_spec_system_doctor, cmd_spec_system_explain, cmd_spec_system_init,
    cmd_spec_system_worklist,
};

const PROFILE_NAME: &str = "spec-system";
const DEFAULT_OWNED_ARTIFACT_LEDGER: &str = ".allow/artifacts/doc-artifacts.toml";
const DEFAULT_OWNED_IMPORTS_ROOT: &str = ".allow/imports";
const DEFAULT_PROFILE_CONFIG: &str = ".allow/profiles/spec-system.toml";
const EXPECTED_TEMPLATE_FILES: [&str; 7] = [
    "docs/templates/proposal.md",
    "docs/templates/spec.md",
    "docs/templates/adr.md",
    "docs/templates/implementation-plan.md",
    "docs/templates/plan-item.md",
    "docs/templates/closeout.md",
    "docs/templates/pr-body.md",
];

#[derive(Debug)]
struct LoadedSpecSystemConfig {
    cfg: SpecSystemConfig,
    source: String,
    provenance: ProfileConfigProvenance,
    path: String,
    found: bool,
    valid: Option<bool>,
    diagnostic: Option<String>,
    resolved: ResolvedProfileConfig,
}

fn default_spec_system_config() -> SpecSystemConfig {
    SpecSystemConfig {
        schema_version: "1.0".to_string(),
        profile: PROFILE_NAME.to_string(),
        mode: SpecSystemMode::Advisory,
        generation: SpecSystemGeneration::CurrentV2,
        roots: SpecSystemRoots {
            proposals: "docs/proposals".to_string(),
            specs: "docs/specs".to_string(),
            adrs: "docs/adr".to_string(),
            plans: "plans".to_string(),
            goals: None,
            support_tiers: "docs/status/SUPPORT_TIERS.md".to_string(),
            artifact_ledger: DEFAULT_OWNED_ARTIFACT_LEDGER.to_string(),
        },
        requirements: SpecSystemRequirements {
            ledger_required: true,
            templates_required: true,
            support_tiers_required: true,
            active_goal_required: false,
            closeout_required_for_done_items: true,
        },
        import_roots: None,
    }
}

fn collect_validation(
    findings: &mut Vec<SpecSystemFinding>,
    kind: &'static str,
    result: CargoAllowResult<()>,
) {
    if let Err(err) = result {
        findings.push(SpecSystemFinding::new(kind, err.to_string()));
    }
}

fn work_items_from_artifact_files(
    root: &Path,
    ledger: &DocArtifactLedger,
) -> Vec<SpecSystemWorkItem> {
    let mut items = Vec::new();
    for artifact in &ledger.artifact {
        let source_path = root_relative_path(root, Path::new(&artifact.path));
        if !source_path.is_file() {
            items.push(artifact_work_item(
                "artifact_file_missing",
                artifact,
                format!(
                    "{} artifact file is missing: {}",
                    artifact.id, artifact.path
                ),
                vec![
                    "create the registered artifact file".to_string(),
                    "or correct the artifact path in .allow/artifacts/doc-artifacts.toml"
                        .to_string(),
                ],
            ));
            continue;
        }

        match read_text_file_capped(&source_path) {
            Ok(text) if !contains_artifact_id(&text, &artifact.id) => {
                items.push(artifact_work_item(
                    "artifact_id_not_in_file",
                    artifact,
                    format!(
                        "{} is registered but does not appear in {}",
                        artifact.id, artifact.path
                    ),
                    vec![
                        "add the artifact id to the file so links are machine-readable".to_string(),
                        "or correct the id/path pair in .allow/artifacts/doc-artifacts.toml"
                            .to_string(),
                    ],
                ));
            }
            Ok(_) => {}
            Err(err) => items.push(artifact_work_item(
                "artifact_file_unreadable",
                artifact,
                format!("failed to read artifact file {}: {err}", artifact.path),
                vec![
                    "make the registered artifact file readable".to_string(),
                    "or correct the artifact path in .allow/artifacts/doc-artifacts.toml"
                        .to_string(),
                ],
            )),
        }
    }
    items
}

fn work_items_from_artifact_links(ledger: &DocArtifactLedger) -> Vec<SpecSystemWorkItem> {
    let mut items = Vec::new();
    for artifact in &ledger.artifact {
        items.extend(work_items_from_required_edges(artifact));
        for (field, value) in artifact_link_fields(artifact) {
            let Some(target) = value.filter(|target| !target.trim().is_empty()) else {
                continue;
            };
            if resolve_target_kind(ledger, target).is_none() {
                items.push(artifact_work_item(
                    "unknown_link_target",
                    artifact,
                    format!(
                        "{} {field} target {} is not registered",
                        artifact.id, target
                    ),
                    vec![
                        format!("register {target} in .allow/artifacts/doc-artifacts.toml"),
                        format!("or correct {field} in {}", artifact.path),
                    ],
                ));
            }
        }
    }
    items
}

fn work_items_from_required_edges(artifact: &DocArtifact) -> Vec<SpecSystemWorkItem> {
    let mut items = Vec::new();
    match artifact.kind {
        ArtifactKind::Spec
            if artifact.status == ArtifactStatus::Accepted
                && !has_artifact_value(artifact.linked_proposal.as_deref())
                && !has_artifact_value(artifact.standalone_reason.as_deref()) =>
        {
            items.push(artifact_work_item(
                "missing_linked_proposal",
                artifact,
                format!(
                    "{} accepted spec requires linked_proposal or standalone_reason",
                    artifact.id
                ),
                vec![
                    "link this accepted spec to the proposal that justified it".to_string(),
                    "or add standalone_reason if the spec is intentionally standalone".to_string(),
                ],
            ));
        }
        ArtifactKind::Adr
            if artifact.status == ArtifactStatus::Accepted
                && !has_artifact_value(artifact.linked_spec.as_deref())
                && !has_artifact_value(artifact.standalone_reason.as_deref()) =>
        {
            items.push(missing_required_edge_work_item(
                artifact,
                "linked_spec",
                "accepted ADR requires linked_spec or standalone_reason",
            ));
        }
        ArtifactKind::ImplementationPlan | ArtifactKind::PlanItem
            if artifact.status == ArtifactStatus::Active
                && !has_artifact_value(artifact.linked_proposal.as_deref())
                && !has_artifact_value(artifact.linked_spec.as_deref()) =>
        {
            items.push(missing_required_edge_work_item(
                artifact,
                "linked_proposal or linked_spec",
                "active plan requires linked_proposal or linked_spec",
            ));
        }
        ArtifactKind::ActiveGoal if artifact.status == ArtifactStatus::Active => {
            for (field, value) in [
                ("linked_proposal", artifact.linked_proposal.as_deref()),
                ("linked_spec", artifact.linked_spec.as_deref()),
                ("linked_plan", artifact.linked_plan.as_deref()),
            ] {
                if !has_artifact_value(value) {
                    items.push(missing_required_edge_work_item(
                        artifact,
                        field,
                        "active goal requires links to proposal, spec, and plan",
                    ));
                }
            }
        }
        ArtifactKind::Closeout if !has_artifact_value(artifact.linked_plan.as_deref()) => {
            items.push(missing_required_edge_work_item(
                artifact,
                "linked_plan",
                "closeout requires linked_plan",
            ));
        }
        _ => {}
    }
    items
}

fn work_items_from_missing_closeouts(
    ledger: &DocArtifactLedger,
    closeout_required_for_done_items: bool,
) -> Vec<SpecSystemWorkItem> {
    if !closeout_required_for_done_items {
        return Vec::new();
    }
    ledger
        .artifact
        .iter()
        .filter(|artifact| {
            matches!(
                artifact.kind,
                ArtifactKind::ImplementationPlan | ArtifactKind::PlanItem
            ) && artifact.status == ArtifactStatus::Done
                && !has_artifact_value(artifact.linked_closeout.as_deref())
        })
        .map(|artifact| {
            artifact_work_item(
                "missing_closeout",
                artifact,
                format!("{} done plan item requires linked_closeout", artifact.id),
                vec![
                    "add a closeout artifact and link it with linked_closeout".to_string(),
                    "or move the plan item out of done until closeout evidence exists".to_string(),
                ],
            )
        })
        .collect()
}

fn work_items_from_support_tiers(
    support_tiers_path: &str,
    rows: &[allow_policy::spec_system::SupportTierRow],
) -> Vec<SpecSystemWorkItem> {
    rows.iter()
        .filter(|row| {
            matches!(
                row.tier,
                SupportTierLevel::Stable | SupportTierLevel::Stabilizing
            ) && row.proof_command.trim().is_empty()
        })
        .map(|row| SpecSystemWorkItem {
            kind: "missing_proof_command",
            artifact_id: None,
            path: Some(support_tiers_path.to_string()),
            owner: None,
            status: Some(support_tier_level_name(row.tier).to_string()),
            message: format!(
                "{} support-tier claim requires a proof command",
                row.surface
            ),
            suggested_actions: vec![
                "add a non-empty proof command to the support-tier row".to_string(),
                "or lower the tier if the claim is not ready for proof-backed status".to_string(),
            ],
            proof_commands: spec_system_proof_commands(),
            ledger_id: None,
            ledger_path: None,
            lane: None,
            mode: None,
            role: None,
        })
        .collect()
}

fn work_items_from_config_findings(findings: &[SpecSystemFinding]) -> Vec<SpecSystemWorkItem> {
    findings
        .iter()
        .filter(|finding| finding.kind == "profile_config")
        .map(|finding| {
            missing_node_work_item(
                "spec-system profile config",
                DEFAULT_PROFILE_CONFIG,
                &finding.message,
                vec![
                    format!("create {DEFAULT_PROFILE_CONFIG} with spec-system roots"),
                    "or pass --config with the intended spec-system profile config".to_string(),
                ],
            )
        })
        .collect()
}

fn active_goal_work_item(path: &str, message: &str) -> SpecSystemWorkItem {
    let kind = active_goal_work_item_kind(message);
    SpecSystemWorkItem {
        kind,
        artifact_id: None,
        path: Some(path.to_string()),
        owner: Some("codex".to_string()),
        status: None,
        message: format!("active goal manifest is missing or invalid: {message}"),
        suggested_actions: active_goal_suggested_actions(kind),
        proof_commands: spec_system_proof_commands(),
        ledger_id: None,
        ledger_path: None,
        lane: None,
        mode: None,
        role: None,
    }
}

fn active_goal_work_item_kind(message: &str) -> &'static str {
    if message.contains("proof_commands") || message.contains("proof command") {
        return "missing_proof_command";
    }
    if message.contains("closeout") {
        return "missing_closeout";
    }
    "stale_active_goal"
}

fn active_goal_suggested_actions(kind: &str) -> Vec<String> {
    match kind {
        "missing_proof_command" => vec![
            "add non-empty proof_commands to ready, in_progress, or done active goal work items"
                .to_string(),
            "or move the work item to blocked with blocker_reason if proof cannot be named"
                .to_string(),
        ],
        "missing_closeout" => vec![
            "link done active goal work items to a registered closeout artifact".to_string(),
            "or move the work item out of done until closeout evidence exists".to_string(),
        ],
        _ => vec![
            "update the active goal manifest so its IDs, status, and links match the doc artifact ledger"
                .to_string(),
            "or register the intended active goal, linked plan, spec, proposal, and support tier in the doc artifact ledger"
                .to_string(),
        ],
    }
}

fn missing_required_edge_work_item(
    artifact: &DocArtifact,
    field: &str,
    reason: &str,
) -> SpecSystemWorkItem {
    artifact_work_item(
        "missing_required_edge",
        artifact,
        format!("{} {reason}", artifact.id),
        vec![
            format!("add {field} to the registered artifact metadata"),
            "or add standalone_reason where the artifact is intentionally standalone".to_string(),
        ],
    )
}

fn missing_node_work_item(
    node: &str,
    path: &str,
    message: &str,
    suggested_actions: Vec<String>,
) -> SpecSystemWorkItem {
    SpecSystemWorkItem {
        kind: "missing_node",
        artifact_id: None,
        path: Some(path.to_string()),
        owner: None,
        status: None,
        message: format!("{node} is missing or invalid: {message}"),
        suggested_actions,
        proof_commands: spec_system_proof_commands(),
        ledger_id: None,
        ledger_path: None,
        lane: None,
        mode: None,
        role: None,
    }
}

fn apply_work_item_ledger_provenance(
    work_items: &mut [SpecSystemWorkItem],
    provenance: &allow_core::LedgerProvenance,
) {
    for item in work_items {
        // ledger_id and ledger_path are always the doc-artifact ledger identity.
        item.ledger_id = Some(provenance.ledger_id.clone());
        item.ledger_path = Some(provenance.ledger_path.clone());
        // lane/mode/role are only filled in if the work item didn't already
        // set them from its own derivation context (e.g., import-graph items
        // set lane="import", migration items set lane="migration").
        // Overwriting those with the ledger's lane would silently lose the
        // work item's origin signal (#3241).
        if item.lane.is_none() {
            item.lane = Some(provenance.lane.clone());
        }
        if item.mode.is_none() {
            item.mode = Some(provenance.mode.clone());
        }
        if item.role.is_none() {
            item.role = Some(provenance.role.clone());
        }
    }
}

fn artifact_work_item(
    kind: &'static str,
    artifact: &DocArtifact,
    message: String,
    suggested_actions: Vec<String>,
) -> SpecSystemWorkItem {
    SpecSystemWorkItem {
        kind,
        artifact_id: Some(artifact.id.clone()),
        path: Some(artifact.path.clone()),
        owner: Some(artifact.owner.clone()),
        status: Some(artifact_status_name(artifact.status).to_string()),
        message,
        suggested_actions,
        proof_commands: spec_system_proof_commands(),
        ledger_id: None,
        ledger_path: None,
        lane: None,
        mode: None,
        role: None,
    }
}

fn has_artifact_value(value: Option<&str>) -> bool {
    value.is_some_and(|value| !value.trim().is_empty())
}

fn root_relative_display(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).map_or_else(
        |_| allow_report::source_tree_path_text(path),
        allow_report::source_tree_path_text,
    )
}

fn collect_artifacts(ledger: &DocArtifactLedger) -> Vec<SpecSystemArtifact> {
    ledger
        .artifact
        .iter()
        .map(|artifact| SpecSystemArtifact {
            id: artifact.id.clone(),
            kind: artifact_kind_name(artifact.kind),
            path: artifact.path.clone(),
            status: artifact_status_name(artifact.status),
            owner: artifact.owner.clone(),
            created: artifact.created.clone(),
        })
        .collect()
}

fn collect_links(ledger: &DocArtifactLedger) -> Vec<SpecSystemLink> {
    let mut links = Vec::new();
    for artifact in &ledger.artifact {
        collect_link_fields(&mut links, artifact, ledger);
    }
    links
}

fn collect_link_fields(
    links: &mut Vec<SpecSystemLink>,
    artifact: &DocArtifact,
    ledger: &DocArtifactLedger,
) {
    for (field, value) in artifact_link_fields(artifact) {
        let Some(target) = value.filter(|target| !target.trim().is_empty()) else {
            continue;
        };
        links.push(SpecSystemLink {
            source_id: artifact.id.clone(),
            field,
            target: target.to_string(),
            target_kind: resolve_target_kind(ledger, target),
        });
    }
}

fn artifact_link_fields(artifact: &DocArtifact) -> [(&'static str, Option<&str>); 10] {
    [
        ("linked_proposal", artifact.linked_proposal.as_deref()),
        ("linked_spec", artifact.linked_spec.as_deref()),
        ("linked_adr", artifact.linked_adr.as_deref()),
        ("linked_plan", artifact.linked_plan.as_deref()),
        ("linked_goal", artifact.linked_goal.as_deref()),
        (
            "linked_support_tier",
            artifact.linked_support_tier.as_deref(),
        ),
        ("linked_closeout", artifact.linked_closeout.as_deref()),
        ("supersedes", artifact.supersedes.as_deref()),
        ("superseded_by", artifact.superseded_by.as_deref()),
        ("replaces", artifact.replaces.as_deref()),
    ]
}

fn resolve_target_kind(ledger: &DocArtifactLedger, target: &str) -> Option<&'static str> {
    ledger
        .artifact
        .iter()
        .find(|artifact| {
            artifact.id == target
                || normalize_source_path(&artifact.path) == normalize_source_path(target)
        })
        .map(|artifact| artifact_kind_name(artifact.kind))
}

fn artifact_kind_name(kind: ArtifactKind) -> &'static str {
    match kind {
        ArtifactKind::Proposal => "proposal",
        ArtifactKind::Spec => "spec",
        ArtifactKind::Adr => "adr",
        ArtifactKind::ImplementationPlan => "implementation_plan",
        ArtifactKind::PlanItem => "plan_item",
        ArtifactKind::ActiveGoal => "active_goal",
        ArtifactKind::SupportTier => "support_tier",
        ArtifactKind::PolicyLedger => "policy_ledger",
        ArtifactKind::Closeout => "closeout",
        ArtifactKind::ReleaseRecord => "release_record",
    }
}

fn artifact_status_name(status: ArtifactStatus) -> &'static str {
    match status {
        ArtifactStatus::Draft => "draft",
        ArtifactStatus::Proposed => "proposed",
        ArtifactStatus::Accepted => "accepted",
        ArtifactStatus::Active => "active",
        ArtifactStatus::Done => "done",
        ArtifactStatus::Superseded => "superseded",
    }
}

/// Parse an explicit `--mode` value for a `check --profile spec-system` run
/// into a [`SpecSystemMode`] override.
///
/// The shared `--mode` flag is validated by clap against the source-tree
/// vocabulary (`audit`, `no-new`, `strict`, `release`). Of those, `audit` is
/// the report-only mode, so it maps to spec-system `advisory` and makes the
/// documented `--mode audit` proof command work. The enforcing source-tree
/// modes have no unambiguous spec-system meaning, so they fail closed with a
/// clear error rather than silently reverting to the config mode (#1941).
/// Shadow and blocking enforcement stay config-driven.
fn parse_spec_system_mode_override(value: &str) -> CargoAllowResult<SpecSystemMode> {
    match value.trim().to_ascii_lowercase().as_str() {
        "audit" | "advisory" => Ok(SpecSystemMode::Advisory),
        other => Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Artifact,
            format!(
                "--mode `{other}` is not supported with --profile spec-system; use --mode audit for a report-only run, and set shadow or blocking enforcement in the spec-system config"
            ),
        )),
    }
}

fn spec_system_mode_name(mode: &SpecSystemMode) -> &'static str {
    allow_report::spec_system_mode_name(mode)
}

fn spec_system_command_failed(report: &SpecSystemReport) -> bool {
    report.command_failed()
}

fn spec_system_blocking_finding_count(report: &SpecSystemReport) -> usize {
    report.blocking_finding_count()
}

fn spec_system_proof_commands() -> Vec<String> {
    allow_report::spec_system_proof_commands()
}

fn support_tier_level_name(tier: SupportTierLevel) -> &'static str {
    match tier {
        SupportTierLevel::Stable => "stable",
        SupportTierLevel::Stabilizing => "stabilizing",
        SupportTierLevel::Experimental => "experimental",
        SupportTierLevel::Compatibility => "compatibility",
        SupportTierLevel::Advisory => "advisory",
        SupportTierLevel::NotIncluded => "not included",
    }
}

fn normalize_source_path(path: &str) -> String {
    path.trim_matches('/').replace('\\', "/")
}

#[cfg(test)]
fn json_escape(value: &str) -> String {
    allow_report::json_escape(value)
}

#[cfg(test)]
fn optional_bool_json(value: Option<bool>) -> &'static str {
    allow_report::optional_bool_json(value)
}

#[cfg(test)]
pub(crate) fn sample_spec_system_json_for_contract_test() -> String {
    let report = doctor_report_fixture("check");
    spec_system_render::render_spec_system_json(&report)
}

#[cfg(test)]
pub(crate) fn sample_spec_system_doctor_json_for_contract_test() -> String {
    // Live-render mirror of `doctor --profile spec-system` on a legacy-v1
    // tree whose federation registry is not configured (#4625): readiness
    // carries the full check sequence in emitter order and always ends with
    // the federation_ledgers check, so the published readiness_check kind
    // enum cannot silently drift away from the emitter again.
    let mut report = doctor_report_fixture("doctor");
    report.readiness = Some(doctor_readiness_fixture());
    spec_system_render::render_spec_system_json(&report)
}

#[cfg(test)]
pub(crate) fn sample_spec_system_doctor_allow_profiles_json_for_contract_test() -> String {
    // Live-render mirror of `doctor --profile spec-system` on a tree whose
    // profile config carries allow-profiles provenance (#4636): the emitter
    // inserts the allow_imports check between templates and
    // federation_ledgers for this provenance, so the published
    // readiness_check kind enum carries it and the sample locks the real
    // render shape.
    let mut report = doctor_report_fixture("doctor");
    report.config_provenance = ProfileConfigProvenance::AllowProfiles.as_str().to_string();
    report.readiness = Some(doctor_readiness_fixture_allow_profiles());
    spec_system_render::render_spec_system_json(&report)
}

#[cfg(test)]
fn doctor_report_fixture(command: &'static str) -> SpecSystemReport {
    SpecSystemReport {
        command: command.to_string(),
        root: PathBuf::from("H:/Code/Rust/cargo-allow"),
        config_source: "policy/spec-system.toml".to_string(),
        config_provenance: ProfileConfigProvenance::LegacyPolicy.as_str().to_string(),
        mode: SpecSystemMode::Advisory,
        artifacts: vec![
            SpecSystemArtifact {
                id: "CARGO-ALLOW-PROP-0001".to_string(),
                kind: "proposal",
                path: "docs/proposals/CARGO-ALLOW-PROP-0001-spec-system-profile.md".to_string(),
                status: "accepted",
                owner: "repo-infra".to_string(),
                created: "2026-06-12".to_string(),
            },
            SpecSystemArtifact {
                id: "CARGO-ALLOW-SPEC-0001".to_string(),
                kind: "spec",
                path: "docs/specs/CARGO-ALLOW-SPEC-0001-spec-system-profile.md".to_string(),
                status: "accepted",
                owner: "repo-infra".to_string(),
                created: "2026-06-12".to_string(),
            },
        ],
        links: vec![SpecSystemLink {
            source_id: "CARGO-ALLOW-SPEC-0001".to_string(),
            field: "linked_proposal",
            target: "CARGO-ALLOW-PROP-0001".to_string(),
            target_kind: Some("proposal"),
        }],
        support_tier_rows: 1,
        findings: vec![SpecSystemFinding::new(
            "artifact_link",
            "example structural graph finding".to_string(),
        )],
        work_items: vec![SpecSystemWorkItem {
            kind: "unknown_link_target",
            artifact_id: Some("CARGO-ALLOW-SPEC-0001".to_string()),
            path: Some("docs/specs/CARGO-ALLOW-SPEC-0001-spec-system-profile.md".to_string()),
            owner: Some("repo-infra".to_string()),
            status: Some("accepted".to_string()),
            message: "CARGO-ALLOW-SPEC-0001 linked_proposal target CARGO-ALLOW-PROP-0001 is not registered".to_string(),
            suggested_actions: vec![
                "register CARGO-ALLOW-PROP-0001 in .allow/artifacts/doc-artifacts.toml".to_string(),
                "or correct linked_proposal in docs/specs/CARGO-ALLOW-SPEC-0001-spec-system-profile.md".to_string(),
            ],
            proof_commands: spec_system_proof_commands(),
            ledger_id: None,
            ledger_path: None,
            lane: None,
            mode: None,
            role: None,
        }],
        readiness: None,
        federation: None,
        import_graph: None,
    }
}

#[cfg(test)]
fn doctor_readiness_fixture() -> SpecSystemReadiness {
    // Mirrors `collect_spec_system_readiness` for a legacy-v1 profile with
    // legacy_policy provenance: no allow_imports check (profiles/config
    // provenance only) and the not-configured federation registry outcome.
    let ready_check = |kind: &'static str, path: &str, message: String| SpecSystemReadinessCheck {
        kind,
        path: Some(path.to_string()),
        found: true,
        valid: Some(true),
        status: "ready",
        message,
    };
    SpecSystemReadiness {
        ready: true,
        mode: "advisory",
        checks: vec![
            ready_check(
                "profile_config",
                "policy/spec-system.toml",
                "spec-system profile config parsed (provenance: legacy_policy)".to_string(),
            ),
            ready_check(
                "artifact_root",
                "docs/proposals",
                "artifact root docs/proposals exists".to_string(),
            ),
            ready_check(
                "artifact_root",
                "docs/specs",
                "artifact root docs/specs exists".to_string(),
            ),
            ready_check(
                "artifact_root",
                "docs/adrs",
                "artifact root docs/adrs exists".to_string(),
            ),
            ready_check(
                "artifact_root",
                "docs/plans",
                "artifact root docs/plans exists".to_string(),
            ),
            ready_check(
                "artifact_ledger",
                ".allow/artifacts/doc-artifacts.toml",
                "doc artifact ledger .allow/artifacts/doc-artifacts.toml parsed".to_string(),
            ),
            ready_check(
                "support_tiers",
                "docs/status/SUPPORT_TIERS.md",
                "support-tier file docs/status/SUPPORT_TIERS.md parsed".to_string(),
            ),
            ready_check(
                "active_goal",
                "docs/plans/active.toml",
                "active goal manifest docs/plans/active.toml parsed".to_string(),
            ),
            ready_check(
                "templates",
                "docs/templates",
                "all spec-system templates exist".to_string(),
            ),
            SpecSystemReadinessCheck {
                kind: "federation_ledgers",
                path: Some(allow_policy::federation::FEDERATION_CONFIG_REL_PATH.to_string()),
                found: false,
                valid: None,
                status: "ready",
                message: "federation ledger registry `.allow/config.toml` is not configured"
                    .to_string(),
            },
        ],
    }
}

#[cfg(test)]
fn doctor_readiness_fixture_allow_profiles() -> SpecSystemReadiness {
    // Mirrors `collect_spec_system_readiness` for allow-profiles provenance
    // (#4636): the emitter inserts the allow_imports check between templates
    // and federation_ledgers for this provenance, so the sample locks its
    // real render shape against the published enum.
    let mut readiness = doctor_readiness_fixture();
    let insert_at = readiness
        .checks
        .iter()
        .position(|check| check.kind == "templates")
        .map(|index| index + 1)
        .unwrap_or(readiness.checks.len());
    readiness.checks.insert(
        insert_at,
        SpecSystemReadinessCheck {
            kind: "allow_imports",
            path: Some(DEFAULT_OWNED_IMPORTS_ROOT.to_string()),
            found: true,
            valid: Some(true),
            status: "ready",
            message: "owned import root .allow/imports exists".to_string(),
        },
    );
    if let Some(profile_config) = readiness
        .checks
        .iter_mut()
        .find(|check| check.kind == "profile_config")
    {
        profile_config.message =
            "spec-system profile config parsed (provenance: allow_profiles)".to_string();
    }
    readiness
}

#[cfg(test)]
#[path = "spec_system_tests.rs"]
mod tests;
