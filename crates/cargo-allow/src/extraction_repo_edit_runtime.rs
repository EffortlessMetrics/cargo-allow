//! Runtime parity adapters for the RepoEdit extraction stage (#3373).
//!
//! The compatibility surface in `cargo-allow` is intentionally private, but
//! it remains an authority that must agree with the direct extracted crate
//! until the shim is removed. This harness executes both surfaces for the
//! core containment, atomic-write, and mutation-lock contracts. It does not
//! promote a cutover or manufacture command-receipt evidence.

use allow_core::{
    AllowConfig, AllowEntry, CargoAllowError, CargoAllowErrorKind, CargoAllowResult, FindingKind,
    LastSeen, Lifecycle, MatchStatus, Selector, SimpleDate,
};
use allow_match::{CheckMode, evaluate};
use allow_policy::extraction_parity::{ParityComparison, ParityObservation, compare_observations};
use allow_policy::{
    ledger_self_receipt, parse_policy, render_policy, starter_policy, validate_policy,
};
use effortless_repo_edit::{SingleTargetApplyMode, SingleTargetApplyRequest, apply_single_target};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_ROOT_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepoEditParityRun {
    pub cases: Vec<RepoEditParityCase>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepoEditParityCase {
    pub id: String,
    pub comparison: ParityComparison,
    pub old_output: String,
    pub new_output: String,
}

/// Execute the live compatibility and direct authorities on equivalent roots.
pub(crate) fn run_repo_edit_parity() -> CargoAllowResult<RepoEditParityRun> {
    let workspace = parity_workspace()?;
    let result = crate::command_support::without_fixture_reports(|| run_cases(&workspace));
    let cleanup = fs::remove_dir_all(&workspace);
    result.and_then(|run| {
        cleanup.map_err(|error| {
            CargoAllowError::new(format!(
                "failed to clean RepoEdit parity workspace {}: {error}",
                workspace.display()
            ))
        })?;
        Ok(run)
    })
}

fn run_cases(workspace: &Path) -> CargoAllowResult<RepoEditParityRun> {
    let cases = vec![
        containment_case(workspace),
        atomic_write_case(workspace),
        apply_receipt_case(workspace),
        no_overwrite_case(workspace),
        mutation_lock_case(workspace),
        init_command_case(workspace),
        migrate_command_case(workspace),
        add_command_case(workspace),
        refresh_command_case(workspace),
        prune_command_case(workspace),
        propose_command_case(workspace),
    ]
    .into_iter()
    .collect::<CargoAllowResult<Vec<_>>>()?;
    Ok(RepoEditParityRun { cases })
}

fn refresh_command_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("refresh-old");
    let new_root = workspace.join("refresh-new");
    let old_policy = old_root.join("policy").join("allow.toml");
    let new_policy = new_root.join("policy").join("allow.toml");
    let source = "pub fn fixture_refresh_drift() -> u32 {\n    // Padding lines so the expect attribute drifts beyond the\n    // DRIFT_LINE_TOLERANCE (3) relative to last_seen (line 2).\n    //\n    //\n    //\n    #[expect(clippy::unwrap_used, reason = \"policy:allow-0250: refresh receipt fixture\")]\n    let value = Some(1).unwrap();\n    value\n}\n";
    let prefix = concat!(
        "\u{feff}# retained refresh envelope\r\n",
        "schema_version = 1\r\nowner='custom'\nstatus='advisory'\r\n",
        "[[allow]]\nid='allow-0250'\r\nkind='lint_exception'\n",
        "family='expect_attribute'\r\npath='src/lib.rs'\nowner='lint'\r\n",
        "classification='reviewed_lint_exception'\nreason='Refresh receipt fixture.'\r\n",
        "evidence=['test:refresh-receipt-fixture']\ncreated='2026-05-09'\r\n",
        // Runtime cmd_refresh also evaluates this source fixture against the
        // actual UTC day; bound its selected lifetime away from calendar rollover.
        "review_after='2099-01-01'\nexpires='2099-12-31'\r\n",
        "[allow.selector]\nast_kind='attribute'\r\nlint='clippy::unwrap_used'\n",
        "target_fingerprint='policy:allow-0250'\r\ncontainer='fixture_refresh_drift'\n",
        "line_hint='1' # inert legacy hint\r\n[allow.last_seen]\nline = "
    );
    let initial = format!("{prefix}1 # selected line\r\ncolumn = 1 # EOF");
    for root in [&old_root, &new_root] {
        fs::create_dir_all(root.join("policy")).map_err(io_error)?;
        fs::create_dir_all(root.join("src")).map_err(io_error)?;
        fs::write(root.join("src/lib.rs"), source).map_err(io_error)?;
        fs::write(root.join("policy/allow.toml"), &initial).map_err(io_error)?;
    }

    let (_, preflight_config, preflight_findings, _, _) = crate::load_world_with_evidence_mode(
        Some(&old_root),
        Some(&PathBuf::from("policy/allow.toml")),
        true,
        None,
        true,
        crate::EvidenceValidationMode::ReportOnly,
    )?;
    let preflight_outcomes = evaluate(
        &preflight_config,
        &preflight_findings,
        CheckMode::NoNew,
        allow_core::SimpleDate {
            year: 2026,
            month: 10,
            day: 1,
        },
    );
    let preflight_status = preflight_outcomes
        .iter()
        .find(|outcome| outcome.allow_id.as_deref() == Some("allow-0250"))
        .map(|outcome| outcome.status);
    if preflight_status != Some(MatchStatus::LocationDrift) {
        let findings = preflight_findings
            .iter()
            .map(|finding| format!("{}:{:?}", finding.path.display(), finding.identity))
            .collect::<Vec<_>>()
            .join(", ");
        let outcomes = preflight_outcomes
            .iter()
            .map(|outcome| format!("{:?}:{:?}", outcome.allow_id, outcome.status))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!(
                "refresh parity fixture precondition was {:?}; findings [{}]; outcomes [{}]",
                preflight_status, findings, outcomes
            ),
        ));
    }

    crate::refresh::cmd_refresh(&crate::refresh::parity_refresh_args(
        old_root.clone(),
        PathBuf::from("policy/allow.toml"),
    ))?;

    let (_, config, findings, _, _) = crate::load_world_with_evidence_mode(
        Some(&new_root),
        Some(&PathBuf::from("policy/allow.toml")),
        true,
        None,
        true,
        crate::EvidenceValidationMode::ReportOnly,
    )?;
    let finding = findings
        .iter()
        .find(|finding| {
            finding.path == Path::new("src/lib.rs")
                && finding.family.as_deref() == Some("expect_attribute")
        })
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "refresh parity finding was not discovered",
            )
        })?;
    let span = finding.span.as_ref().ok_or_else(|| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "refresh parity finding has no source span",
        )
    })?;
    let mut expected_config = config;
    let entry = expected_config
        .allow
        .iter_mut()
        .find(|entry| entry.id == "allow-0250")
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "refresh parity entry was not loaded",
            )
        })?;
    entry.last_seen = Some(LastSeen {
        line: span.line,
        column: span.column,
    });
    validate_policy(&expected_config)?;
    let expected = allow_policy::refresh_policy_entry(
        &initial,
        "allow-0250",
        &LastSeen {
            line: span.line,
            column: span.column,
        },
    )?;
    let independent = format!(
        "{prefix}{} # selected line\r\ncolumn = {} # EOF",
        span.line, span.column
    );
    if expected != independent || parse_policy(&expected)? != expected_config {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "direct refresh changed unrelated policy bytes or semantics",
        ));
    }
    apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target: &new_policy,
        contents: &expected,
        caller_reference: Some("cargo-allow:refresh"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::AtomicReplace,
    })
    .into_result()
    .map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("new refresh apply failed: {error}"),
        )
    })?;

    let old_output = fs::read_to_string(old_policy).map_err(io_error)?;
    let new_output = fs::read_to_string(new_policy).map_err(io_error)?;
    Ok(parity_case(
        "parity-repo-edit-refresh-command-v1",
        "refresh:policy/allow.toml",
        old_output,
        new_output,
    ))
}

