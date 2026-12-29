//! Human and machine artifact rendering for cargo-allow.
//!
//! This crate renders reports, receipts, PR summaries, explanations, lists,
//! worklists, migration summaries, SARIF, and HTML while preserving the
//! source-tree claim boundary. Renderers describe what cargo-allow scanned and
//! what it did not execute; they do not perform scanning or validation.

mod add;
mod add_finding_plan;
#[cfg(test)]
mod add_finding_plan_tests;
mod add_plan_application;
#[cfg(test)]
mod add_plan_application_tests;
#[cfg(test)]
mod add_tests;
#[cfg(test)]
mod adoption_plan_tests;
mod advisory_class;
mod allow_entry_json;
#[cfg(test)]
mod allow_entry_json_tests;
mod release_evidence_json;
pub use release_evidence_json::decode_release_evidence;
mod artifacts;
pub use artifacts::{
    CADENCE_CLAIM_BOUNDARY, EXPIRING_SOON_DAYS, LifecycleCadenceAsOfSourceV1,
    LifecycleCadenceClassV1, LifecycleCadenceDrivingDateV1, LifecycleCadenceHorizonsV1,
    LifecycleCadenceInventoryV1, LifecycleCadenceReportV1, LifecycleCadenceRowV1,
    LifecycleCadenceSummaryV1, REVIEW_DUE_SOON_DAYS, lifecycle_cadence_report,
    lifecycle_cadence_row, lifecycle_cadence_summary, render_lifecycle_cadence_report_human,
    render_lifecycle_cadence_report_markdown, render_lifecycle_cadence_report_v1,
    sort_lifecycle_cadence_rows,
};
pub use artifacts::{
    CargoAllowFinalRegistryPreflightV1, FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID,
    FINAL_REGISTRY_PREFLIGHT_SCHEMA_VERSION, FinalRegistryContextV1, FinalRegistryExpectedRowV1,
    FinalRegistryNextActionV1, FinalRegistryObservationOriginV1, FinalRegistryObservationV1,
    FinalRegistryOwnerStateV1, FinalRegistryPreflightFindingV1, FinalRegistryPreflightInputV1,
    FinalRegistryPreflightResultV1, FinalRegistryPreflightRowV1, FinalRegistryProvenanceV1,
    FinalRegistryProviderV1, FinalRegistryPublishAuthorityV1, FinalRegistryRowRoleV1,
    FinalRegistrySharedAuthorityV1, FinalRegistryVersionResponseV1, FinalRegistryVersionStateV1,
    evaluate_final_registry_preflight_v1, final_registry_bindings_v1,
    render_final_registry_preflight_v1,
};
mod audit_remediation;
#[cfg(test)]
mod audit_remediation_tests;
mod command_display;
mod contracts;
#[cfg(test)]
mod dependency_graph_delta_compiler_tests;
#[cfg(test)]
mod dependency_graph_evidence_tests;
mod diff;
mod diff_finding_detail;
#[cfg(test)]
mod diff_finding_detail_tests;
mod diff_human;
mod diff_json;
mod diff_markdown;
mod diff_movement;
mod diff_policy_detail;
mod diff_posture;
#[cfg(test)]
mod diff_row_test_support;
mod doctor;
#[cfg(test)]
mod doctor_tests;
mod evidence_reference_human;
mod evidence_repair;
#[cfg(test)]
mod evidence_repair_tests;
mod explain;
mod explain_common;
#[cfg(test)]
mod explain_common_tests;
mod explain_human;
mod explain_json;
#[cfg(test)]
mod explain_tests;
mod html;
#[cfg(test)]
mod html_tests;
mod json;
#[cfg(test)]
mod json_tests;
mod ledger_posture;
#[cfg(test)]
mod lifecycle_cadence_tests;
mod list;
#[cfg(test)]
mod list_tests;
mod migrate;
mod migrate_closeout;
mod migrate_closeout_queues;
#[cfg(test)]
mod migrate_tests;
mod mutation_receipt;
#[cfg(test)]
mod mutation_receipt_tests;
mod non_rust;
mod path_text;
#[cfg(test)]
mod path_text_tests;
mod propose;
#[cfg(test)]
mod propose_tests;
mod prune;
#[cfg(test)]
mod prune_tests;
mod read_model;
mod receipt;
#[cfg(test)]
mod receipt_tests;
mod refresh;
#[cfg(test)]
mod refresh_tests;
mod report_json;
mod report_text;
mod resolved_config;
mod sarif;
#[cfg(test)]
mod sarif_tests;
mod source_inventory;
mod style;
mod summary;
mod text;
mod why;
mod why_json;
#[cfg(test)]
mod why_tests;
mod worklist;
mod worklist_human;
mod worklist_json;
mod worklist_summary;
#[cfg(test)]
mod worklist_summary_tests;

