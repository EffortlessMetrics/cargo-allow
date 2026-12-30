use super::*;
use allow_core::{Finding, MatchOutcome};
use allow_inventory::InventorySource;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn require(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn report_args<'a>(
    root: &'a Path,
    output: Option<&'a Path>,
    format: OutputFormat,
    findings: &'a [Finding],
    outcomes: &'a [MatchOutcome],
    inventory_facts: crate::InventoryFacts,
) -> ReportRenderArgs<'a> {
    ReportRenderArgs {
        command: "audit",
        format,
        baseline_debt_entries: 0,
        evidence: crate::EvidenceReportSummary::default(),
        findings,
        outcomes,
        failed: false,
        output,
        scope: crate::core_command_summary::CommandScope::for_test(root),
        selection: crate::reporting::ReportSelection::default(),
        inventory_facts,
        legacy_compatibility: None,
        inventory_source_identity: None,
        enforcement: None,
        denied_classes: None,
        outcome_failures: None,
        artifact_emission: None,
    }
}

#[test]
fn report_summary_declares_absolute_artifact_dir_writes() {
    // #4566/#4575 review: an absolute --artifact-dir must keep its own
    // path text when it is not under the scan root.
    let root = std::env::temp_dir().join("report-summary-absolute-artifacts");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("create fixture root: {err}")));
    let artifacts = std::env::current_dir()
        .unwrap_or_else(|err| std::panic::panic_any(format!("resolve cwd: {err}")))
        .join("target/absolute-artifacts-probe");
    let facts = crate::core_command_router::ReportSummaryFacts {
        command: "check",
        scope: crate::core_command_summary::CommandScope::for_test(&root),
        selection: crate::reporting::ReportSelection::default(),
        inventory_facts: crate::InventoryFacts::scanned(
            allow_inventory::InventorySource::GitTracked,
            7,
        ),
        failed: false,
        advisory_count: 0,
        subject: crate::core_command_router::report_subject_from_identity(
            "identity:fixture",
            crate::InventoryFacts::scanned(allow_inventory::InventorySource::GitTracked, 7),
            None,
        ),
        artifact_emission: Some(&artifacts),
    };
    let summary = crate::core_command_router::build_report_summary_from_facts(facts)
        .unwrap_or_else(|err| std::panic::panic_any(format!("summary builds: {err}")));
    assert!(summary.operation_effects.writes_repository);
    let declared = summary.operation_effects.write_paths.join(";");
    assert!(
        declared.contains("absolute-artifacts-probe"),
        "the write path must name the artifact directory: {declared}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn human_report_starts_with_the_common_summary() -> Result<(), String> {
    let root = temp_root("human").map_err(|error| error.to_string())?;
    let output = root.join("report.txt");
    let args = report_args(
        &root,
        Some(&output),
        OutputFormat::Human,
        &[],
        &[],
        crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
    );
    print_report_with_summary_config(args, None).map_err(|error| error.to_string())?;
    let text = fs::read_to_string(&output).map_err(|error| error.to_string())?;
    require(
        text.starts_with("Outcome: satisfied\nWhy:"),
        format!("common summary was not first: {text}"),
    )?;
    require(
        text.contains("cargo-allow audit"),
        "detailed human report was not preserved",
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

#[test]
fn non_core_report_commands_delegate_without_a_summary() -> Result<(), String> {
    let root = temp_root("delegation").map_err(|error| error.to_string())?;
    let output = root.join("report.txt");
    let mut args = report_args(
        &root,
        Some(&output),
        OutputFormat::Human,
        &[],
        &[],
        crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
    );
    args.command = "other";
    print_report(args).map_err(|error| error.to_string())?;
    let text = fs::read_to_string(&output).map_err(|error| error.to_string())?;
    require(
        !text.starts_with("Outcome:"),
        format!("non-core command received a common summary: {text}"),
    )?;
    require(
        text.contains("cargo-allow other"),
        "delegated detailed report was not preserved",
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

#[test]
fn json_detail_is_byte_equal_to_the_existing_renderer() -> Result<(), String> {
    let root = temp_root("json").map_err(|error| error.to_string())?;
    let expected_path = root.join("expected.json");
    let actual_path = root.join("actual.json");
    let facts = crate::InventoryFacts::scanned(InventorySource::GitTracked, 1);
    crate::reporting::print_report(report_args(
        &root,
        Some(&expected_path),
        OutputFormat::Json,
        &[],
        &[],
        facts,
    ))
    .map_err(|error| error.to_string())?;
    print_report_with_summary_config(
        report_args(
            &root,
            Some(&actual_path),
            OutputFormat::Json,
            &[],
            &[],
            facts,
        ),
        None,
    )
    .map_err(|error| error.to_string())?;
    let expected = fs::read(&expected_path).map_err(|error| error.to_string())?;
    let actual = fs::read(&actual_path).map_err(|error| error.to_string())?;
    require(expected == actual, "detailed JSON bytes changed")?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

#[test]
fn canonical_json_sorting_is_recursive_and_deterministic() -> Result<(), String> {
    let mut nested = Map::new();
    nested.insert("z".to_string(), Value::from(1));
    nested.insert("a".to_string(), Value::from(2));
    let mut root = Map::new();
    root.insert("z".to_string(), Value::Object(nested));
    root.insert("a".to_string(), Value::from(3));
    let mut value = Value::Object(root);
    sort_json_keys(&mut value);
    let bytes = serde_json::to_vec(&value).map_err(|error| error.to_string())?;
    require(
        bytes == br#"{"a":3,"z":{"a":2,"z":1}}"#,
        format!(
            "canonical JSON order changed: {}",
            String::from_utf8_lossy(&bytes)
        ),
    )
}

#[test]
fn summary_sidecar_is_structured_and_rejects_output_collision() -> Result<(), String> {
    let root = temp_root("sidecar").map_err(|error| error.to_string())?;
    let detail = root.join("report.json");
    let summary = root.join("summary.json");
    let config = SummaryOutputConfig::new(
        summary.clone(),
        vec![(ConflictBase::WorkingDirectory, detail.clone())],
    );
    print_report_with_summary_config(
        report_args(
            &root,
            Some(&detail),
            OutputFormat::Json,
            &[],
            &[],
            crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
        ),
        Some(&config),
    )
    .map_err(|error| error.to_string())?;
    let value: Value =
        serde_json::from_str(&fs::read_to_string(&summary).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
    let schema_id = value.pointer("/schema_id").and_then(Value::as_str);
    require(
        schema_id == Some(crate::core_command_summary::CORE_COMMAND_SUMMARY_SCHEMA_ID),
        "summary sidecar schema ID is missing",
    )?;
    let collision = SummaryOutputConfig::new(
        detail.clone(),
        vec![(ConflictBase::WorkingDirectory, detail.clone())],
    );
    let error = print_report_with_summary_config(
        report_args(
            &root,
            Some(&detail),
            OutputFormat::Json,
            &[],
            &[],
            crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
        ),
        Some(&collision),
    )
    .err()
    .ok_or_else(|| "summary/detail collision should fail".to_string())?;
    require(
        error.kind() == CargoAllowErrorKind::Usage,
        format!("collision used the wrong error kind: {}", error.code()),
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

#[test]
fn summary_sidecar_rejects_canonical_alias_collision_before_detail_write() -> Result<(), String> {
    let root = temp_root("alias-sidecar").map_err(|error| error.to_string())?;
    let detail = root.join("report.json");
    fs::write(&detail, "detail sentinel\n").map_err(|error| error.to_string())?;
    let summary_alias = root.join(".").join("report.json");
    let config = SummaryOutputConfig::new(
        summary_alias,
        vec![(ConflictBase::WorkingDirectory, detail.clone())],
    );
    let error = print_report_with_summary_config(
        report_args(
            &root,
            Some(&detail),
            OutputFormat::Json,
            &[],
            &[],
            crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
        ),
        Some(&config),
    )
    .err()
    .ok_or_else(|| "canonical alias collision should fail".to_string())?;
    require(
        error.kind() == CargoAllowErrorKind::Usage,
        format!(
            "alias collision used the wrong error kind: {}",
            error.code()
        ),
    )?;
    require(
        fs::read_to_string(&detail).map_err(|error| error.to_string())? == "detail sentinel\n",
        "alias collision changed the detail sentinel",
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

#[test]
fn summary_sidecar_rejects_untracked_default_ledger_collision() -> Result<(), String> {
    // #4507: the summary write is an unconditional replace, and the tracked-file
    // guard cannot see a ledger that `init` just created but the operator has
    // not committed yet. The conventional ledger location is therefore an
    // implicit collision even with no explicit --config conflict registered.
    let root = temp_root("ledger-sidecar").map_err(|error| error.to_string())?;
    let ledger = root.join("policy").join("allow.toml");
    fs::create_dir_all(ledger.parent().expect("policy parent"))
        .map_err(|error| error.to_string())?;
    fs::write(&ledger, "sentinel ledger\n").map_err(|error| error.to_string())?;
    let config = SummaryOutputConfig::new(ledger.clone(), Vec::new());

    let error = print_report_with_summary_config(
        report_args(
            &root,
            Some(&root.join("report.json")),
            OutputFormat::Json,
            &[],
            &[],
            crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
        ),
        Some(&config),
    )
    .err()
    .ok_or_else(|| "untracked default-ledger collision should fail".to_string())?;
    require(
        error.kind() == CargoAllowErrorKind::Usage,
        format!(
            "ledger collision used the wrong error kind: {}",
            error.code()
        ),
    )?;
    require(
        error.message().contains("default location"),
        format!("unexpected ledger collision message: {}", error.message()),
    )?;
    require(
        fs::read_to_string(&ledger).map_err(|error| error.to_string())? == "sentinel ledger\n",
        "ledger collision destroyed the untracked policy ledger",
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

#[cfg(unix)]
#[test]
fn summary_sidecar_rejects_parent_symlink_escape_before_emit() -> Result<(), String> {
    use std::os::unix::fs::symlink;

    let root = temp_root("symlink-sidecar").map_err(|error| error.to_string())?;
    let foreign = temp_root("symlink-sidecar-foreign").map_err(|error| error.to_string())?;
    let sentinel = foreign.join("sentinel.txt");
    fs::write(&sentinel, "foreign sentinel\n").map_err(|error| error.to_string())?;
    let link_parent = root.join("out");
    symlink(&foreign, &link_parent).map_err(|error| error.to_string())?;
    let config = SummaryOutputConfig::new(link_parent.join("summary.json"), Vec::new());

    let error = print_report_with_summary_config(
        report_args(
            &root,
            None,
            OutputFormat::Json,
            &[],
            &[],
            crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
        ),
        Some(&config),
    )
    .err()
    .ok_or_else(|| "parent symlink escape should fail closed".to_string())?;
    require(
        error.kind() == CargoAllowErrorKind::Usage,
        format!("symlink escape used the wrong error kind: {}", error.code()),
    )?;
    require(
        fs::read_to_string(&sentinel).map_err(|error| error.to_string())? == "foreign sentinel\n",
        "parent symlink escape changed the foreign sentinel",
    )?;
    require(
        !foreign.join("summary.json").exists(),
        "parent symlink escape emitted a foreign sidecar",
    )?;
    let _ = fs::remove_file(&link_parent);
    fs::remove_dir_all(root).map_err(|error| error.to_string())?;
    fs::remove_dir_all(foreign).map_err(|error| error.to_string())
}

/// An absolute working-directory conflict resolves to itself, so the collision
/// must be found without consulting the process working directory. This pins the
/// case that matters if `current_dir()` is ever unavailable: the guard must still
/// refuse, rather than skip the comparison and let the sidecar clobber the
/// artifact (an absolute `why --plan` target being the reachable example).
#[test]
fn an_absolute_working_directory_conflict_is_caught_independently_of_the_cwd() -> Result<(), String>
{
    let root = temp_root("abs-conflict").map_err(|error| error.to_string())?;
    let detail = root.join("plan.json");
    require(
        detail.is_absolute(),
        "fixture must use an absolute conflict path to exercise the base-free branch",
    )?;
    let collision = SummaryOutputConfig::new(
        detail.clone(),
        vec![(ConflictBase::WorkingDirectory, detail.clone())],
    );
    let error = print_report_with_summary_config(
        report_args(
            &root,
            Some(&detail),
            OutputFormat::Json,
            &[],
            &[],
            crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
        ),
        Some(&collision),
    )
    .err()
    .ok_or_else(|| "absolute working-directory collision should fail".to_string())?;
    require(
        error.kind() == CargoAllowErrorKind::Usage,
        format!("collision used the wrong error kind: {}", error.code()),
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

/// A relative `--command-summary-output` resolves against the working
/// directory (#4363), the same base as `--output` on the working-directory
/// commands, never against the source-tree root. (`adopt --output` and
/// `migrate --out` resolve against the source-tree root instead, so the
/// sidecar base can differ from the artifact base on those commands.)
#[test]
fn relative_summary_requests_resolve_against_the_working_directory() -> Result<(), String> {
    let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
    let resolved = resolve_summary_output_request(Path::new("sidecar.json"))
        .map_err(|error| error.to_string())?;
    require(
        resolved == cwd.join("sidecar.json"),
        format!(
            "relative summary request ignored the working-directory base: {resolved:?} != {:?}",
            cwd.join("sidecar.json")
        ),
    )
}

/// This test process's working directory (the crate dir) sits outside the
/// fixture root, so a cwd-relative sidecar request must fail closed with the
/// containment error instead of silently relocating the sidecar under the
/// scanned root (#4363).
#[test]
fn a_relative_summary_request_from_outside_the_root_fails_closed() -> Result<(), String> {
    let root = temp_root("relative-sidecar").map_err(|error| error.to_string())?;
    let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
    require(
        !cwd.starts_with(&root),
        "fixture requires the test cwd to sit outside the scanned root",
    )?;
    let config = SummaryOutputConfig::new(PathBuf::from("sidecar.json"), Vec::new());
    let error = print_report_with_summary_config(
        report_args(
            &root,
            None,
            OutputFormat::Json,
            &[],
            &[],
            crate::InventoryFacts::scanned(InventorySource::GitTracked, 1),
        ),
        Some(&config),
    )
    .err()
    .ok_or_else(|| "a cwd-relative sidecar outside the root must fail".to_string())?;
    require(
        error.kind() == CargoAllowErrorKind::InvalidConfig,
        format!(
            "outside-root sidecar used the wrong error kind: {}",
            error.code()
        ),
    )?;
    require(
        !root.join("sidecar.json").exists(),
        "the rejected sidecar must not be relocated into the scanned root",
    )?;
    require(
        !cwd.join("sidecar.json").exists(),
        "the rejected sidecar must not be written to the working directory either",
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

// Exercise the reporting boundary even on filesystems that cannot store the
// selected name. Unix can carry an invalid byte and Windows an unpaired surrogate.
#[cfg(any(unix, windows))]
#[test]
fn clean_audit_requires_a_decision_for_an_unrepresentable_policy() -> Result<(), String> {
    #[cfg(unix)]
    let name = {
        use std::os::unix::ffi::OsStrExt;
        std::ffi::OsStr::from_bytes(b"team-\xff.toml")
    };
    #[cfg(windows)]
    let name = {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0xd800])
    };
    let root = std::env::current_dir().map_err(|error| error.to_string())?;
    let policy = root.join(name);
    let facts = crate::InventoryFacts::scanned(InventorySource::GitTracked, 1);
    for format in [
        OutputFormat::Human,
        OutputFormat::Markdown,
        OutputFormat::Html,
    ] {
        let mut args = report_args(&root, None, format, &[], &[], facts);
        args.scope.config = Some(&policy);
        let summary = build_report_summary(&args).map_err(|error| error.to_string())?;
        let step = super::selected_step(&args, &summary);
        let detail = super::render_detail(&args, step.as_deref());
        let rendered = if args.format == OutputFormat::Human {
            format!("{}\n{detail}", render_core_command_summary_human(&summary))
        } else {
            detail
        };
        require(
            summary.posture == CoreCommandPostureV1::Satisfied
                && summary
                    .primary_action
                    .as_ref()
                    .is_some_and(|action| action.program.is_none())
                && summary.next_proof.is_none()
                && rendered.contains("original root and policy paths")
                && !rendered.contains("cargo-allow check"),
            format!("a clean audit lost the selected policy: {rendered}"),
        )?;
    }
    Ok(())
}

#[test]
fn report_guidance_uses_only_commands_that_read_the_selected_inputs() -> Result<(), String> {
    let root = std::env::current_dir().map_err(|error| error.to_string())?;
    let mut facts = crate::InventoryFacts::scanned(InventorySource::GitTracked, 1);
    facts.completeness = InventoryCompleteness::Partial;
    let mut args = report_args(&root, None, OutputFormat::Human, &[], &[], facts);
    args.scope.config = Some(Path::new("ops/custom policy.toml"));
    args.scope.include_untracked = true;
    let primary = |report: &ReportRenderArgs<'_>| {
        build_report_summary(report)
            .map_err(|error| error.to_string())?
            .primary_action
            .ok_or_else(|| "expected review guidance".to_string())
    };
    let doctor = primary(&args)?;
    require(
        doctor.args.first().is_some_and(|arg| arg == "doctor")
            && doctor
                .args
                .windows(2)
                .any(|pair| pair == ["--config", "ops/custom policy.toml"])
            && !doctor.args.iter().any(|arg| arg == "--include-untracked"),
        format!("doctor must receive the policy and only supported flags: {doctor:?}"),
    )?;
    args.selection.policy = crate::reporting::ReportPolicy::Legacy;
    let legacy = primary(&args)?;
    require(
        legacy.program.is_none() && legacy.title.contains("legacy policy"),
        "doctor cannot inspect a legacy selection",
    )?;
    args.command = "check";
    args.selection = Default::default();
    args.inventory_source_identity = Some("index-snapshot");
    args.inventory_facts = crate::InventoryFacts::scanned(InventorySource::GitTracked, 1);
    args.failed = true;
    let staged = primary(&args)?;
    require(
        staged.program.is_none() && staged.title.contains("Git index"),
        "worklist cannot inspect the staged snapshot",
    )?;
    args.selection.federation.blocking_divergences = 2;
    args.evidence.broken_evidence_links = 1;
    let failures = std::collections::BTreeMap::new();
    args.outcome_failures = Some(&failures);
    let divergence = build_report_summary(&args).map_err(|error| error.to_string())?;
    let step = super::selected_step(&args, &divergence);
    let detail = super::render_detail(&args, step.as_deref());
    require(
        divergence.reason.message.contains("blocking divergence")
            && divergence.primary_action.as_ref().is_some_and(|action| {
                action.program.is_none()
                    && action.title.contains(".allow/config.toml")
                    && action.title.contains("Git index")
            })
            && detail.contains("2 blocking federation divergences")
            && detail.contains("1 broken evidence link)"),
        format!("a non-matching failure trigger was lost: {detail}"),
    )?;
    args.inventory_facts.completeness = InventoryCompleteness::Partial;
    args.selection.federation.registry_invalid = true;
    let partial = build_report_summary(&args).map_err(|error| error.to_string())?;
    require(
        partial.result_class == ResultClassV1::PartialData
            && partial
                .reason
                .message
                .contains("federation configuration invalid")
            && partial.reason.message.contains("partial"),
        format!(
            "incomplete coverage must preserve both causes: {:?}",
            partial.reason
        ),
    )
}

#[test]
fn partial_inventory_cannot_render_as_satisfied() -> Result<(), String> {
    let root = temp_root("partial").map_err(|error| error.to_string())?;
    let mut facts = crate::InventoryFacts::scanned(InventorySource::GitTracked, 1);
    facts.completeness = InventoryCompleteness::Partial;
    let args = report_args(&root, None, OutputFormat::Json, &[], &[], facts);
    let summary = build_report_summary(&args).map_err(|error| error.to_string())?;
    require(
        summary.result_class == ResultClassV1::PartialData,
        "partial inventory did not remain partial-data",
    )?;
    require(
        summary.posture == CoreCommandPostureV1::Blocking,
        "partial inventory did not remain blocking",
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

#[test]
fn scoped_inventory_with_a_later_scanner_skip_remains_partial() -> Result<(), String> {
    let root = temp_root("scoped-skip").map_err(|error| error.to_string())?;
    let facts =
        crate::InventoryFacts::scanned(InventorySource::GitTracked, 1).with_rust_files_skipped(1);
    let args = report_args(&root, None, OutputFormat::Json, &[], &[], facts);
    let summary = build_report_summary(&args).map_err(|error| error.to_string())?;
    require(
        summary.completeness == CompletenessV1::Partial,
        "scoped inventory hid a later Rust scanner skip",
    )?;
    require(
        summary.result_class == ResultClassV1::PartialData,
        "scoped inventory with scanner omissions did not remain partial-data",
    )?;
    fs::remove_dir_all(root).map_err(|error| error.to_string())
}

static NEXT_TEMP_ROOT: AtomicUsize = AtomicUsize::new(0);

fn temp_root(label: &str) -> std::io::Result<PathBuf> {
    let id = NEXT_TEMP_ROOT.fetch_add(1, Ordering::Relaxed);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "cargo-allow-core-router-{label}-{}-{stamp}-{id}",
        std::process::id()
    ));
    fs::create_dir_all(&root)?;
    Ok(root)
}

fn identity(artifact_json: &str, root: &Path) -> Result<String, String> {
    canonical_semantic_identity(artifact_json, Some(root)).map_err(|error| error.to_string())
}

#[test]
fn semantic_identity_survives_repository_relocation() -> Result<(), String> {
    // The same repository content checked out at two different absolute paths
    // must produce one identity. Key scrubbing alone cannot reach a root that
    // is embedded inside a suggested command string (#3149).
    let artifact = |root: &str| {
        format!(
            r#"{{"root":{{"path":"{root}"}},
                "inventory":{{"root":"{root}","files_scanned":7}},
                "config":{{"suggested_init_command":"cargo-allow init --root \"{root}\""}}}}"#
        )
    };
    let left = identity(
        &artifact("/home/alice/checkout"),
        Path::new("/home/alice/checkout"),
    )?;
    let right = identity(&artifact("/srv/ci/build-42"), Path::new("/srv/ci/build-42"))?;
    require(
        left == right,
        format!("relocated identity drifted: {left} != {right}"),
    )
}

#[test]
fn semantic_identity_ignores_checkout_quoting_in_proof_commands() -> Result<(), String> {
    let artifact = |path: &str| -> Result<String, String> {
        let root = Path::new(path);
        let config = root.join("policy/my team.toml");
        let scope = crate::core_command_summary::CommandScope {
            root,
            config: Some(&config),
            include_untracked: true,
        };
        let proof = scope
            .display_command(vec!["explain".into(), "--help".into()])
            .ok_or("missing display command")?;
        identity(
            &serde_json::json!({"proof_commands": [proof]}).to_string(),
            root,
        )
    };
    let expected = artifact("/repo")?;
    for path in ["/checkout with spaces", "/team's checkout", "/team (ci)"] {
        require(
            artifact(path)? == expected,
            format!("display quote changed identity for {path}"),
        )?;
    }
    Ok(())
}

#[test]
fn semantic_identity_keeps_the_content_behind_local_guidance() -> Result<(), String> {
    let root = Path::new("/repo");
    let reports = |id: &str| {
        [
            serde_json::json!({"schema_id": allow_report::WORKLIST_SCHEMA_ID, "work_items": [{"allow_id": id}]}),
            serde_json::json!({"schema_id": allow_report::WHY_SCHEMA_ID, "outcome": {"allow_id": id}}),
            serde_json::json!({"schema_id": allow_report::EXPLAIN_SCHEMA_ID, "entry": {"id": id}}),
            serde_json::json!({"schema_id": allow_report::DOCTOR_SCHEMA_ID, "config": {"policy_digest": id}}),
        ]
    };
    for (first, second) in reports("a").into_iter().zip(reports("b")) {
        require(
            identity(&first.to_string(), root)? != identity(&second.to_string(), root)?,
            format!("local guidance filtering lost a meaningful change: {first}"),
        )?;
    }
    Ok(())
}

#[test]
fn semantic_identity_still_separates_different_content() -> Result<(), String> {
    // Root redaction must not flatten genuinely different repositories into
    // one identity.
    let root = Path::new("/home/alice/checkout");
    let left = identity(r#"{"inventory":{"files_scanned":7},"findings":1}"#, root)?;
    let right = identity(r#"{"inventory":{"files_scanned":7},"findings":2}"#, root)?;
    require(
        left != right,
        "different findings must not share a semantic identity",
    )
}

#[test]
fn semantic_identity_redacts_both_path_spellings() -> Result<(), String> {
    // Windows artifacts mix native backslash roots with forward-slash portable
    // paths in the same document; both must redact to the same placeholder.
    let root = Path::new(r"C:\work\repo");
    let mixed = identity(
        r#"{"a":"C:\\work\\repo\\src","b":"C:/work/repo/src"}"#,
        root,
    )?;
    let redacted = identity(
        r#"{"a":"<repository-root>\\src","b":"<repository-root>/src"}"#,
        root,
    )?;
    require(
        mixed == redacted,
        "native and portable root spellings must redact identically",
    )
}

#[test]
fn semantic_identity_redacts_a_verbatim_prefixed_root() -> Result<(), String> {
    // #3180 strips the Win32 verbatim prefix from operator-facing text, so an
    // artifact can name the root as `D:\repo` while the resolved root is still
    // `\\?\D:\repo`. Both must redact to the same identity, or a Windows
    // checkout drifts against itself.
    let verbatim = identity(
        r#"{"a":"D:\\repo\\src","b":"D:/repo/src"}"#,
        Path::new(r"\\?\D:\repo"),
    )?;
    let plain = identity(
        r#"{"a":"D:\\repo\\src","b":"D:/repo/src"}"#,
        Path::new(r"D:\repo"),
    )?;
    require(
        verbatim == plain,
        format!("verbatim and plain roots must redact identically: {verbatim} != {plain}"),
    )
}

#[test]
fn semantic_identity_never_redacts_a_bare_separator_root() -> Result<(), String> {
    // A root of `/` or `\` would otherwise match every separator in the
    // document and destroy its structure. Such a root is not a real checkout.
    let artifact = r#"{"a":"/usr/lib/x","b":"findings/1"}"#;
    let separator_root = identity(artifact, Path::new("/"))?;
    let untouched = canonical_semantic_identity(artifact, None).map_err(|e| e.to_string())?;
    require(
        separator_root == untouched,
        "a bare separator root must redact nothing",
    )
}