fn prune_command_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("prune-old");
    let new_root = workspace.join("prune-new");
    let old_policy = old_root.join("policy").join("allow.toml");
    let new_policy = new_root.join("policy").join("allow.toml");
    let initial = parity_prune_policy();
    for root in [&old_root, &new_root] {
        fs::create_dir_all(root.join("policy")).map_err(io_error)?;
        fs::create_dir_all(root.join("docs")).map_err(io_error)?;
        fs::write(root.join("docs/live.md"), "# live\n").map_err(io_error)?;
        fs::write(root.join("policy/allow.toml"), &initial).map_err(io_error)?;
    }

    crate::prune::cmd_prune(&crate::prune::parity_prune_args(
        old_root.clone(),
        PathBuf::from("policy/allow.toml"),
    ))?;

    let mut expected_config = parse_policy(&initial)?;
    expected_config
        .allow
        .retain(|entry| entry.id != "allow-stale");
    validate_policy(&expected_config)?;
    // The direct writer receives the same byte-preserving prune contract as
    // the compatibility command. Keep byte parity strict; canonicalizing here
    // would hide or manufacture unrelated ledger edits.
    let expected = allow_policy::prune_policy_entries(&initial, &["allow-stale"])?;
    if render_policy(&parse_policy(&expected)?) != render_policy(&expected_config) {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "prune parity source splice changed surviving policy semantics",
        ));
    }
    apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target: &new_policy,
        contents: &expected,
        caller_reference: Some("cargo-allow:prune"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::AtomicReplace,
    })
    .into_result()
    .map_err(|error| {
        CargoAllowError::with_kind(CargoAllowErrorKind::Internal, error.to_string())
    })?;

    let old_output = fs::read_to_string(old_policy).map_err(io_error)?;
    let new_output = fs::read_to_string(new_policy).map_err(io_error)?;
    Ok(parity_case(
        "parity-repo-edit-prune-command-v1",
        "prune:policy/allow.toml",
        old_output,
        new_output,
    ))
}

