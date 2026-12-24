//! Replay the guidance from check and audit outside the selected checkout.

#[path = "../support/fixture_dir.rs"]
mod fixture_dir;

use fixture_dir::FixtureDir;
use serde_json::Value;
use std::fs;

use super::{
    field, fixture_command, git_commit_fixture, read_summary_json, require, run, run_from, stdout,
    temp_root, write_source,
};

#[test]
fn audit_without_a_ledger_suggests_read_only_adoption_before_a_gate() -> Result<(), String> {
    let root = FixtureDir(temp_root("no-ledger-yet")?);
    let root = root.0.as_path();
    let scratch = FixtureDir(temp_root("no-ledger-cwd")?);
    let scratch = scratch.0.as_path();
    write_source(root, "pub fn clean() {}\n")?;
    git_commit_fixture(root)?;
    for (label, source) in [
        ("clean", "pub fn clean() {}\n"),
        (
            "findings",
            "pub fn value(v: Option<u8>) -> u8 { v.unwrap() }\n",
        ),
    ] {
        // A previous sidecar is now an input to --include-untracked.
        let sidecar = root.join(format!("target/audit-{label}.json"));
        write_source(root, source)?;
        let result = run(
            root,
            &[
                "audit",
                "--include-untracked",
                "--command-summary-output",
                &sidecar.to_string_lossy(),
            ],
        )?;
        require(
            result.status.success(),
            format!("audit {label} failed: {result:?}"),
        )?;
        let summary = read_summary_json(&sidecar)?;
        require(
            stdout(&result)?.contains("Next: cargo-allow adopt")
                && summary.get("next_proof").is_none(),
            format!("unconfigured audit suggested a ledger-dependent action: {summary}"),
        )?;
        let argv = summary
            .pointer("/primary_action/args")
            .and_then(Value::as_array)
            .ok_or("missing adoption action")?
            .iter()
            .map(|value| value.as_str().ok_or("non-string argument"))
            .collect::<Result<Vec<_>, _>>()?;
        require(
            argv.first() == Some(&"adopt") && argv.contains(&"--include-untracked"),
            format!("wrong adoption arguments: {argv:?}"),
        )?;
        let replay = run_from(scratch, &argv)?;
        require(
            replay.status.success() && !root.join("policy/allow.toml").exists(),
            format!("adoption preview failed or wrote a policy: {replay:?}"),
        )?;
    }
    Ok(())
}