pub use add::{render_add_human, render_add_human_styled, render_add_json};
pub use add_finding_plan::{
    render_add_finding_plan_json, render_add_finding_plan_json_with_result_class,
};
pub use add_plan_application::render_add_plan_application_json;
pub use advisory_class::{ADVISORY_DENY_FIELD_NAMES, AdvisoryClass, advisory_count_for_deny_field};
pub use allow_entry_json::{render_allow_entry_json, render_last_seen_json, render_selector_json};
pub use artifacts::{
    AddFindingPlanCandidate, AddFindingPlanFinding, AddFindingPlanOutcome, AddFindingPlanPolicy,
    AddFindingPlanProofPlan, AddFindingPlanRepository, AddFindingPlanV1, AddPlanApplicationV1,
    AddReport, AdoptionAction, AdoptionActionKind, AdoptionFacts, AdoptionInventoryFacts,
    AdoptionPolicyFacts, ArtifactInnerFileV1, AttemptArtifactObservationV1,
    AttemptJobObservationV1, BaseScanCompletenessV1, BootstrapDisposition, BootstrapPackageRowV1,
    BootstrapPromotionV1, BootstrapRowFamilyV1, CANDIDATE_APPLY_CLAIM_BOUNDARY_V1,
    CANDIDATE_APPLY_RECEIPT_SCHEMA_V1, CANDIDATE_OPERATION_PLAN_SCHEMA_V1,
    CANDIDATE_PREPARATION_CLAIM_BOUNDARY_V1, CANDIDATE_PREPARATION_PLAN_SCHEMA_V1,
    CANDIDATE_PREPARATION_RECEIPT_CLAIM_BOUNDARY_V1, CANDIDATE_PREPARATION_RECEIPT_SCHEMA_V1,
    CANDIDATE_PREPARATION_RESULT_SCHEMA_V1,
    CRATES_IO_FIRST_PUBLICATION_BOOTSTRAP_RECEIPT_SCHEMA_ID,
    CRATES_IO_FIRST_PUBLICATION_BOOTSTRAP_RECEIPT_SCHEMA_VERSION,
    CRATES_IO_REGISTRY_INSTALL_JOURNEY_RECEIPT_SCHEMA_ID,
    CRATES_IO_REGISTRY_INSTALL_JOURNEY_RECEIPT_SCHEMA_VERSION,
    CRATES_IO_TRUSTED_PUBLISHING_RECEIPT_SCHEMA_ID,
    CRATES_IO_TRUSTED_PUBLISHING_RECEIPT_SCHEMA_VERSION, CandidateApplyLockRecordV1,
    CandidateApplyOperationRecordV1, CandidateApplyReceiptV1, CandidateApplyStateV1,
    CandidateChangedFileV1, CandidateCollisionResultV1, CandidateContentStateV1,
    CandidateCorpusRoleV1, CandidateCorpusSourceV1, CandidateExternalObservationV1,
    CandidateFileOperationV1, CandidateGovernedFileClassV1, CandidateGraphRowV1,
    CandidateOperationCompilerInput, CandidateOperationPlanV1, CandidateOperationPostureV1,
    CandidatePackageRowV1, CandidatePreparationDecisionV1, CandidatePreparationDirtyStateV1,
    CandidatePreparationInputIdentityV1, CandidatePreparationOperationV1,
    CandidatePreparationPlanV1, CandidatePreparationReadinessV1, CandidatePreparationReceiptV1,
    CandidatePreparationResultV1, CandidatePreparationStateV1, CandidateProjectionInput,
    CandidateReleaseIdentityProjectionV1, CandidateResolvedDecisionV1, CandidateSelectedRowV1,
    CandidateSupportChannelPostureV1, CandidateSurfaceDecisionV1, CandidateSurfaceInputV1,
    CandidateValidationObligationV1, CandidateValidationResultV1, CandidateValidationRowV1,
    CargoAllowGitHubPrAnnotationV1, CargoAllowGitHubPrCheckReceiptV1, CargoAllowGitHubPrCheckV1,
    CargoAllowRelocatedPackageDocsReceiptV1, ChangedRegionV1, ChannelPostureV1,
    ConfigProvenanceSummary, ConfiguredLedgerSummary, ConsumedEvidenceV1, CoreAdoptionPlanV1,
    CratesIoAuthClassV1, CratesIoFirstPublicationBootstrapReceiptV1,
    CratesIoFirstPublicationBootstrapResultV1, CratesIoFirstPublicationBootstrapValidationV1,
    CratesIoRegistryInstallJourneyReceiptV1, CratesIoRegistryInstallJourneyResultV1,
    CratesIoRegistryInstallJourneyValidationV1, CratesIoTrustedPublishingReceiptV1,
    CratesIoTrustedPublishingResultV1, CratesIoTrustedPublishingValidationV1, DiffEvidenceChange,
    DiffExceptionIdentityChange, DiffFindingChange, DiffLedgerMovementSummary, DiffLifecycleChange,
    DiffMetadataChange, DiffMovementCounts, DiffOccurrenceLimitChange, DiffPolicyChange,
    DiffPolicyStatusChange, DiffPostureDeltaCounts, DiffPostureSummary, DiffReport,
    DiffRequirementChange, DiffScopeChange, DiffSelectorIdentityChange,
    DiffSelectorPrecisionChange, DoctorReport, EVALUATION_ARTIFACT_SET_V1_SCHEMA_ID,
    EVALUATION_ARTIFACT_SET_V1_SCHEMA_VERSION, EXACT_CANDIDATE_RECEIPT_V2_SCHEMA_ID,
    EXACT_CANDIDATE_RECEIPT_V2_SCHEMA_VERSION, EvaluationArtifactEntryV1,
    EvaluationArtifactSetResultV2, EvaluationArtifactSetV1, EvaluationArtifactSetV1Validation,
    EvaluationContext, EvaluationInventoryV1, EvaluationResultClass, EvaluationResultClassV2,
    EvidenceReference, ExactCandidateJourneyStepV2, ExactCandidatePackageRowV2,
    ExactCandidatePayloadV2, ExactCandidateResultV2, ExactCandidateV2Validation, ExplainReport,
    FederationDiagnosticSummary, FederationDivergenceKindCount, FederationDivergenceRecordSummary,
    FederationDivergenceSummary, FederationReportContext, FileFamilyConflictSummary,
    FileFamilyRuleSummary, FinalCandidateEligibilityV1,
    GITHUB_PR_CHECK_PROVIDER_OUTCOME_NOT_ATTEMPTED,
    GITHUB_PR_CHECK_PROVIDER_OUTCOME_PROVIDER_UNAVAILABLE,
    GITHUB_PR_CHECK_PROVIDER_OUTCOME_PUBLICATION_FAILED,
    GITHUB_PR_CHECK_PROVIDER_OUTCOME_PUBLISHED, GITHUB_PR_CHECK_PROVIDER_OUTCOMES_V1,
    GITHUB_PR_CHECK_RECEIPT_V1_SCHEMA_ID, GITHUB_PR_CHECK_RECEIPT_V1_SCHEMA_VERSION,
    GITHUB_PR_CHECK_V1_SCHEMA_ID, GITHUB_PR_CHECK_V1_SCHEMA_VERSION, GitHubPrAnnotationClassV1,
    GitHubPrCheckResultV1, GitHubPrCheckSubjectV1, GitHubPrDiffReportViewV1, GitHubPrDiffViewV1,
    GitHubPrFindingChangeRowViewV1, GitHubPrInventoryViewV1, GitHubReleaseObservationV1,
    ISOLATED_INSTALL_RECEIPT_V2_SCHEMA_ID, ISOLATED_INSTALL_RECEIPT_V2_SCHEMA_VERSION,
    InstallObservationV1, InventoryCompleteness, InventoryMode, IsolatedInstallGraphComparisonV2,
    IsolatedInstallPackageRowV2, IsolatedInstallPayloadV2, IsolatedInstallResultV2,
    IsolatedInstallV2Validation, LedgerContributorSummary, ListColumn, ListFilters, ListRow,
    MigrateReport, ObservationCompletenessV1, OidcPostureV1, PACKAGE_CANDIDATE_V2_SCHEMA_ID,
    PACKAGE_CANDIDATE_V2_SCHEMA_VERSION, PackageCandidateDependencyKindV2,
    PackageCandidateDependencyRowV2, PackageCandidateFamilyV2, PackageCandidatePayloadV2,
    PackageCandidateResultV2, PackageCandidateRowV2, PackageCandidateV2Validation,
    PackageRowClassV1, PolicyState, ProposeReport, PruneCandidate, PruneModeContext,
    PublicationClassificationV1, PublicationStateV1, RC_PUBLICATION_INCIDENT_SCHEMA,
    RECONCILED_PACKAGE_PUBLICATION_SCHEMA, RELEASE_MANIFEST_V2_SCHEMA_ID,
    RELEASE_MANIFEST_V2_SCHEMA_VERSION, RELOCATED_PACKAGE_DOCS_CLAIM_BOUNDARY_V1,
    RELOCATED_PACKAGE_DOCS_EXPECTED_ROWS_V1, RELOCATED_PACKAGE_DOCS_RECEIPT_SCHEMA_V1,
    REQUIRED_SURFACE_OWNERS, RcPublicationIncidentV1, ReconciledPackagePublicationV1,
    RefreshModeContext, RefreshReport, RegistryInstallChannelV1, RegistryJourneyStepV1,
    RegistryObservationV1, RegistryResolvedRowV1, ReleaseAssetObservationV1, ReleaseAttemptV1,
    ReleaseChannelV1, ReleaseIdentityErrorV1, ReleaseIdentityV1, ReleaseManifestAuthenticationV2,
    ReleaseManifestEnvelopeV2, ReleaseManifestOperationV2, ReleaseManifestPackageRowV2,
    ReleaseManifestPayloadV2, ReleaseManifestPublicationPostureV2, ReleaseManifestResultV2,
    ReleaseManifestSupportPostureV2, ReleaseManifestV2Validation, ReleaseVersionV1,
    RelocatedPackageDocsAggregateV1, RelocatedPackageDocsBasisV1, RelocatedPackageDocsNegativeV1,
    RelocatedPackageDocsReferenceProjectionV1, RelocatedPackageDocsResultV1,
    RelocatedPackageDocsRowV1, RendererFormatV1, RowReconciliationV1,
    SUPPORTED_TOPOLOGY_GENERATION_V1, TagObservationV1, WhyCandidateEntry, WhyLineTargeting,
    WhyProofPlan, WhyReport, WhyTargetScan, WhyTargetScanReport, WorklistFilters, WorklistItem,
    WorklistPaging, WritePosture, build_github_pr_check_receipt, compile_candidate_operations,
    manifest_rows_from_reconciled, prepare_candidate_plan, project_github_pr_check,
    project_prepublication_manifest_v2, receipt_matches_current, recommend_core_adoption_plan,
    render_crates_io_first_publication_bootstrap_receipt_v1,
    render_crates_io_first_publication_bootstrap_receipt_v1_bytes,
    render_crates_io_registry_install_journey_receipt_v1,
    render_crates_io_registry_install_journey_receipt_v1_bytes,
    render_crates_io_trusted_publishing_receipt_v1,
    render_crates_io_trusted_publishing_receipt_v1_bytes, render_evaluation_artifact_set_v1,
    render_evaluation_artifact_set_v1_bytes, render_exact_candidate_v2,
    render_exact_candidate_v2_bytes, render_isolated_install_v2, render_isolated_install_v2_bytes,
    render_package_candidate_v2, render_package_candidate_v2_bytes,
    render_release_manifest_v2_envelope, render_release_manifest_v2_envelope_bytes,
    render_release_manifest_v2_payload, render_release_manifest_v2_payload_bytes,
    validate_candidate_operation_set, validate_crates_io_first_publication_bootstrap_receipt_v1,
    validate_crates_io_registry_install_journey_receipt_v1,
    validate_crates_io_trusted_publishing_receipt_v1, validate_exact_candidate_v2,
    validate_github_pr_check_receipt_v1, validate_github_pr_check_v1, validate_isolated_install_v2,
    validate_package_candidate_v2, validate_release_manifest_v2,
};

