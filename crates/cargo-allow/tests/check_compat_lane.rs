use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn unique_root(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("{label}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    root
}

fn remove_root(root: &Path) {
    let _ = fs::remove_dir_all(root);
}

fn network_policy_fixture() -> &'static str {
    r#"schema_version = 1
policy = "network-allowlist"
owner = "EffortlessMetrics"
status = "advisory"

[[allow]]
id = "net-crates-io-fetch"
destination = "crates.io"
auth_required = false
lane = "build"
owner = "release"
reason = "cargo fetch resolves and downloads crate dependencies."
created = "2026-05-09"
expires = "permanent"
"#
}

fn write_compat_fixture(label: &str) -> std::path::PathBuf {
    let root = unique_root(label);
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create src dir: {err}")));
    fs::write(
        root.join("policy/network-allowlist.toml"),
        network_policy_fixture(),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write legacy policy: {err}")));
    fs::write(root.join("src/lib.rs"), "pub fn ok() {}\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write source: {err}")));
    root
}

#[test]
fn check_compat_binds_legacy_policy_digest_and_guards_the_selected_policy() {
    // #4590/#4593: the compat world's inventory facts never carried a policy
    // digest, so `check --compat --emit` always failed the artifact-set
    // identity gate and `check --compat --receipt` dropped policy-byte
    // provenance; #4591: with no canonical policy the collision guard
    // no-opped and artifact files landed beside the live legacy ledger.
    let root = write_compat_fixture("check-compat-digest-guard");
    git_init(&root);

    // Digest + guard: the emit succeeds with the legacy policy's own digest
    // bound, and the collision guard protects the legacy file itself.
    let output = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
        .arg("check")
        .arg("--compat")
        .arg("--kind")
        .arg("network")
        .arg("--root")
        .arg(&root)
        .arg("--artifact-dir")
        .arg(root.join("policy"))
        .arg("--emit")
        .arg("json")
        .arg("--format")
        .arg("json")
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run compat check: {err}")));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !output.status.success(),
        "a policy-colliding compat emit must fail: {stderr}"
    );
    assert!(
        stderr.contains("would contain the selected policy file"),
        "the collision guard must protect the compat-selected legacy policy: {stderr}"
    );
    for entry in fs::read_dir(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("read policy dir: {err}")))
    {
        let name = entry
            .unwrap_or_else(|err| std::panic::panic_any(format!("read dir entry: {err}")))
            .file_name();
        assert!(
            name.to_string_lossy() == "network-allowlist.toml",
            "the legacy policy directory must hold only the legacy policy: {name:?}"
        );
    }

    // Safe artifact dir: the emit succeeds with the legacy policy digest
    // bound in both the manifest identity and the receipt provenance.
    let output = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
        .arg("check")
        .arg("--compat")
        .arg("--kind")
        .arg("network")
        .arg("--root")
        .arg(&root)
        .arg("--artifact-dir")
        .arg(root.join("artifacts"))
        .arg("--emit")
        .arg("json,receipt")
        .arg("--receipt")
        .arg(root.join("compat-receipt.json"))
        .arg("--format")
        .arg("json")
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run compat check: {err}")));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "a safe compat emit must succeed: {stderr}"
    );

    let manifest_text = fs::read_to_string(root.join("artifacts/check-artifact_set_manifest.json"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("read manifest: {err}")));
    let manifest: serde_json::Value = serde_json::from_str(&manifest_text)
        .unwrap_or_else(|err| std::panic::panic_any(format!("manifest must be JSON: {err}")));
    let identity = manifest
        .get("resolved_config_identity")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let legacy_text = fs::read_to_string(root.join("policy/network-allowlist.toml"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("read legacy policy: {err}")));
    let expected_digest = allow_core::sha256_v1_bytes(legacy_text.as_bytes());
    assert_eq!(
        identity, expected_digest,
        "resolved_config_identity must be the legacy policy bytes' digest"
    );

    let receipt_text = fs::read_to_string(root.join("compat-receipt.json"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("read receipt: {err}")));
    assert!(
        receipt_text.contains(&expected_digest),
        "the compat receipt must carry the legacy policy digest: {receipt_text}"
    );

    assert!(
        receipt_text.contains("policy/network-allowlist.toml"),
        "{receipt_text}"
    );
    let emitted = fs::read_to_string(root.join("artifacts/check-receipt.receipt.json"));
    assert_eq!(emitted.as_deref().ok(), Some(receipt_text.as_str()));

    remove_root(&root);
}