fn parity_prune_policy() -> String {
    let mut config = AllowConfig::empty();
    config
        .allow
        .push(parity_prune_entry("allow-live", "docs/live.md"));
    config
        .allow
        .push(parity_prune_entry("allow-stale", "docs/stale.md"));
    format!(
        "\u{feff}# retained parity history\r\n{}# retained EOF comment",
        render_policy(&config).replace('\n', "\r\n")
    )
}

fn parity_prune_entry(id: &str, path: &str) -> AllowEntry {
    AllowEntry {
        id: id.to_string(),
        kind: FindingKind::NonRustFile,
        family: Some("documentation".to_string()),
        path: Some(PathBuf::from(path)),
        glob: None,
        owner: "parity".to_string(),
        classification: "reviewed_lint_exception".to_string(),
        reason: "RepoEdit prune parity fixture.".to_string(),
        evidence: Vec::new(),
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: Lifecycle {
            created: Some("2026-05-09".to_string()),
            review_after: Some("2099-01-01".to_string()),
            expires: None,
        },
        selector: Selector {
            ast_kind: Some("tracked_file".to_string()),
            ..Selector::default()
        },
        last_seen: None,
    }
}

fn propose_command_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("propose-old");
    let new_root = workspace.join("propose-new");
    let old_policy = old_root.join("policy").join("proposed.toml");
    let new_policy = new_root.join("policy").join("proposed.toml");
    for root in [&old_root, &new_root] {
        fs::create_dir_all(root.join("policy")).map_err(io_error)?;
        fs::create_dir_all(root.join("docs")).map_err(io_error)?;
        fs::write(root.join("docs/new.md"), "# new\n").map_err(io_error)?;
    }

    crate::propose::cmd_propose(&crate::propose::parity_propose_args(
        old_root.clone(),
        old_policy.clone(),
    ))?;

    let (_, _, findings, _, _) = crate::load_world_with_evidence_mode(
        Some(&new_root),
        None,
        false,
        None,
        true,
        crate::EvidenceValidationMode::ReportOnly,
    )?;
    let finding = findings
        .iter()
        .find(|finding| finding.path == Path::new("docs/new.md"))
        .ok_or_else(|| {
            CargoAllowError::with_kind(
                CargoAllowErrorKind::Internal,
                "propose parity finding was not discovered",
            )
        })?;
    let expiry = SimpleDate::today_utc_approx().add_days(30).to_string();
    let mut expected_config = AllowConfig::empty();
    expected_config.allow.push(AllowEntry {
        id: "allow-0001".to_string(),
        kind: finding.kind,
        family: finding.family.clone(),
        path: Some(finding.path.clone()),
        glob: None,
        owner: "unowned".to_string(),
        classification: "baseline_debt".to_string(),
        reason: "Generated by cargo-allow propose; requires human review.".to_string(),
        evidence: Vec::new(),
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: Lifecycle {
            created: Some(SimpleDate::today_utc_approx().to_string()),
            review_after: None,
            expires: Some(expiry),
        },
        selector: crate::selector_from_finding(finding),
        last_seen: finding.span.as_ref().map(|span| LastSeen {
            line: span.line,
            column: span.column,
        }),
    });
    expected_config.allow.push(ledger_self_receipt(
        "allow-0002",
        "policy/proposed.toml",
        "core/policy",
    ));
    validate_policy(&expected_config)?;
    let expected = render_policy(&expected_config);
    apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target: &new_policy,
        contents: &expected,
        caller_reference: Some("cargo-allow:propose"),
        lock_identity: Some("policy/proposed.toml".to_string()),
        mode: SingleTargetApplyMode::CreateNewOnly,
    })
    .into_result()
    .map_err(|error| {
        CargoAllowError::with_kind(CargoAllowErrorKind::Internal, error.to_string())
    })?;

    let old_output = fs::read_to_string(old_policy).map_err(io_error)?;
    let new_output = fs::read_to_string(new_policy).map_err(io_error)?;
    Ok(parity_case(
        "parity-repo-edit-propose-command-v1",
        "propose:policy/proposed.toml",
        old_output,
        new_output,
    ))
}

