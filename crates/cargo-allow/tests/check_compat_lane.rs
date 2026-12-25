#[path = "support/fixture_dir.rs"]
mod fixture_dir;
#[path = "support/isolated_command.rs"]
mod isolated_command;
#[path = "support/writer_checks.rs"]
mod writer_checks;

use std::fs;
use std::path::{Path, PathBuf};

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
fn check_compat_binds_legacy_policy_digest_and_guards_the_selected_policy() -> TestResult {
    // #4590/#4593: the compat world's inventory facts never carried a policy
    // digest, so `check --compat --emit` always failed the artifact-set
    // identity gate and `check --compat --receipt` dropped policy-byte
    // provenance; #4591: with no canonical policy the collision guard
    // no-opped and artifact files landed beside the live legacy ledger.
    let root = write_compat_fixture("check-compat-digest-guard");
    git_init(&root);

    // Digest + guard: the emit succeeds with the legacy policy's own digest
    // bound, and the collision guard protects the legacy file itself.
    let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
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
    let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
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

    writer_checks::require(
        receipt_text.contains("policy/network-allowlist.toml"),
        &receipt_text,
    )?;
    let emitted = fs::read_to_string(root.join("artifacts/check-receipt.receipt.json"));
    writer_checks::equal(
        &emitted.as_deref().ok(),
        &Some(receipt_text.as_str()),
        "direct and emitted compatibility receipts",
    )?;

    remove_root(&root);
    Ok(())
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
        let output = isolated_command::isolated("git")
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
fn compat_audit_follow_up_keeps_the_legacy_kind_and_path() -> TestResult {
    let root = fixture_dir::FixtureDir(write_compat_fixture("compat-audit-follow-up"));
    let root = root.0.as_path();
    let config = "policy/custom.toml";
    fs::write(
        root.join(config),
        r#"schema_version = 1
policy = "unsafe-allowlist"
owner = "team"
status = "advisory"
allow = []
"#,
    )?;
    git_init(root);
    let sidecar = root.join("summary.json");
    let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(root)
        .args(["audit", "--compat", "--kind", "unsafe", "--config", config])
        .arg("--root")
        .arg(root)
        .arg("--command-summary-output")
        .arg(&sidecar)
        .output()?;
    writer_checks::require(output.status.success(), format_args!("{output:?}"))?;
    let summary: serde_json::Value = serde_json::from_slice(&fs::read(&sidecar)?)?;
    let argv = summary
        .pointer("/next_proof/args")
        .and_then(serde_json::Value::as_array)
        .ok_or("missing legacy check command")?
        .iter()
        .map(|arg| arg.as_str().ok_or("non-string argument"))
        .collect::<Result<Vec<_>, _>>()?;
    writer_checks::equal(&argv.first(), &Some(&"check"), "compat follow-up verb")?;
    writer_checks::require(
        argv.contains(&"--compat") && argv.windows(2).any(|args| args == ["--kind", "unsafe"]),
        format_args!("legacy selection lost from {argv:?}"),
    )?;
    // A compatibility override is relative to the caller's working directory.
    let replay_policy = argv
        .windows(2)
        .find(|args| args.first() == Some(&"--config"))
        .and_then(|args| args.last())
        .ok_or("missing compat path")?;
    writer_checks::equal(
        &fs::canonicalize(replay_policy)?,
        &fs::canonicalize(root.join(config))?,
        "legacy check should read the policy selected by audit",
    )?;
    let replay = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .args(&argv)
        .output()?;
    writer_checks::require(replay.status.success(), format_args!("{replay:?}"))?;
    Ok(())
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
        let output = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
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

    fn cli(&self, command: &str) -> std::process::Command {
        let mut cli = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"));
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
    writer_checks::require(
        !text.contains("FIXTURE-4824"),
        format_args!("{format} disclosed a field value"),
    )?;
    writer_checks::equal(
        &text.matches("approval_ticket").count(),
        &1,
        "occurrences of approval_ticket",
    )?;
    writer_checks::equal(
        &text.matches("language").count(),
        &1,
        "occurrences of language",
    )?;
    writer_checks::equal(
        &text.matches("fixture-readme").count(),
        &2,
        "occurrences of fixture-readme",
    )?;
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
        writer_checks::equal(
            &report.pointer(pointer),
            &Some(&serde_json::json!({
                "affected_entries": 1,
                "unmapped_fields": [
                    {"entry_id": "fixture-readme", "field": "approval_ticket"},
                    {"entry_id": "fixture-readme", "field": "language"}
                ]
            })),
            "unmapped legacy fields",
        )?;
        if format == "json" {
            let row = report
                .pointer_mut("/legacy_compatibility/unmapped_fields/0")
                .and_then(serde_json::Value::as_object_mut)
                .ok_or("missing row")?;
            row.insert("value".into(), serde_json::json!("must be rejected"));
            writer_checks::require(
                !schema.is_valid(&report),
                "schema accepted a malformed legacy disclosure",
            )?;
        }
    } else {
        writer_checks::require(
            text.contains("Unmapped legacy fields (1 affected entry)"),
            "missing unmapped field count",
        )?;
        if format == "markdown" {
            writer_checks::require(
                text.contains(
                    "| `fixture-readme` | `approval_ticket` |\n| `fixture-readme` | `language` |",
                ),
                "expected one Markdown row for each omitted field",
            )?;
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
            writer_checks::require(output.status.success(), format_args!("{output:?}"))?;
            assert_unmapped_report(&String::from_utf8(output.stdout)?, format, &schema)?;
            if format != "human" {
                let emitted = fs::read_to_string(dir.join(format!("{command}-{format}.{ext}")))?;
                assert_unmapped_report(&emitted, format, &schema)?;
            }
        }
    }
    writer_checks::equal(
        &fs::read(root.0.join(NON_RUST_POLICY))?,
        &UNMAPPED_SOURCE.as_bytes(),
        "contents of NON_RUST_POLICY",
    )?;
    writer_checks::require(
        !root.0.join("policy/allow.toml").exists(),
        "unexpected policy/allow.toml in root checkout",
    )?;
    Ok(())
}

#[test]
fn non_rust_compat_preserves_tracked_policy_verdict_and_strict_migrations() -> TestResult {
    let root = NonRustFixture::new("compat-unmapped-tracked")?;
    writer_checks::require(
        isolated_command::isolated("git")
            .current_dir(&root.0)
            .args(["add", NON_RUST_POLICY])
            .status()?
            .success(),
        "failed to stage fixture files",
    )?;
    // The tracked policy itself is a new configuration file. Mapping
    // diagnostics must neither suppress nor add to that failure.
    let output = root
        .cli("check")
        .args([
            "--compat", "--kind", "non-rust", "--mode", "no-new", "--format", "markdown",
        ])
        .output()?;
    writer_checks::equal(&output.status.code(), &Some(1), "CLI exit status")?;
    let report = String::from_utf8(output.stdout)?;
    writer_checks::require(
        report.contains("failed (1 new)") && report.contains(NON_RUST_POLICY),
        "missing failure or selected legacy policy in the report",
    )?;
    writer_checks::require(
        report.contains("Unmapped legacy fields (1 affected entry)"),
        "missing unmapped field count",
    )?;
    writer_checks::equal(
        &report.matches("fixture-readme").count(),
        &2,
        "occurrences of fixture-readme",
    )?;

    for (flag, source) in [("--from", NON_RUST_POLICY), ("--repo-policy", "policy")] {
        let target = root.0.join(format!("output{flag}.toml"));
        let output = root
            .cli("migrate")
            .args([flag, source, "--out"])
            .arg(&target)
            .output()?;
        writer_checks::require(
            !output.status.success() && !target.exists(),
            "strict migration must refuse unmapped fields without writing a candidate",
        )?;
        let error = String::from_utf8(output.stderr)?;
        writer_checks::require(
            error.contains("unsupported field")
                && (error.contains("language") || error.contains("approval_ticket")),
            format_args!("{error}"),
        )?;
        writer_checks::equal(
            &fs::read(root.0.join(NON_RUST_POLICY))?,
            &UNMAPPED_SOURCE.as_bytes(),
            "contents of NON_RUST_POLICY",
        )?;
        writer_checks::equal(
            &fs::read(root.0.join("README.md"))?,
            &b"# Fixture\n",
            "contents of README.md",
        )?;
    }
    Ok(())
}

#[test]
fn non_rust_compat_counts_source_entries_and_omits_empty_disclosures() -> TestResult {
    let root = NonRustFixture::new("compat-unmapped-count")?;
    fs::create_dir_all(root.0.join("docs"))?;
    fs::write(root.0.join("docs/guide.md"), "# Guide\n")?;
    writer_checks::require(
        isolated_command::isolated("git")
            .current_dir(&root.0)
            .args(["add", "docs/guide.md"])
            .status()?
            .success(),
        "failed to stage fixture files",
    )?;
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
    writer_checks::require(output.status.success(), format_args!("{output:?}"))?;
    let text = String::from_utf8(output.stdout)?;
    writer_checks::require(
        !text.contains("HIDDEN_FIELD_VALUE"),
        "legacy report disclosed a field value",
    )?;
    let report: serde_json::Value = serde_json::from_str(&text)?;
    writer_checks::equal(
        &report.pointer("/legacy_compatibility"),
        &Some(&serde_json::json!({
            "affected_entries": 2,
            "unmapped_fields": [
                {"entry_id": "fixture-readme", "field": "approval_ticket"},
                {"entry_id": "fixture-readme", "field": "language"},
                {"entry_id": "legacy-non-rust-0001", "field": "language"}
            ]
        })),
        "report /legacy_compatibility",
    )?;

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
        writer_checks::require(output.status.success(), format_args!("{output:?}"))?;
        let report: serde_json::Value = serde_json::from_slice(&output.stdout)?;
        writer_checks::require(
            report.get("legacy_compatibility").is_none(),
            "unexpected disclosure in a report without unmapped keys",
        )?;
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
        writer_checks::require(
            !canonical.status.success(),
            format_args!("expected failure from {canonical:?}"),
        )?;
        writer_checks::require(
            String::from_utf8_lossy(&canonical.stderr).contains("may not overwrite"),
            "missing protected-input diagnostic",
        )?;
        writer_checks::equal(
            &fs::read_to_string(&path)?,
            &contents,
            format_args!("contents at {path:?}"),
        )?;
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
        writer_checks::require(
            matches!(
                receipt.get("status").and_then(serde_json::Value::as_str),
                Some("passed" | "failed")
            ),
            format_args!("{control:?}"),
        )?;
        fs::remove_file(root.0.join("target/control.json"))?;
        let upper = kind.to_ascii_uppercase();
        for spelling in [kind, upper.as_str()] {
            for flag in ["--receipt", "--output"] {
                let result = root
                    .cli("check")
                    .args(["--compat", "--kind", spelling, flag, input])
                    .output()?;
                writer_checks::require(!result.status.success(), format_args!("{result:?}"))?;
                writer_checks::require(
                    String::from_utf8_lossy(&result.stderr).contains("may not overwrite"),
                    format_args!("{result:?}"),
                )?;
                writer_checks::equal(
                    &fs::read_to_string(&path)?,
                    &contents,
                    format_args!("contents at {path:?}"),
                )?;
            }
        }
        // A malformed policy must not redirect an error receipt into
        // the same adapter input.
        fs::write(&policy, "invalid = [")?;
        let failed = root
            .cli("check")
            .args(["--compat", "--kind", kind, "--receipt", input])
            .output()?;
        writer_checks::require(
            !failed.status.success(),
            format_args!("expected failure from {failed:?}"),
        )?;
        writer_checks::equal(
            &fs::read_to_string(&path)?,
            &contents,
            format_args!("contents at {path:?}"),
        )?;
    }
    Ok(())
}