fn git_init(root: &std::path::Path) {
    let git_invocations: [&[&str]; 5] = [
        &["init", "-q"],
        &["config", "user.email", "cargo-allow@example.invalid"],
        &["config", "user.name", "cargo-allow test"],
        &["add", "."],
        &["commit", "-m", "compat fixture"],
    ];
    for git_args in git_invocations {
        let output = std::process::Command::new("git")
            .args(git_args)
            .current_dir(root)
            .output()
            .unwrap_or_else(|err| std::panic::panic_any(format!("git {git_args:?}: {err}")));
        assert!(
            output.status.success(),
            "git {git_args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn audit_compat_accepts_uppercase_kind_spellings() {
    // #4589: parse_kind_filter is case-insensitive, and load_compat_world
    // now normalizes the raw kind before dispatch, so `--kind UNSAFE` must
    // behave exactly like `--kind unsafe` instead of failing with a usage
    // error that lists the lowercase spelling as supported.
    let root = unique_root("check-compat-uppercase");
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy dir: {err}")));
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create src dir: {err}")));
    fs::write(
        root.join("policy/network-allowlist.toml"),
        network_policy_fixture(),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write legacy policy: {err}")));
    fs::write(
        root.join("policy/unsafe-allowlist.toml"),
        r#"schema_version = 1
policy = "unsafe-allowlist"
owner = "EffortlessMetrics"
status = "advisory"

[[allow]]
id = "unsafe-read"
path = "src/lib.rs"
family = "unsafe_block"
owner = "runtime"
classification = "reviewed_unsafe_boundary"
reason = "Caller validates pointer before read."
evidence = ["unsafe-review:docs/evidence/unsafe/read.json"]
created = "2026-05-09"
expires = "permanent"
"#,
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write unsafe policy: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "pub fn ok() {}
",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write source: {err}")));

    // `generated` is covered by the compat_selected_policy_path unit
    // tests; its legacy fixture needs a generator row, so it is not
    // duplicated here.
    for kind in ["UNSAFE", "NETWORK"] {
        let output = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
            .arg("audit")
            .arg("--compat")
            .arg("--kind")
            .arg(kind)
            .arg("--root")
            .arg(&root)
            .arg("--artifact-dir")
            .arg(root.join("target/artifacts"))
            .arg("--emit")
            .arg("json")
            .output()
            .unwrap_or_else(|err| std::panic::panic_any(format!("run compat audit {kind}: {err}")));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success(),
            "uppercase/spaced kind {kind} must load like the lowercase spelling: {stderr}"
        );
    }

    remove_root(&root);
}

// Exact #4824 source bytes. README.md is exempt from the legacy inventory,
// so declarations must be reported even when no entry expands to a finding.
const NON_RUST_POLICY: &str = "policy/non-rust-allowlist.toml";
const UNMAPPED_SOURCE: &str = r#"schema_version = 1
policy = "non-rust-allowlist"
owner = "fixture"
status = "advisory"

[[allow]]
id = "fixture-readme"
path = "README.md"
owner = "fixture"
reason = "The fixture grants one exact Markdown path."
language = "markdown"
approval_ticket = "FIXTURE-4824"
"#;

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct NonRustFixture(PathBuf);