fn add_command_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("add-old");
    let new_root = workspace.join("add-new");
    let old_policy = old_root.join("policy").join("allow.toml");
    let new_policy = new_root.join("policy").join("allow.toml");
    let initial = starter_policy(false, "policy/allow.toml");
    fs::create_dir_all(old_root.join("policy")).map_err(io_error)?;
    fs::create_dir_all(old_root.join("src")).map_err(io_error)?;
    fs::create_dir_all(new_root.join("policy")).map_err(io_error)?;
    fs::write(
        old_root.join("src/lib.rs"),
        "fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .map_err(io_error)?;
    fs::write(&old_policy, &initial).map_err(io_error)?;
    git_fixture(&old_root, &["init", "--template="])?;
    git_fixture(&old_root, &["add", "policy/allow.toml", "src/lib.rs"])?;
    git_fixture(
        &old_root,
        &[
            "-c",
            "user.name=cargo-allow parity",
            "-c",
            "user.email=cargo-allow@example.invalid",
            "commit",
            "--no-gpg-sign",
            "-m",
            "parity fixture",
        ],
    )?;

    crate::add::cmd_add(&crate::add::parity_add_args(old_root.clone(), old_policy))?;
    let expected = expected_add_policy(&initial)?;
    apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target: &new_policy,
        contents: &expected,
        caller_reference: Some("cargo-allow:add"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::AtomicReplace,
    })
    .into_result()
    .map_err(|error| CargoAllowError::new(format!("new add apply failed: {error}")))?;

    let old_output = fs::read_to_string(old_root.join("policy/allow.toml")).map_err(io_error)?;
    let new_output = fs::read_to_string(new_policy).map_err(io_error)?;
    Ok(parity_case(
        "parity-repo-edit-add-command-v1",
        "add:policy/allow.toml",
        old_output,
        new_output,
    ))
}

