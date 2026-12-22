#[path = "support/repository_environment.rs"]
mod repository_environment;

#[path = "support/printed_command.rs"]
mod printed_command;

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[test]
fn adopt_supports_clean_no_git_repositories_and_human_json_parity() -> Result<(), String> {
    let root = temp_root("adoption-clean-no-git")?;
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;

    let human = run_adopt(&root, &[])?;
    require(
        human.status.success(),
        "clean human adoption should succeed",
    )?;
    let human_text = String::from_utf8(human.stdout).map_err(|error| error.to_string())?;
    require(
        human_text.contains("Repository state: clean_no_policy"),
        "human disposition",
    )?;
    require(
        human_text.contains("Recommended next step: continue_advisory_audit"),
        "human action",
    )?;
    require(
        human_text.contains("Writes: nothing"),
        "human write posture",
    )?;
    // #4500 pins the documented marker order (docs/getting-started.md): the
    // summary frame — `Outcome:` first, then `Recommended next step:`,
    // `Run:`, `Writes:`, `Rollback:` — leads, and `Repository state:` appears
    // inside the plan body that follows. An agent keying the first line as
    // `Repository state:` (the pre-#4500 wording) would misclassify every
    // healthy adopt run.
    let outcome_position = human_text
        .find("Outcome:")
        .ok_or("human adoption must open with the Outcome frame")?;
    let repository_state_position = human_text
        .find("Repository state:")
        .ok_or("human adoption must carry the repository disposition")?;
    require(
        outcome_position < repository_state_position,
        "the Outcome frame must lead and Repository state must appear in the plan body",
    )?;
    require(
        human_text.contains("Run: ") && human_text.contains("Rollback:"),
        "human adoption must carry the copyable Run command and the rollback statement",
    )?;
    require(
        human_text.contains("Next: cargo-allow audit --root ")
            && human_text.contains("Run: cargo-allow audit --root "),
        "both command displays must name the inspected repository",
    )?;
    // #4530 pins frame membership, not just ordering: `Subject:` and
    // `Coverage:` are summary-frame lines (before the plan body), while
    // `Recommended next step:`, `Run:`, and `Rollback:` are plan-body lines
    // (after `Repository state:`).
    let subject_position = human_text
        .find("Subject:")
        .ok_or("human adoption must carry the Subject frame line")?;
    let coverage_position = human_text
        .find("Coverage:")
        .ok_or("human adoption must carry the Coverage frame line")?;
    let next_step_position = human_text
        .find("Recommended next step:")
        .ok_or("human adoption must carry exactly the plan's recommended step")?;
    let run_position = human_text
        .find("Run: ")
        .ok_or("human adoption must carry a copyable Run command")?;
    let rollback_position = human_text
        .find("Rollback:")
        .ok_or("human adoption must carry a rollback statement")?;
    require(
        subject_position < repository_state_position
            && coverage_position < repository_state_position,
        "Subject and Coverage are frame lines and must precede the plan body",
    )?;
    require(
        repository_state_position < next_step_position
            && next_step_position < run_position
            && run_position < rollback_position,
        "Recommended next step, Run, and Rollback are plan-body lines after Repository state",
    )?;

    let human_output_name = format!("adoption-human-{}.txt", std::process::id());
    let human_output = run_adopt(&root, &["--output", human_output_name.as_str()])?;
    require(
        human_output.status.success() && human_output.stdout.is_empty(),
        "human output file should succeed without stdout data",
    )?;
    let human_file =
        fs::read_to_string(root.join(&human_output_name)).map_err(|error| error.to_string())?;
    require(
        human_file.contains("Repository state: clean_no_policy"),
        "human output file should use the plain renderer",
    )?;
    fs::remove_file(root.join(human_output_name)).map_err(|error| error.to_string())?;

    let json = run_adopt(&root, &["--format", "json"])?;
    require(json.status.success(), "clean JSON adoption should succeed")?;
    let artifact = parse_stdout(&json)?;
    require(
        artifact
            .pointer("/plan/bootstrap_disposition")
            .and_then(Value::as_str)
            == Some("CleanNoPolicy"),
        "JSON clean disposition",
    )?;
    require(
        artifact
            .pointer("/plan/primary_action/kind")
            .and_then(Value::as_str)
            == Some("ContinueAdvisoryAudit"),
        "JSON clean action",
    )?;
    require(
        artifact
            .pointer("/plan/inventory/mode")
            .and_then(Value::as_str)
            == Some("Filesystem"),
        "no-Git repositories should use filesystem inventory",
    )?;
    require(
        artifact
            .pointer("/plan/selected_root")
            .and_then(Value::as_str)
            == Some("<repository-root>"),
        "JSON should keep the root portable",
    )?;

    let strict = run_adopt(&root, &["--format", "json", "--strict"])?;
    require(
        strict.status.success(),
        "strict clean adoption should succeed",
    )?;
    let strict_artifact = parse_stdout(&strict)?;
    require(
        strict_artifact
            .pointer("/plan/primary_action/kind")
            .and_then(Value::as_str)
            == Some("PreviewInit")
            && strict_artifact.pointer("/plan/primary_action/argv")
                == Some(&serde_json::json!([
                    "cargo-allow",
                    "init",
                    "--dry-run",
                    "--strict"
                ])),
        "strict clean adoption must preview the requested mode",
    )?;

    let output_name = format!("adoption-plan-{}.json", std::process::id());
    let written = run_adopt(
        &root,
        &["--format", "json", "--output", output_name.as_str()],
    )?;
    require(written.status.success(), "JSON output file should succeed")?;
    require(
        written.stdout.is_empty(),
        "JSON output file should not mix data into stdout",
    )?;
    require(
        root.join(&output_name).is_file(),
        "relative output should resolve under --root",
    )?;
    let written_contents =
        fs::read_to_string(root.join(&output_name)).map_err(|error| error.to_string())?;
    serde_json::from_str::<Value>(&written_contents)
        .map_err(|error| format!("JSON output file should parse: {error}"))?;
    require(
        !PathBuf::from(&output_name).is_file(),
        "relative output must not resolve in the caller's working directory",
    )?;

    remove_temp_root(root)?;
    Ok(())
}