pub use artifacts::{
    LandedEffectStatusV1, LandedEffectV1, NextFrontierV1, PostMergeReconciliationRequestV1,
    PostMergeReconciliationResultV1, ReconciliationDispositionV1,
};

// Direct minimum version drift guard (#3903 PR D).
pub use artifacts::{
    DRIFT_RELEASE_SET_PRODUCT, MINIMUM_DIRECT_VERSION_DRIFT_SCHEMA_ID,
    MINIMUM_DIRECT_VERSION_DRIFT_SCHEMA_VERSION, MinimumVersionDriftEvaluationV1,
    MinimumVersionDriftFloorRowV1, MinimumVersionDriftObservationV1, MinimumVersionDriftVerdictV1,
    evaluate_minimum_version_drift, render_minimum_version_drift_human,
    render_minimum_version_drift_json,
};

// Workflow construction and security inventory (#3907 PR A).
pub use artifacts::{
    WORKFLOW_CONSTRUCTION_FAMILIES_ALL, WORKFLOW_CONSTRUCTION_INVENTORY_SCHEMA_ID,
    WORKFLOW_CONSTRUCTION_INVENTORY_SCHEMA_VERSION, WorkflowConstructionExclusionV1,
    WorkflowConstructionFamilyCoverageV1, WorkflowConstructionFamilyV1,
    WorkflowConstructionInventoryV1, WorkflowConstructionSurfaceClassV1,
    WorkflowConstructionSurfaceKindV1, WorkflowConstructionSurfaceV1, WorkflowSecurityFixtureV1,
    WorkflowSecurityToolSelectionV1, WorkflowSecurityToolStatusV1, workflow_construction_inventory,
    workflow_security_fixtures,
};

// Workflow syntax lane (#3907 PR B).
pub use artifacts::{
    WORKFLOW_SYNTAX_LANE_SCHEMA_ID, WORKFLOW_SYNTAX_LANE_SCHEMA_VERSION, WorkflowSyntaxFindingV1,
    WorkflowSyntaxLaneReportV1, WorkflowSyntaxLaneResultV1, WorkflowSyntaxRawFindingV1,
    WorkflowSyntaxToolRunV1, WorkflowSyntaxUncoveredSurfaceV1, evaluate_workflow_syntax_run,
    render_workflow_syntax_human, render_workflow_syntax_json,
};

// Workflow security lane (#3907 PR C).
pub use artifacts::{
    WORKFLOW_SECURITY_LANE_SCHEMA_ID, WORKFLOW_SECURITY_LANE_SCHEMA_VERSION,
    WorkflowSecurityDispositionV1, WorkflowSecurityExceptionV1, WorkflowSecurityFindingV1,
    WorkflowSecurityLaneReportV1, WorkflowSecurityLaneResultV1, WorkflowSecurityRawFindingV1,
    WorkflowSecurityToolRunV1, evaluate_workflow_security_run, render_workflow_security_human,
    render_workflow_security_json, workflow_security_rule_family,
};

// Workflow construction aggregate (#3907 PR D).
pub use artifacts::{
    WORKFLOW_CONSTRUCTION_AGGREGATE_SCHEMA_ID, WORKFLOW_CONSTRUCTION_AGGREGATE_SCHEMA_VERSION,
    WorkflowConstructionAggregateLaneV1, WorkflowConstructionAggregateResultV1,
    WorkflowConstructionAggregateV1, aggregate_workflow_construction,
    render_workflow_construction_aggregate_human, render_workflow_construction_aggregate_json,
};

// Dependency graph delta contract (#3920 PR A).
pub use artifacts::{
    DEPENDENCY_GRAPH_DELTA_SCHEMA_ID, DEPENDENCY_GRAPH_DELTA_SCHEMA_VERSION, DependencyClassV1,
    DependencyGraphDeltaFixtureV1, DependencyGraphDeltaIdentityV1, DependencyGraphDeltaKindV1,
    DependencyGraphDeltaReceiptV1, DependencyGraphDeltaRowV1, dependency_graph_delta_fixtures,
};
pub use artifacts::{
    compile_dependency_graph_delta, validate_lock_document, validate_manifest_document,
};

// Dependency graph evidence adjacency (#3920 PR C).
pub use artifacts::{
    DEPENDENCY_GRAPH_EVIDENCE_MAX_RECORDS, DEPENDENCY_GRAPH_EVIDENCE_MAX_REF_LEN,
    DEPENDENCY_GRAPH_EVIDENCE_MAX_ROWS, DEPENDENCY_GRAPH_EVIDENCE_SCHEMA_ID,
    DEPENDENCY_GRAPH_EVIDENCE_SCHEMA_VERSION, DependencyEvidenceAttachmentV1,
    DependencyEvidenceAuthorityV1, DependencyEvidenceBundleV1, DependencyEvidenceDispositionV1,
    DependencyEvidenceRecordV1, DependencyGraphEvidenceFormat, DependencyGraphEvidenceReceiptV1,
    DependencyGraphEvidenceResultV1, DependencyGraphEvidenceRowV1,
    attach_dependency_graph_evidence, render_dependency_graph_evidence,
};

// Supported feature-configuration matrix and proof contracts (#3905 PR A).
pub use artifacts::{
    CrateFeatureInventoryV1, CrateOptionalDependencyV1, FEATURE_CONFIGURATION_MATRIX_ID,
    FEATURE_CONFIGURATION_PROOF_RECEIPT_V1_SCHEMA_ID,
    FEATURE_CONFIGURATION_PROOF_RECEIPT_V1_SCHEMA_VERSION,
    FEATURE_CONFIGURATION_PROOF_REQUEST_V1_SCHEMA_ID,
    FEATURE_CONFIGURATION_PROOF_REQUEST_V1_SCHEMA_VERSION, FeatureConfigurationCommandResultV1,
    FeatureConfigurationCommandStatusV1, FeatureConfigurationEnforcementPostureV1,
    FeatureConfigurationGapV1, FeatureConfigurationMatrixResultV1,
    FeatureConfigurationMatrixValidationV1, FeatureConfigurationNonSelectionV1,
    FeatureConfigurationProductV1, FeatureConfigurationProofDepthV1,
    FeatureConfigurationProofOutcomeV1, FeatureConfigurationProofReceiptV1,
    FeatureConfigurationProofRequestV1, FeatureConfigurationReceiptResultV1,
    FeatureConfigurationReceiptValidationV1, FeatureConfigurationRequestResultV1,
    FeatureConfigurationRequestValidationV1, FeatureConfigurationSupportTierV1,
    FeatureConfigurationTargetClassV1, FeatureImplicationV1, NoDefaultFeaturesPostureV1,
    SUPPORTED_FEATURE_CONFIGURATION_V1_SCHEMA_ID,
    SUPPORTED_FEATURE_CONFIGURATION_V1_SCHEMA_VERSION, SupportedFeatureConfigurationV1,
    WORKSPACE_RUST_VERSION, crate_feature_inventory, current_feature_configuration_gaps,
    effective_feature_set, render_feature_configuration_proof_receipt_v1,
    render_feature_configuration_proof_receipt_v1_bytes,
    render_feature_configuration_proof_request_v1,
    render_supported_feature_configuration_matrix_v1,
    render_supported_feature_configuration_matrix_v1_bytes,
    row_for_supported_feature_configuration, supported_feature_configuration_matrix,
    supported_feature_configuration_rows, validate_feature_configuration_proof_receipt_v1,
    validate_feature_configuration_proof_request_v1,
    validate_supported_feature_configuration_matrix_v1,
};