fn expected_add_policy(initial: &str) -> CargoAllowResult<String> {
    let mut config = parse_policy(initial)?;
    config.allow.push(AllowEntry {
        id: "allow-0002".to_string(),
        kind: FindingKind::Panic,
        family: Some("unwrap".to_string()),
        path: None,
        glob: Some("src/lib.rs".to_string()),
        owner: "parity".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "RepoEdit parity fixture exception".to_string(),
        evidence: Vec::new(),
        links: Vec::new(),
        occurrence_limit: Some(1),
        lifecycle: Lifecycle {
            created: Some(SimpleDate::today_utc_approx().to_string()),
            review_after: Some(crate::add::REPO_EDIT_PARITY_REVIEW_AFTER.to_string()),
            expires: None,
        },
        selector: Selector {
            callee: Some("unwrap".to_string()),
            glob: Some("src/lib.rs".to_string()),
            ..Selector::default()
        },
        last_seen: None,
    });
    Ok(render_policy(&config))
}

fn git_fixture(root: &Path, args: &[&str]) -> CargoAllowResult<()> {
    // This repository is synthetic. A caller's index, object store, hooks
    // and commit configuration must never receive the fixture writes.
    let output = crate::isolated_command::isolated("git")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", root.join("absent-global-config"))
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|error| CargoAllowError::new(format!("git fixture command failed: {error}")))?;
    if output.status.success() {
        return Ok(());
    }
    Err(CargoAllowError::new(format!(
        "git fixture command {:?} failed: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    )))
}

fn migrate_command_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("migrate-old");
    let new_root = workspace.join("migrate-new");
    let old_source = old_root.join("legacy-policy.toml");
    let old_output = old_root.join("policy").join("migrated.toml");
    let new_output = new_root.join("policy").join("migrated.toml");
    fs::create_dir_all(&old_root).map_err(io_error)?;
    fs::create_dir_all(&new_root).map_err(io_error)?;
    let contents = starter_policy(false, "policy/migrated.toml");
    fs::write(&old_source, &contents).map_err(io_error)?;

    crate::migrate::cmd_migrate(&crate::migrate::parity_migrate_args(
        old_root.clone(),
        old_source.clone(),
        old_output,
    ))?;
    apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target: &new_output,
        contents: &contents,
        caller_reference: Some("cargo-allow:migrate:out"),
        lock_identity: Some("policy/migrated.toml".to_string()),
        mode: SingleTargetApplyMode::CreateNewOnly,
    })
    .into_result()
    .map_err(|error| CargoAllowError::new(format!("new migrate apply failed: {error}")))?;

    let old_output = fs::read_to_string(old_root.join("policy/migrated.toml")).map_err(io_error)?;
    let new_output = fs::read_to_string(new_output).map_err(io_error)?;
    Ok(parity_case(
        "parity-repo-edit-migrate-command-v1",
        "migrate:policy/migrated.toml",
        old_output,
        new_output,
    ))
}