impl NonRustFixture {
    fn new(label: &str) -> std::io::Result<Self> {
        let root = Self(unique_root(label));
        fs::create_dir_all(root.0.join("policy"))?;
        fs::write(root.0.join("README.md"), "# Fixture\n")?;
        git_init(&root.0);
        fs::write(root.0.join(NON_RUST_POLICY), UNMAPPED_SOURCE)?;
        Ok(root)
    }

    fn cli(&self, command: &str) -> Command {
        let mut cli = Command::new(env!("CARGO_BIN_EXE_cargo-allow"));
        cli.current_dir(&self.0).arg(command);
        cli
    }
}

impl Drop for NonRustFixture {
    fn drop(&mut self) {
        remove_root(&self.0);
    }
}

fn assert_unmapped_report(text: &str, format: &str, schema: &jsonschema::Validator) -> TestResult {
    assert!(
        !text.contains("FIXTURE-4824"),
        "{format} disclosed a field value"
    );
    assert_eq!(text.matches("approval_ticket").count(), 1);
    assert_eq!(text.matches("language").count(), 1);
    assert_eq!(text.matches("fixture-readme").count(), 2);
    if matches!(format, "json" | "sarif") {
        let mut report: serde_json::Value = serde_json::from_str(text)?;
        let pointer = if format == "json" {
            schema
                .validate(&report)
                .map_err(|error| error.to_string())?;
            "/legacy_compatibility"
        } else {
            "/runs/0/properties/legacy_compatibility"
        };
        assert_eq!(
            report.pointer(pointer),
            Some(&serde_json::json!({
                "affected_entries": 1,
                "unmapped_fields": [
                    {"entry_id": "fixture-readme", "field": "approval_ticket"},
                    {"entry_id": "fixture-readme", "field": "language"}
                ]
            }))
        );
        if format == "json" {
            let row = report
                .pointer_mut("/legacy_compatibility/unmapped_fields/0")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or("missing row")?;
            row.insert("value".into(), serde_json::json!("must be rejected"));
            assert!(!schema.is_valid(&report));
        }
    } else {
        assert!(text.contains("Unmapped legacy fields (1 affected entry)"));
        if format == "markdown" {
            assert!(text.contains(
                "| `fixture-readme` | `approval_ticket` |\n| `fixture-readme` | `language` |"
            ));
        }
    }
    Ok(())
}

#[test]
fn non_rust_compat_reports_unmapped_keys_in_direct_and_emitted_reports() -> TestResult {
    let root = NonRustFixture::new("compat-reports-unmapped")?;
    let schema = jsonschema::validator_for(&serde_json::from_str(include_str!(
        "../../../docs/schemas/report.schema.json"
    ))?)?;
    for command in ["check", "audit"] {
        let dir = root.0.join(format!("{command}-reports"));
        for (format, ext) in [
            ("human", "txt"),
            ("json", "json"),
            ("html", "html"),
            ("markdown", "md"),
            ("sarif", "json"),
        ] {
            let mut cli = root.cli(command);
            cli.args(["--compat", "--kind", "non-rust", "--format", format]);
            if command == "check" {
                cli.args(["--mode", "no-new"]);
            }
            if format == "human" {
                cli.arg("--artifact-dir")
                    .arg(&dir)
                    .args(["--emit", "json,html,markdown,sarif"]);
            }
            let output = cli.output()?;
            assert!(output.status.success(), "{output:?}");
            assert_unmapped_report(&String::from_utf8(output.stdout)?, format, &schema)?;
            if format != "human" {
                let emitted = fs::read_to_string(dir.join(format!("{command}-{format}.{ext}")))?;
                assert_unmapped_report(&emitted, format, &schema)?;
            }
        }
    }
    assert_eq!(
        fs::read(root.0.join(NON_RUST_POLICY))?,
        UNMAPPED_SOURCE.as_bytes()
    );
    assert!(!root.0.join("policy/allow.toml").exists());
    Ok(())
}