// Root re-exports for the four release-artifact modules that #4007 dropped
// from `artifacts.rs` while switching `final_evidence_graph_v1` to a glob
// export. The modules and their contents were never removed, only unwired,
// so their consumers in `crates/cargo-allow/tests/` stopped resolving.
pub use artifacts::{
    ActualDownloadedFileV1, AggregateOperationStateV1, ArtifactTransferDispositionV1,
    ArtifactTransferFileV1, ArtifactTransferInitV1, CandidateCustodyInitV1,
    CargoAllowFrozenCandidateCustodyV1, CargoAllowPostMergeQualificationV1,
    CargoAllowReleaseArtifactTransferV1, CargoAllowReleaseOperationV1, ConfidentialityClassV1,
    ConsumerContextV1, CustodyDispositionV1, CustodyFileV1, MergeMethodV1, MergedStateV1,
    OperationClassV1, OperationEventKindV1, OperationEventV1, PostMergeEquivalenceVerdictV1,
    PostMergeQualificationInitV1, ProducerIdentityV1, RetainedCustodyItemV1, ReviewedContextV1,
    TrustClassV1, UntrustedInputPostureV1,
};

// Root re-exports for the typed release-impact routing contract (#3794).
pub use artifacts::{
    CargoAllowReleaseImpactReceiptV1, CargoAllowReleaseRehearsalRequiredResultV1,
    RELEASE_IMPACT_SCHEMA_ID, RELEASE_IMPACT_SCHEMA_VERSION,
    RELEASE_REHEARSAL_OBSERVATION_SCHEMA_ID, RELEASE_REHEARSAL_OBSERVATION_SCHEMA_VERSION,
    RELEASE_REHEARSAL_REQUIRED_SCHEMA_ID, RELEASE_REHEARSAL_REQUIRED_SCHEMA_VERSION,
    RELEASE_SENSITIVE_PATH_RULES_V1, RELEASE_UNRELATED_PATH_RULES_V1,
    RELEASE_UNRESOLVED_GOVERNANCE_RULES_V1, ReleaseImpactClassifierInputV1,
    ReleaseImpactDecisionV1, ReleaseImpactDenominatorBindingV1, ReleaseImpactDenominatorV1,
    ReleaseImpactPathDecisionV1, ReleaseImpactPathMatchV1, ReleaseImpactPathRuleV1,
    ReleaseImpactSubjectV1, ReleaseRehearsalObservationOutcomeV1, ReleaseRehearsalObservationV1,
    ReleaseRehearsalRequiredAggregateV1, classify_release_impact_v1,
    evaluate_release_rehearsal_required_v1, is_git_object_name, observe_release_rehearsal_v1,
    release_impact_denominator, render_release_impact_receipt_human,
    render_release_impact_receipt_json, render_release_rehearsal_observation_human,
    render_release_rehearsal_observation_json, render_release_rehearsal_required_human,
    render_release_rehearsal_required_json, validate_release_impact_receipt_v1,
};
// Root re-exports for the one-operation release authorization contract (#3789).
pub use artifacts::{
    CargoAllowReleaseAuthorizationV1, RELEASE_AUTHORIZATION_AUTH_CLASS,
    RELEASE_AUTHORIZATION_EXACT_STATEMENT, RELEASE_AUTHORIZATION_EXPECTED_CONTEXT_SCHEMA_ID,
    RELEASE_AUTHORIZATION_EXPECTED_CONTEXT_SCHEMA_VERSION, RELEASE_AUTHORIZATION_FINAL_OPERATION,
    RELEASE_AUTHORIZATION_FINAL_TAG, RELEASE_AUTHORIZATION_FINAL_VERSION,
    RELEASE_AUTHORIZATION_MAX_STATEMENT_LEN, RELEASE_AUTHORIZATION_RECOVERY_OPERATION,
    RELEASE_AUTHORIZATION_REPOSITORY, RELEASE_AUTHORIZATION_SCHEMA_ID,
    RELEASE_AUTHORIZATION_SCHEMA_VERSION, RELEASE_AUTHORIZATION_SELECTION,
    RELEASE_AUTHORIZATION_STABLE_CHANNEL, ReleaseAuthorizationAuthorityKindV1,
    ReleaseAuthorizationAuthorityV1, ReleaseAuthorizationConsumptionV1,
    ReleaseAuthorizationEvidenceV1, ReleaseAuthorizationExpectedContextV1,
    ReleaseAuthorizationFindingV1, ReleaseAuthorizationFreezeV1, ReleaseAuthorizationInputV1,
    ReleaseAuthorizationOperationV1, ReleaseAuthorizationPackageRowV1,
    ReleaseAuthorizationResultV1, ReleaseAuthorizationSecretAvailabilityV1,
    ReleaseAuthorizationSecretStateV1, ReleaseAuthorizationSharedRowV1,
    ReleaseAuthorizationSourceKindV1, ReleaseAuthorizationSourceV1,
    ReleaseAuthorizationUseObservationV1, compile_release_authorization_v1,
    release_authorization_denominator_binding_v1, render_release_authorization_v1,
    transition_authorization_consumption, validate_release_authorization_continuation_v1,
};
// Canonical shared release-operation authority (#3940 PR A).
pub use artifacts::{
    CargoAllowReleaseOperationAssetRowV1, CargoAllowReleaseOperationAuthorityKindV1,
    CargoAllowReleaseOperationClassV1, CargoAllowReleaseOperationEvaluationV1,
    CargoAllowReleaseOperationEventClassV1, CargoAllowReleaseOperationEventInitV1,
    CargoAllowReleaseOperationEventSubjectV1, CargoAllowReleaseOperationEventV1,
    CargoAllowReleaseOperationHeadV1, CargoAllowReleaseOperationIdentityInitV1,
    CargoAllowReleaseOperationIdentityV1, CargoAllowReleaseOperationPackageRowV1,
    CargoAllowReleaseOperationPredecessorProofV1, CargoAllowReleaseOperationProducerV1,
    CargoAllowReleaseOperationResponsePostureV1, CargoAllowReleaseOperationSemanticResultV1,
    CargoAllowReleaseOperationStateV1, CargoAllowReleaseOperationTimestampSourceV1,
    RELEASE_OPERATION_ASSET_SELECTION, RELEASE_OPERATION_AUTHORITY_SCHEMA_VERSION,
    RELEASE_OPERATION_CHANNEL, RELEASE_OPERATION_EVALUATION_SCHEMA_ID,
    RELEASE_OPERATION_EVENT_SCHEMA_ID, RELEASE_OPERATION_GENESIS_DIGEST,
    RELEASE_OPERATION_HEAD_SCHEMA_ID, RELEASE_OPERATION_IDENTITY_SCHEMA_ID,
    RELEASE_OPERATION_PRODUCT, RELEASE_OPERATION_REPOSITORY, RELEASE_OPERATION_TAG,
    RELEASE_OPERATION_VERSION, append_release_operation_event_v1,
    append_release_operation_event_with_predecessor_v1, build_release_operation_identity_v1,
    build_release_operation_identity_with_predecessor_v1, compile_release_operation_head_v1,
    compile_release_operation_head_with_predecessor_v1, evaluate_release_operation_v1,
    evaluate_release_operation_with_predecessor_v1, release_operation_event_digest_v1,
    release_operation_head_digest_v1, release_operation_identity_digest_v1,
    render_release_operation_evaluation_v1, render_release_operation_event_v1,
    render_release_operation_head_v1, render_release_operation_identity_v1,
    validate_release_operation_evaluation_v1,
    validate_release_operation_evaluation_with_predecessor_v1, validate_release_operation_head_v1,
    validate_release_operation_head_with_predecessor_v1, validate_release_operation_history_v1,
    validate_release_operation_history_with_predecessor_v1, validate_release_operation_identity_v1,
    validate_release_operation_predecessor_v1,
};

