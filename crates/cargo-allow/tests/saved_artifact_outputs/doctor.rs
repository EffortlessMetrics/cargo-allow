use super::*;

#[test]
fn explicit_policy_recovery_checks_for_occupancy() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = SourceTreeFixture::new("explicit-policy-recovery");
    let caller = SourceTreeFixture::new("unrelated-caller");
    caller.write_minimal_policy();
    std::fs::write(fixture.root.join("lib.rs"), "pub fn ok() {}\n")?;
    commit_fixture_base(&fixture.root);
    let default = fixture.root.join("policy/allow.toml");
    let commands: [&[&str]; 4] = [
        &["why", "--kind", "panic", "--path", "lib.rs", "--line", "1"],
        &["check", "--mode", "no-new"],
        &["cadence"],
        &["capabilities"],
    ];
    enum Advice {
        Starter,
        Custom,
        Repair,
    }
    let check = |config: &std::path::Path,
                 advice: Advice|
     -> Result<(), Box<dyn std::error::Error>> {
        let preview = matches!(advice, Advice::Starter);
        let custom = matches!(advice, Advice::Custom);
        for args in commands {
            let mut cmd = support::cargo_allow_command();
            cmd.current_dir(&caller.root)
                .args(args)
                .args(["--root", fixture.root_str(), "--config"])
                .arg(config);
            let output = repository_environment::isolate_repository(&mut cmd).output()?;
            let error = String::from_utf8(output.stderr)?;
            if output.status.code() != Some(1)
                || error.matches("Next:").count() != 1
                || error.matches("cargo-allow init").count() != usize::from(preview)
                || (preview
                    && (!error.contains("init --dry-run --root")
                        || !error.contains("explicit-policy-recovery")))
                || error.contains("reported path") != custom
            {
                return Err(
                    format!("unexpected recovery for {args:?} with {config:?}: {error}").into(),
                );
            }
        }
        Ok(())
    };
    check("policy/allow.toml".as_ref(), Advice::Starter)?;
    check(&default, Advice::Starter)?;
    check("custom.toml".as_ref(), Advice::Custom)?;
    check("missing/../policy/allow.toml".as_ref(), Advice::Starter)?;
    #[cfg(unix)]
    {
        std::fs::create_dir_all(fixture.root.join("other/child"))?;
        std::os::unix::fs::symlink("other/child", fixture.root.join("alias"))?;
        // Traversing one parent from the link target still leaves us in other/.
        check("alias/../policy/allow.toml".as_ref(), Advice::Custom)?;
        check("alias/../../policy/allow.toml".as_ref(), Advice::Starter)?;
    }
    if default.try_exists()? || fixture.root.join("custom.toml").try_exists()? {
        return Err("recovery wrote a policy".into());
    }
    std::fs::write(&default, "policy = [\n")?;
    check(&default, Advice::Repair)?;
    check("custom.toml".as_ref(), Advice::Custom)?;
    std::fs::remove_file(&default)?;
    std::fs::create_dir(&default)?;
    check(&default, Advice::Repair)?;
    #[cfg(unix)]
    {
        std::fs::remove_dir(&default)?;
        std::os::unix::fs::symlink("missing-target", &default)?;
        check(&default, Advice::Repair)?;
    }
    Ok(())
}

#[test]
fn deleted_tracked_policy_needs_recovery_instead_of_init() -> Result<(), Box<dyn std::error::Error>>
{
    let fixture = SourceTreeFixture::new("deleted-policy");
    fixture.write_minimal_policy();
    std::fs::write(fixture.root.join("lib.rs"), "pub fn ok() {}\n")?;
    commit_fixture_base(&fixture.root);
    let path = fixture.root.join("policy/allow.toml");
    std::fs::remove_file(&path)?;

    let commands: [&[&str]; 6] = [
        &["init", "--dry-run"],
        &["check"],
        &["check", "--config", "policy/allow.toml"],
        &["capabilities", "--config", "policy/allow.toml"],
        &["doctor", "--require-clean"],
        &["doctor", "--require-clean", "--format", "json"],
    ];
    for args in commands {
        let mut cmd = support::cargo_allow_command();
        cmd.current_dir(&fixture.root).args(args);
        let output = repository_environment::isolate_repository(&mut cmd).output()?;
        let error = String::from_utf8(output.stderr)?;
        let stdout = String::from_utf8(output.stdout)?;
        if output.status.success()
            || path.try_exists()?
            || (args.first() != Some(&"init")
                && (error.contains("cargo-allow init")
                    || stdout.contains("cargo-allow init")
                    || !error.contains("--config")))
        {
            return Err(format!("unexpected advice for {args:?}: {error} {stdout}").into());
        }
        if args.contains(&"json") {
            let value: serde_json::Value = serde_json::from_str(&stdout)?;
            if value.pointer("/config/suggested_init_command").is_some()
                || value.pointer("/config/diagnostic").is_none()
            {
                return Err(format!("expected a repair diagnosis: {value}").into());
            }
        }
    }
    Ok(())
}