fn migration_cli(root: &Path, command: &str) -> std::process::Command {
    let mut cli = isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"));
    cli.current_dir(root).arg(command);
    cli
}

#[test]
fn missing_compat_policy_identifies_the_required_input() -> TestResult {
    let root = fixture_dir::FixtureDir(write_compat_fixture("missing-compat-policy"));
    fs::remove_file(root.0.join("policy/network-allowlist.toml"))?;
    git_init(&root.0);
    for command in ["check", "audit"] {
        for lane in allow_policy_legacy::all_legacy_lane_descriptors() {
            for selected in [None, Some("custom.toml")] {
                let mut cmd = migration_cli(&root.0, command);
                cmd.args([
                    "--compat",
                    "--kind",
                    lane.compat_kind_id(),
                    "--format",
                    "json",
                ]);
                if let Some(path) = selected {
                    cmd.args(["--config", path]);
                }
                let output = cmd.output()?;
                let error = String::from_utf8(output.stderr)?;
                writer_checks::equal(&output.status.code(), &Some(1), &error)?;
                writer_checks::require(
                    error.contains("E0003_INVALID_POLICY")
                        && error.contains(selected.unwrap_or(lane.legacy_filename))
                        && error.contains("Next: ")
                        && error.contains("legacy policy file"),
                    format!("{command} {} {selected:?}: {error}", lane.compat_kind_id()),
                )?;
            }
        }
    }
    Ok(())
}