#[test]
#[cfg(unix)]
fn clean_audit_never_substitutes_a_default_check_for_a_non_utf8_policy() -> Result<(), String> {
    use std::os::unix::ffi::OsStrExt;

    let root = FixtureDir(temp_root("audit-non-utf8-policy")?);
    let root = root.0.as_path();
    write_source(root, "pub fn clean() {}\n")?;
    git_commit_fixture(root)?;
    let policy = root.join(std::ffi::OsStr::from_bytes(b"team-\xff.toml"));
    let audit = |format: &str, sidecar: &std::path::Path| {
        fixture_command(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(root)
            .args(["audit", "--config"])
            .arg(&policy)
            .args(["--format", format, "--command-summary-output"])
            .arg(sidecar)
            .output()
            .map_err(|err| err.to_string())
    };
    let missing = root.join("target/missing.json");
    let rejected = audit("human", &missing)?;
    let error_summary = read_summary_json(&missing)?;
    require(
        !rejected.status.success()
            && String::from_utf8_lossy(&rejected.stderr).contains("E0002_INVALID_CONFIG")
            && error_summary.get("posture").and_then(Value::as_str) == Some("blocking")
            && error_summary.get("next_proof").is_none()
            && !stdout(&rejected)?.contains("cargo-allow check"),
        format!("an unreadable explicit policy must fail the audit: {rejected:?}"),
    )?;
    match fs::write(&policy, "schema_version = 1\n") {
        Ok(()) => {}
        // Darwin EILSEQ. This volume can only exercise the rejection above.
        // The router test covers the clean result without a filesystem.
        #[cfg(target_os = "macos")]
        Err(err) if err.raw_os_error() == Some(92) => return Ok(()),
        Err(err) => return Err(format!("create non-UTF-8 policy: {err}")),
    }
    for format in ["human", "markdown", "html"] {
        let sidecar = root.join(format!("target/{format}.json"));
        let result = audit(format, &sidecar)?;
        let summary = read_summary_json(&sidecar)?;
        let text = stdout(&result)?;
        require(
            result.status.success()
                && summary.get("posture").and_then(Value::as_str) == Some("satisfied")
                && field(&summary, &["primary_action", "kind"]).and_then(Value::as_str)
                    == Some("decision")
                && summary.get("next_proof").is_none()
                && text.contains("original root and policy paths")
                && !text.contains("cargo-allow check"),
            format!("{format} lost the policy on a clean audit: {text}"),
        )?;
    }
    Ok(())
}

#[test]
fn audit_follow_up_pins_the_discovered_policy_against_a_check_override() -> Result<(), String> {
    let root = FixtureDir(temp_root("audit-discovered")?);
    let root = root.0.as_path();
    let scratch = FixtureDir(temp_root("follow-up-cwd")?);
    let scratch = scratch.0.as_path();
    write_source(root, "pub fn new(x: Option<u8>) -> u8 { x.unwrap() }\n")?;
    fs::create_dir_all(root.join("policy")).map_err(|error| error.to_string())?;
    for (name, ignored) in [
        ("allow", r#"["policy/**", "target/**"]"#),
        ("other", r#"["policy/**", "target/**", "src/**"]"#),
    ] {
        fs::write(
            root.join(format!("policy/{name}.toml")),
            format!("schema_version = \"0.1\"\npolicy = \"cargo-allow\"\n[workspace]\nignored = {ignored}\n"),
        )
        .map_err(|error| error.to_string())?;
    }
    git_commit_fixture(root)?;
    let sidecar = root.join("target/discovered.json");
    let audit = fixture_command(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(root)
        .args(["audit", "--kind", "panic", "--command-summary-output"])
        .arg(&sidecar)
        .output()
        .map_err(|error| error.to_string())?;
    require(
        audit.status.success() && stdout(&audit)?.contains("src/lib.rs"),
        "missing audit finding",
    )?;
    let summary = read_summary_json(&sidecar)?;
    let argv: Vec<String> = serde_json::from_value(
        summary
            .pointer("/next_proof/args")
            .ok_or("no follow-up gate")?
            .clone(),
    )
    .map_err(|error| error.to_string())?;
    let check = |args: &[String]| {
        fixture_command(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(scratch)
            .env("CARGO_ALLOW_CONFIG", "policy/other.toml")
            .args(args)
            .output()
            .map_err(|error| error.to_string())
    };
    let wrong = check(&[
        "check".into(),
        "--mode".into(),
        "no-new".into(),
        "--root".into(),
        root.to_string_lossy().into_owned(),
    ])?;
    let replay = check(&argv)?;
    require(
        wrong.status.success()
            && replay.status.code() == Some(1)
            && stdout(&replay)?.contains("src/lib.rs"),
        format!("audit follow-up must use the discovered ledger: {argv:?}"),
    )?;
    Ok(())
}

#[test]
fn default_audit_keeps_repair_queues_and_pins_the_follow_up() -> Result<(), String> {
    let root = FixtureDir(temp_root("audit-roadmap")?);
    let root = root.0.as_path();
    write_source(root, "pub fn load(x: Option<u8>) -> u8 { x.unwrap() }\n")?;
    fs::create_dir_all(root.join("policy")).map_err(|err| err.to_string())?;
    fs::write(
        root.join("policy/allow.toml"),
        r#"schema_version = "0.1"
policy = "cargo-allow"

[workspace]
ignored = ["policy/**", "target/**"]

[[allow]]
id = "missing-doc"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The audit should route this missing local evidence to its repair queue."
evidence = ["doc:docs/missing-evidence.md"]
created = "2025-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "load"
callee = "unwrap"
"#,
    )
    .map_err(|err| err.to_string())?;
    git_commit_fixture(root)?;
    for format in ["human", "markdown", "html"] {
        let sidecar = root.join(format!("target/{format}.json"));
        let audit = fixture_command(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(root)
            .args(["audit", "--format", format, "--command-summary-output"])
            .arg(&sidecar)
            .output()
            .map_err(|err| err.to_string())?;
        let text = stdout(&audit)?.to_lowercase();
        require(
            audit.status.success()
                && text.contains("recommended next step")
                && text.contains("audit remediation roadmap")
                && text.contains("evidence repair queues")
                && text.contains("worklist --broken-evidence"),
            format!("missing default guidance in {format}: {text}"),
        )?;
        let summary = read_summary_json(&sidecar)?;
        for key in ["primary_action", "next_proof"] {
            require(
                field(&summary, &[key, "args"])
                    .and_then(Value::as_array)
                    .is_some_and(|args| {
                        args.windows(2).any(|pair| {
                            pair.first().and_then(Value::as_str) == Some("--config")
                                && pair
                                    .last()
                                    .and_then(Value::as_str)
                                    .map(std::path::Path::new)
                                    == Some(std::path::Path::new("policy/allow.toml"))
                        })
                    }),
                format!("missing discovered ledger in {key}: {summary}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn report_follow_ups_replay_the_selected_policy_and_inventory() -> Result<(), String> {
    let root = FixtureDir(temp_root("selected policy")?);
    let root = root.0.as_path();
    let scratch = FixtureDir(temp_root("follow-up-cwd")?);
    let scratch = scratch.0.as_path();
    // Joining to a verbatim Windows root uses native separators. Check
    // the exact argument we passed on each host, including the space.
    let relative = std::path::Path::new("review").join("custom policy.toml");
    let policy = relative.to_str().ok_or("invalid fixture path")?;
    write_source(root, "pub fn clean() {}\n")?;
    fs::create_dir_all(root.join("review")).map_err(|error| error.to_string())?;
    fs::write(
        root.join(policy),
        "schema_version = 1\n[workspace]\nignored = []\n",
    )
    .map_err(|error| error.to_string())?;
    git_commit_fixture(root)?;
    fs::write(
        root.join("src/new.rs"),
        "pub fn new(v: Option<u8>) -> u8 { v.unwrap() }\n",
    )
    .map_err(|error| error.to_string())?;

    for command in ["audit", "check"] {
        let sidecar = root.join(format!("target/{command}-summary.json"));
        let mut cli = fixture_command(env!("CARGO_BIN_EXE_cargo-allow"));
        cli.current_dir(scratch)
            .arg("--command-summary-output")
            .arg(&sidecar)
            .arg(command)
            .arg("--include-untracked")
            .args(["--kind", "panic"])
            .arg("--root")
            .arg(root);
        if command == "check" {
            cli.env("CARGO_ALLOW_CONFIG", policy);
        } else {
            // macOS and Windows can have two spellings of the temp root.
            // Exercise an absolute override beneath the resolved source root.
            cli.arg("--config")
                .arg(root.canonicalize().map_err(|e| e.to_string())?.join(policy));
        }
        let artifacts = root.join(format!("target/{command}-artifacts"));
        cli.args(["--emit", "markdown,html", "--artifact-dir"])
            .arg(&artifacts);
        let initial = cli.output().map_err(|error| error.to_string())?;
        require(
            initial.status.code() == Some(i32::from(command == "check")),
            format!("unexpected {command} result: {initial:?}"),
        )?;
        for name in ["markdown.md", "html.html"] {
            let path = artifacts.join(format!("{command}-{name}"));
            let saved = fs::read_to_string(&path).map_err(|error| error.to_string())?;
            require(
                saved.lines().any(|line| {
                    line.contains("cargo-allow worklist")
                        && line.contains("--config")
                        && line.contains(policy)
                        && line.contains("--include-untracked")
                        && line.contains("--kind")
                }),
                format!("lost the selected worklist for {policy:?} in {path:?}: {saved}"),
            )?;
        }
        let summary = read_summary_json(&sidecar)?;
        let human = stdout(&initial)?;
        for line in human.lines().filter(|line| line.contains("cargo-allow ")) {
            if ["worklist", "prune", "why", "propose", "check --mode"]
                .iter()
                .any(|name| line.contains(&format!("cargo-allow {name}")))
            {
                require(
                    line.contains("--config")
                        && line.contains(policy)
                        && line.contains("--include-untracked"),
                    format!("a secondary suggestion would change the selection: {line}"),
                )?;
            }
        }
        for (key, label, target) in [
            ("primary_action", "Next:", "worklist"),
            ("next_proof", "Then:", "check"),
        ] {
            if command == "check" && key == "next_proof" {
                continue;
            }
            let argv = field(&summary, &[key, "args"])
                .and_then(Value::as_array)
                .ok_or_else(|| format!("missing {key} for {command}"))?
                .iter()
                .map(|value| value.as_str().ok_or("non-string argument"))
                .collect::<Result<Vec<_>, _>>()?;
            require(
                argv.first() == Some(&target)
                    && argv.windows(2).any(|pair| pair == ["--config", policy])
                    && argv.contains(&"--include-untracked")
                    && (argv.windows(2).any(|pair| pair == ["--kind", "panic"])
                        == (target == "worklist"))
                    && human.lines().any(|line| {
                        line.starts_with(label)
                            && line.contains("--config")
                            && line.contains(policy)
                            && line.contains("--include-untracked")
                    }),
                format!("{command} lost its selection in {key}: {argv:?}"),
            )?;
            // run_from clears CARGO_ALLOW_CONFIG. Neither the parent process
            // nor a default ledger can rescue a command that dropped the override.
            let replay = run_from(scratch, &argv)?;
            require(
                replay.status.code() == Some(i32::from(target == "check"))
                    && stdout(&replay)?.contains("src/new.rs"),
                format!("{command} -> {target} lost the untracked finding: {replay:?}"),
            )?;
        }
    }
    Ok(())
}