#[test]
fn missing_metadata_target_is_not_a_foreign_policy() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = SourceTreeFixture::new("metadata-target-missing");
    std::fs::write(
        fixture.root.join("Cargo.toml"),
        "[workspace.metadata.cargo-allow]\nconfig = \"missing.toml\"\n",
    )?;
    commit_fixture_base(&fixture.root);
    for args in [
        ["check"].as_slice(),
        &["list"],
        &["doctor", "--require-clean", "--format", "json"],
    ] {
        let mut cmd = support::cargo_allow_command();
        cmd.current_dir(&fixture.root).args(args);
        let output = repository_environment::isolate_repository(&mut cmd).output()?;
        let error = String::from_utf8(output.stderr)?;
        let stdout = String::from_utf8(output.stdout)?;
        if output.status.code() != Some(1)
            || !error.contains("--config")
            || !error.contains("skipped")
            || error.contains("foreign-dialect")
            || stdout.contains("foreign-dialect")
            || stdout.contains("suggested_init_command")
            || error.contains("cargo-allow init")
            || fixture.root.join("missing.toml").try_exists()?
        {
            return Err(format!("incorrect recovery for {args:?}: {error} {stdout}").into());
        }
    }
    Ok(())
}

#[test]
fn strict_adoption_needs_a_usable_starter_location() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = SourceTreeFixture::new("blocked-starter");
    std::fs::write(fixture.root.join("lib.rs"), "pub fn ok() {}\n")?;
    commit_fixture_base(&fixture.root);
    let path = fixture.root.join("policy/allow.toml");
    let check = || -> Result<(), Box<dyn std::error::Error>> {
        let mut cmd = support::cargo_allow_command();
        cmd.current_dir(&fixture.root)
            .args(["adopt", "--strict", "--format", "json"]);
        let output = repository_environment::isolate_repository(&mut cmd).output()?;
        let value: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        let plan = value.get("plan").ok_or("missing adoption plan")?;
        let error = String::from_utf8(output.stderr)?;
        if output.status.code() != Some(1)
            || plan
                .pointer("/policy/state")
                .and_then(serde_json::Value::as_str)
                != Some("Absent")
            || plan
                .pointer("/primary_action/kind")
                .and_then(serde_json::Value::as_str)
                != Some("RepairPolicy")
            || !error.contains("--config")
        {
            return Err(format!("unusable strict preview: {error} {plan}").into());
        }
        Ok(())
    };
    // Discovery skips this file. A keep-only preview cannot create a strict policy.
    let foreign = "schema_version = \"0.1\"\npolicy = \"another\"\n";
    std::fs::write(&path, foreign)?;
    check()?;
    if std::fs::read_to_string(&path)? != foreign {
        return Err("adoption changed a foreign policy".into());
    }
    #[cfg(unix)]
    {
        std::fs::remove_file(&path)?;
        std::fs::remove_dir(fixture.root.join("policy"))?;
        std::os::unix::fs::symlink(".git", fixture.root.join("policy"))?;
        check()?;
        if path.try_exists()? {
            return Err("adoption wrote a policy in Git metadata".into());
        }
    }
    Ok(())
}