#[test]
fn compat_rejects_directories_and_non_text_inputs_with_a_repair() -> TestResult {
    let root = fixture_dir::FixtureDir(write_compat_fixture("invalid-compat-input"));
    git_init(&root.0);
    fs::write(root.0.join("invalid.toml"), [0xff])?;
    for command in ["check", "audit"] {
        for (path, hint) in [("policy", "regular file"), ("invalid.toml", "UTF-8")] {
            let output = migration_cli(&root.0, command)
                .args(["--compat", "--kind", "workflow", "--config", path])
                .output()?;
            let error = String::from_utf8(output.stderr)?;
            writer_checks::require(
                output.status.code() == Some(1)
                    && error.contains("E0003_INVALID_POLICY")
                    && error.contains(path)
                    && error.contains(hint)
                    && error.contains("Next: "),
                error,
            )?;
        }
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn policy_readers_never_wait_for_a_writer_to_supply_a_policy() -> TestResult {
    use std::os::unix::fs::symlink;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let root = fixture_dir::FixtureDir(write_compat_fixture("compat-policy-pipe"));
    git_init(&root.0);
    let create = isolated_command::isolated("mkfifo")
        .current_dir(&root.0)
        .arg("unused.pipe")
        .output()?;
    writer_checks::require(
        create.status.success(),
        String::from_utf8_lossy(&create.stderr),
    )?;
    symlink("unused.pipe", root.0.join("linked.toml"))?;
    symlink("policy/network-allowlist.toml", root.0.join("valid.toml"))?;
    for path in ["unused.pipe", "linked.toml"] {
        for (command, compatibility) in [
            ("check", true),
            ("audit", true),
            ("migrate", false),
            ("check", false),
            ("audit", false),
            ("list", false),
            ("doctor", false),
        ] {
            let mut cli = migration_cli(&root.0, command);
            if command == "migrate" {
                cli.args(["--from", path, "--out", "candidate.toml"]);
            } else if compatibility {
                cli.args(["--compat", "--kind", "network", "--config", path]);
            } else {
                cli.args(["--config", path]);
                if command == "doctor" {
                    cli.arg("--require-clean");
                }
            }
            let mut child = cli.stdout(Stdio::null()).stderr(Stdio::piped()).spawn()?;
            let start = Instant::now();
            while child.try_wait()?.is_none() {
                if start.elapsed() > Duration::from_secs(5) {
                    let _ = child.kill();
                    child.wait()?;
                    return Err(format!("{command} blocked opening {path}").into());
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            let output = child.wait_with_output()?;
            let error = String::from_utf8(output.stderr)?;
            let expected = if compatibility || command == "migrate" {
                error.contains("E0003_INVALID_POLICY") && error.contains("regular file")
            } else if command == "doctor" {
                error.contains("E0003_INVALID_POLICY") && error.contains("policy config")
            } else {
                error.contains("E0002_INVALID_CONFIG")
                    && error.contains("regular file")
                    && error.contains("--config")
            };
            writer_checks::require(
                output.status.code() == Some(1)
                    && expected
                    && !root.0.join("candidate.toml").exists(),
                format!("{command} {path} compat={compatibility}: {error}"),
            )?;
        }
    }
    let output = migration_cli(&root.0, "audit")
        .args([
            "--compat",
            "--kind",
            "network",
            "--config",
            "valid.toml",
            "--format",
            "json",
        ])
        .output()?;
    writer_checks::require(
        output.status.success(),
        String::from_utf8_lossy(&output.stderr),
    )?;
    Ok(())
}

#[test]
fn strict_bare_add_refuses_preview_and_update_without_inventing_a_ledger_id() -> TestResult {
    let root = fixture_dir::FixtureDir(write_compat_fixture("strict-bare-allow"));
    fs::write(
        root.0.join("src/lib.rs"),
        "#[allow(dead_code)]\nfn unused() {}\n",
    )?;
    git_init(&root.0);
    let init = migration_cli(&root.0, "init").arg("--strict").output()?;
    writer_checks::require(init.status.success(), String::from_utf8(init.stderr)?)?;
    let ledger = root.0.join("policy/allow.toml");
    let before = fs::read(&ledger)?;
    let selection = [
        "--kind",
        "lint-exception",
        "--path",
        "src/lib.rs",
        "--line",
        "1",
    ];
    let inputs = ["--config", "policy/allow.toml", "--include-untracked"];
    let plan = migration_cli(&root.0, "why")
        .args(inputs)
        .args(selection)
        .args(["--plan", "target/plan.json"])
        .output()?;
    writer_checks::require(plan.status.success(), String::from_utf8(plan.stderr)?)?;
    for (selector, flags) in [
        (selection.as_slice(), &[] as &[&str]),
        (&selection, &["--dry-run"]),
        (&selection, &["--update"]),
        (&selection, &["--write", "candidate.toml"]),
        (&["--from-plan", "target/plan.json"], &["--update"]),
    ] {
        let output = migration_cli(&root.0, "add")
            .args(inputs)
            .args(selector)
            .args([
                "--owner",
                "core",
                "--reason",
                "Deliberately unused in this fixture.",
                "--evidence",
                "test:fixture",
            ])
            .args(flags)
            .output()?;
        let error = String::from_utf8(output.stderr)?;
        writer_checks::equal(&output.status.code(), &Some(1), &error)?;
        writer_checks::require(
            error.contains("E0003_INVALID_POLICY")
                && error.contains("requirements.allow_bare_allow_attributes = false")
                && error.contains("Next: ")
                && error.contains("#[expect")
                && error.contains("--config")
                && error.contains("allow.toml")
                && error.contains("--include-untracked")
                && error.contains("--root")
                && !error.contains("candidate.toml")
                && !error.contains("allow-000")
                && !error.contains("repair the policy entry"),
            error,
        )?;
        writer_checks::equal(
            &fs::read(&ledger)?,
            &before,
            "refused entry changed the ledger",
        )?;
        writer_checks::require(
            !root.0.join("candidate.toml").exists() && !ledger.with_extension("toml.bak").exists(),
            "refusal persisted a candidate or backup",
        )?;
    }
    Ok(())
}

#[test]
fn repeated_migration_preserves_both_outputs_and_suggests_fresh_paths() -> TestResult {
    let root = fixture_dir::FixtureDir(write_compat_fixture("existing-migration-candidate"));
    git_init(&root.0);
    let candidate = root.0.join("candidate.toml");
    let summary = root.0.join("summary.json");
    let migrate = || {
        migration_cli(&root.0, "migrate")
            .args([
                "--from",
                "policy/network-allowlist.toml",
                "--out",
                "candidate.toml",
                "--summary-format",
                "json",
                "--summary-output",
                "summary.json",
            ])
            .output()
    };
    let created = migrate()?;
    writer_checks::require(created.status.success(), String::from_utf8(created.stderr)?)?;
    let original = [fs::read(&candidate)?, fs::read(&summary)?];
    let output = migrate()?;
    let error = String::from_utf8(output.stderr)?;
    writer_checks::equal(&output.status.code(), &Some(1), &error)?;
    writer_checks::require(
        error.contains("E0007_ARTIFACT")
            && error.contains("candidate.toml")
            && error.contains("already exists")
            && error.contains("Next: ")
            && error.contains("--out")
            && error.contains("--summary-output")
            && !error.contains("writable")
            && !error.contains("--force"),
        error,
    )?;
    writer_checks::equal(
        &[fs::read(&candidate)?, fs::read(&summary)?],
        &original,
        "migration replaced the previous output",
    )?;
    writer_checks::require(
        !candidate.with_extension("toml.bak").exists(),
        "migration created a backup",
    )?;
    Ok(())
}