fn init_command_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("init-old");
    let new_root = workspace.join("init-new");
    fs::create_dir_all(&old_root).map_err(io_error)?;
    fs::create_dir_all(&new_root).map_err(io_error)?;
    let config = PathBuf::from("policy/allow.toml");
    let contents = starter_policy(false, "policy/allow.toml");

    crate::init::cmd_init(&crate::init::parity_init_args(
        old_root.clone(),
        config.clone(),
    ))?;
    let new_path = new_root.join(&config);
    apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target: &new_path,
        contents: &contents,
        caller_reference: Some("cargo-allow:init"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::CreateNewOnly,
    })
    .into_result()
    .map_err(|error| CargoAllowError::new(format!("new init apply failed: {error}")))?;

    let old_output = fs::read_to_string(old_root.join(&config)).map_err(io_error)?;
    let new_output = fs::read_to_string(new_path).map_err(io_error)?;
    Ok(parity_case(
        "parity-repo-edit-init-command-v1",
        "init:policy/allow.toml",
        old_output,
        new_output,
    ))
}

fn containment_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("containment-old");
    let new_root = workspace.join("containment-new");
    fs::create_dir_all(&old_root).map_err(io_error)?;
    fs::create_dir_all(&new_root).map_err(io_error)?;
    let old_output = containment_output(
        crate::policy_config::assert_path_within_root(&old_root, &old_root.join("target.toml")),
        &old_root,
    );
    let new_output = containment_output(
        effortless_repo_edit::assert_path_within_root(&new_root, &new_root.join("target.toml")),
        &new_root,
    );
    let old_escape = containment_output(
        crate::policy_config::assert_path_within_root(&old_root, &old_root.join("..")),
        &old_root,
    );
    let new_escape = containment_output(
        effortless_repo_edit::assert_path_within_root(&new_root, &new_root.join("..")),
        &new_root,
    );
    Ok(parity_case(
        "parity-repo-edit-path-containment-v1",
        "containment",
        format!("inside={old_output}|escape={old_escape}"),
        format!("inside={new_output}|escape={new_escape}"),
    ))
}

fn atomic_write_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("atomic-old");
    let new_root = workspace.join("atomic-new");
    let old_path = old_root.join("nested").join("policy.toml");
    let new_path = new_root.join("nested").join("policy.toml");
    let old_result = crate::command_support::write_file(&old_path, "[policy]\nvalue = 1\n");
    let new_result = effortless_repo_edit::write_file(&new_path, "[policy]\nvalue = 1\n");
    let old_output = write_output(old_result, &old_path);
    let new_output = write_output(new_result, &new_path);
    Ok(parity_case(
        "parity-repo-edit-atomic-write-v1",
        "atomic_write",
        old_output,
        new_output,
    ))
}

fn apply_receipt_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("apply-receipt-old");
    let new_root = workspace.join("apply-receipt-new");
    let target = Path::new("policy/allow.toml");
    for root in [&old_root, &new_root] {
        fs::create_dir_all(root.join("policy")).map_err(io_error)?;
    }

    let old_success = crate::mutation_apply::apply_target(SingleTargetApplyRequest {
        repository_root: &old_root,
        target,
        contents: "schema_version = 1\n",
        caller_reference: Some("cargo-allow:parity-apply"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::CreateNewOnly,
    });
    let new_success = apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target,
        contents: "schema_version = 1\n",
        caller_reference: Some("cargo-allow:parity-apply"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::CreateNewOnly,
    });
    old_success.result.map_err(|error| {
        CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            format!("legacy apply-receipt success fixture failed: {error}"),
        )
    })?;
    if !new_success.receipt.applied() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "repo-edit apply-receipt success fixture failed",
        ));
    }

    for root in [&old_root, &new_root] {
        fs::write(root.join(target), "existing\n").map_err(io_error)?;
    }
    let old_failure = crate::mutation_apply::apply_target(SingleTargetApplyRequest {
        repository_root: &old_root,
        target,
        contents: "replacement\n",
        caller_reference: Some("cargo-allow:parity-apply"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::CreateNewOnly,
    });
    let new_failure = apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target,
        contents: "replacement\n",
        caller_reference: Some("cargo-allow:parity-apply"),
        lock_identity: Some("policy/allow.toml".to_string()),
        mode: SingleTargetApplyMode::CreateNewOnly,
    });
    if old_failure.result.is_ok() || new_failure.receipt.applied() {
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Internal,
            "apply-receipt failure fixture unexpectedly applied",
        ));
    }

    let old_output = format!(
        "success={}\nfailure={}",
        effortless_repo_edit::render_apply_receipt_json(&old_success.receipt, ""),
        effortless_repo_edit::render_apply_receipt_json(&old_failure.receipt, "")
    );
    let new_output = format!(
        "success={}\nfailure={}",
        effortless_repo_edit::render_apply_receipt_json(&new_success.receipt, ""),
        effortless_repo_edit::render_apply_receipt_json(&new_failure.receipt, "")
    );
    Ok(parity_case(
        "parity-repo-edit-apply-receipt-v1",
        "apply-receipt:policy/allow.toml",
        old_output,
        new_output,
    ))
}