#[test]
fn non_rust_compat_preserves_tracked_policy_verdict_and_strict_migrations() -> TestResult {
    let root = NonRustFixture::new("compat-unmapped-tracked")?;
    assert!(
        Command::new("git")
            .current_dir(&root.0)
            .args(["add", NON_RUST_POLICY])
            .status()?
            .success()
    );
    // The tracked policy itself is a new configuration file. Mapping
    // diagnostics must neither suppress nor add to that failure.
    let output = root
        .cli("check")
        .args([
            "--compat", "--kind", "non-rust", "--mode", "no-new", "--format", "markdown",
        ])
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    let report = String::from_utf8(output.stdout)?;
    assert!(report.contains("failed (1 new)") && report.contains(NON_RUST_POLICY));
    assert!(report.contains("Unmapped legacy fields (1 affected entry)"));
    assert_eq!(report.matches("fixture-readme").count(), 2);

    for (flag, source) in [("--from", NON_RUST_POLICY), ("--repo-policy", "policy")] {
        let target = root.0.join(format!("output{flag}.toml"));
        let output = root
            .cli("migrate")
            .args([flag, source, "--out"])
            .arg(&target)
            .output()?;
        assert!(!output.status.success() && !target.exists());
        let error = String::from_utf8(output.stderr)?;
        assert!(
            error.contains("unsupported field")
                && (error.contains("language") || error.contains("approval_ticket")),
            "{error}"
        );
        assert_eq!(
            fs::read(root.0.join(NON_RUST_POLICY))?,
            UNMAPPED_SOURCE.as_bytes()
        );
        assert_eq!(fs::read(root.0.join("README.md"))?, b"# Fixture\n");
    }
    Ok(())
}

#[test]
fn non_rust_compat_counts_source_entries_and_omits_empty_disclosures() -> TestResult {
    let root = NonRustFixture::new("compat-unmapped-count")?;
    fs::create_dir_all(root.0.join("docs"))?;
    fs::write(root.0.join("docs/guide.md"), "# Guide\n")?;
    assert!(
        Command::new("git")
            .current_dir(&root.0)
            .args(["add", "docs/guide.md"])
            .status()?
            .success()
    );
    let second = r#"
[[allow]]
path = "docs/guide.md"
owner = "fixture"
reason = "The guide is part of the fixture."
created = "2026-05-09"
expires = "permanent"
language = { name = "HIDDEN_FIELD_VALUE" }
"#;
    fs::write(
        root.0.join("other.toml"),
        format!("{UNMAPPED_SOURCE}{second}"),
    )?;
    let output = root
        .cli("check")
        .args([
            "--compat",
            "--config",
            "other.toml",
            "--mode",
            "no-new",
            "--format",
            "json",
        ])
        .output()?;
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout)?;
    assert!(!text.contains("HIDDEN_FIELD_VALUE"));
    let report: serde_json::Value = serde_json::from_str(&text)?;
    assert_eq!(
        report.pointer("/legacy_compatibility"),
        Some(&serde_json::json!({
            "affected_entries": 2,
            "unmapped_fields": [
                {"entry_id": "fixture-readme", "field": "approval_ticket"},
                {"entry_id": "fixture-readme", "field": "language"},
                {"entry_id": "legacy-non-rust-0001", "field": "language"}
            ]
        }))
    );

    // Canonical audit ignores the legacy file. An all-mapped compat read
    // likewise preserves the existing report shape.
    let mapped = UNMAPPED_SOURCE
        .split_once("language =")
        .ok_or("missing test key")?
        .0;
    fs::write(root.0.join("mapped.toml"), mapped)?;
    for args in [vec![], vec!["--compat", "--config", "mapped.toml"]] {
        let output = root
            .cli("audit")
            .args(args)
            .args(["--format", "json"])
            .output()?;
        assert!(output.status.success(), "{output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        assert!(report.get("legacy_compatibility").is_none());
    }
    Ok(())
}

