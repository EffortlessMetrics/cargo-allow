use super::{PruneArgs, cmd_prune};
use crate::{HumanJsonFormat, RootArgs};
use allow_core::{
    AllowConfig, AllowEntry, CargoAllowErrorKind, FindingKind, LastSeen, Lifecycle, Selector,
};
use allow_policy::{load_policy, render_policy};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

type TestResult = Result<(), Box<dyn std::error::Error>>;
static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(0);

struct Fixture {
    root: PathBuf,
    policy: PathBuf,
    output: PathBuf,
}

impl Fixture {
    fn args(&self, id: Option<&str>, write: bool) -> PruneArgs {
        PruneArgs {
            root: RootArgs {
                root: Some(self.root.clone()),
            },
            config: Some(self.policy.clone()),
            stale: true,
            allow_id: id.map(str::to_owned),
            dry_run: !write,
            write,
            include_untracked: false,
            format: HumanJsonFormat::Json,
            output: Some(self.output.clone()),
        }
    }

    fn artifact(&self) -> Result<Value, Box<dyn std::error::Error>> {
        Ok(serde_json::from_slice(&fs::read(&self.output)?)?)
    }

    fn command_scope(
        &self,
        include_untracked: bool,
    ) -> crate::core_command_summary::CommandScope<'_> {
        crate::core_command_summary::CommandScope {
            root: &self.root,
            config: Some(std::path::Path::new("policy/allow.toml")),
            include_untracked,
        }
    }

    fn apply_action(&self, args: &[String]) -> TestResult {
        use clap::Parser;
        let argv = std::iter::once("cargo-allow").chain(args.iter().map(String::as_str));
        let parsed = crate::CargoAllowCli::try_parse_from(argv)?;
        let Some(crate::CargoAllowCommand::Prune(args)) = parsed.command else {
            return Err("summary action did not parse as prune".into());
        };
        // Replay only the suggested argv. Check the checkout before any write.
        let root = args
            .root
            .root
            .as_deref()
            .ok_or("prune action lost --root")?;
        require(
            root.is_absolute() && root.canonicalize()? == self.root.canonicalize()?,
            "prune action must select the fixture checkout from any working directory",
        )?;
        cmd_prune(&args)?;
        Ok(())
    }
}