// Root re-exports for the durable operation lease (#3925).
pub use artifacts::{
    CargoAllowReleaseOperationLeaseV1, LeaseReadbackV1, OPERATION_LEASE_CHECKPOINT_ROLE,
    OPERATION_LEASE_FINAL_OPERATION, OPERATION_LEASE_FINAL_TAG, OPERATION_LEASE_FINAL_VERSION,
    OPERATION_LEASE_RECOVERY_OPERATION, OPERATION_LEASE_SCHEMA_ID, OPERATION_LEASE_SCHEMA_VERSION,
    OperationLeaseAcquireInitV1, OperationLeaseCheckpointReadbackV1, OperationLeaseClassV1,
    OperationLeaseHeadAdvanceV1, OperationLeaseHolderV1, OperationLeaseKeyV1,
    OperationLeaseStateV1, OperationLeaseTransitionV1, RunnerLossEvidenceV1,
    acquire_operation_lease_for_operation_v1, acquire_operation_lease_v1,
    advance_operation_lease_heads_v1, cancel_operation_lease_v1, note_lease_irreversible_start_v1,
    observe_lease_provider_unavailable_v1, observe_runner_loss_v1, operation_lease_key_digest_v1,
    operation_lease_subject_digest_v1, release_operation_lease_v1,
    render_release_operation_lease_v1, renew_operation_lease_v1,
    validate_operation_lease_checkpoint_v1, verify_lease_readback_v1,
};
// Root re-exports for the operator-side authorization custody protocol (#3927).
pub use artifacts::{
    AUTHORIZATION_CONSUMPTION_SCHEMA_ID, AUTHORIZATION_CONSUMPTION_SCHEMA_VERSION,
    AUTHORIZATION_CUSTODY_COMPLETE_REPLAY_RESULTS, AUTHORIZATION_CUSTODY_SCHEMA_ID,
    AUTHORIZATION_CUSTODY_SCHEMA_VERSION, AuthorizationCustodyMintInitV1,
    AuthorizationCustodyMintV1, AuthorizationCustodyStorageV1, AuthorizationCustodyTransitionV1,
    AuthorizationSelectionPayloadV1, CargoAllowReleaseAuthorizationConsumptionV1,
    CargoAllowReleaseAuthorizationCustodyV1, CustodyReadbackV1, authorization_evidence_digest_v1,
    mint_authorization_custody_v1, note_custody_readback_v1, note_irreversible_start_v1,
    render_release_authorization_consumption_v1, render_release_authorization_custody_v1,
    revoke_authorization_custody_v1, select_authorization_for_operation_v1,
    select_authorization_for_run_v1, selection_payload_v1, settle_authorization_consumption_v1,
    verify_custody_readback_v1,
};
// Root re-exports for the exactly-once tag transaction (#3930).
pub use artifacts::{
    CargoAllowFinalTagTransactionV1, FINAL_TAG_CHANNEL, FINAL_TAG_MAX_PUSH_ATTEMPTS,
    FINAL_TAG_OPERATION, FINAL_TAG_REQUIRED_AUTHORIZATION_STATE, FINAL_TAG_REQUIRED_LEASE_STATE,
    FINAL_TAG_TAG, FINAL_TAG_TRANSACTION_SCHEMA_ID, FINAL_TAG_TRANSACTION_SCHEMA_VERSION,
    FINAL_TAG_VERSION, FinalTagDurabilityV1, FinalTagIdentityV1, FinalTagRemoteObservationV1,
    FinalTagTransactionInitV1, TagTransactionStateV1, TagTransactionTransitionV1,
    begin_tag_transaction_for_authorized_operation_v1, begin_tag_transaction_for_operation_v1,
    begin_tag_transaction_v1, reconcile_tag_push_unknown_v1, record_tag_push_intent_v1,
    record_tag_push_response_v1, record_tag_push_started_v1, render_final_tag_transaction_v1,
    tag_push_intent_digest_v1, tag_release_gate_open_v1,
};
// Root re-exports for the remote publication checkpoints (#3922).
pub use artifacts::{
    CargoAllowPublicationCheckpointV1, CheckpointProviderOutcomeV1,
    PUBLICATION_CHECKPOINT_JOURNAL_SCHEMA_ID, PUBLICATION_CHECKPOINT_MAX_NOTE_LEN,
    PUBLICATION_CHECKPOINT_MAX_RETENTION_DAYS, PUBLICATION_CHECKPOINT_MIN_RETENTION_DAYS,
    PUBLICATION_CHECKPOINT_SCHEMA_ID, PUBLICATION_CHECKPOINT_SCHEMA_VERSION,
    PublicationCheckpointClassV1, PublicationCheckpointInitV1, PublicationCheckpointKindV1,
    PublicationCheckpointProducerV1, PublicationCheckpointProviderObjectV1,
    PublicationCheckpointProviderV1, PublicationCheckpointReadbackV1,
    PublicationCheckpointReadbackWitnessV1, PublicationCheckpointRowStateV1,
    PublicationCheckpointRowV1, begin_publication_checkpoint_for_operation_v1,
    begin_publication_checkpoint_v1, checkpoint_permits_dependant_v1, checkpoint_permits_upload_v1,
    digest_publication_checkpoint_body_v1, digest_publication_checkpoint_bytes_v1,
    digest_publication_checkpoint_link_v1, digest_publication_checkpoint_v1,
    record_checkpoint_readback_v1, record_checkpoint_readback_with_witness_v1,
    render_publication_checkpoint_v1, select_checkpoint_by_exact_identity_v1,
    verify_checkpoint_against_journal_v1,
};
// Root re-exports for unknown-upload recovery (#3924).
pub use artifacts::{
    CargoAllowUnknownUploadRecoveryV1, PUBLICATION_RECOVERY_MAX_OBSERVATION_ROUNDS,
    PUBLICATION_RECOVERY_SCHEMA_ID, PUBLICATION_RECOVERY_SCHEMA_VERSION, RecoveryAuthorizationV1,
    RecoveryAuthorizationsV1, RecoveryCheckpointPositionV1, RecoveryCustodyV1,
    RecoveryRegistryObservationsV1, RecoverySurfaceObservationV1, UnknownUploadRecoveryClassV1,
    decide_unknown_upload_recovery_for_operation_v1, decide_unknown_upload_recovery_v1,
    recovery_dependant_may_begin_v1, render_unknown_upload_recovery_v1,
};
// Root re-exports for the append-only publication journal (#3921).
pub use artifacts::{
    CargoAllowPublicationJournalEntryV1, CargoAllowPublicationJournalV1,
    PUBLICATION_JOURNAL_GENESIS_DIGEST, PUBLICATION_JOURNAL_MAX_RESPONSE_DETAIL_LEN,
    PUBLICATION_JOURNAL_MAX_UPLOAD_ATTEMPTS, PUBLICATION_JOURNAL_OPERATION,
    PUBLICATION_JOURNAL_RECOVERY_OPERATION, PUBLICATION_JOURNAL_SCHEMA_ID,
    PUBLICATION_JOURNAL_SCHEMA_VERSION, PublicationJournalAppendV1, PublicationJournalClassV1,
    PublicationJournalEventV1, PublicationJournalInitV1, PublicationJournalRowV1,
    PublicationRegistryObservationV1, PublicationUploadResponseV1, UploadResponseClassV1,
    append_journal_event_v1, begin_publication_journal_for_operation_v1,
    begin_publication_journal_v1, render_publication_journal_v1, verify_publication_journal_v1,
};
// Root re-exports for the GitHub Release transaction journal (#3933).
pub use artifacts::{
    CargoAllowGitHubReleaseJournalEntryV1, CargoAllowGitHubReleaseJournalV1,
    GITHUB_RELEASE_JOURNAL_GENESIS_DIGEST, GITHUB_RELEASE_JOURNAL_SCHEMA_ID,
    GITHUB_RELEASE_JOURNAL_SCHEMA_VERSION, GitHubReleaseActualAssetV1,
    GitHubReleaseExpectedAssetV1, GitHubReleaseJournalAppendV1, GitHubReleaseJournalClassV1,
    GitHubReleaseJournalEventV1, GitHubReleaseJournalInitV1,
    append_github_release_journal_event_v1, begin_github_release_journal_for_operation_v1,
    begin_github_release_journal_v1, observe_github_release_identity_v1,
    render_github_release_journal_v1, verify_github_release_journal_v1,
};
// Root re-exports for the GitHub Release remote checkpoints (#3933).
pub use artifacts::{
    CargoAllowGitHubReleaseCheckpointV1, GITHUB_RELEASE_CHECKPOINT_MAX_NOTE_LEN,
    GITHUB_RELEASE_CHECKPOINT_MAX_RETENTION_DAYS, GITHUB_RELEASE_CHECKPOINT_MIN_RETENTION_DAYS,
    GITHUB_RELEASE_CHECKPOINT_SCHEMA_ID, GITHUB_RELEASE_CHECKPOINT_SCHEMA_VERSION,
    GitHubCheckpointProviderOutcomeV1, GitHubReleaseCheckpointClassV1,
    GitHubReleaseCheckpointInitV1, GitHubReleaseCheckpointKindV1,
    GitHubReleaseCheckpointProducerV1, GitHubReleaseCheckpointProviderObjectV1,
    GitHubReleaseCheckpointProviderV1, GitHubReleaseCheckpointReadbackV1,
    GitHubReleaseCheckpointReadbackWitnessV1, begin_github_release_checkpoint_for_operation_v1,
    begin_github_release_checkpoint_v1, digest_github_release_checkpoint_body_v1,
    digest_github_release_checkpoint_bytes_v1, digest_github_release_checkpoint_link_v1,
    digest_github_release_checkpoint_v1, record_github_release_checkpoint_readback_v1,
    record_github_release_checkpoint_readback_with_witness_v1, render_github_release_checkpoint_v1,
    select_github_release_checkpoint_by_exact_identity_v1,
    verify_github_release_checkpoint_against_journal_v1,
};
// Root re-exports for the installed-experience receipt (#3151).
pub use artifacts::{
    CargoAllowReleaseDocsExecutionEvaluationV1, RELEASE_EXPERIENCE_DOCS_EXECUTION_SCHEMA_ID,
    RELEASE_EXPERIENCE_DOCS_EXECUTION_SCHEMA_VERSION, ReleaseExperienceDocsCheckKindV1,
    ReleaseExperienceDocsCheckOutcomeV1, ReleaseExperienceDocsCheckV1,
    ReleaseExperienceDocsExecutionClaimV1, ReleaseExperienceDocsExecutionV1,
    evaluate_release_experience_docs_execution_v1, rust_floor_satisfied, rust_floor_token,
};
pub use artifacts::{
    CargoAllowReleaseExperienceV1, RELEASE_EXPERIENCE_MAX_TEXT_LEN,
    RELEASE_EXPERIENCE_REQUIRED_DOCS, RELEASE_EXPERIENCE_SCHEMA_ID,
    RELEASE_EXPERIENCE_SCHEMA_VERSION, ReleaseExperienceBrownfieldPostureV1,
    ReleaseExperienceDocsIdentityV1, ReleaseExperienceFindingV1,
    ReleaseExperienceFrictionDispositionV1, ReleaseExperienceFrictionV1, ReleaseExperienceInputV1,
    ReleaseExperiencePilotResultV1, ReleaseExperiencePilotV1, ReleaseExperienceResultV1,
    evaluate_release_experience_v1, render_release_experience_v1,
};
pub use command_display::{
    push_option_value, render_argv_for_display, try_render_argv_for_display,
};
pub use contracts::{
    ADD_FINDING_PLAN_CLAIM_BOUNDARY, ADD_FINDING_PLAN_SCHEMA_ID, ADD_FINDING_PLAN_SCHEMA_VERSION,
    ADD_PLAN_APPLICATION_CLAIM_BOUNDARY, ADD_PLAN_APPLICATION_SCHEMA_ID,
    ADD_PLAN_APPLICATION_SCHEMA_VERSION, ADD_SCHEMA_ID, ADD_SCHEMA_VERSION, ARTIFACT_CONTRACTS,
    ARTIFACT_STATUS_ERROR, ARTIFACT_STATUS_FAILED, ARTIFACT_STATUS_PASSED, ARTIFACT_STATUSES,
    ArtifactContract, CADENCE_SCHEMA_ID, CADENCE_SCHEMA_VERSION, CLAIM_BOUNDARY,
    CLAIM_BOUNDARY_TEXT, CORE_ADOPTION_PLAN_SCHEMA_ID, CORE_ADOPTION_PLAN_SCHEMA_VERSION,
    DOCTOR_SCHEMA_ID, DOCTOR_SCHEMA_VERSION, DiffAnalysisContext, EXPLAIN_SCHEMA_ID,
    EXPLAIN_SCHEMA_VERSION, INVENTORY_SCANNER_POLICY_MIGRATION, INVENTORY_SCANNER_SOURCE_SYNTAX,
    INVENTORY_SCANNER_SOURCE_TREE_GRAPH, INVENTORY_SCOPE_SOURCE_TREE, INVENTORY_SOURCE_UNKNOWN,
    InventoryContext, LIST_SCHEMA_ID, LIST_SCHEMA_VERSION, MIGRATE_SCHEMA_ID,
    MIGRATE_SCHEMA_VERSION, MissingChangeNote, PROPOSE_SCHEMA_ID, PROPOSE_SCHEMA_VERSION,
    PRUNE_SCHEMA_ID, PRUNE_SCHEMA_VERSION, RECEIPT_COMMAND_CHECK, RECEIPT_COMMAND_DIFF,
    RECEIPT_COMMANDS, RECEIPT_ENFORCEMENT_ADVISORY, RECEIPT_ENFORCEMENT_ENFORCING,
    RECEIPT_LIFECYCLE_POSTURE_CALENDAR_EXPIRY_BLOCKING, RECEIPT_LIFECYCLE_POSTURE_CANDIDATE_MODE,
    RECEIPT_SCHEMA_ID, RECEIPT_SCHEMA_VERSION, RECEIPT_STATUSES, REFRESH_SCHEMA_ID,
    REFRESH_SCHEMA_VERSION, REPORT_COMMAND_AUDIT, REPORT_COMMAND_CHECK, REPORT_COMMAND_DIFF,
    REPORT_COMMANDS, REPORT_SCHEMA_ID, REPORT_SCHEMA_VERSION, ReportContext, ReportGuidance,
    SCANNER_LIMITATIONS, SPEC_SYSTEM_CLAIM_BOUNDARY, SPEC_SYSTEM_SCANNER_LIMITATIONS,
    SPEC_SYSTEM_SCHEMA_ID, SPEC_SYSTEM_SCHEMA_VERSION, WHY_SCHEMA_ID, WHY_SCHEMA_VERSION,
    WORKLIST_SCHEMA_ID, WORKLIST_SCHEMA_VERSION, artifact_contract_for_schema_id,
    claim_boundary_for_schema_id, is_quiet, scanner_limitations_for_schema_id,
};
pub use diff::{
    DiffInspectionScope, DiffNetPosture, diff_net_posture, diff_posture_summary,
    insert_markdown_pr_summary, render_diff_analysis_human, render_diff_analysis_markdown,
    render_diff_finding_changes_human, render_diff_finding_changes_human_scoped,
    render_diff_finding_changes_human_styled, render_diff_finding_changes_markdown,
    render_diff_finding_changes_markdown_scoped, render_diff_json_with_posture,
    render_diff_policy_changes_human, render_diff_policy_changes_human_styled,
    render_diff_policy_changes_markdown, render_diff_posture_summary_human,
    render_diff_posture_summary_human_styled,
    render_diff_posture_summary_human_with_evidence_health,
    render_diff_posture_summary_human_with_evidence_health_counts,
    render_diff_posture_summary_human_with_evidence_health_counts_styled,
    render_diff_posture_summary_human_with_evidence_health_styled, render_diff_pr_summary_markdown,
    render_diff_pr_summary_markdown_with_evidence_health,
    render_diff_pr_summary_markdown_with_evidence_health_counts,
};
pub use doctor::{render_doctor_human, render_doctor_human_styled, render_doctor_json};
pub(crate) use explain::finding_location_text;
pub use explain::{
    render_explain_finding_json, render_explain_human, render_explain_human_styled,
    render_explain_json,
};
pub use html::{render_html, render_html_with_context, render_html_with_guidance};
pub use json::{
    render_claim_boundary_json, render_inventory_json, render_scanner_limitations_json,
};
pub use ledger_posture::{
    FINDING_CHANGE_LABELS, LedgerPosture, MOVEMENT_PROJECTION_LABELS, NET_POSTURE_LABELS,
    NetPosture, POSTURE_DELTA_FIELD_NAMES, PostureDelta, PresenceMovement,
    finding_change_label_for, parse_finding_change_label,
};
pub use list::{
    render_list_human, render_list_human_columns, render_list_human_columns_styled,
    render_list_human_concise, render_list_human_concise_styled,
    render_list_human_concise_styled_with_width, render_list_json,
};
pub use migrate::{render_migrate_human, render_migrate_human_styled, render_migrate_json};
pub use migrate_closeout::{
    BASELINE_DEBT_ITEM_KIND, MISSING_EVIDENCE_ITEM_KIND, MigrateBaselineDebtProjection,
    MigrateCloseoutInput, MigrateLegacySource, NO_NEW_GATE_ITEM_KIND, NO_NEW_GATE_SIGNAL,
    migrate_closeout_from_input,
};
pub use mutation_receipt::{
    MUTATION_RECEIPT_CLAIM_BOUNDARY, MUTATION_RECEIPT_SCHEMA_ID, MUTATION_RECEIPT_SCHEMA_VERSION,
    MutationReceipt, render_mutation_receipt_json,
};
pub use path_text::source_tree_path_text;
pub use propose::{
    ProposeWorklistCommands, render_propose_human, render_propose_human_styled,
    render_propose_human_with_commands, render_propose_json, render_propose_json_with_commands,
};
pub use prune::{
    render_prune_human, render_prune_human_with_context, render_prune_human_with_context_styled,
    render_prune_json,
};
pub use read_model::{
    LedgerReadState, ledger_outcome_status, ledger_outcomes_by_allow_id, ledger_project_outcomes,
    ledger_read_state, ledger_read_state_for_outcomes, ledger_read_statuses,
};
pub use receipt::{
    render_error_receipt, render_receipt, render_receipt_with_context,
    render_receipt_with_context_and_inventory,
};
pub use refresh::{render_refresh_human, render_refresh_human_styled, render_refresh_json};
pub use report_json::{
    render_diff_json_with_notes, render_json, render_json_with_context,
    render_json_with_context_and_diff,
};
pub use report_text::{
    render_human, render_human_with_context, render_human_with_guidance, render_markdown,
    render_markdown_with_context, render_markdown_with_guidance,
};
pub use resolved_config::render_resolved_cargo_allow_config_json;
pub use sarif::{render_sarif, render_sarif_with_context};
pub use spec_system_render::{
    SpecSystemRenderFormat, filter_spec_system_report_for_artifact, json_escape,
    optional_bool_json, render_spec_system_explain_markdown, render_spec_system_json,
    render_spec_system_markdown, render_spec_system_report, spec_system_mode_name,
    spec_system_proof_commands,
};
pub use spec_system_report_types::{
    SpecSystemArtifact, SpecSystemFederationSummary, SpecSystemFinding, SpecSystemImportDiagnostic,
    SpecSystemImportEdge, SpecSystemImportGraphSummary, SpecSystemImportNode,
    SpecSystemLedgerContributor, SpecSystemLink, SpecSystemReadiness, SpecSystemReadinessCheck,
    SpecSystemReport, SpecSystemWorkItem, spec_system_blocking_reason,
    spec_system_work_item_blocking_reason,
};
pub use style::{
    ColorChoice, Style, StyleEnv, StyleReason, resolve as resolve_style, sanitize_terminal_text,
};
pub use summary::{
    Summary, matched_occurrence_counts, matched_policy_missing_evidence_entries,
    occurrence_headroom_entries, occurrence_headroom_for_entry, policy_baseline_debt_entries,
    policy_missing_evidence_entries,
};
pub use why::{render_why_json, render_why_json_with_result_class, render_why_target_scan_json};
pub use worklist::{render_worklist_human, render_worklist_human_styled, render_worklist_json};