#[test]
fn strict_bootstrap_keeps_the_previewed_mode_and_target() -> Result<(), String> {
    let scratch = temp_root("adopt-strict")?;
    let root = scratch.join("selected project");
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    git(&root, &["init"])?;
    git(&root, &["add", "src/lib.rs"])?;
    let sidecar = root.join("target/cargo-allow/next.json");
    let step = |args: &[String]| -> Result<(String, Value), String> {
        let output = cargo_allow_command()
            .current_dir(&scratch)
            .arg("--command-summary-output")
            .arg(&sidecar)
            .args(args)
            .output()
            .map_err(|error| error.to_string())?;
        if !output.status.success() {
            return Err(format!(
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let summary = serde_json::from_slice(&fs::read(&sidecar).map_err(|e| e.to_string())?)
            .map_err(|error| error.to_string())?;
        Ok((
            String::from_utf8(output.stdout).map_err(|e| e.to_string())?,
            summary,
        ))
    };
    let (_, plan) = step(&[
        "adopt".into(),
        "--strict".into(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
    ])?;
    let preview_args = primary_args(&plan)?;
    let (preview, apply) = step(&preview_args)?;
    let default = root.join("policy/allow.toml");
    require(
        preview.contains("default_mode       = strict")
            && preview.contains("stale_entries_fail = true")
            && primary_args(&apply)?.iter().any(|arg| arg == "--strict")
            && !default.exists(),
        "a strict recommendation must lead to a strict, read-only preview and a strict apply",
    )?;
    let config = "policy/my rules & ledger.toml";
    let mut custom = preview_args;
    custom.extend(["--config".into(), config.into()]);
    let (_, apply) = step(&custom)?;
    let (written, check) = step(&primary_args(&apply)?)?;
    let policy = root.join(config);
    let bytes = fs::read_to_string(&policy).map_err(|e| e.to_string())?;
    let gate = primary_args(&check)?;
    require(
        !default.exists()
            && bytes.contains("default_mode = \"strict\"")
            && gate.iter().any(|arg| arg == "strict")
            && gate.iter().any(|arg| arg == config)
            && !written.contains("git add policy/my rules & ledger.toml")
            && !written.contains("cargo-allow add --update"),
        "applying the preview should select the same policy and strict check",
    )?;
    git(&root, &["add", "--", config])?;
    step(&gate)?;
    // Interactive zsh and cmd.exe can interpret a trailing shell comment as
    // extra arguments. The explanatory prose belongs outside the command.
    let commands: Vec<_> = written
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("cargo-allow "))
        .collect();
    require(
        commands.len() == 3 && commands.iter().all(|line| !line.contains("  # ")),
        "audit, propose and check lines must be copyable without editing out prose",
    )?;
    let (kept, keep) = step(&custom)?;
    require(
        kept.contains("would keep")
            && keep.pointer("/primary_action/kind").and_then(Value::as_str) == Some("decision")
            && keep.pointer("/primary_action/args").is_none()
            && fs::read_to_string(&policy).map_err(|e| e.to_string())? == bytes,
        "an existing policy without explicit --force must not suggest an inapplicable write",
    )?;
    custom.push("--force".into());
    let (preview, overwrite) = step(&custom)?;
    let overwrite = primary_args(&overwrite)?;
    require(
        preview.contains("would overwrite")
            && overwrite.iter().any(|arg| arg == "--force")
            && overwrite.iter().any(|arg| arg == "--strict")
            && overwrite.iter().any(|arg| arg == config)
            && fs::read_to_string(&policy).map_err(|e| e.to_string())? == bytes
            && !policy.with_extension("toml.bak").exists(),
        "an explicit overwrite preview must keep its target and flags without touching the file",
    )?;
    let outside = cargo_allow_command()
        .current_dir(&scratch)
        .args([
            "init",
            "--dry-run",
            "--strict",
            "--config",
            "../outside.toml",
            "--root",
        ])
        .arg(&root)
        .output()
        .map_err(|error| error.to_string())?;
    require(
        !outside.status.success()
            && !String::from_utf8_lossy(&outside.stdout).contains("would create")
            && !scratch.join("outside.toml").exists(),
        "a preview must not offer to create a policy outside the selected root",
    )?;
    remove_temp_root(scratch)
}

#[test]
fn init_checks_the_starter_receipt_before_offering_or_writing_it() -> Result<(), String> {
    let root = temp_root("init-receipt")?;
    for name in [
        "rules [draft].toml", // not a literal selector
        "lib.rs",             // Rust syntax, not a tracked configuration file
        "rustfmt.toml",       // exempt from the non-Rust scanner
        "target/allow.toml",  // ignored by the starter policy
    ] {
        let path = root.join(name);
        reject_unusable_starter(&root, &path).map_err(|error| format!("{name}: {error}"))?;
    }
    remove_temp_root(root)
}

#[test]
fn bootstrap_checks_the_original_filename_before_resolving_paths() -> Result<(), String> {
    let root = temp_root("ledger-spelling")?;
    for path in ["policy/trailing/", "policy/trailing/.", "policy/..", "."] {
        for args in [
            ["init", "--dry-run", "--config"].as_slice(),
            &["init", "--force", "--config"],
            &["init", "--profile", "spec-system", "--dry-run", "--config"],
            &["init", "--profile", "spec-system", "--force", "--config"],
            &["propose", "--force", "--write"],
        ] {
            let result = cargo_allow_command()
                .current_dir(&root)
                .args(args)
                .arg(path)
                .output()
                .map_err(|error| error.to_string())?;
            let flag = args.last().ok_or("missing path option")?;
            require(
                result.status.code() == Some(2)
                    && String::from_utf8_lossy(&result.stderr)
                        .contains(&format!("{flag} must end with a filename"))
                    && !root.join("policy").exists()
                    && !root.join(".allow").exists(),
                &format!("{args:?} {path} should refuse the original spelling before setup"),
            )?;
        }
    }
    remove_temp_root(root)
}

#[test]
fn bootstrap_requires_a_file_destination_before_offering_a_write() -> Result<(), String> {
    let root = temp_root("ledger-file")?;
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    git(&root, &["init"])?;
    git(&root, &["add", "--", "src/lib.rs"])?;
    fs::create_dir_all(root.join("policy/dir")).map_err(|error| error.to_string())?;
    fs::write(root.join("regular"), "unchanged").map_err(|error| error.to_string())?;
    for path in ["policy/dir", "regular/ledger.toml"] {
        reject_ledger_destination(&root, path)?;
    }
    require(
        root.join("policy/dir").is_dir()
            && fs::read_to_string(root.join("regular")).map_err(|e| e.to_string())? == "unchanged",
        "reject invalid destinations without creating a differently named file",
    )?;
    git(&root, &["init", "nested"])?;
    for flags in [["--dry-run"].as_slice(), &[]] {
        let result = cargo_allow_command()
            .current_dir(&root)
            .args(["init", "--config", "nested/team.toml"])
            .args(flags)
            .output()
            .map_err(|error| error.to_string())?;
        require(
            !result.status.success() && !root.join("nested/team.toml").exists(),
            "the outer Git inventory cannot contain the inner repository's ledger",
        )?;
    }
    let nested = cargo_allow_command()
        .current_dir(&root)
        .args(["init", "--root", "nested", "--config", "team.toml"])
        .output()
        .map_err(|error| error.to_string())?;
    require_exit_code(&nested, 0, "select the nested checkout directly")?;
    remove_temp_root(root)
}

#[test]
fn forced_previews_respect_tracked_sources_and_recovery_files() -> Result<(), String> {
    let root = temp_root("protected-init-preview")?;
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    git(&root, &["init"])?;
    let config = "team.toml";
    let policy = root.join(config);
    let backup = root.join("team.toml.bak");
    let write = |path: &Path, bytes: &[u8]| fs::write(path, bytes).map_err(|err| err.to_string());
    let read = |path: &Path| fs::read(path).map_err(|err| err.to_string());

    // A tracked non-policy remains protected even if deleted in the worktree.
    let source = b"# ordinary document\n";
    write(&policy, source)?;
    git(&root, &["add", "--", config, "src/lib.rs"])?;
    reject_ledger_destination(&root, config)?;
    require(
        read(&policy)? == source && !backup.exists(),
        "forced preview or write touched a source file",
    )?;
    fs::remove_file(&policy).map_err(|err| err.to_string())?;
    reject_ledger_destination(&root, config)?;
    require(!policy.exists(), "recreated a deleted tracked file")?;

    // Even a real ledger cannot rotate a tracked sibling or a directory.
    let prior = b"policy = \"cargo-allow\"\n";
    write(&policy, prior)?;
    git(&root, &["add", "--", config])?;
    fs::create_dir(&backup).map_err(|err| err.to_string())?;
    reject_ledger_destination(&root, config)?;
    fs::remove_dir(&backup).map_err(|err| err.to_string())?;
    write(&backup, source)?;
    // Global ignore files commonly exclude backups.
    git(&root, &["add", "--force", "--", "team.toml.bak"])?;
    reject_ledger_destination(&root, config)?;
    require(
        read(&policy)? == prior && read(&backup)? == source,
        "forced preview or write changed a ledger with a protected backup",
    )?;
    remove_temp_root(root)
}

fn reject_ledger_destination(root: &Path, path: &str) -> Result<(), String> {
    for args in [
        ["init", "--dry-run", "--force", "--config"].as_slice(),
        &["init", "--force", "--config"],
        &["propose", "--force", "--write"],
    ] {
        let output = cargo_allow_command()
            .current_dir(root)
            .args(args)
            .arg(path)
            .output()
            .map_err(|error| error.to_string())?;
        let error = String::from_utf8_lossy(&output.stderr);
        require(
            !output.status.success()
                && !String::from_utf8_lossy(&output.stdout).contains("would ")
                && !error.contains("pass --force to overwrite"),
            &format!("{args:?} {path} must refuse this destination"),
        )?;
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn bootstrap_refuses_link_leaves_and_stages_the_actual_ledger() -> Result<(), String> {
    use std::os::unix::fs::symlink;

    let root = temp_root("ledger-link")?;
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    git(&root, &["init"])?;
    git(&root, &["add", "--", "src/lib.rs"])?;
    fs::create_dir(root.join("policy")).map_err(|error| error.to_string())?;
    fs::write(root.join("policy/prior.toml"), "untouched").map_err(|error| error.to_string())?;
    symlink("policy/prior.toml", root.join("link.toml")).map_err(|error| error.to_string())?;
    reject_ledger_destination(&root, "link.toml")?;
    require(
        root.join("link.toml").is_symlink()
            && fs::read_to_string(root.join("policy/prior.toml")).map_err(|e| e.to_string())?
                == "untouched"
            && !root.join("policy/prior.toml.bak").exists(),
        "refusing a symlink must preserve its target and leave no backup",
    )?;
    symlink("policy", root.join("alias")).map_err(|error| error.to_string())?;
    let run = |args: &[&str]| {
        cargo_allow_command()
            .current_dir(&root)
            .args(args)
            .output()
            .map_err(|error| error.to_string())
    };
    let written = run(&["init", "--strict", "--config", "alias/team.toml"])?;
    require_exit_code(&written, 0, "in-tree directory alias")?;
    let text = String::from_utf8_lossy(&written.stdout);
    let stage = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("git "))
        .ok_or("missing staging step")?;
    require(
        stage.ends_with(" policy/team.toml"),
        "Git cannot stage through a symlink",
    )?;
    git(&root, &stage.split_whitespace().collect::<Vec<_>>())?;
    let check = run(&["check", "--mode", "strict", "--config", "alias/team.toml"])?;
    require_exit_code(&check, 0, "the staged policy must receipt itself")?;
    remove_temp_root(root)
}

#[cfg(unix)]
#[test]
fn bootstrap_never_records_a_different_filename() -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;

    let root = temp_root("ledger-path-spelling")?;
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    git(&root, &["init"])?;
    git(&root, &["add", "--", "src/lib.rs"])?;
    // These would collapse into a real directory separator or U+FFFD.
    for name in [b"custom\\ledger.toml".as_slice(), b"ledger-\xff.toml"] {
        let path = root.join(std::ffi::OsStr::from_bytes(name));
        for (bootstrap, flag) in [("init", "--config"), ("propose", "--write")] {
            let output = cargo_allow_command()
                .current_dir(&root)
                .args([bootstrap, flag])
                .arg(&path)
                .output()
                .map_err(|error| error.to_string())?;
            require_exit_code(&output, 2, "unrepresentable ledger name")?;
            require(
                !path.exists() && String::from_utf8_lossy(&output.stderr).contains(flag),
                "reject the path before writing and name the affected option",
            )?;
        }
    }
    remove_temp_root(root)
}

#[test]
fn bootstrap_receipts_match_the_actual_tracked_file_family() -> Result<(), String> {
    for (bootstrap, flag) in [("init", "--config"), ("propose", "--write")] {
        for (config, neighbor) in [
            ("custom/ledger.data", "custom/other.data"),
            ("docs/team.toml", "docs/other.toml"),
        ] {
            let root = temp_root("custom-ledger-family")?;
            write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
            git(&root, &["init"])?;
            git(&root, &["add", "--", "src/lib.rs"])?;
            let run = |args: &[&str]| {
                cargo_allow_command()
                    .current_dir(&root)
                    .args(args)
                    .output()
                    .map_err(|error| error.to_string())
            };
            let written = run(&[bootstrap, flag, config])?;
            require_exit_code(&written, 0, &format!("{bootstrap} {config}"))?;
            git(&root, &["add", "--", config])?;
            let check = || run(&["check", "--mode", "strict", "--config", config]);
            require_exit_code(
                &check()?,
                0,
                "the tracked ledger must match its own receipt",
            )?;
            // Only the ledger itself is covered, even in a custom family.
            fs::write(root.join(neighbor), "unreviewed").map_err(|error| error.to_string())?;
            git(&root, &["add", "--", neighbor])?;
            let rejected = check()?;
            require_exit_code(&rejected, 1, "a sibling must remain a new finding")?;
            require(
                String::from_utf8_lossy(&rejected.stdout).contains(neighbor),
                "the new finding should identify the sibling",
            )?;
            remove_temp_root(root)?;
        }
    }
    Ok(())
}

fn reject_unusable_starter(root: &Path, path: &Path) -> Result<(), String> {
    let invoke = |flags: &[&str]| {
        cargo_allow_command()
            .current_dir(root)
            .arg("init")
            .args(flags)
            .arg("--config")
            .arg(path)
            .output()
            .map_err(|error| error.to_string())
    };
    for args in [vec!["--dry-run"], vec![]] {
        let rejected = invoke(&args)?;
        require_exit_code(&rejected, 2, "invalid starter policy filename")?;
        require(
            String::from_utf8_lossy(&rejected.stderr).contains("--config")
                && !String::from_utf8_lossy(&rejected.stdout).contains("would create")
                && !path.exists(),
            "reject an unrepresentable self-receipt before suggesting or writing a policy",
        )?;
    }
    fs::create_dir_all(path.parent().ok_or("missing target parent")?)
        .map_err(|error| error.to_string())?;
    fs::write(path, "keep me").map_err(|error| error.to_string())?;
    let kept = invoke(&["--dry-run"])?;
    require(
        kept.status.success() && String::from_utf8_lossy(&kept.stdout).contains("would keep"),
        "keeping existing bytes does not create a starter receipt",
    )?;
    for flags in [["--force", "--dry-run"].as_slice(), &["--force"]] {
        require_exit_code(&invoke(flags)?, 2, "invalid forced starter policy")?;
    }
    require(
        fs::read_to_string(path).map_err(|error| error.to_string())? == "keep me"
            && !path.with_added_extension("bak").exists(),
        "a bad starter receipt must leave an existing file intact",
    )
}

#[test]
fn profile_init_points_to_the_same_profile_and_config() -> Result<(), String> {
    let scratch = temp_root("profile-init")?;
    let root = scratch.join("selected project");
    fs::create_dir(&root).map_err(|error| error.to_string())?;
    let config = "policy/custom profile.toml";
    let run = |args: &[&str]| {
        cargo_allow_command()
            .current_dir(&scratch)
            .args(args)
            .args(["--profile", "spec-system", "--config", config, "--root"])
            .arg(&root)
            .output()
            .map_err(|error| error.to_string())
    };
    let init = run(&["init"])?;
    let text = String::from_utf8_lossy(&init.stdout);
    require(
        init.status.success()
            && text.contains("cargo-allow doctor --profile spec-system --config ")
            && text.contains(config)
            && text.contains("--root ")
            && !text.contains("cargo-allow propose")
            && !root.join("policy/allow.toml").exists(),
        "a profile bootstrap must point to the selected profile's own doctor",
    )?;
    let doctor = run(&["doctor", "--format", "json"])?;
    require(
        doctor.status.success()
            && parse_stdout(&doctor)?.get("status").and_then(Value::as_str) == Some("passed"),
        "the scoped profile setup check must pass",
    )?;
    remove_temp_root(scratch)
}

fn primary_args(summary: &Value) -> Result<Vec<String>, String> {
    action_args(summary, "primary_action")
}

fn action_args(summary: &Value, field: &str) -> Result<Vec<String>, String> {
    let args = summary
        .pointer(&format!("/{field}/args"))
        .ok_or_else(|| format!("missing command arguments for {field}"))?;
    serde_json::from_value(args.clone())
        .map_err(|error| format!("invalid command arguments: {error}"))
}

#[test]
fn propose_follow_up_checks_the_written_ledger_and_the_same_inventory() -> Result<(), String> {
    let scratch = temp_root("propose-elsewhere")?;
    let root = scratch.join("selected repository");
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    git(&root, &["init"])?;
    git(&root, &["add", "--", "src/lib.rs"])?;
    let sidecar = root.join("target/cargo-allow/summary.json");
    let config = "-candidate.toml";
    let output = cargo_allow_command()
        .current_dir(&scratch)
        .arg("--command-summary-output")
        .arg(&sidecar)
        .args(["propose", "--include-untracked", "--root"])
        .arg(&root)
        .arg("--write")
        .arg(root.join(config))
        .output()
        .map_err(|error| error.to_string())?;
    require_exit_code(&output, 0, "write proposal from a foreign cwd")?;
    git(&root, &["add", "--", config])?;
    let summary: Value = serde_json::from_slice(&fs::read(sidecar).map_err(|e| e.to_string())?)
        .map_err(|error| error.to_string())?;
    let argv = action_args(&summary, "next_proof")?;
    let check = || {
        cargo_allow_command()
            .current_dir(&scratch)
            .args(&argv)
            .output()
            .map_err(|error| error.to_string())
    };
    require_exit_code(&check()?, 0, "check the dash-prefixed ledger")?;
    fs::write(
        root.join("src/new.rs"),
        "pub fn new(v: Option<u8>) -> u8 { v.unwrap() }\n",
    )
    .map_err(|error| error.to_string())?;
    let rejected = check()?;
    require_exit_code(&rejected, 1, "reject new untracked debt")?;
    require(
        String::from_utf8_lossy(&rejected.stdout).contains("src/new.rs"),
        "the suggested gate must keep the untracked inventory",
    )?;
    remove_temp_root(scratch)
}

#[test]
fn follow_ups_from_a_custom_ledger_keep_the_selected_inventory() -> Result<(), String> {
    let scratch = temp_root("read-follow-ups")?;
    let root = scratch.join("team repo");
    write_source(&root, "pub fn value(x: Option<u8>) -> u8 { x.unwrap() }\n")?;
    git(&root, &["init"])?;
    git(&root, &["add", "--", "src/lib.rs"])?;
    let config = "-candidate.toml";
    let run = || {
        let mut command = cargo_allow_command();
        command.current_dir(&scratch);
        command
    };
    let proposed = run()
        .args(["propose", "--root"])
        .arg(&root)
        .arg("--write")
        .arg(root.join(config))
        .output()
        .map_err(|error| error.to_string())?;
    require_exit_code(&proposed, 0, "save candidate")?;
    // A legal ID can look exactly like a CLI flag.
    let policy = root.join(config);
    let text = fs::read_to_string(&policy).map_err(|error| error.to_string())?;
    fs::write(&policy, text.replace("allow-0001", "--help")).map_err(|error| error.to_string())?;
    git(&root, &["add", "--", config])?;
    fs::write(
        root.join("src/new.rs"),
        "pub fn new(x: Option<u8>) -> u8 { x.unwrap() }\n",
    )
    .map_err(|error| error.to_string())?;

    fs::create_dir_all(root.join("policy")).map_err(|e| e.to_string())?;
    fs::write(root.join("policy/allow.toml"), b"malformed = !").map_err(|e| e.to_string())?;

    // Ignoring the extra file would pass. Falling back to the default policy
    // would fail before scanning. Execute each recommendation from elsewhere.
    let selection = "--config=-candidate.toml";
    let why = [
        "why",
        "--kind",
        "panic",
        "--path",
        "src/lib.rs",
        "--line",
        "1",
    ];
    for (index, (args, field, expected)) in [
        (["audit"].as_slice(), "next_proof", "check"),
        (&["audit"], "primary_action", "worklist"),
        (&["check", "--mode", "no-new"], "primary_action", "worklist"),
        (
            &["worklist", "--offset", "9999"],
            "primary_action",
            "worklist",
        ),
        (&["worklist"], "next_proof", "check"),
        (&["list", "--allow-id=--help"], "primary_action", "explain"),
        (&["explain"], "next_proof", "check"),
        (&why, "next_proof", "check"),
        (&["doctor"], "next_proof", "check"),
    ]
    .into_iter()
    .enumerate()
    {
        let sidecar = root.join(format!("target/cargo-allow/step-{index}.json"));
        let mut command = run();
        let operation = *args.first().ok_or("missing command")?;
        let list = operation == "list";
        let untracked = operation != "doctor";
        if !list {
            command.arg("--command-summary-output").arg(&sidecar);
        }
        command.args(args).arg(selection).arg("--root").arg(&root);
        if list {
            command.args(["--format", "json"]);
        }
        if untracked {
            command.arg("--include-untracked");
        }
        if operation == "explain" {
            command.args(["--", "--help"]);
        }
        let result = command.output().map_err(|error| error.to_string())?;
        require_exit_code(&result, i32::from(operation == "check"), operation)?;
        let summary: Value = if list {
            parse_stdout(&result)?
                .get("core_command_summary")
                .ok_or("missing list summary")?
                .clone()
        } else {
            let text = String::from_utf8_lossy(&result.stdout);
            let label = if field == "next_proof" {
                "Then:"
            } else {
                "Next:"
            };
            require(
                text.lines()
                    .any(|line| line.starts_with(label) && line.contains(selection)),
                &format!("{args:?} lost the selected policy in {label}"),
            )?;
            serde_json::from_slice(&fs::read(sidecar).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?
        };
        let follow_up = action_args(&summary, field)?;
        require(
            follow_up.first().is_some_and(|arg| arg == expected)
                && follow_up.iter().any(|arg| arg == selection)
                && follow_up.iter().any(|arg| arg == "--include-untracked") == untracked,
            &format!("{args:?} selected the wrong {field}: {follow_up:?}"),
        )?;
        let replay = run()
            .args(&follow_up)
            .output()
            .map_err(|error| error.to_string())?;
        let blocks = expected == "check" && untracked;
        require_exit_code(&replay, i32::from(blocks), &format!("{follow_up:?}"))?;
        if list {
            require(
                String::from_utf8_lossy(&replay.stdout).contains("Outcome:"),
                "explain must inspect the entry, not print help",
            )?;
        }
        if blocks {
            require(
                String::from_utf8_lossy(&replay.stdout).contains("src/new.rs"),
                "the enforcing check must identify the untracked file",
            )?;
        }
    }
    check_lookup_retries(&scratch, &root, selection)?;
    remove_temp_root(scratch)
}

// The same line request is ambiguous for both commands. The new draft
// would go to a different file from the policy we inspected.
fn check_lookup_retries(caller: &Path, root: &Path, config: &str) -> Result<(), String> {
    let path = "src/new.rs";
    let draft = root.join("unwritten.toml");
    let source = "pub fn a(x: Option<u8>) -> u8 { x.unwrap() }\n\n\
                  pub fn b(x: Option<u8>) -> u8 { x.unwrap() }\n";
    fs::write(root.join(path), source).map_err(|error| error.to_string())?;
    for verb in ["add", "why"] {
        let mut command = cargo_allow_command();
        command
            .current_dir(caller)
            .arg(verb)
            .arg("--root")
            .arg(root)
            .args([
                config,
                "--include-untracked",
                "--kind",
                "panic",
                "--path",
                path,
                "--line",
                "2",
            ]);
        if verb == "add" {
            command
                .args(["--owner", "team", "--reason", "review"])
                .args(["--dry-run", "--write"])
                .arg(&draft);
        }
        let output = command.output().map_err(|error| error.to_string())?;
        require_exit_code(&output, 2, verb)?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        let (printed, _) = stderr
            .lines()
            .find_map(|line| line.strip_prefix("Next: run `"))
            .and_then(|step| step.rsplit_once('`'))
            .ok_or_else(|| format!("missing line lookup for {verb}: {stderr}"))?;
        require(
            stderr.contains("ambiguous finding location")
                && printed.starts_with("cargo-allow check --kind panic --format json ")
                && printed.contains(config)
                && printed.contains("--include-untracked")
                && !printed.contains("unwritten.toml"),
            &format!("wrong input for {verb}: {printed}"),
        )?;
        let replay = printed_command::run_printed_command(caller, printed)
            .map_err(|error| error.to_string())?;
        require_exit_code(&replay, 1, printed)?;
        let report = parse_stdout(&replay)?;
        let lines = report
            .get("findings")
            .and_then(Value::as_array)
            .ok_or("missing findings")?
            .iter()
            .filter(|row| row.get("path").and_then(Value::as_str) == Some(path))
            .filter_map(|row| row.get("line").and_then(Value::as_u64))
            .collect::<Vec<_>>();
        require(
            lines == [1, 3] && !draft.exists(),
            &format!("expected both lines and no write after {verb}: {lines:?}"),
        )?;
    }
    Ok(())
}

#[test]
fn why_templates_keep_custom_paths_and_cannot_commit_example_values() -> Result<(), String> {
    let scratch = temp_root("why-templates")?;
    let root = scratch.join("team's project");
    fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    git(&root, &["init"])?;
    let run = |args: &[&str]| {
        let output = cargo_allow_command()
            .current_dir(&scratch)
            .args(args)
            .args(["--config=-team.toml", "--root"])
            .arg(&root)
            .output()
            .map_err(|error| error.to_string())?;
        require_exit_code(&output, 0, &format!("{args:?}"))?;
        Ok::<Output, String>(output)
    };
    run(&["init"])?;
    git(&root, &["add", "--", "-team.toml"])?;
    let policy = root.join("-team.toml");
    let before = fs::read(&policy).map_err(|error| error.to_string())?;
    fs::write(
        root.join("-two words.rs"),
        "pub fn load(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n",
    )
    .map_err(|error| error.to_string())?;
    let path = root.join("target/cargo-allow/plan.json");
    let why = parse_stdout(&run(&[
        "why",
        "--kind",
        "unsafe",
        "--path=-two words.rs",
        "--line",
        "2",
        "--format",
        "json",
        "--include-untracked",
        "--plan",
        path.to_str().ok_or("non-UTF-8 fixture path")?,
    ])?)?;
    let plan = serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
        .map_err(|error| error.to_string())?;
    for args in [
        action_args(&why, "next/proof_plans/0")?,
        action_args(&plan, "proof_plans/0")?,
    ] {
        require(
            args.first().is_some_and(|cmd| cmd == "add")
                && [
                    "--path=-two words.rs",
                    "--config=-team.toml",
                    "--include-untracked",
                    "--evidence",
                    "test:<test-name>",
                    "--dry-run",
                ]
                .iter()
                .all(|expected| args.iter().any(|arg| arg == expected))
                && !args.iter().any(|arg| arg == "--update" || arg == "--write"),
            &format!("wrong preview command: {args:?}"),
        )?;
        let replay = cargo_allow_command()
            .current_dir(&scratch)
            .args(&args)
            .output()
            .map_err(|error| error.to_string())?;
        require_exit_code(&replay, 0, "preview from the saved proof")?;
        require(
            fs::read(&policy).map_err(|error| error.to_string())? == before,
            "the template changed the selected policy",
        )?;
    }
    remove_temp_root(scratch)
}

#[test]
fn maintenance_after_bootstrap_replays_the_selected_ledger_and_entry() -> Result<(), String> {
    let scratch = temp_root("maintenance-follow-ups")?;
    let root = scratch.join("team project");
    let source = "pub fn read(x: Option<u8>) -> u8 { x.unwrap() }\n";
    write_source(&root, source)?;
    git(&root, &["init"])?;
    let sequence = std::cell::Cell::new(0);
    let run = |argv: &[String]| -> Result<Value, String> {
        sequence.set(sequence.get() + 1);
        let sidecar = root.join(format!("target/cargo-allow/step-{}.json", sequence.get()));
        let out = cargo_allow_command()
            .current_dir(&scratch)
            .arg("--command-summary-output")
            .arg(&sidecar)
            .args(argv)
            .output()
            .map_err(|e| e.to_string())?;
        require_exit_code(
            &out,
            0,
            &format!("replay {argv:?}: {}", String::from_utf8_lossy(&out.stderr)),
        )?;
        let bytes =
            fs::read(&sidecar).map_err(|e| format!("{argv:?} did not save a summary: {e}"))?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    };
    let config = "--config=-team.toml";
    let selected = |args: &[&str]| -> Result<Value, String> {
        let mut argv: Vec<_> = args.iter().map(|arg| arg.to_string()).collect();
        argv.extend([
            config.to_string(),
            "--root".to_string(),
            root.to_string_lossy().into_owned(),
        ]);
        if args.first() != Some(&"init") {
            argv.push("--include-untracked".to_string());
        }
        run(&argv)
    };
    // Only the ledger is tracked. Dropping the untracked inventory would
    // hide the finding during refresh or make the new receipt appear stale.
    selected(&["init"])?;
    git(&root, &["add", "--", "-team.toml"])?;
    let added = selected(&[
        "add",
        "--kind",
        "panic",
        "--path",
        "src/lib.rs",
        "--line",
        "1",
        "--id=--help",
        "--owner",
        "fixture",
        "--reason",
        "reviewed fixture",
        "--update",
    ])?;
    let verify = |summary: &Value, inspect: bool| -> Result<(), String> {
        if inspect {
            let explain = run(&primary_args(summary)?)?;
            require(
                explain.get("operation").and_then(Value::as_str) == Some("explain"),
                "inspect the selected entry instead of showing help",
            )?;
        }
        let check = action_args(summary, "next_proof")?;
        require(
            check.iter().any(|arg| arg == config)
                && check.iter().any(|arg| arg == "--include-untracked"),
            &format!("wrong follow-up gate: {check:?}"),
        )?;
        run(&check)?;
        Ok(())
    };
    verify(&added, true)?;
    let check_preview = |verb: &str| -> Result<(), String> {
        for command in ["worklist", "explain"] {
            let mut detail = cargo_allow_command();
            detail
                .current_dir(&scratch)
                .args([
                    command,
                    config,
                    "--format",
                    "json",
                    "--include-untracked",
                    "--root",
                ])
                .arg(&root);
            let items = if command == "worklist" {
                detail.arg("--allow-id=--help");
                "/work_items"
            } else {
                detail.args(["--", "--help"]);
                "/next"
            };
            let out = detail.output().map_err(|error| error.to_string())?;
            require_exit_code(&out, 0, command)?;
            let report = parse_stdout(&out)?;
            let rows = report.pointer(items).ok_or("missing proof commands")?;
            let rows = rows
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(rows));
            let proofs = rows
                .iter()
                .filter_map(|row| row.get("proof_commands")?.as_array())
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            if verb == "refresh" {
                require(
                    proofs.iter().any(|line| {
                        line.starts_with("cargo-allow list --location-drift --format json ")
                            && line.contains(config)
                            && line.contains("--include-untracked")
                    }) && !proofs.iter().any(|line| line.contains(" --review-due ")),
                    &format!("{command} must list the moved entry: {proofs:?}"),
                )?;
            }
            require(
                proofs.iter().any(|line| {
                    line.starts_with(&format!("cargo-allow {verb} "))
                        && [
                            "--allow-id=--help",
                            "--dry-run",
                            config,
                            "--include-untracked",
                            "--root",
                        ]
                        .iter()
                        .all(|flag| line.contains(flag))
                }),
                &format!("{command} lost the targeted {verb} preview: {proofs:?}"),
            )?;
        }
        Ok(())
    };
    write_source(&root, &format!("{}{source}", "\n".repeat(10)))?;
    check_preview("refresh")?;
    let refresh = selected(&["refresh", "--allow-id=--help"])?;
    let refresh_write = primary_args(&refresh)?;
    require(
        refresh_write.iter().any(|arg| arg == "--include-untracked"),
        "refresh must replay the same inventory",
    )?;
    verify(&run(&refresh_write)?, true)?;
    write_source(&root, "pub fn read() -> u8 { 1 }\n")?;
    check_preview("prune")?;
    let prune = selected(&["prune", "--stale", "--allow-id=--help"])?;
    verify(&run(&primary_args(&prune)?)?, false)?;
    require(
        !fs::read_to_string(root.join("-team.toml"))
            .map_err(|e| e.to_string())?
            .contains("--help"),
        "prune must remove the selected stale entry",
    )?;
    remove_temp_root(scratch)
}

#[test]
fn proposal_receipt_and_queues_only_target_a_saved_candidate() -> Result<(), String> {
    let scratch = temp_root("propose-queues")?;
    let root = scratch.join("selected repository");
    write_source(
        &root,
        "pub unsafe fn value(p: *const u8) -> u8 { unsafe { *p } }\n",
    )?;
    git(&root, &["init"])?;
    git(&root, &["add", "--", "src/lib.rs"])?;
    let propose = |save: bool| -> Result<Value, String> {
        // The next --include-untracked scan can see the preview. Preserve it.
        let output = root.join("target/cargo-allow").join(if save {
            "written.json"
        } else {
            "preview.json"
        });
        let mut command = cargo_allow_command();
        command
            .current_dir(&scratch)
            .args(["propose", "--include-untracked", "--root"])
            .arg(&root)
            .args(["--summary-format", "json", "--summary-output"])
            .arg(&output);
        if save {
            command.arg("--write").arg(root.join("-candidate.toml"));
        }
        let result = command.output().map_err(|e| e.to_string())?;
        require_exit_code(&result, 0, "proposal with unsafe findings")?;
        serde_json::from_slice(&fs::read(&output).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())
    };
    let preview = propose(false)?;
    require(
        preview.get("follow_up_queues").is_none()
            && preview
                .pointer("/mutation_receipt/next_commands")
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
            && preview
                .pointer("/summary/unsafe_baseline_debt_entries_proposed")
                .and_then(Value::as_u64)
                .is_some_and(|count| count > 0),
        "show preview counts without suggesting commands against an unsaved policy",
    )?;
    let written = propose(true)?;
    let get = |path: &str| {
        written
            .pointer(path)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("missing proposal command at {path}"))
    };
    let baseline = get("/follow_up_queues/0/command")?;
    let evidence = get("/follow_up_queues/1/command")?;
    let check = get("/mutation_receipt/next_commands/1")?;
    require(
        baseline == get("/mutation_receipt/next_commands/0")?
            && baseline.contains("worklist --baseline-debt")
            && evidence.contains("--item-kind weak_evidence_reference --kind unsafe")
            && check.contains("check --mode no-new"),
        "the receipt and the worklist queues must agree on the proposed actions",
    )?;
    for command in [baseline, evidence, check] {
        require(
            command.contains("--config=-candidate.toml")
                && command.contains("--root ")
                && command.contains("selected repository")
                && command.contains("--include-untracked"),
            &format!("missing proposal scope in {command}"),
        )?;
    }
    remove_temp_root(scratch)
}

#[test]
fn propose_does_not_count_the_tracked_ledger_as_truncated_debt() -> Result<(), String> {
    let root = temp_root("propose-tracked-ledger")?;
    let config = "allow.toml";
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    fs::write(
        root.join(config),
        "schema_version = \"0.1\"\npolicy = \"cargo-allow\"\n",
    )
    .map_err(|error| error.to_string())?;
    git(&root, &["init"])?;
    git(&root, &["add", "--", config, "src/lib.rs"])?;
    let output = cargo_allow_command()
        .current_dir(&root)
        .args(["propose", "--write", config, "--force", "--max", "0"])
        .output()
        .map_err(|error| error.to_string())?;
    require_exit_code(&output, 0, "receipt the tracked ledger")?;
    require(
        !String::from_utf8_lossy(&output.stderr).contains("truncated:")
            && fs::read_to_string(root.join(config))
                .map_err(|error| error.to_string())?
                .contains("source_exception_policy"),
        "the durable self-receipt must not trigger a rerun with --max 0",
    )?;
    remove_temp_root(root)
}

#[test]
fn positive_proposal_cap_counts_only_truncated_debt() -> Result<(), String> {
    // Rust findings precede the tracked non-Rust files. The cap covers
    // a.rs, the selected ledger gets its own receipt, and only the final
    // .gitignore should be reported as truncated.
    for extra in [false, true] {
        let root = temp_root("propose-ledger-at-cap")?;
        let config = "allow.toml";
        fs::write(
            root.join(config),
            "schema_version = \"0.1\"\npolicy = \"cargo-allow\"\n",
        )
        .map_err(|e| e.to_string())?;
        fs::write(
            root.join("a.rs"),
            "pub fn f(v: Option<u8>) -> u8 { v.unwrap() }\n",
        )
        .map_err(|e| e.to_string())?;
        git(&root, &["init"])?;
        git(&root, &["add", "--", config, "a.rs"])?;
        if extra {
            fs::create_dir(root.join("z")).map_err(|e| e.to_string())?;
            fs::write(root.join("z/.gitignore"), "target/\n").map_err(|e| e.to_string())?;
            git(&root, &["add", "--", "z/.gitignore"])?;
        }
        let output = cargo_allow_command()
            .current_dir(&root)
            .args(["propose", "--write", config, "--force", "--max", "1"])
            .output()
            .map_err(|e| e.to_string())?;
        require_exit_code(&output, 0, "write a capped proposal")?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        require(
            stderr.matches("truncated:").count() == usize::from(extra)
                && (!extra || stderr.contains("truncated: 1 more new finding ")),
            &format!("only ordinary debt beyond the cap is truncated: {stderr}"),
        )?;
        let saved = allow_policy::load_policy(root.join(config)).map_err(|e| e.to_string())?;
        let has_receipt = |path: &str, classification: &str| {
            saved.allow.iter().any(|entry| {
                entry.path.as_deref() == Some(Path::new(path))
                    && entry.classification == classification
            })
        };
        require(
            saved.allow.len() == 2
                && has_receipt("a.rs", "baseline_debt")
                && has_receipt(config, "source_exception_policy"),
            "expected the capped source proposal and durable ledger receipt",
        )?;
        remove_temp_root(root)?;
    }
    Ok(())
}

#[test]
fn adopt_follow_up_can_run_verbatim_outside_the_selected_repository() -> Result<(), String> {
    let scratch = temp_root("adopt-elsewhere")?;
    let root = scratch.join("project & tests");
    let config = "policy/review ledger.toml";
    write_source(&root, "pub fn value(v: Option<u8>) -> u8 { v.unwrap() }\n")?;
    git(&root, &["init"])?;
    git(&root, &["add", "src/lib.rs"])?;
    let baseline = cargo_allow_command()
        .current_dir(&root)
        .args(["propose", "--write", config])
        .output()
        .map_err(|error| error.to_string())?;
    require(baseline.status.success(), "create a non-default ledger")?;
    git(&root, &["add", config])?;

    let sidecar = root.join("target/cargo-allow/summary.json");
    let output = cargo_allow_command()
        .current_dir(&scratch)
        .arg("--command-summary-output")
        .arg(&sidecar)
        .args(["adopt", "--config", config, "--include-untracked", "--root"])
        .arg(&root)
        .output()
        .map_err(|error| error.to_string())?;
    require(output.status.success(), "inspect from a foreign cwd")?;
    let human = String::from_utf8(output.stdout).map_err(|error| error.to_string())?;
    let summary: Value = serde_json::from_slice(&fs::read(sidecar).map_err(|e| e.to_string())?)
        .map_err(|error| error.to_string())?;
    let argv = primary_args(&summary)?;
    let line = |prefix| human.lines().find_map(|line| line.strip_prefix(prefix));
    let run = line("Run: ").ok_or("missing executable adoption follow-up")?;
    require(
        line("Next: ") == Some(run)
            && run.starts_with("cargo-allow check --mode no-new ")
            && run.contains("project & tests")
            && run.contains("review ledger.toml")
            && argv.iter().any(|arg| arg == "--config")
            && argv.iter().any(|arg| arg == "--root")
            && argv.iter().any(|arg| arg == "--include-untracked"),
        "Next, Run and structured argv must keep the selected root, config and inventory",
    )?;
    let follow = |expected| -> Result<(), String> {
        let structured = cargo_allow_command()
            .current_dir(&scratch)
            .args(&argv)
            .output()
            .map_err(|error| error.to_string())?;
        require_exit_code(&structured, expected, "adoption argv")?;
        // Run the actual display string. Reconstructing it from argv would
        // miss lost shell quoting around the checkout or selected ledger.
        let printed = printed_command::run_printed_command(&scratch, run)
            .map_err(|error| error.to_string())?;
        require_exit_code(&printed, expected, run)?;
        require(
            printed.stdout == structured.stdout && printed.stderr == structured.stderr,
            &format!("pasting {run} must check the same inventory as structured argv"),
        )
    };
    follow(0)?;
    fs::write(
        root.join("src/new.rs"),
        "pub fn new(v: Option<u8>) -> u8 { v.unwrap() }\n",
    )
    .map_err(|error| error.to_string())?;
    // Both forms must block new untracked debt in the selected root.
    follow(1)?;
    let new = run_adopt(&root, &["--config", config, "--include-untracked"])?;
    let guidance = String::from_utf8(new.stdout).map_err(|error| error.to_string())?;
    require(
        new.status.success()
            && guidance.contains("Inspect: cargo-allow worklist --status new --config ")
            && guidance.contains("--include-untracked")
            && !guidance.contains("<finding>")
            && !guidance.contains("Run: "),
        "ask the user to select a finding from the same inventory",
    )?;
    // The untracked file is outside the default inventory. Moving the
    // original finding should offer a lookup, not a refresh of a guessed id.
    write_source(
        &root,
        "\n\n\n\npub fn value(v: Option<u8>) -> u8 { v.unwrap() }\n",
    )?;
    let moved = run_adopt(&root, &["--config", config])?;
    let guidance = String::from_utf8(moved.stdout).map_err(|error| error.to_string())?;
    require(
        moved.status.success()
            && guidance.contains("Input needed: Choose an entry ID.")
            && guidance.contains("Inspect: cargo-allow list --config ")
            && !guidance.contains("Run: "),
        "a moved finding needs an entry ID before a refresh preview",
    )?;
    write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
    let stale = run_adopt(&root, &["--config", config])?;
    let guidance = String::from_utf8(stale.stdout).map_err(|error| error.to_string())?;
    require(
        stale.status.success()
            && guidance.contains("Inspect: cargo-allow worklist --status stale --config ")
            && !guidance.contains("has an exact safe plan")
            && !guidance.contains("<plan>")
            && !guidance.contains("Run: "),
        "a stale entry alone cannot certify or apply an update plan",
    )?;
    remove_temp_root(scratch)
}

#[test]
fn adopt_projects_findings_without_policy_and_ci_guidance() -> Result<(), String> {
    let findings_root = temp_root("adoption-findings-no-policy")?;
    write_source(
        &findings_root,
        "pub fn value() -> u8 { None::<u8>.unwrap() }\n",
    )?;
    let findings = run_adopt(&findings_root, &["--format", "json"])?;
    require(
        findings.status.success(),
        "findings plan should be advisory success",
    )?;
    let findings_artifact = parse_stdout(&findings)?;
    require(
        findings_artifact
            .pointer("/plan/bootstrap_disposition")
            .and_then(Value::as_str)
            == Some("FindingsNoPolicy"),
        "findings disposition",
    )?;
    require(
        findings_artifact
            .pointer("/plan/primary_action/kind")
            .and_then(Value::as_str)
            == Some("PreviewPropose"),
        "findings action",
    )?;
    remove_temp_root(findings_root)?;

    let healthy_root = temp_root("adoption-healthy-policy")?;
    write_source(&healthy_root, "pub fn value() -> u8 { 1 }\n")?;
    fs::create_dir_all(healthy_root.join(".github/workflows"))
        .map_err(|error| error.to_string())?;
    fs::write(
        healthy_root.join(".github/workflows/ci.yml"),
        "cargo-allow check --mode no-new\n",
    )
    .map_err(|error| error.to_string())?;
    git(&healthy_root, &["init"])?;
    git(
        &healthy_root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    )?;
    git(&healthy_root, &["config", "user.name", "cargo-allow test"])?;
    git(&healthy_root, &["add", "."])?;
    git(&healthy_root, &["commit", "-m", "healthy adoption fixture"])?;
    let init = cargo_allow_command()
        .current_dir(&healthy_root)
        .args(["init", "--strict"])
        .output()
        .map_err(|error| format!("run init: {error}"))?;
    require(init.status.success(), "strict init should succeed")?;
    git(&healthy_root, &["add", "."])?;
    git(&healthy_root, &["commit", "-m", "healthy adoption policy"])?;
    let healthy = run_adopt(
        &healthy_root,
        &["--format", "json", "--config", "policy/allow.toml"],
    )?;
    require(healthy.status.success(), "healthy plan should succeed")?;
    let healthy_artifact = parse_stdout(&healthy)?;
    require(
        healthy_artifact
            .pointer("/plan/bootstrap_disposition")
            .and_then(Value::as_str)
            == Some("ExistingPolicyHasNewFindings"),
        "workflow guidance should remain observable alongside the new finding",
    )?;
    require(
        healthy_artifact
            .pointer("/plan/primary_action/kind")
            .and_then(Value::as_str)
            == Some("InspectNewFinding"),
        "new finding should remain the primary action",
    )?;
    let decision = run_adopt(&healthy_root, &["--config", "policy/allow.toml"])?;
    let text = String::from_utf8(decision.stdout).map_err(|error| error.to_string())?;
    require(
        decision.status.success()
            && text.contains("Input needed:")
            && text.contains("cargo-allow worklist --status new")
            && text.contains("--config")
            && !text.contains("<finding>")
            && !text.contains("Run: "),
        "a finding choice must not become an invalid shell command in the plan body",
    )?;
    let choices = cargo_allow_command()
        .current_dir(&healthy_root)
        .args([
            "worklist",
            "--status",
            "new",
            "--config",
            "policy/allow.toml",
            "--format",
            "json",
        ])
        .output()
        .map_err(|error| format!("run worklist: {error}"))?;
    require(
        choices.status.success()
            && String::from_utf8_lossy(&choices.stdout).contains(".github/workflows/ci.yml"),
        "the suggested worklist must find the pending choice in the selected repository",
    )?;
    require(
        healthy_artifact
            .pointer("/plan/follow_up_actions/0/kind")
            .and_then(Value::as_str)
            == Some("RunNoNewCheck"),
        "ci guidance should produce a no-new follow-up",
    )?;
    let absolute_config = run_adopt(
        &healthy_root,
        &[
            "--format",
            "json",
            "--config",
            healthy_root
                .join("policy/allow.toml")
                .to_string_lossy()
                .as_ref(),
        ],
    )?;
    require(
        absolute_config.status.success(),
        "absolute in-root config should succeed",
    )?;
    parse_stdout(&absolute_config)?;
    let include_untracked = run_adopt(&healthy_root, &["--format", "json", "--include-untracked"])?;
    require(
        include_untracked.status.success(),
        "tracked adoption should tolerate include-untracked",
    )?;
    parse_stdout(&include_untracked)?;
    remove_temp_root(healthy_root)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn adopt_does_not_trust_conventional_policy_after_federation_failure() -> Result<(), String> {
    let root = temp_root("adoption-federation-failure")?;
    fs::create_dir_all(root.join("policy")).map_err(|error| error.to_string())?;
    fs::write(
        root.join("policy/allow.toml"),
        "schema_version = \"0.1\"\npolicy = \"cargo-allow\"\nowner = \"core/policy\"\nstatus = \"active\"\n\n[workspace]\nroot = \".\"\ndefault_mode = \"no-new\"\n",
    )
        .map_err(|error| error.to_string())?;
    fs::create_dir_all(root.join(".allow")).map_err(|error| error.to_string())?;
    fs::write(root.join(".allow/config.toml"), "not valid = [toml\n")
        .map_err(|error| error.to_string())?;

    let result = run_adopt(&root, &["--format", "json", "--strict"])?;
    require(
        !result.status.success(),
        "strict adoption must fail closed when federation evaluation fails",
    )?;
    remove_temp_root(root)?;
    Ok(())
}

#[test]
fn adopt_fails_closed_for_invalid_policy_and_preserves_collision_targets() -> Result<(), String> {
    let invalid_root = temp_root("adoption-invalid-policy")?;
    write_source(&invalid_root, "pub fn value() -> u8 { 1 }\n")?;
    fs::create_dir_all(invalid_root.join("policy")).map_err(|error| error.to_string())?;
    fs::write(invalid_root.join("policy/allow.toml"), "not = [valid")
        .map_err(|error| error.to_string())?;
    let invalid = run_adopt(&invalid_root, &["--format", "json"])?;
    require(
        !invalid.status.success(),
        "invalid policy should fail closed",
    )?;
    require_exit_code(&invalid, 1, "invalid policy")?;
    let invalid_artifact = parse_stdout(&invalid)?;
    require(
        invalid_artifact
            .pointer("/plan/bootstrap_disposition")
            .and_then(Value::as_str)
            == Some("InvalidPolicy"),
        "invalid policy disposition",
    )?;
    let outside_config = invalid_root
        .parent()
        .ok_or_else(|| "invalid fixture should have a parent".to_string())?
        .join("outside-policy.toml");
    let invalid_config = run_adopt(
        &invalid_root,
        &[
            "--format",
            "json",
            "--config",
            outside_config.to_string_lossy().as_ref(),
        ],
    )?;
    require(
        !invalid_config.status.success(),
        "config outside the selected root should fail",
    )?;
    require_exit_code(&invalid_config, 2, "config outside root")?;
    let absolute_output = invalid_root
        .parent()
        .ok_or_else(|| "invalid fixture should have a parent".to_string())?
        .join("adoption-outside.json");
    let outside_output = run_adopt(
        &invalid_root,
        &[
            "--format",
            "json",
            "--output",
            absolute_output.to_string_lossy().as_ref(),
        ],
    )?;
    require(
        !outside_output.status.success(),
        "output outside the selected root should fail",
    )?;
    require_exit_code(&outside_output, 1, "output outside root")?;
    remove_temp_root(invalid_root)?;

    let collision_root = temp_root("adoption-output-collision")?;
    write_source(&collision_root, "pub fn value() -> u8 { 1 }\n")?;
    git(&collision_root, &["init"])?;
    git(
        &collision_root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    )?;
    git(
        &collision_root,
        &["config", "user.name", "cargo-allow test"],
    )?;
    fs::write(collision_root.join("README.md"), "preserve me\n")
        .map_err(|error| error.to_string())?;
    git(&collision_root, &["add", "."])?;
    git(
        &collision_root,
        &["commit", "-m", "tracked collision fixture"],
    )?;
    let collision = run_adopt(
        &collision_root,
        &["--format", "json", "--output", "README.md"],
    )?;
    require(
        !collision.status.success(),
        "tracked output collision should fail",
    )?;
    require_exit_code(&collision, 2, "tracked output collision")?;
    let contents =
        fs::read_to_string(collision_root.join("README.md")).map_err(|error| error.to_string())?;
    require(
        contents == "preserve me\n",
        "tracked output collision must preserve bytes",
    )?;

    fs::create_dir_all(collision_root.join("policy")).map_err(|error| error.to_string())?;
    fs::write(collision_root.join("policy/allow.toml"), "").map_err(|error| error.to_string())?;
    let policy_contents = fs::read_to_string(collision_root.join("policy/allow.toml"))
        .map_err(|error| error.to_string())?;
    let policy_collision = run_adopt(
        &collision_root,
        &["--format", "json", "--output", "policy/allow.toml"],
    )?;
    require(
        !policy_collision.status.success(),
        "repository metadata output collision should fail",
    )?;
    require_exit_code(&policy_collision, 2, "repository metadata collision")?;
    require(
        fs::read_to_string(collision_root.join("policy/allow.toml"))
            .map_err(|error| error.to_string())?
            == policy_contents,
        "output collision must preserve existing bytes",
    )?;
    remove_temp_root(collision_root)?;
    Ok(())
}

fn write_source(root: &Path, source: &str) -> Result<(), String> {
    fs::create_dir_all(root.join("src")).map_err(|error| error.to_string())?;
    fs::write(root.join("src/lib.rs"), source).map_err(|error| error.to_string())
}

fn cargo_allow_command() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-allow"));
    repository_environment::isolate_repository(&mut command)
        .env_remove("CARGO_ALLOW_ROOT")
        .env_remove("CARGO_ALLOW_CONFIG")
        .env("NO_COLOR", "1");
    command
}

#[test]
fn summary_identity_survives_the_loss_of_copyable_commands() -> Result<(), String> {
    let scratch = temp_root("summary-replay")?;
    let mut original: Option<Vec<String>> = None;
    let unsafe_name = if cfg!(windows) {
        "no%replay%"
    } else {
        "no\treplay"
    };
    for name in ["team's repo", unsafe_name] {
        let root = scratch.join(name);
        write_source(&root, "pub fn f(v: Option<u8>) -> u8 { v.unwrap() }\n")?;
        git(&root, &["init"])?;
        git(&root, &["add", "src/lib.rs"])?;
        let mut identities = Vec::new();
        let commands: [(&str, &[&str]); 4] = [
            ("doctor", &[]),
            ("worklist", &[]),
            ("explain", &["allow-0001"]),
            (
                "why",
                &["--kind", "panic", "--path", "src/lib.rs", "--line", "1"],
            ),
        ];
        for (command, flags) in commands {
            let sidecar = root.join(format!("target/{command}.json"));
            let output = cargo_allow_command()
                .current_dir(&scratch)
                .arg(command)
                .args(flags)
                .args(["--format", "json", "--root"])
                .arg(&root)
                .arg("--command-summary-output")
                .arg(&sidecar)
                .output()
                .map_err(|e| e.to_string())?;
            require_exit_code(&output, 0, command)?;
            let summary: Value =
                serde_json::from_slice(&fs::read(sidecar).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())?;
            identities.push(
                summary
                    .pointer("/subject/repository_identity")
                    .and_then(Value::as_str)
                    .ok_or("missing repository identity")?
                    .to_string(),
            );
            if command == "doctor" {
                let proposed = cargo_allow_command()
                    .current_dir(&root)
                    .args(["propose", "--write", "policy/allow.toml"])
                    .output()
                    .map_err(|e| e.to_string())?;
                require_exit_code(&proposed, 0, "write a baseline")?;
                git(&root, &["add", "policy/allow.toml"])?;
            } else if matches!(command, "worklist" | "explain") {
                let report = parse_stdout(&output)?;
                let row = report
                    .pointer(if command == "worklist" {
                        "/work_items/0"
                    } else {
                        "/next"
                    })
                    .ok_or("missing maintenance advice")?;
                let omitted = row
                    .get("proof_commands")
                    .and_then(Value::as_array)
                    .ok_or("missing proofs")?
                    .is_empty();
                let manual = row
                    .get("suggested_actions")
                    .and_then(Value::as_array)
                    .ok_or("missing actions")?
                    .iter()
                    .filter_map(Value::as_str)
                    .any(|s| s.contains("policy manually"));
                require(
                    omitted == (name == unsafe_name) && manual == omitted,
                    "omitted commands require manual advice",
                )?;
            }
        }
        if let Some(previous) = original {
            require(
                previous == identities,
                &format!(
                    "local command availability changed the subject: {previous:?} vs {identities:?}"
                ),
            )?;
        }
        original = Some(identities);
    }
    remove_temp_root(scratch)
}

#[cfg(unix)]
#[test]
fn setup_hints_preserve_the_checkout_and_cannot_forge_a_prompt() -> Result<(), String> {
    let caller = temp_root("setup-hints")?;
    for component in [
        std::ffi::OsStr::new("team's $HOME"),
        std::ffi::OsStr::new("team\nRun: WRONG"),
        // APFS rejects malformed UTF-8 at mkdir. The report tests also
        // exercise the lossy display path without creating a directory.
        #[cfg(not(target_vendor = "apple"))]
        {
            use std::os::unix::ffi::OsStrExt;
            std::ffi::OsStr::from_bytes(b"team-\xff")
        },
    ] {
        let root = caller.join(component);
        write_source(&root, "pub fn value() -> u8 { 1 }\n")?;
        git(&root, &["init", "-q"])?;
        git(&root, &["add", "--", "src/lib.rs"])?;
        let run = |command: &str, flags: &[&str]| -> Result<Output, String> {
            cargo_allow_command()
                .current_dir(&caller)
                .arg(command)
                .arg("--root")
                .arg(&root)
                .args(flags)
                .output()
                .map_err(|error| error.to_string())
        };
        let json = run("doctor", &["--format", "json"])?;
        require_exit_code(&json, 0, "missing policy")?;
        let value = parse_stdout(&json)?;
        let hint = value.pointer("/config/suggested_init_command");
        let human = run("doctor", &[])?;
        let text = String::from_utf8_lossy(&human.stdout);
        if component == "team's $HOME" {
            let command = hint.and_then(Value::as_str).ok_or("missing preview")?;
            require(
                command.starts_with("cargo-allow init --dry-run --root '")
                    && command.ends_with(r"team'\''s $HOME'")
                    && text.contains(command),
                "doctor must quote the root and preview before writing",
            )?;
        } else {
            require(hint.is_none(), "unsafe or lossy init command")?;
            let adopt = run("adopt", &[])?;
            require_exit_code(&adopt, 0, "inspect a non-pasteable root")?;
            let action = String::from_utf8_lossy(&adopt.stdout);
            let guidance = if component.to_str().is_some() {
                "Use primary_action from --command-summary-output"
            } else {
                "Select the same repository and policy manually"
            };
            require(
                action.contains("Input needed:")
                    && action.contains(guidance)
                    && !action.lines().any(|line| line.starts_with("Run:")),
                "adopt must distinguish unsafe shell text from an unrepresentable argument",
            )?;
        }
        require(!text.contains("\nRun: WRONG"), "root forged a doctor line")?;
        require_exit_code(&run("init", &[])?, 0, "create disposable policy")?;
        git(&root, &["add", "--", "policy/allow.toml"])?;
        for command in ["list", "audit", "check", "worklist"] {
            let report = run(command, &[])?;
            require_exit_code(&report, 0, command)?;
            let text = String::from_utf8_lossy(&report.stdout);
            require(!text.contains("\nRun: WRONG"), "root forged a report line")?;
        }
    }
    remove_temp_root(caller)
}

#[test]
fn adoption_fixtures_leave_the_callers_repository_untouched() -> Result<(), String> {
    repository_environment::require_isolated_fixture_test(
        "propose_follow_up_checks_the_written_ledger_and_the_same_inventory",
    )
}

#[path = "support/command_root.rs"]
mod command_root;

fn temp_root(label: &str) -> Result<PathBuf, String> {
    command_root::create(label).map_err(|error| format!("create temp root: {error}"))
}

fn remove_temp_root(root: PathBuf) -> Result<(), String> {
    fs::remove_dir_all(&root)
        .map_err(|error| format!("remove temp root {}: {error}", root.display()))
}

fn run_adopt(root: &Path, args: &[&str]) -> Result<Output, String> {
    let mut command = cargo_allow_command();
    command.arg("adopt").arg("--root").arg(root).args(args);
    command
        .output()
        .map_err(|error| format!("run adopt: {error}"))
}

fn parse_stdout(output: &Output) -> Result<Value, String> {
    serde_json::from_slice(&output.stdout).map_err(|error| {
        format!(
            "expected JSON on stdout: {error}; stderr={}",
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn git(root: &Path, args: &[&str]) -> Result<(), String> {
    let output = repository_environment::isolate_repository(&mut Command::new("git"))
        .args(["-c", "commit.gpgsign=false"])
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|error| format!("git {args:?}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

fn require(condition: bool, message: &str) -> Result<(), String> {
    condition.then_some(()).ok_or_else(|| message.to_string())
}

fn require_exit_code(output: &Output, expected: i32, label: &str) -> Result<(), String> {
    require(
        output.status.code() == Some(expected),
        &format!(
            "{label} should exit {expected}, got {:?}",
            output.status.code()
        ),
    )
}