fn no_overwrite_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_root = workspace.join("no-overwrite-old");
    let new_root = workspace.join("no-overwrite-new");
    let old_path = old_root.join("policy.toml");
    let new_path = new_root.join("policy.toml");
    fs::create_dir_all(&old_root).map_err(io_error)?;
    fs::create_dir_all(&new_root).map_err(io_error)?;
    fs::write(&old_path, "original\n").map_err(io_error)?;
    fs::write(&new_path, "original\n").map_err(io_error)?;
    let old_result =
        crate::command_support::write_file_no_overwrite(&old_path, "replacement\n", true);
    let new_result = apply_single_target(SingleTargetApplyRequest {
        repository_root: &new_root,
        target: &new_path,
        contents: "replacement\n",
        caller_reference: Some("extraction-parity"),
        lock_identity: None,
        mode: SingleTargetApplyMode::ReplaceWithBackup,
    });
    let old_output = backup_output(old_result, &old_path);
    let new_output = backup_receipt_output(new_result, &new_path);
    Ok(parity_case(
        "parity-repo-edit-apply-backup-mode-v1",
        "no_overwrite",
        old_output,
        new_output,
    ))
}

fn backup_output<E: std::fmt::Display>(result: Result<(), E>, path: &Path) -> String {
    match result {
        Ok(()) => file_and_backup_output(path),
        Err(error) => format!("error:{error}"),
    }
}

fn backup_receipt_output(
    response: effortless_repo_edit::SingleTargetApplyResponse,
    path: &Path,
) -> String {
    if response.receipt.applied() {
        file_and_backup_output(path)
    } else {
        format!(
            "error:{}",
            response
                .receipt
                .error_detail
                .as_deref()
                .unwrap_or("single-target apply failed")
        )
    }
}

fn file_and_backup_output(path: &Path) -> String {
    let backup = path.with_extension("toml.bak");
    match (fs::read_to_string(path), fs::read_to_string(backup)) {
        (Ok(contents), Ok(backup)) => format!("target={contents}|backup={backup}"),
        (target, backup) => format!("target={target:?}|backup={backup:?}"),
    }
}

fn mutation_lock_case(workspace: &Path) -> CargoAllowResult<RepoEditParityCase> {
    let old_target = workspace.join("lock-old").join("policy.toml");
    let new_target = workspace.join("lock-new").join("policy.toml");
    let old_result = crate::mutation_lock::MutationLock::acquire_with_timeout(
        &old_target,
        std::time::Duration::from_secs(1),
    );
    let new_result = effortless_repo_edit::MutationLock::acquire_with_timeout(
        &new_target,
        std::time::Duration::from_secs(1),
    );
    let old_output = lock_output(old_result);
    let new_output = lock_output(new_result);
    Ok(parity_case(
        "parity-repo-edit-mutation-lock-alias-v1",
        "mutation_lock",
        old_output,
        new_output,
    ))
}