#[test]
fn missing_policy_previews_the_selected_tree() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = SourceTreeFixture::new("missing-policy-recovery");
    let caller = SourceTreeFixture::new("unrelated-caller");
    std::fs::write(fixture.root.join("lib.rs"), "pub fn ok() {}\n")?;
    commit_fixture_base(&fixture.root);
    let commands: [&[&str]; 5] = [
        &["check", "--mode", "no-new"],
        &["list"],
        &["worklist"],
        &["explain", "unknown"],
        &["prune", "--stale"],
    ];
    for args in commands {
        let mut cmd = support::cargo_allow_command();
        cmd.current_dir(&caller.root)
            .args(args)
            .args(["--root", fixture.root_str()]);
        let output = repository_environment::isolate_repository(&mut cmd).output()?;
        let error = String::from_utf8(output.stderr)?;
        if output.status.code() != Some(1)
            || !error.contains("E0002_INVALID_CONFIG")
            || error.matches("Next:").count() != 1
            || !error.contains("--config")
            || !error.contains("cargo-allow init --dry-run --root")
            || !error.contains("missing-policy-recovery")
            || error.contains("cargo-allow init`")
            || fixture.root.join("policy/allow.toml").exists()
            || caller.root.join("policy/allow.toml").exists()
        {
            return Err(format!("expected a scoped preview for {args:?}: {error}").into());
        }
    }
    Ok(())
}

#[test]
fn strict_doctor_keeps_recovery_on_the_selected_tree() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = SourceTreeFixture::new("strict-doctor-recovery");
    let strict = |opts: &[&str]| -> Result<(String, String), Box<dyn std::error::Error>> {
        let mut cmd = support::cargo_allow_command();
        cmd.args(["doctor", "--require-clean", "--root", fixture.root_str()])
            .args(opts);
        let output = repository_environment::isolate_repository(&mut cmd).output()?;
        if output.status.code() != Some(1) {
            return Err(format!("expected a failing strict diagnosis: {output:?}").into());
        }
        Ok((
            String::from_utf8(output.stdout)?,
            String::from_utf8(output.stderr)?,
        ))
    };

    std::fs::write(fixture.root.join("lib.rs"), "pub fn ok() {}\n")?;
    commit_fixture_base(&fixture.root);
    let (_, missing) = strict(&[])?;
    if !missing.contains("E0002_INVALID_CONFIG")
        || !missing.contains("init --dry-run")
        || !missing.contains("--root")
        || fixture.root.join("policy/allow.toml").exists()
    {
        return Err(format!("missing policy needs a scoped preview: {missing}").into());
    }

    let foreign = "schema_version = \"1\"\nowner = \"foreign-owner\"\n";
    let default = fixture.root.join("policy/allow.toml");
    std::fs::write(&default, foreign)?;
    let formats: [&[&str]; 2] = [&[], &["--format", "json"]];
    for options in formats {
        let (screen, error) = strict(options)?;
        if !screen.contains("foreign-dialect")
            || screen.contains("suggested_init_command")
            || screen.contains("cargo-allow init")
            || !error.contains("--config")
            || error.contains("cargo-allow init")
            || std::fs::read_to_string(&default)? != foreign
        {
            return Err(format!("skipped a foreign policy: {screen}\n{error}").into());
        }
    }

    fixture.write_policy_with_broken_evidence();
    let selected = fixture.root.join("team policy.toml");
    std::fs::rename(fixture.root.join("policy/allow.toml"), &selected)?;
    let original = std::fs::read(&selected)?;
    fixture::git(&fixture.root, &["add", "--", "team policy.toml"]);
    for untracked in [false, true] {
        if untracked {
            std::fs::create_dir_all(fixture.root.join("docs"))?;
            std::fs::write(fixture.root.join("docs/missing-evidence.md"), "review")?;
        }
        let (screen, error) = strict(&["--config", "team policy.toml"])?;
        if !screen.contains("Next: Check the evidence path and Git tracking")
            || screen.contains("migration draft")
            || !error.contains("E0006_POLICY_VIOLATION")
            || !error.contains("worklist --broken-evidence")
            || !error.contains("--root")
            || !error.contains("--config")
            || !error.contains("team policy.toml")
            || error.contains("--include-untracked")
            || std::fs::read(&selected)? != original
        {
            return Err(format!("untracked={untracked}: {screen}\n{error}").into());
        }
    }
    Ok(())
}