#[test]
fn compat_reports_preserve_files_selected_outside_the_git_inventory() -> TestResult {
    let root = NonRustFixture::new("compat-direct-inputs")?;
    fs::create_dir_all(root.0.join(".github/workflows"))?;
    fs::write(
        root.0.join("policy/allow.toml"),
        "policy = \"cargo-allow\"\n",
    )?;
    for (kind, input, contents) in [
        (
            "generated",
            ".gitattributes",
            "report.rs linguist-generated=true\n",
        ),
        ("workflow", ".github/workflows/build.yml", "name: build\n"),
        ("workflow", ".github/workflows/test.yaml", "name: test\n"),
    ] {
        let policy = root.0.join(format!("policy/{kind}-allowlist.toml"));
        let entry = if kind == "generated" {
            "[[allow]]\nid = \"generated-fixture\"\npath = \"report.rs\"\ngenerator = \"cargo xtask\"\nregenerate_command = \"cargo xtask\"\n".to_string()
        } else {
            format!(
                "[[entry]]\npath = \"{input}\"\npermissions = [\"contents:read\"]\nsecrets_used = []\nexternal_actions = []\n"
            )
        };
        fs::write(
            &policy,
            format!(
                "schema_version = 1\npolicy = \"{kind}-allowlist\"\nowner = \"fixture\"\nstatus = \"advisory\"\n\n{entry}owner = \"team\"\nreason = \"Fixture entry\"\ncreated = \"2026-05-09\"\nexpires = \"permanent\"\n"
            ),
        )?;
        let path = root.0.join(input);
        fs::write(&path, contents)?;
        let canonical = root.cli("check").args(["--receipt", input]).output()?;
        assert!(!canonical.status.success());
        assert!(String::from_utf8_lossy(&canonical.stderr).contains("may not overwrite"));
        assert_eq!(fs::read_to_string(&path)?, contents);
        let control = root
            .cli("check")
            .args([
                "--compat",
                "--kind",
                kind,
                "--mode",
                "no-new",
                "--receipt",
                "target/control.json",
            ])
            .output()?;
        let receipt: serde_json::Value =
            serde_json::from_slice(&fs::read(root.0.join("target/control.json"))?)?;
        assert!(
            matches!(
                receipt.get("status").and_then(serde_json::Value::as_str),
                Some("passed" | "failed")
            ),
            "{control:?}"
        );
        fs::remove_file(root.0.join("target/control.json"))?;
        let upper = kind.to_ascii_uppercase();
        for spelling in [kind, upper.as_str()] {
            for flag in ["--receipt", "--output"] {
                let result = root
                    .cli("check")
                    .args(["--compat", "--kind", spelling, flag, input])
                    .output()?;
                assert!(!result.status.success(), "{result:?}");
                assert!(
                    String::from_utf8_lossy(&result.stderr).contains("may not overwrite"),
                    "{result:?}"
                );
                assert_eq!(fs::read_to_string(&path)?, contents);
            }
        }
        // A malformed policy must not redirect an error receipt into
        // the same adapter input.
        fs::write(&policy, "invalid = [")?;
        let failed = root
            .cli("check")
            .args(["--compat", "--kind", kind, "--receipt", input])
            .output()?;
        assert!(!failed.status.success());
        assert_eq!(fs::read_to_string(&path)?, contents);
    }
    Ok(())
}