fn require(condition: bool, message: &str) -> TestResult {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

fn with_fixture(test: impl FnOnce(&Fixture) -> TestResult) -> TestResult {
    let parent = std::env::temp_dir().canonicalize()?;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let root = parent.join(format!(
        "cargo-allow-prune-selection-{}-{stamp}-{}",
        std::process::id(),
        NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root)?;
    let result = (|| {
        fs::create_dir(root.join("policy"))?;
        fs::create_dir(root.join("docs"))?;
        fs::create_dir(root.join("target"))?;
        fs::write(root.join("docs/live.md"), "# retained live document\n")?;
        let fixture = Fixture {
            policy: root.join("policy/allow.toml"),
            output: root.join("target/prune.json"),
            root: root.clone(),
        };
        let mut config = AllowConfig::empty();
        for (id, path) in [
            ("allow-stale-a", "docs/missing-a.md"),
            ("allow-stale-b", "docs/missing-b.md"),
            ("allow-live", "docs/live.md"),
        ] {
            config.allow.push(AllowEntry {
                id: id.to_owned(),
                kind: FindingKind::NonRustFile,
                family: Some("documentation".to_owned()),
                path: Some(path.into()),
                glob: None,
                owner: format!("owner/{id}"),
                classification: "reviewed_exception".to_owned(),
                reason: format!("retained judgment for {id}"),
                evidence: Vec::new(),
                links: Vec::new(),
                occurrence_limit: Some(1),
                lifecycle: Lifecycle {
                    review_after: Some("2027-01-01".to_owned()),
                    ..Lifecycle::empty()
                },
                selector: Selector {
                    ast_kind: Some("tracked_file".to_owned()),
                    ..Selector::default()
                },
                last_seen: None,
            });
        }
        fs::write(&fixture.policy, render_policy(&config))?;
        test(&fixture)
    })();
    require(
        root.canonicalize()?.starts_with(&parent),
        "fixture escaped its temporary parent",
    )?;
    let cleanup = fs::remove_dir_all(&root);
    result?;
    cleanup?;
    Ok(())
}

fn require_candidates(artifact: &Value, ids: &[&str]) -> TestResult {
    require(
        artifact
            .pointer("/summary/stale_entries")
            .and_then(Value::as_u64)
            == Some(ids.len() as u64),
        "summary must count only selected candidates",
    )?;
    let entries = artifact
        .get("stale_entries")
        .and_then(Value::as_array)
        .ok_or("missing stale entries")?;
    let actual = entries
        .iter()
        .map(|entry| entry.get("id").and_then(Value::as_str))
        .collect::<Vec<_>>();
    require(
        actual == ids.iter().copied().map(Some).collect::<Vec<_>>(),
        "preview candidate IDs differ",
    )?;
    require(
        artifact.pointer("/mutation_receipt/changed_allow_ids") == Some(&json!(ids)),
        "receipt must name exactly the selected candidates",
    )?;
    for field in ["before_fingerprints", "after_fingerprints"] {
        require(
            artifact
                .pointer(&format!("/mutation_receipt/{field}"))
                .and_then(Value::as_array)
                .map(Vec::len)
                == Some(ids.len()),
            "receipt fingerprint denominator differs from selection",
        )?;
    }
    require(
        artifact
            .get("removed_toml_blocks")
            .and_then(Value::as_array)
            .map(Vec::len)
            == Some(ids.len()),
        "TOML removal denominator differs from selection",
    )
}

#[test]
fn prune_byte_splice_rejects_changed_preimage_without_touching_policy() -> TestResult {
    with_fixture(|fixture| {
        let before = fs::read(&fixture.policy)?;
        let digest = allow_core::sha256_v1_bytes(&before);
        let mut edited = b"# concurrent ledger edit\r\n".to_vec();
        edited.extend_from_slice(&before);
        fs::write(&fixture.policy, &edited)?;
        let error =
            super::prune_policy::prune_bound_policy(&fixture.policy, &digest, &["allow-stale-a"])
                .expect_err("changed preimage must refuse");
        require(
            error.kind() == CargoAllowErrorKind::Usage,
            "wrong error kind",
        )?;
        require(
            fs::read(&fixture.policy)? == edited,
            "preimage refusal changed policy",
        )?;
        require(
            !fixture.output.exists(),
            "preimage refusal emitted a receipt",
        )
    })
}

#[test]
fn prune_selection_preview_limits_json_human_and_receipt() -> TestResult {
    with_fixture(|fixture| {
        let before = fs::read(&fixture.policy)?;
        let config = load_policy(&fixture.policy)?;
        let selected = config
            .allow
            .iter()
            .find(|entry| entry.id == "allow-stale-a")
            .ok_or("missing selected fixture entry")?;
        let fingerprint = allow_core::allow_entry_content_fingerprint(selected);
        cmd_prune(&fixture.args(Some("allow-stale-a"), false))?;
        let artifact = fixture.artifact()?;
        require_candidates(&artifact, &["allow-stale-a"])?;
        require(
            artifact.pointer("/mutation_receipt/before_fingerprints")
                == Some(&json!([fingerprint])),
            "wrong selected fingerprint",
        )?;
        require(
            artifact.pointer("/mutation_receipt/after_fingerprints") == Some(&json!([null])),
            "prune receipt should remove the selected fingerprint",
        )?;
        let block = artifact
            .pointer("/removed_toml_blocks/0")
            .and_then(Value::as_str)
            .ok_or("missing removal block")?;
        require(
            block.contains("id = \"allow-stale-a\"") && !block.contains("allow-stale-b"),
            "wrong TOML removal block",
        )?;
        let mut args = fixture.args(Some("allow-stale-a"), false);
        args.format = HumanJsonFormat::Human;
        args.dry_run = false; // The default preview must preserve selection too.
        cmd_prune(&args)?;
        let human = fs::read_to_string(&fixture.output)?;
        require(
            human.contains("allow-stale-a")
                && !human.contains("allow-stale-b")
                && !human.contains("allow-live"),
            "human preview widened selection",
        )?;
        require(
            fs::read(&fixture.policy)? == before,
            "preview changed policy",
        )
    })
}

#[test]
fn prune_selection_summary_apply_command_retains_selected_id() -> TestResult {
    use crate::core_command_summary::{PruneSummaryFactsV1, core_command_summary_from_prune};
    with_fixture(|fixture| {
        let summary = core_command_summary_from_prune(PruneSummaryFactsV1 {
            repository_identity: "local-repository:test".to_owned(),
            portable_identity: "worktree:prune:policy/allow.toml:1".to_owned(),
            selection: fixture.command_scope(false),
            policy_path: "policy/allow.toml".to_owned(),
            candidate_count: 1,
            allow_id: Some("allow-stale-a".to_owned()),
            write_requested: false,
            dry_run: true,
            completeness: effortless_repo_protocol::CompletenessV1::Complete,
        })?;
        let action = summary.primary_action.ok_or("missing apply command")?;
        let expected = vec![
            "prune".to_owned(),
            "--stale".to_owned(),
            "--allow-id=allow-stale-a".to_owned(),
            "--write".to_owned(),
            "--config".to_owned(),
            "policy/allow.toml".to_owned(),
            // The suggested command names its root so it runs from any cwd (#4393).
            "--root".to_owned(),
            allow_report::source_tree_path_text(&fixture.root),
        ];
        require(
            action.args == expected,
            &format!(
                "expected selected prune action {expected:?}, got {:?}",
                action.args
            ),
        )?;
        let mut unselected = load_policy(&fixture.policy)?;
        unselected.allow.retain(|entry| entry.id != "allow-stale-a");
        fixture.apply_action(&action.args)?;
        require(
            load_policy(&fixture.policy)? == unselected,
            "executing the summary action changed an unselected entry",
        )
    })
}

#[test]
fn prune_summary_apply_preserves_hyphen_leading_id() -> TestResult {
    use crate::core_command_summary::{PruneSummaryFactsV1, core_command_summary_from_prune};
    with_fixture(|fixture| {
        let mut config = load_policy(&fixture.policy)?;
        let selected = config
            .allow
            .iter_mut()
            .find(|entry| entry.id == "allow-stale-a")
            .ok_or("missing selected fixture entry")?;
        selected.id = "--write".to_owned();
        fs::write(&fixture.policy, render_policy(&config))?;
        cmd_prune(&fixture.args(Some("--write"), false))?;
        require_candidates(&fixture.artifact()?, &["--write"])?;
        let summary = core_command_summary_from_prune(PruneSummaryFactsV1 {
            repository_identity: "local-repository:test".to_owned(),
            portable_identity: "worktree:prune:policy/allow.toml:1".to_owned(),
            selection: fixture.command_scope(false),
            policy_path: "policy/allow.toml".to_owned(),
            candidate_count: 1,
            allow_id: Some("--write".to_owned()),
            write_requested: false,
            dry_run: true,
            completeness: effortless_repo_protocol::CompletenessV1::Complete,
        })?;
        let action = summary.primary_action.ok_or("missing apply action")?;
        config.allow.retain(|entry| entry.id != "--write");
        fixture.apply_action(&action.args)?;
        require(
            load_policy(&fixture.policy)? == config,
            "hyphen-leading ID action changed an unselected entry",
        )
    })
}

#[test]
fn prune_summary_apply_preserves_untracked_inventory() -> TestResult {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    use crate::core_command_summary::{PruneSummaryFactsV1, core_command_summary_from_prune};
    with_fixture(|fixture| {
        // Track only the policy: docs/live.md must remain an untracked finding.
        for args in [
            ["init", "--quiet"].as_slice(),
            ["add", "--", "policy/allow.toml"].as_slice(),
        ] {
            let output = crate::isolated_command::isolated("git")
                .args(args)
                .current_dir(&fixture.root)
                .output()?;
            if !output.status.success() {
                return Err(format!(
                    "git fixture setup: {}",
                    String::from_utf8_lossy(&output.stderr)
                )
                .into());
            }
        }
        let mut preview = fixture.args(None, false);
        preview.include_untracked = true;
        cmd_prune(&preview)?;
        require_candidates(&fixture.artifact()?, &["allow-stale-a", "allow-stale-b"])?;

        let summary = core_command_summary_from_prune(PruneSummaryFactsV1 {
            repository_identity: "local-repository:test".to_owned(),
            portable_identity: "worktree:prune:policy/allow.toml:2".to_owned(),
            selection: fixture.command_scope(true),
            policy_path: "policy/allow.toml".to_owned(),
            candidate_count: 2,
            allow_id: None,
            write_requested: false,
            dry_run: true,
            completeness: effortless_repo_protocol::CompletenessV1::Complete,
        })?;
        let action = summary.primary_action.ok_or("missing apply action")?;
        let mut expected = load_policy(&fixture.policy)?;
        expected.allow.retain(|entry| entry.id == "allow-live");
        fixture.apply_action(&action.args)?;
        require(
            load_policy(&fixture.policy)? == expected,
            "summary apply removed the untracked live entry excluded by preview",
        )
    })
}

#[test]
fn prune_selection_write_preserves_unrelated_policy_bytes() -> TestResult {
    with_fixture(|fixture| {
        let canonical = fs::read_to_string(&fixture.policy)?;
        let mut blocks = canonical.split("\n[[allow]]\n");
        let prefix = format!(
            "\u{feff}# Historical CRLF header\r\n{}\n",
            blocks
                .next()
                .ok_or("missing policy header")?
                .replace('\n', "\r\n")
        );
        let selected = format!(
            "[[allow]]\r\n{}",
            blocks
                .next()
                .ok_or("missing selected entry")?
                .replace('\n', "\r\n")
        );
        let retained = blocks.next().ok_or("missing unselected stale entry")?;
        let live = blocks.next().ok_or("missing unselected live entry")?;
        require(blocks.next().is_none(), "unexpected extra fixture entry")?;
        let suffix = format!(
            "\n# Recent LF comment with 日本語\n[[allow]]\n{}\n[[allow]]\r\n{}# Preserve EOF comment without newline",
            retained.replace(
                "owner = \"owner/allow-stale-b\"",
                "owner = 'owner/allow-stale-b'"
            ),
            live.replace('\n', "\r\n"),
        );
        let before = format!("{prefix}{selected}{suffix}");
        fs::write(&fixture.policy, &before)?;
        let mut expected = load_policy(&fixture.policy)?;
        expected.allow.retain(|entry| entry.id != "allow-stale-a");
        cmd_prune(&fixture.args(Some("allow-stale-a"), true))?;
        let after = fs::read(&fixture.policy)?;
        require(
            after == format!("{prefix}{suffix}").as_bytes(),
            "selected prune must preserve every byte outside the removed entry",
        )?;
        require(
            load_policy(&fixture.policy)? == expected,
            "prune semantics differ",
        )?;
        require_candidates(&fixture.artifact()?, &["allow-stale-a"])?;
        let receipt = fixture.artifact()?;
        let error = cmd_prune(&fixture.args(Some("allow-stale-a"), true))
            .err()
            .ok_or("repeated selected prune must refuse")?;
        require(
            error.kind() == CargoAllowErrorKind::Usage,
            "replay must be a usage error",
        )?;
        require(
            fs::read(&fixture.policy)? == after,
            "replay changed policy bytes",
        )?;
        require(
            fixture.artifact()? == receipt,
            "replay replaced the application receipt",
        )
    })
}

#[test]
fn prune_selection_write_preserves_every_unselected_entry() -> TestResult {
    with_fixture(|fixture| {
        let mut expected = load_policy(&fixture.policy)?;
        expected.allow.retain(|entry| entry.id != "allow-stale-a");
        cmd_prune(&fixture.args(Some("allow-stale-a"), true))?;
        require(
            load_policy(&fixture.policy)? == expected,
            "selected write changed an unselected entry or global policy",
        )?;
        require_candidates(&fixture.artifact()?, &["allow-stale-a"])?;
        let bytes = fs::read(&fixture.policy)?;
        fs::write(&fixture.output, "preserve existing output")?;
        let error = cmd_prune(&fixture.args(Some("allow-stale-a"), true))
            .err()
            .ok_or("removed ID must not select remaining stale entries")?;
        require(
            error.kind() == CargoAllowErrorKind::Usage,
            "missing selected ID must be a usage error",
        )?;
        require(
            fs::read(&fixture.policy)? == bytes,
            "second selected write changed policy",
        )?;
        require(
            fs::read_to_string(&fixture.output)? == "preserve existing output",
            "failed second selection replaced output",
        )
    })
}

#[test]
fn prune_selection_live_and_location_drift_are_no_ops() -> TestResult {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    for last_seen in [
        None,
        Some(LastSeen {
            line: 42,
            column: 1,
        }),
    ] {
        with_fixture(|fixture| {
            let mut config = load_policy(&fixture.policy)?;
            config
                .allow
                .iter_mut()
                .find(|entry| entry.id == "allow-live")
                .ok_or("missing live fixture entry")?
                .last_seen = last_seen;
            fs::write(&fixture.policy, render_policy(&config))?;
            let before = fs::read(&fixture.policy)?;
            cmd_prune(&fixture.args(Some("allow-live"), true))?;
            let artifact = fixture.artifact()?;
            require_candidates(&artifact, &[])?;
            require(
                artifact.pointer("/mode/written_path") == Some(&Value::Null),
                "non-stale selection wrote policy",
            )?;
            require(
                fs::read(&fixture.policy)? == before,
                "non-stale selection removed other stale rows",
            )
        })?;
    }
    Ok(())
}

#[test]
fn prune_selection_unknown_id_preserves_policy_and_output() -> TestResult {
    with_fixture(|fixture| {
        let before = fs::read(&fixture.policy)?;
        for write in [false, true] {
            fs::write(&fixture.output, "preserve existing output")?;
            let error = cmd_prune(&fixture.args(Some("allow-missing"), write))
                .err()
                .ok_or("unknown ID must fail")?;
            require(
                error.kind() == CargoAllowErrorKind::Usage
                    && error.to_string().contains("allow-missing"),
                "unknown ID needs a typed diagnostic naming the selection",
            )?;
            require(
                fs::read(&fixture.policy)? == before,
                "unknown selection changed policy",
            )?;
            require(
                fs::read_to_string(&fixture.output)? == "preserve existing output",
                "unknown selection replaced output",
            )?;
        }
        Ok(())
    })
}

#[test]
fn prune_selection_unknown_id_precedes_inventory_failure() -> TestResult {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    // The executable_file family makes the world load run
    // `git ls-files --stage` (allow_files::executable_findings_from_git)
    // inside load_world_from_resolved_policy_with_options. The fixture
    // root is not a git repository, so the world load fails
    // deterministically after policy loading succeeds — no
    // permission-dependent OS setup.
    with_fixture(|fixture| {
        let mut config = load_policy(&fixture.policy)?;
        config.allow.push(AllowEntry {
            id: "allow-exec-sensor".to_owned(),
            kind: FindingKind::PolicyException,
            family: Some("executable_file".to_owned()),
            path: Some("docs/live.md".into()),
            glob: None,
            owner: "owner/allow-exec-sensor".to_owned(),
            classification: "reviewed_exception".to_owned(),
            reason: "deterministic inventory failure fixture".to_owned(),
            evidence: Vec::new(),
            links: Vec::new(),
            occurrence_limit: Some(1),
            lifecycle: Lifecycle {
                review_after: Some("2027-01-01".to_owned()),
                ..Lifecycle::empty()
            },
            selector: Selector {
                ast_kind: Some("tracked_file".to_owned()),
                ..Selector::default()
            },
            last_seen: None,
        });
        fs::write(&fixture.policy, render_policy(&config))?;
        let before = fs::read(&fixture.policy)?;

        for write in [false, true] {
            fs::write(&fixture.output, "preserve existing output")?;
            let error = cmd_prune(&fixture.args(Some("allow-missing"), write))
                .err()
                .ok_or("unknown ID must fail before inventory")?;
            require(
                error.kind() == CargoAllowErrorKind::Usage
                    && error.to_string().contains("allow-missing"),
                "unknown ID must keep the typed Usage diagnostic despite the later inventory failure",
            )?;
            require(
                fs::read(&fixture.policy)? == before,
                "unknown selection changed policy",
            )?;
            require(
                fs::read_to_string(&fixture.output)? == "preserve existing output",
                "unknown selection replaced output",
            )?;
        }

        let known = cmd_prune(&fixture.args(Some("allow-stale-a"), false))
            .err()
            .ok_or("known ID must still reach the failing inventory")?;
        let bulk = cmd_prune(&fixture.args(None, false))
            .err()
            .ok_or("unselected prune must still reach the failing inventory")?;
        require(
            known.kind() != CargoAllowErrorKind::Usage
                && bulk.kind() == known.kind()
                && known.to_string() == bulk.to_string(),
            "known ID must report the same inventory failure as unselected prune",
        )?;
        require(
            known.to_string().contains("git ls-files --stage"),
            "inventory failure must be the deterministic git fixture failure",
        )?;
        require(
            fs::read(&fixture.policy)? == before,
            "known selection changed policy",
        )?;
        Ok(())
    })
}

#[test]
fn prune_selection_default_bulk_and_second_no_op_remain_available() -> TestResult {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    with_fixture(|fixture| {
        let mut expected = load_policy(&fixture.policy)?;
        expected.allow.retain(|entry| entry.id == "allow-live");
        cmd_prune(&fixture.args(None, true))?;
        require_candidates(&fixture.artifact()?, &["allow-stale-a", "allow-stale-b"])?;
        require(
            load_policy(&fixture.policy)? == expected,
            "bulk prune did not preserve the live row",
        )?;
        let before = fs::read(&fixture.policy)?;
        cmd_prune(&fixture.args(None, true))?;
        require_candidates(&fixture.artifact()?, &[])?;
        require(
            fs::read(&fixture.policy)? == before,
            "second bulk prune rewrote a no-op",
        )
    })
}

#[test]
fn prune_selection_write_validates_evidence_of_unselected_stale_rows() -> TestResult {
    with_fixture(|fixture| {
        let mut config = load_policy(&fixture.policy)?;
        config
            .allow
            .iter_mut()
            .find(|entry| entry.id == "allow-stale-b")
            .ok_or("missing retained stale fixture entry")?
            .evidence
            .push("doc:docs/missing-evidence.md".to_owned());
        fs::write(&fixture.policy, render_policy(&config))?;
        let before = fs::read(&fixture.policy)?;
        fs::write(&fixture.output, "preserve existing output")?;
        let error = cmd_prune(&fixture.args(Some("allow-stale-a"), true))
            .err()
            .ok_or("selected prune must validate retained broken evidence")?;
        require(
            error.to_string().contains("allow-stale-b")
                && error.to_string().contains("missing-evidence.md"),
            "diagnostic must identify the retained broken evidence",
        )?;
        require(
            fs::read(&fixture.policy)? == before,
            "evidence failure changed policy",
        )?;
        require(
            fs::read_to_string(&fixture.output)? == "preserve existing output",
            "evidence failure replaced output",
        )
    })
}