pub use non_rust::LegacyCompatibility;
pub(crate) use non_rust::{FilePosture, non_rust_file_rows};
pub(crate) use source_inventory::{
    render_source_inventory_html, render_source_inventory_human, render_source_inventory_json,
    render_source_inventory_markdown,
};
pub(crate) use summary::{
    AUDIT_REVIEW_QUEUE_STATUSES, ReviewSignals, STATUS_COUNT_ORDER, audit_review_queue,
    baseline_debt_count, broken_evidence_link_count, policy_missing_evidence_count,
    render_advisory_count_fields, render_count_fields_with_policy_context,
    weak_evidence_reference_count,
};

#[cfg(test)]
mod diff_human_tests;
#[cfg(test)]
mod diff_json_detail_tests;
#[cfg(test)]
mod diff_json_tests;
#[cfg(test)]
mod diff_markdown_tests;
#[cfg(test)]
mod schema_tests;
mod spec_system_render;
mod spec_system_report_types;
#[cfg(test)]
mod text_tests;
#[cfg(test)]
mod worklist_tests;

pub use artifacts::{
    FINAL_EVIDENCE_EDGE_SCHEMA_ID, FINAL_EVIDENCE_EDGE_SCHEMA_VERSION,
    FINAL_EVIDENCE_EVALUATION_SCHEMA_ID, FINAL_EVIDENCE_EVALUATION_SCHEMA_VERSION,
    FINAL_EVIDENCE_GRAPH_SCHEMA_ID, FINAL_EVIDENCE_GRAPH_SCHEMA_VERSION,
    FINAL_EVIDENCE_NODE_SCHEMA_ID, FINAL_EVIDENCE_NODE_SCHEMA_VERSION,
    FinalEvidenceAuthorityScopeV1, FinalEvidenceCurrentnessV1, FinalEvidenceEdgeKindV1,
    FinalEvidenceEdgeV1, FinalEvidenceEvaluationResultV1, FinalEvidenceFindingKindV1,
    FinalEvidenceFindingV1, FinalEvidenceGraphEvaluationV1, FinalEvidenceGraphModeV1,
    FinalEvidenceGraphV1, FinalEvidenceInvalidationDimensionV1, FinalEvidenceNodeClassV1,
    FinalEvidenceNodeDispositionV1, FinalEvidenceNodeResultV1, FinalEvidenceNodeV1,
    FinalEvidenceOriginV1, FinalEvidencePackageRoleV1, FinalEvidencePackageSubjectV1,
    FinalEvidenceProducerExpectationV1, FinalEvidenceProducerV1, FinalEvidenceReleaseIdentityV1,
    FinalEvidenceSelectedSubjectV1, FinalEvidenceSubjectBindingV1, evaluate_final_evidence_graph,
    final_evidence_graph_digest, render_final_evidence_evaluation_json,
    render_final_evidence_evaluation_markdown, render_final_evidence_graph_canonical_bytes,
    render_final_evidence_graph_canonical_json,
};