#[test]
fn compat_summary_replays_legacy_check_from_another_cwd() -> TestResult {
    let root = NonRustFixture::new("compat-replay")?;
    let caller = NonRustFixture::new("compat-replay-caller")?;
    let replay = NonRustFixture::new("compat-replay-other")?;
    let mapped = UNMAPPED_SOURCE
        .split_once("language =")
        .ok_or("missing test key")?
        .0;
    fs::write(caller.0.join("mapped policy.toml"), mapped)?;
    fs::write(
        root.0.join("policy/allow.toml"),
        "policy = \"cargo-allow\"\n",
    )?;
    for explicit in [true, false] {
        let summary = root.0.join(format!("audit-{explicit}.json"));
        let mut audit = caller.cli("audit");
        audit
            .arg("--root")
            .arg(&root.0)
            .arg("--compat")
            .arg("--command-summary-output")
            .arg(&summary);
        let policy = if explicit {
            audit.args(["--kind", "non-rust", "--config", "mapped policy.toml"]);
            mapped
        } else {
            UNMAPPED_SOURCE
        };
        let report = audit.output()?;
        assert!(report.status.success(), "{report:?}");
        let summary: serde_json::Value = serde_json::from_slice(&fs::read(summary)?)?;
        assert!(summary.get("primary_action").is_none(), "{summary}");
        let args: Vec<String> = serde_json::from_value(
            summary
                .pointer("/next_proof/args")
                .ok_or("missing legacy gate")?
                .clone(),
        )?;
        assert!(args.iter().any(|a| a == "--compat"));
        assert!(args.windows(2).any(|pair| pair == ["--kind", "non-rust"]));
        let receipt = root.0.join(format!("receipt-{explicit}.json"));
        let check = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
            .current_dir(&replay.0)
            .args(&args)
            .arg("--receipt")
            .arg(&receipt)
            .output()?;
        assert!(check.status.success(), "{args:?} {check:?}");
        assert!(
            fs::read_to_string(receipt)?.contains(&allow_core::sha256_v1_bytes(policy.as_bytes()))
        );
    }
    Ok(())
}

#[test]
fn migrated_worklist_rechecks_canonical_policy_exception() -> TestResult {
    let root = NonRustFixture::new("compat-migrated-query")?;
    let legacy = root.0.join("legacy");
    fs::create_dir_all(&legacy)?;
    fs::write(
        legacy.join("network-allowlist.toml"),
        network_policy_fixture(),
    )?;
    let summary = root.0.join("legacy-summary.json");
    let audit = root
        .cli("audit")
        .args([
            "--compat",
            "--kind",
            "network",
            "--config",
            "legacy/network-allowlist.toml",
        ])
        .arg("--command-summary-output")
        .arg(&summary)
        .output()?;
    assert!(audit.status.success(), "{audit:?}");
    let summary: serde_json::Value = serde_json::from_slice(&fs::read(summary)?)?;
    // Neither doctor nor worklist accepts this legacy adapter.
    assert!(summary.get("primary_action").is_none(), "{summary}");

    let migrate = root
        .cli("migrate")
        .arg("--repo-policy")
        .arg(&legacy)
        .arg("--out")
        .arg(root.0.join("migrated.toml"))
        .output()?;
    assert!(migrate.status.success(), "{migrate:?}");
    let report = root
        .cli("worklist")
        .args(["--config", "migrated.toml", "--format", "json"])
        .output()?;
    assert!(report.status.success(), "{report:?}");
    let worklist: serde_json::Value = serde_json::from_slice(&report.stdout)?;
    let items = worklist
        .get("work_items")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing work items")?;
    let kind = items
        .iter()
        .filter(|item| {
            item.get("family").and_then(serde_json::Value::as_str) == Some("network_destination")
        })
        .filter_map(|item| {
            item.get("proof_commands")
                .and_then(serde_json::Value::as_array)
        })
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .find_map(|command| command.strip_prefix("cargo-allow check --kind "))
        .and_then(|args| args.split_ascii_whitespace().next())
        .ok_or("missing migrated gate")?;
    // Exercise the kind guard and the real companion collector, not just Clap.
    let check = root
        .cli("check")
        .args([
            "--kind",
            kind,
            "--mode",
            "no-new",
            "--config",
            "migrated.toml",
            "--format",
            "json",
        ])
        .output()?;
    assert!(check.status.success(), "{kind}: {check:?}");
    let detail: serde_json::Value = serde_json::from_slice(&check.stdout)?;
    assert_eq!(
        detail.pointer("/summary/findings"),
        Some(&serde_json::json!(1))
    );
    Ok(())
}