fn parity_workspace() -> CargoAllowResult<PathBuf> {
    for _ in 0..32 {
        let id = NEXT_ROOT_ID.fetch_add(1, Ordering::Relaxed);
        let workspace = std::env::temp_dir().join(format!(
            "cargo-allow-repo-edit-parity-{}-{id}",
            std::process::id()
        ));
        match fs::create_dir(&workspace) {
            Ok(()) => return Ok(workspace),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(io_error(error)),
        }
    }
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::Internal,
        "failed to allocate a unique RepoEdit parity workspace",
    ))
}

fn parity_case(
    id: &str,
    source_identity: &str,
    old_output: String,
    new_output: String,
) -> RepoEditParityCase {
    let comparison = compare_observations(
        &ParityObservation {
            source_identity: source_identity.to_string(),
            canonical_output: old_output.clone(),
        },
        &ParityObservation {
            source_identity: source_identity.to_string(),
            canonical_output: new_output.clone(),
        },
    );
    RepoEditParityCase {
        id: id.to_string(),
        comparison,
        old_output,
        new_output,
    }
}

fn containment_output<T, E: std::fmt::Display>(result: Result<T, E>, root: &Path) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(error) => error
            .to_string()
            .replace(&*root.to_string_lossy(), "<root>"),
    }
}

fn write_output<E: std::fmt::Display>(result: Result<(), E>, path: &Path) -> String {
    match result {
        Ok(()) => match fs::read_to_string(path) {
            Ok(contents) => format!("ok:{contents}"),
            Err(error) => format!("read_error:{error}"),
        },
        Err(error) => error
            .to_string()
            .replace(&*path.to_string_lossy(), "<target>"),
    }
}

fn lock_output<T, E: std::fmt::Display>(result: Result<T, E>) -> String {
    match result {
        Ok(_) => "ok".to_string(),
        Err(error) => error.to_string(),
    }
}

fn io_error(error: std::io::Error) -> CargoAllowError {
    CargoAllowError::new(error.to_string())
}

/// Project a neutral repository-edit failure into cargo-allow's product error surface.
pub(crate) fn map_repo_edit_error(error: effortless_repo_edit::RepoEditError) -> CargoAllowError {
    let message = error.to_string();
    let kind = if message.contains("outside")
        || message.contains("not inside")
        || message.contains("escape")
    {
        allow_core::CargoAllowErrorKind::InvalidConfig
    } else {
        allow_core::CargoAllowErrorKind::Artifact
    };
    CargoAllowError::with_kind(kind, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use allow_policy::extraction_parity::{
        ExtractionStage, ParityComparisonResult, parse_extraction_parity_registry_at,
    };

    #[test]
    fn repo_edit_runtime_covers_current_policy_cases() -> Result<(), String> {
        if crate::fixture_test_support::reran_isolated() {
            return Ok(());
        }
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let registry_path = root.join("policy/extraction-parity.toml");
        let registry_text = fs::read_to_string(&registry_path)
            .map_err(|error| format!("read parity registry: {error}"))?;
        let registry = parse_extraction_parity_registry_at(Some(&registry_path), &registry_text)
            .map_err(|error| format!("parse parity registry: {error}"))?;
        let mut expected: Vec<_> = registry
            .case
            .iter()
            .filter(|case| case.stage == ExtractionStage::RepoEdit)
            .map(|case| case.id.clone())
            .collect();
        expected.sort();

        let run = run_repo_edit_parity().map_err(|error| error.to_string())?;
        let mut actual: Vec<_> = run.cases.iter().map(|case| case.id.clone()).collect();
        actual.sort();
        if actual != expected {
            return Err(format!(
                "RepoEdit runtime case ids differ from policy: expected {expected:?}, actual {actual:?}"
            ));
        }
        for case in run.cases {
            if case.comparison.result != ParityComparisonResult::SemanticallyEquivalent {
                return Err(format!(
                    "RepoEdit case `{}` was not semantically equivalent: {:?}",
                    case.id, case.comparison
                ));
            }
            if case.old_output != case.new_output {
                return Err(format!(
                    "RepoEdit case `{}` emitted different canonical outputs",
                    case.id
                ));
            }
        }
        Ok(())
    }
}