// Root re-exports for the #3929 final pre-freeze readiness aggregate.
pub use artifacts::{
    CargoAllowFinalReadinessV1, FINAL_READINESS_SCHEMA_ID, FINAL_READINESS_SCHEMA_VERSION,
    FinalReadinessClaimNarrowingV1, FinalReadinessCustodyPostureV1, FinalReadinessDecisionInputsV1,
    FinalReadinessDecisionStateV1, FinalReadinessPostMergePostureV1,
    FinalReadinessQualificationPostureV1, FinalReadinessRequiredEvidenceV1,
    FinalReadinessRootDecisionV1, FinalReadinessRowKindV1, FinalReadinessRowV1,
    FinalReadinessSupportedLimitationV1, FinalReadinessVerdictV1, aggregate_final_readiness,
    render_final_readiness_json, render_final_readiness_markdown,
};

// Root re-exports for the #3919 final-freeze replay contract.
pub use artifacts::{
    CargoAllowFinalFreezeReceiptV1, CargoAllowFinalFreezeReplayInputsV1,
    CargoAllowFinalFreezeReplayV1, FINAL_FREEZE_EXPECTED_SHARED_ROWS_V1,
    FINAL_FREEZE_EXPECTED_UPLOAD_ROWS_V1, FINAL_FREEZE_RECEIPT_SCHEMA_ID,
    FINAL_FREEZE_RECEIPT_SCHEMA_VERSION, FINAL_FREEZE_REPLAY_SCHEMA_ID,
    FINAL_FREEZE_REPLAY_SCHEMA_VERSION, FinalFreezeManifestBindingV1, FinalFreezeManifestResultV1,
    FinalFreezeReceiptInitV1, FinalFreezeReplayResultV1, FinalFreezeReplayRowKindV1,
    FinalFreezeReplayRowV1, ObservationFreshnessV1, ObservationReadingRowV1, ObservationReadingV1,
    RefreshableObservationAdapterV1, RefreshableObservationKindV1, RefreshableObservationV1,
    RetainedArtifactBytesV1, RetainedExactArtifactV1, render_final_freeze_replay_json,
    render_final_freeze_replay_markdown, replay_final_freeze,
};