#[test]
fn saved_doctor_output_reports_broken_evidence_config_diagnostic() {
    let fixture = SourceTreeFixture::new("saved-doctor-broken-evidence");
    fixture.write_policy_with_broken_evidence();

    let artifact_dir = fixture.root.join("target/cargo-allow");
    let doctor = artifact_dir.join("doctor.json");

    run_cargo_allow(&[
        "doctor",
        "--root",
        fixture.root_str(),
        "--config",
        "policy/allow.toml",
        "--format",
        "json",
        "--output",
        path_arg(&doctor),
    ]);
    let value = assert_source_syntax_artifact(&doctor, allow_report::DOCTOR_SCHEMA_ID, "doctor");
    assert_eq!(
        value
            .pointer("/config/valid")
            .and_then(serde_json::Value::as_bool),
        Some(false),
        "doctor should mark config invalid when local evidence is broken"
    );
    let diagnostic = value
        .pointer("/config/diagnostic")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| std::panic::panic_any("doctor diagnostic should be a string"));
    assert!(
        diagnostic.contains("allow-broken-evidence evidence"),
        "doctor diagnostic should identify the allow entry: {diagnostic}"
    );
    assert!(
        diagnostic.contains("docs/missing-evidence.md"),
        "doctor diagnostic should include the missing evidence path: {diagnostic}"
    );
}

#[test]
fn saved_doctor_output_routes_redundant_segment_evidence_scope_repair_queue() {
    let fixture = SourceTreeFixture::new("saved-doctor-redundant-evidence-scope");
    fixture.write_policy_with_redundant_segment_evidence_scope();

    let value = run_doctor_json(&fixture, "doctor-redundant-evidence-scope.json");
    assert_eq!(
        value
            .pointer("/config/valid")
            .and_then(serde_json::Value::as_bool),
        Some(false)
    );
    assert_eq!(
        value
            .pointer("/config/broken_evidence_links")
            .and_then(serde_json::Value::as_u64),
        Some(1)
    );
    assert_eq!(
        value
            .pointer("/config/weak_evidence_references")
            .and_then(serde_json::Value::as_u64),
        Some(0)
    );
    let diagnostic = value
        .pointer("/config/diagnostic")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| std::panic::panic_any("doctor diagnostic should be a string"));
    assert!(
        diagnostic
            .contains("allow-redundant-segment-evidence-scope evidence `doc:docs/./safety.md`")
    );
    assert!(diagnostic.contains("evidence path must not contain current directory segments"));
    let queues = value
        .pointer("/evidence_repair_queues")
        .and_then(serde_json::Value::as_array)
        .unwrap_or_else(|| {
            std::panic::panic_any("doctor should route redundant evidence repair queue")
        });
    assert_doctor_evidence_repair_queue(
        queues,
        "broken_evidence_links",
        "broken_evidence_link",
        "broken_evidence",
        "cargo-allow worklist --broken-evidence --format json",
    );
}

#[test]
fn saved_doctor_output_routes_redundant_segment_link_scope_repair_queue() {
    let fixture = SourceTreeFixture::new("saved-doctor-redundant-link-scope");
    fixture.write_policy_with_redundant_segment_link_scope();

    let value = run_doctor_json(&fixture, "doctor-redundant-link-scope.json");
    assert_eq!(
        value
            .pointer("/config/valid")
            .and_then(serde_json::Value::as_bool),
        Some(false)
    );
    assert_eq!(
        value
            .pointer("/config/broken_evidence_links")
            .and_then(serde_json::Value::as_u64),
        Some(1)
    );
    assert_eq!(
        value
            .pointer("/config/weak_evidence_references")
            .and_then(serde_json::Value::as_u64),
        Some(0)
    );
    let diagnostic = value
        .pointer("/config/diagnostic")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_else(|| std::panic::panic_any("doctor diagnostic should be a string"));
    assert!(diagnostic.contains("allow-redundant-segment-link-scope link `doc:docs/./safety.md`"));
    assert!(diagnostic.contains("link path must not contain current directory segments"));
    let queues = value
        .pointer("/evidence_repair_queues")
        .and_then(serde_json::Value::as_array)
        .unwrap_or_else(|| {
            std::panic::panic_any("doctor should route redundant link repair queue")
        });
    assert_doctor_evidence_repair_queue(
        queues,
        "broken_evidence_links",
        "broken_evidence_link",
        "broken_evidence",
        "cargo-allow worklist --broken-evidence --format json",
    );
}