// Root re-exports for the #3845 campaign closeout verifier.
pub use artifacts::{
    CAMPAIGN_ISSUE_CLOSEOUT_SCHEMA_ID, CAMPAIGN_ISSUE_CLOSEOUT_SCHEMA_VERSION,
    CampaignAcceptanceRowV1, CampaignCheckEvidenceV1, CampaignCheckOutcomeV1,
    CampaignCloseoutRecordV1, CampaignCloseoutResultV1, CampaignCloseoutVerdictV1,
    CampaignEvidenceClassV1, CampaignPrEvidenceV1, CampaignPrStateV1, CampaignRepositoryStateV1,
    CampaignReviewPairV1, evaluate_campaign_closeout,
};

// Root re-exports for the #3928 frozen-subject lock contract.
pub use artifacts::{
    CargoAllowFrozenSubjectLockV1, FROZEN_SUBJECT_LOCK_SCHEMA_ID,
    FROZEN_SUBJECT_LOCK_SCHEMA_VERSION, FrozenSubjectChangeV1, FrozenSubjectInvalidationV1,
    FrozenSubjectLockInputV1, FrozenSubjectPathClassV1, FrozenSubjectPathKindV1,
    FrozenSubjectReceiptIdentityV1, FrozenSubjectStateV1, FrozenSubjectVerdictV1,
    classify_frozen_subject_path, evaluate_frozen_subject_lock,
};

// Root re-exports for the #3843 review-disposition contract.
pub use artifacts::{
    IndependentReviewPostureV1, REVIEW_DISPOSITION_MAX_CHECKS, REVIEW_DISPOSITION_MAX_FINDINGS,
    REVIEW_DISPOSITION_MAX_TEXT_LEN, REVIEW_DISPOSITION_MAX_THREADS, REVIEW_DISPOSITION_SCHEMA_ID,
    REVIEW_DISPOSITION_SCHEMA_VERSION, ReviewActorClassV1, ReviewCheckObservationV1,
    ReviewCurrentnessV1, ReviewDispositionOutcomeV1, ReviewDispositionParseFailureV1,
    ReviewDispositionV1, ReviewFindingSeverityV1, ReviewFindingV1, ReviewLiveSourceV1,
    ReviewReadinessStateV1, ReviewReadinessTransitionV1, ReviewRequiredCiV1,
    ReviewTransitionRequestV1, evaluate_review_disposition, evaluate_review_readiness_transition,
    parse_review_disposition_bytes, parse_review_live_source_bytes,
    parse_review_transition_request_bytes, render_review_disposition_human,
    render_review_disposition_json, review_semantic_identity,
};

// Root re-exports for the #3904 PR C lint drift guard.
pub use artifacts::{
    WORKSPACE_LINT_DRIFT_GUARD_SCHEMA_ID, WORKSPACE_LINT_DRIFT_GUARD_SCHEMA_VERSION,
    WorkspaceLintDriftClassV1, WorkspaceLintDriftFindingV1, WorkspaceLintDriftReportV1,
    WorkspaceLintExceptionScopeV1, WorkspaceLintExceptionV1, WorkspaceLocalLintRowV1,
    evaluate_workspace_lint_drift, render_workspace_lint_drift_human,
    render_workspace_lint_drift_json,
};

// Root re-exports for the #3903 direct minimum version contract.
pub use artifacts::{
    DirectDependencyClassV1, DirectMinimumVersionSetV1, DirectRequirementRowV1,
    MINIMUM_DIRECT_VERSION_SCHEMA_ID, MINIMUM_DIRECT_VERSION_SCHEMA_VERSION, MinimumFloorResultV1,
    MinimumFloorRowV1, MinimumProofEvaluationV1, MinimumProofVerdictV1,
    MinimumVersionExecutionProvenanceV1, MinimumVersionProofReceiptV1,
    MinimumVersionProofRequestV1, MinimumVersionRowResultV1, ProductDependencySetV1,
    evaluate_minimum_version_proof, render_minimum_proof_human, render_minimum_proof_json,
};

// Root re-exports for the #3904 workspace lint inventory.
pub use artifacts::{
    ClippyCommandLaneV1, DeclaredLintV1, LintPackageRowV1, WORKSPACE_LINT_INVENTORY_SCHEMA_ID,
    WORKSPACE_LINT_INVENTORY_SCHEMA_VERSION, WorkspaceLintFindingKindV1, WorkspaceLintFindingV1,
    WorkspaceLintFindingsV1, WorkspaceLintInventoryV1, classify_workspace_lint_inventory,
    render_workspace_lint_findings_human, render_workspace_lint_findings_json,
};

// Root re-exports for the #3836 Stage 1 pre-gate.
pub use artifacts::{
    CI_PRE_GATE_SCHEMA_ID, CI_PRE_GATE_SCHEMA_VERSION, CiPreGateCheckResultV1,
    CiPreGateCheckStateV1, CiPreGateEvaluationV1, CiPreGateResultV1, CiPreGateStateV1,
    evaluate_ci_pre_gate, render_ci_pre_gate_human, render_ci_pre_gate_json,
};

// Root re-exports for the #3835 CI performance receipt.
pub use artifacts::{
    CI_PERFORMANCE_CLAIM_BOUNDARY, CI_PERFORMANCE_MAX_JOBS_PER_RUN, CI_PERFORMANCE_MAX_LIMITS,
    CI_PERFORMANCE_MAX_RUNS, CI_PERFORMANCE_RECEIPT_SCHEMA_ID,
    CI_PERFORMANCE_RECEIPT_SCHEMA_VERSION, CiCacheClassV1, CiCacheObservationV1, CiEnvironmentV1,
    CiJobConclusionV1, CiJobObservationV1, CiJobPurposeV1, CiPerformanceReceiptV1,
    CiRunObservationV1, CiSourcePairV1, CiTimingBreakdownV1, render_ci_performance_receipt_human,
    render_ci_performance_receipt_json, validate_ci_performance_receipt,
};

// Root re-exports for the #3844 review-readiness check projection.
pub use artifacts::{
    REVIEW_READINESS_CHECK_CONTEXT, REVIEW_READINESS_CHECK_SCHEMA_ID,
    REVIEW_READINESS_CHECK_SCHEMA_VERSION, ReviewReadinessBindingV1, ReviewReadinessConclusionV1,
    ReviewReadinessDispositionInputV1, ReviewReadinessDraftStateV1, ReviewReadinessEventV1,
    ReviewReadinessObservationV1, ReviewReadinessProjectionInputV1, ReviewReadinessProjectionV1,
    evaluate_review_readiness_projection, parse_review_readiness_live_bytes,
    render_review_readiness_human, render_review_readiness_json,
};

pub use artifacts::{
    CargoAllowSupportPolicyDecisionV1, SUPPORT_POLICY_DECISION_DIGEST, SupportPolicyErrorV1,
};

// Root re-exports for the #3737 final support-selection freeze contract.
pub use artifacts::{
    FINAL_SELECTION_IDENTITY_ROLE, FINAL_SUPPORT_SELECTION_SCHEMA_ID,
    FINAL_SUPPORT_SELECTION_SCHEMA_VERSION, FinalSelectionDispositionV1, FinalSelectionRowV1,
    FinalSupportSelectionErrorV1, FinalSupportSelectionV1,
};