fn run_doctor_json(fixture: &SourceTreeFixture, file_name: &str) -> serde_json::Value {
    let artifact_dir = fixture.root.join("target/cargo-allow");
    let doctor = artifact_dir.join(file_name);

    run_cargo_allow(&[
        "doctor",
        "--root",
        fixture.root_str(),
        "--config",
        "policy/allow.toml",
        "--format",
        "json",
        "--output",
        path_arg(&doctor),
    ]);
    assert_source_syntax_artifact(&doctor, allow_report::DOCTOR_SCHEMA_ID, "doctor")
}

fn assert_doctor_evidence_repair_queue(
    queues: &[serde_json::Value],
    signal: &str,
    item_kind: &str,
    worklist_filter: &str,
    command: &str,
) {
    let queue = queues
        .iter()
        .find(|queue| queue.get("signal").and_then(serde_json::Value::as_str) == Some(signal))
        .unwrap_or_else(|| std::panic::panic_any(format!("missing doctor queue for {signal}")));
    assert_eq!(
        queue.get("route_kind").and_then(serde_json::Value::as_str),
        Some("worklist_filter")
    );
    assert_eq!(
        queue.get("item_kind").and_then(serde_json::Value::as_str),
        Some(item_kind)
    );
    assert_eq!(
        queue
            .get("worklist_filter")
            .and_then(serde_json::Value::as_str),
        Some(worklist_filter)
    );
    assert_eq!(
        queue.get("count").and_then(serde_json::Value::as_u64),
        Some(1)
    );
    assert_eq!(
        queue.get("command").and_then(serde_json::Value::as_str),
        Some(command)
    );
}
#[test]
fn saved_doctor_output_suggests_init_when_config_is_missing() {
    let fixture = SourceTreeFixture::new("saved-doctor-missing-config");

    let artifact_dir = fixture.root.join("target/cargo-allow");
    let doctor = artifact_dir.join("doctor.json");

    run_cargo_allow(&[
        "doctor",
        "--root",
        fixture.root_str(),
        "--format",
        "json",
        "--output",
        path_arg(&doctor),
    ]);
    let value = assert_source_syntax_artifact(&doctor, allow_report::DOCTOR_SCHEMA_ID, "doctor");
    assert_eq!(
        value
            .pointer("/config/found")
            .and_then(serde_json::Value::as_bool),
        Some(false),
        "doctor should report missing config in source-tree setup diagnostics"
    );
    // #1825: On Windows the source-tree root is canonicalized by
    // resolve_source_tree_root (yielding long names with a verbatim \\?\
    // prefix), while the test's temp dir may use 8.3 short names. The doctor
    // output uses the canonicalized root with the verbatim prefix stripped.
    // Canonicalize and strip the prefix before building the expected command.
    let canonical_root = fixture
        .root
        .canonicalize()
        .unwrap_or_else(|err| std::panic::panic_any(format!("canonicalize fixture root: {err}")));
    let canonical_root_str = canonical_root
        .to_str()
        .unwrap_or_else(|| std::panic::panic_any("non-UTF-8 canonical root"))
        .replace('\\', "/");
    // Strip the verbatim prefix if present (//?/ on forward-slashed paths).
    let canonical_root_str = canonical_root_str
        .strip_prefix("//?/")
        .map(|s| s.to_string())
        .unwrap_or(canonical_root_str);
    let expected = allow_report::try_render_argv_for_display(
        "cargo-allow",
        &[
            "init".into(),
            "--dry-run".into(),
            "--root".into(),
            canonical_root_str,
        ],
    );
    assert_eq!(
        value
            .pointer("/config/suggested_init_command")
            .and_then(serde_json::Value::as_str),
        expected.as_deref().ok(),
        "doctor should emit a root-aware preview when it can be pasted"
    );
}
