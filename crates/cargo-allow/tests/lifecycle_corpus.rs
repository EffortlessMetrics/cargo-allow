#[path = "support/fixture_dir.rs"]
mod fixture_dir;
#[path = "support/repository_environment.rs"]
mod repository_environment;
mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

use allow_core::allow_entry_content_fingerprint;
use serde_json::{Value, json};
use support::{
    assert_saved_json_artifact, assert_status, assert_stderr_empty, assert_stdout_empty,
    cargo_allow_command, isolated, isolated_command, remove_temp_root, temp_root,
};

const EXPIRED_ID: &str = "allow-expired";
const BROAD_EXPIRED_ID: &str = "allow-broad-expired";
const REVIEW_DUE_ID: &str = "allow-review";
const STALE_ID: &str = "allow-stale";
const DRIFT_ID: &str = "allow-drift";
const HEADROOM_ID: &str = "allow-headroom";
const MISSING_EVIDENCE_ID: &str = "allow-missing-evidence";
const BROKEN_EVIDENCE_ID: &str = "allow-broken-evidence";
const WEAK_EVIDENCE_ID: &str = "allow-weak-evidence";
const BASELINE_DEBT_ID: &str = "allow-baseline-debt";
const MIRROR_LEDGER_ID: &str = "source-policy-mirror";
const MIRROR_LEDGER_PATH: &str = ".allow/mirror/policy.toml";
const AUDIT_ARGS: &[&str] = &["audit"];
const CHECK_NO_NEW_ARGS: &[&str] = &["check", "--mode", "no-new"];
const DIFF_ARGS: &[&str] = &["diff", "--base", "HEAD"];

#[test]
fn revision_note_fixtures_leave_the_callers_index_untouched() -> Result<(), String> {
    repository_environment::require_isolated_fixture_test(
        "explicit_head_uses_only_its_own_revision_notes",
    )
}

/// An explicit pair must give the same answer regardless of the caller's
/// checkout, including a local note that would authorize the wrong pair.
#[test]
fn explicit_head_uses_only_its_own_revision_notes() -> Result<(), Box<dyn std::error::Error>> {
    let root = create_policy_change_fixture("note-subject", "src/lib.rs");
    let commit = |label: &str| -> Result<String, Box<dyn std::error::Error>> {
        git(&root, &["add", "."]);
        git(&root, &["commit", "--no-gpg-sign", "-m", label]);
        let oid = isolated("git")
            .current_dir(&root)
            .args(["rev-parse", "--verify", "HEAD"])
            .output()?;
        Ok(String::from_utf8(oid.stdout)?.trim().to_string())
    };
    let base_policy = policy_with_occurrence_limit(1);
    let head_policy = policy_with_occurrence_limit(3);
    let (before, after) = transition_fingerprints(&base_policy, &head_policy);
    fs::write(root.join("policy/allow.toml"), base_policy)?;
    let base = commit("base")?;
    fs::write(root.join("policy/allow.toml"), head_policy)?;
    let missing = commit("no note")?;
    fs::create_dir_all(root.join(".allow/revisions"))?;
    let note = root.join(".allow/revisions/transition.toml");
    write_revision_note(&root, &before, &after);
    let valid = commit("exact note")?;
    fs::create_dir_all(root.join("custom notes"))?;
    fs::rename(&note, root.join("custom notes/transition.toml"))?;
    // Neither an archived copy nor a link to an otherwise exact note is
    // a direct regular blob in the selected directory.
    fs::create_dir_all(root.join(".allow/revisions/archive"))?;
    fs::copy(
        root.join("custom notes/transition.toml"),
        root.join(".allow/revisions/archive/transition.toml"),
    )?;
    #[cfg(unix)]
    std::os::unix::fs::symlink("../../custom notes/transition.toml", &note)?;
    let custom = commit("custom note directory")?;
    #[cfg(unix)]
    fs::remove_file(&note)?;
    write_revision_note(&root, "sha256:v1:stale", &after);
    let stale = commit("stale note")?;
    fs::write(&note, "[[malformed")?;
    let malformed = commit("invalid TOML")?;

    let check = |head: &str, extra: &[&str]| {
        cargo_allow_command()
            .current_dir(&root)
            .args(["diff", "--base", &base, "--head", head, "--kind", "panic"])
            .args(["--format", "json", "--require-change-note"])
            .args(extra)
            .output()
    };
    // A clean caller with malformed TOML must not spoil the selected pair.
    let schema: Value =
        serde_json::from_str(include_str!("../../../docs/schemas/report.schema.json"))?;
    let validator = jsonschema::validator_for(&schema)?;
    let covered = check(&valid, &[])?;
    assert_status("selected valid note", &covered, true);
    assert_stderr_empty(
        "selected valid note",
        &covered,
        "JSON must keep stderr clean",
    );
    let report: Value = serde_json::from_slice(&covered.stdout)?;
    validator
        .validate(&report)
        .map_err(|error| error.to_string())?;
    if report.pointer("/diff/missing_change_notes") != Some(&json!([])) {
        return Err("checked and covered changes must report zero missing notes".into());
    }
    // Repeat the exact pair from a linked checkout with no local notes.
    git(&root, &["worktree", "add", "--detach", "linked", &base]);
    let linked = cargo_allow_command()
        .current_dir(root.join("linked"))
        .args(["diff", "--base", &base, "--head", &valid, "--kind", "panic"])
        .args(["--format", "json", "--require-change-note"])
        .output()?;
    assert_status("selected pair in linked worktree", &linked, true);
    let other: Value = serde_json::from_slice(&linked.stdout)?;
    if report.get("diff") != other.get("diff") || !linked.stderr.is_empty() {
        return Err("an explicit pair changed across clean checkouts".into());
    }
    git(&root, &["worktree", "remove", "linked"]);
    assert_status(
        "custom directory from selected tree",
        &check(&custom, &["--revisions-dir", "./custom notes"])?,
        true,
    );
    // The local comparison still reads the caller's malformed note. With
    // unchanged policy, the error must not imply any missing obligations.
    for (from, requirements) in [(&base, true), (&malformed, false)] {
        let local = cargo_allow_command()
            .current_dir(&root)
            .args([
                "diff",
                "--base",
                from,
                "--require-change-note",
                "--format",
                "json",
            ])
            .output()?;
        let diagnostic = std::str::from_utf8(&local.stderr)?;
        if local.status.code() != Some(1)
            || !local.stdout.is_empty()
            || !diagnostic.contains("E0002_INVALID_CONFIG")
            || !diagnostic.contains("fix the revision note TOML and retry")
            || diagnostic.contains("Policy changes requiring revision notes") != requirements
        {
            return Err(format!("unexpected local note diagnosis: {diagnostic}").into());
        }
    }
    // A locally valid note must not rescue a missing, stale or malformed one.
    write_revision_note(&root, &before, &after);
    for head in [&missing, &custom, &stale] {
        let output = check(head, &[])?;
        assert_status("missing selected note", &output, false);
        assert_stderr_empty(
            "missing selected note",
            &output,
            "JSON must keep stderr clean",
        );
        let report: Value = serde_json::from_slice(&output.stdout)?;
        validator
            .validate(&report)
            .map_err(|error| error.to_string())?;
        let expected = json!([{
            "allow_id": "allow-transition",
            "change_kind": "occurrence_limit_loosened",
            "severity": "fail",
            "before_fingerprint": before,
            "after_fingerprint": after,
        }]);
        if report.get("failed") != Some(&Value::Bool(true))
            || report.pointer("/diff/missing_change_notes") != Some(&expected)
        {
            return Err(format!(
                "missing or stale note must identify {expected} at {head}: {report}"
            )
            .into());
        }
    }
    let ungated = cargo_allow_command()
        .current_dir(&root)
        .args([
            "diff", "--base", &base, "--head", &missing, "--kind", "panic", "--format", "json",
        ])
        .output()?;
    assert_status("ordinary policy failure", &ungated, false);
    let report: Value = serde_json::from_slice(&ungated.stdout)?;
    if report.pointer("/diff/missing_change_notes").is_some() {
        return Err("ordinary policy failure must not invent a note check".into());
    }
    let invalid = check(
        &malformed,
        &["--command-summary-output", "invalid-note.json"],
    )?;
    assert_status("malformed selected note", &invalid, false);
    assert_stdout_empty(
        "diff --head --format json",
        &invalid,
        "a malformed note prevents evaluation",
    );
    let diagnosis = std::str::from_utf8(&invalid.stderr)?;
    let summary: Value = serde_json::from_slice(&fs::read(root.join("invalid-note.json"))?)?;
    let reason = summary
        .pointer("/reason/message")
        .and_then(Value::as_str)
        .ok_or("missing typed note error")?;
    if summary.pointer("/reason/code") != Some(&json!("E0002_INVALID_CONFIG"))
        || summary.get("result_class") != Some(&json!("malformed_input"))
        || diagnosis.matches("\nNext: ").count() != 1
        || !diagnosis.contains("--head")
    {
        return Err(format!("expected a selected-note parse error: {diagnosis} {summary}").into());
    }
    for detail in [
        "parse revision note",
        "allow-transition",
        "occurrence_limit_loosened",
        &before,
        &after,
    ] {
        if !diagnosis.contains(detail) || !reason.contains(detail) {
            return Err(format!("missing {detail} from {diagnosis} or {reason}").into());
        }
    }
    let escaped = check(&valid, &["--revisions-dir", "../outside"])?;
    assert_status("external explicit revision directory", &escaped, false);
    if !String::from_utf8_lossy(&escaped.stderr).contains("--revisions-dir") {
        return Err(format!("expected a directory selection error: {escaped:?}").into());
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn unreadable_note_stops_local_and_committed_reviews() -> Result<(), Box<dyn std::error::Error>> {
    let root = create_policy_change_fixture("note-read", "src/lib.rs");
    let base = policy_with_occurrence_limit(1);
    let head = policy_with_occurrence_limit(2);
    let (before, after) = transition_fingerprints(&base, &head);
    let policy = root.join("policy/allow.toml");
    fs::write(&policy, base)?;
    git(&root, &["commit", "--no-gpg-sign", "-am", "base limit"]);
    fs::write(&policy, head)?;
    fs::create_dir_all(root.join(".allow/revisions"))?;
    fs::write(root.join(".allow/revisions/unreadable.toml"), [0xff])?;
    git(&root, &["add", "."]);
    git(&root, &["commit", "--no-gpg-sign", "-m", "bad note bytes"]);
    for selected in [false, true] {
        let mut cmd = cargo_allow_command();
        cmd.current_dir(&root).args([
            "diff",
            "--base",
            "HEAD^",
            "--kind",
            "panic",
            "--format",
            "json",
            "--require-change-note",
        ]);
        if selected {
            cmd.args(["--head", "HEAD"]);
        }
        let result = cmd.output()?;
        let diagnostic = std::str::from_utf8(&result.stderr)?;
        if result.status.code() != Some(1)
            || !result.stdout.is_empty()
            || !diagnostic.contains("E0004_INVENTORY")
            || !diagnostic.contains("unreadable.toml")
            || !diagnostic.contains(&before)
            || !diagnostic.contains(&after)
        {
            return Err(format!(
                "expected an unevaluated read error (head={selected}): {diagnostic}"
            )
            .into());
        }
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn diff_reports_preserve_untracked_revision_notes() -> Result<(), Box<dyn std::error::Error>> {
    let root = create_policy_change_fixture("note-outputs", "src/lib.rs");
    let base = policy_with_occurrence_limit(1);
    let head = policy_with_occurrence_limit(2);
    fs::write(root.join("policy/allow.toml"), &base)?;
    git(&root, &["commit", "--no-gpg-sign", "-am", "base limit"]);
    let (before, after) = transition_fingerprints(&base, &head);
    fs::write(root.join("policy/allow.toml"), head)?;
    fs::create_dir_all(root.join(".allow/revisions"))?;
    write_revision_note(&root, &before, &after);
    let notes = root.join(".allow/revisions");
    let draft = notes.join("transition.toml");
    let original = fs::read(&draft)?;
    let review = |args: &[&str]| {
        cargo_allow_command()
            .current_dir(&root)
            .args([
                "diff",
                "--base",
                "HEAD",
                "--kind",
                "panic",
                "--format",
                "json",
                "--require-change-note",
            ])
            .args(args)
            .output()
    };
    assert_status("untracked note", &review(&[])?, true);
    let reject = |args: &[&str]| -> Result<(), Box<dyn std::error::Error>> {
        let output = review(args)?;
        let error = std::str::from_utf8(&output.stderr)?;
        if output.status.code() != Some(2)
            || !output.stdout.is_empty()
            || !error.contains("E0001_USAGE")
            || fs::read(&draft)? != original
        {
            return Err(format!("expected a safe refusal for {args:?}: {error}").into());
        }
        Ok(())
    };
    for flag in ["--output", "--receipt", "--command-summary-output"] {
        reject(&[flag, ".allow/revisions/transition.toml"])?;
    }
    // A report created under a fresh note name would poison the next run.
    reject(&["--output", ".allow/revisions/new.toml"])?;
    // Creating an output directory at that name also breaks the next
    // comparison. A template can use a new note name only as its leaf.
    reject(&["--output", ".allow/revisions/new.toml/report.json"])?;
    reject(&[
        "--artifact-dir",
        ".allow/revisions/new.toml",
        "--emit",
        "json",
    ])?;
    reject(&[
        "--write-change-note-template",
        ".allow/revisions/new.toml/draft.toml",
    ])?;
    if notes.join("new.toml").exists() {
        return Err("refused output created a bogus revision note".into());
    }
    assert_status(
        "non-note output in the same directory",
        &review(&["--output", ".allow/revisions/summary.json"])?,
        true,
    );
    #[cfg(unix)]
    {
        let actual = root.join("draft.txt");
        fs::rename(&draft, &actual)?;
        std::os::unix::fs::symlink(&actual, &draft)?;
        reject(&["--output", "draft.txt"])?;
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn local_note_review_rejects_non_file_inputs() -> Result<(), Box<dyn std::error::Error>> {
    let root = create_policy_change_fixture("note-types", "src/lib.rs");
    let base = policy_with_scope("src/lib.rs");
    let head = policy_with_glob("src/**/*.rs");
    let (before, after) = transition_fingerprints(&base, &head);
    fs::write(root.join("policy/allow.toml"), head)?;
    let review = |dir: &str, expected: &str| -> Result<(), Box<dyn std::error::Error>> {
        let output = cargo_allow_command()
            .current_dir(&root)
            .args([
                "diff",
                "--base",
                "HEAD",
                "--kind",
                "panic",
                "--format",
                "json",
                "--require-change-note",
                "--revisions-dir",
                dir,
            ])
            .output()?;
        let error = std::str::from_utf8(&output.stderr)?;
        if output.status.code() != Some(1)
            || !output.stdout.is_empty()
            || !error.contains("E0004_INVENTORY")
            || !error.contains(expected)
            || !error.contains(&before)
            || !error.contains(&after)
        {
            return Err(format!("expected a revision note input error for {dir}: {error}").into());
        }
        Ok(())
    };
    review("policy/allow.toml", "allow.toml")?;
    fs::create_dir_all(root.join("notes/nested.toml"))?;
    review("notes", "expected a regular file")?;
    #[cfg(unix)]
    {
        // A character device exercises the same guard as a named pipe
        // without blocking the test suite if that guard is removed.
        fs::create_dir(root.join("special"))?;
        std::os::unix::fs::symlink("/dev/null", root.join("special/device.toml"))?;
        review("special", "expected a regular file")?;
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn added_entry_names_the_only_blocker_in_json() -> Result<(), Box<dyn std::error::Error>> {
    let root = create_policy_change_fixture("new-entry-note", "src/lib.rs");
    let head = policy_with_scope("src/lib.rs");
    let (base, _) = head
        .split_once("[[allow]]")
        .ok_or("missing fixture entry")?;
    let policy = root.join("policy/allow.toml");
    fs::write(&policy, base)?;
    git(&root, &["commit", "--no-gpg-sign", "-am", "empty policy"]);
    fs::write(&policy, &head)?;
    git(
        &root,
        &["commit", "--no-gpg-sign", "-am", "reviewable addition"],
    );
    let config = allow_policy::parse_policy(&head)?;
    let after = allow_entry_content_fingerprint(config.allow.first().ok_or("missing entry")?);
    let output = cargo_allow_command()
        .current_dir(&root)
        .args([
            "diff",
            "--base",
            "HEAD^",
            "--head",
            "HEAD",
            "--kind",
            "panic",
            "--format",
            "json",
            "--require-change-note",
        ])
        .output()?;
    assert_stderr_empty("unreceipted addition", &output, "read the JSON diagnostic");
    let report: Value = serde_json::from_slice(&output.stdout)?;
    let summary = report.pointer("/diff/summary").ok_or("missing summary")?;
    let expected = json!([{
        "allow_id": "allow-transition",
        "change_kind": "added_allow",
        "severity": "review",
        "before_fingerprint": null,
        "after_fingerprint": after,
    }]);
    if output.status.code() != Some(1)
        || report.get("failed") != Some(&Value::Bool(true))
        || summary.get("current_failures") != Some(&json!(0))
        || summary.get("policy_failures") != Some(&json!(0))
        || summary.get("policy_review_items") != Some(&json!(1))
        || report.pointer("/diff/missing_change_notes") != Some(&expected)
    {
        return Err(format!("a missing note alone should block this addition: {report}").into());
    }
    remove_temp_root(root);
    Ok(())
}

#[test]
fn passing_diff_names_the_policy_for_the_follow_up_check() -> Result<(), Box<dyn std::error::Error>>
{
    let root = create_policy_change_fixture("diff-policy", "src/lib.rs");
    let sidecar = root.join("target/diff-summary.json");
    let diff = cargo_allow_command()
        .current_dir(&root)
        .args([
            "diff",
            "--base",
            "HEAD",
            "--kind",
            "panic",
            "--command-summary-output",
        ])
        .arg(&sidecar)
        .output()?;
    assert_status("compare the unchanged worktree", &diff, true);
    let summary: Value = serde_json::from_slice(&fs::read(sidecar)?)?;
    let argv: Vec<String> = serde_json::from_value(
        summary
            .pointer("/next_proof/args")
            .ok_or("expected the worktree proof")?
            .clone(),
    )?;
    let check = cargo_allow_command()
        .current_dir(&root)
        .env("CARGO_ALLOW_CONFIG", "policy/nonexistent.toml")
        .args(&argv)
        .output()?;
    assert_status(
        "check the same ledger despite the environment override",
        &check,
        true,
    );
    remove_temp_root(root);
    Ok(())
}

#[test]
fn replaying_a_missing_note_keeps_the_same_gate_and_inputs()
-> Result<(), Box<dyn std::error::Error>> {
    let root = create_policy_change_fixture("note-replay", "src/lib.rs");
    let elsewhere = temp_root("note-replay-caller");
    fs::create_dir_all(&elsewhere)?;
    let policy = root.join("-selected policy.toml");
    let head = policy_with_scope("src/lib.rs");
    let (base, _) = head
        .split_once("[[allow]]")
        .ok_or("missing fixture entry")?;
    fs::write(&policy, base)?;
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "--no-gpg-sign", "-m", "empty selected policy"],
    );
    fs::write(&policy, head)?;
    git(
        &root,
        &["commit", "--no-gpg-sign", "-am", "selected addition"],
    );
    // The worktree run selects untracked inputs, including the previous
    // summary. Give it its own destination.
    for (committed, sidecar) in [
        (true, "target/committed-summary.json"),
        (false, "target/worktree-summary.json"),
    ] {
        let mut command = cargo_allow_command();
        command.current_dir(&root).args([
            "diff",
            "--base",
            "HEAD^",
            "--config=-selected policy.toml",
            "--kind",
            "panic",
            "--require-change-note",
            "--revisions-dir=-review notes",
            "--command-summary-output",
            sidecar,
        ]);
        if committed {
            command.args(["--head", "HEAD"]);
        } else {
            command.args([
                "--include-untracked",
                "--write-change-note-template",
                "target/draft.toml",
            ]);
        }
        let first = command.output()?;
        assert_status("missing note", &first, false);
        let summary: Value = serde_json::from_slice(&fs::read(root.join(sidecar))?)?;
        let argv: Vec<String> = serde_json::from_value(
            summary
                .pointer("/primary_action/args")
                .ok_or("no follow-up command")?
                .clone(),
        )?;
        let replay = cargo_allow_command()
            .current_dir(&elsewhere)
            .args(&argv)
            .output()?;
        if replay.status.code() != Some(1) || !replay.stderr.is_empty() {
            return Err(format!(
                "expected the same missing-note failure from {argv:?}, got {:?}: {}",
                replay.status.code(),
                String::from_utf8_lossy(&replay.stderr)
            )
            .into());
        }
        let report: Value = serde_json::from_slice(&replay.stdout)?;
        if report.pointer("/diff/missing_change_notes/0/allow_id")
            != Some(&json!("allow-transition"))
            || summary.pointer("/reason/code") != Some(&json!("diff.missing_change_notes"))
            || !String::from_utf8(first.stdout)?
                .contains("1 policy change needs a matching revision note")
            || !argv
                .iter()
                .any(|arg| arg == "--revisions-dir=-review notes")
            || !argv.iter().any(|arg| arg == "--kind")
            || argv.iter().any(|arg| arg == "--include-untracked") == committed
            || argv.iter().any(|arg| {
                matches!(
                    arg.as_str(),
                    "--write-change-note-template" | "--command-summary-output"
                )
            })
        {
            return Err(format!("unexpected note follow-up or reason: {summary}").into());
        }
    }
    remove_temp_root(elsewhere);
    remove_temp_root(root);
    Ok(())
}

#[test]
fn policy_change_notes_pin_exact_transition_and_inverse_is_improvement() {
    let weakening_root = create_policy_change_fixture("policy-weakening", "src/lib.rs");
    let weakening_base = policy_with_occurrence_limit(1);
    git(&weakening_root, &["add", "policy/allow.toml"]);
    fs::write(weakening_root.join("policy/allow.toml"), &weakening_base)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write weakening base policy: {err}")));
    git(&weakening_root, &["add", "policy/allow.toml"]);
    git(
        &weakening_root,
        &["commit", "--no-gpg-sign", "-m", "set weakening base"],
    );
    let weakening_head = policy_with_occurrence_limit(3);
    fs::write(weakening_root.join("policy/allow.toml"), &weakening_head)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write weakening policy: {err}")));

    let missing_output = weakening_root.join("target/cargo-allow/weakening-missing.json");
    let missing = run_diff_with_note_requirement(
        &weakening_root,
        &weakening_base,
        &weakening_head,
        &missing_output,
    );
    assert_status("weakening without note", &missing, false);
    let saved = assert_saved_json_artifact(
        &missing_output,
        "weakening without note",
        "cargo-allow.report.v1",
        "diff",
    );
    let missing_changes = policy_changes(&missing_output);
    assert_eq!(
        missing_changes.len(),
        1,
        "unexpected weakening rows: {missing_changes:?}"
    );
    assert_policy_change_fields(
        &missing_output,
        "occurrence_limit_loosened",
        "allow-transition",
        "fail",
        "retained",
        "worsened",
    );
    let (before_fingerprint, after_fingerprint) =
        transition_fingerprints(&weakening_base, &weakening_head);
    // #3218 keeps stderr clean for JSON. Human and Markdown report the same
    // fingerprints there that JSON carries in diff.missing_change_notes.
    assert_eq!(
        saved.pointer("/diff/missing_change_notes"),
        Some(&json!([{
            "allow_id": "allow-transition",
            "change_kind": "occurrence_limit_loosened",
            "severity": "fail",
            "before_fingerprint": before_fingerprint,
            "after_fingerprint": after_fingerprint,
        }]))
    );
    for format in ["human", "markdown"] {
        let rendered = run_diff_rendered(&weakening_root, format, true);
        assert_status("weakening without note", &rendered, false);
        let stderr = String::from_utf8_lossy(&rendered.stderr);
        assert!(
            stderr.contains("change note required: allow-transition occurrence_limit_loosened")
                && stderr.contains(&before_fingerprint)
                && stderr.contains(&after_fingerprint),
            "{format} must identify the same obligation as the saved JSON: {stderr}"
        );
    }

    let template_path = weakening_root.join(".allow/revisions/generated.toml");
    let template_output = weakening_root.join("target/cargo-allow/weakening-template.json");
    let template = run_diff_with_template(
        &weakening_root,
        &weakening_base,
        &weakening_head,
        &template_output,
        Path::new(".allow/revisions/generated.toml"),
    );
    assert_status("weakening template generation", &template, false);
    let template_text = fs::read_to_string(&template_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read generated template: {err}")));
    assert!(template_text.contains("allow_ids = [\"allow-transition\"]"));
    assert!(template_text.contains(&before_fingerprint));
    assert!(template_text.contains(&after_fingerprint));
    assert_stderr_empty(
        "weakening template generation",
        &template,
        "JSON must keep stderr clean",
    );

    let dogfood_receipt =
        weakening_root.join("target/cargo-allow/change-control-dogfood.receipt.json");
    fs::write(
        &dogfood_receipt,
        serde_json::to_vec_pretty(&json!({
            "repository": weakening_root.display().to_string(),
            "base": "HEAD",
            "merge_base": "HEAD",
            "tested_head": "working-tree-policy",
            "policy": "policy/allow.toml",
            "revisions_dir": ".allow/revisions",
            "allow_id": "allow-transition",
            "change_kind": "occurrence_limit_loosened",
            "before_fingerprint": before_fingerprint,
            "after_fingerprint": after_fingerprint,
            "missing_note": "blocked",
            "template": ".allow/revisions/generated.toml",
            "satisfied_note": "passed",
            "stale_note": "blocked",
            "claim_boundary": "fixture-only exact weakening-note-repair journey"
        }))
        .unwrap_or_else(|err| std::panic::panic_any(format!("serialize dogfood receipt: {err}"))),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write dogfood receipt: {err}")));
    write_revision_note(&weakening_root, &before_fingerprint, &after_fingerprint);
    let matching_output = weakening_root.join("target/cargo-allow/weakening-matching.json");
    let matching = run_diff_with_note_requirement(
        &weakening_root,
        &weakening_base,
        &weakening_head,
        &matching_output,
    );
    assert_status("weakening with exact note", &matching, true);
    assert_saved_json_artifact(
        &matching_output,
        "weakening with exact note",
        "cargo-allow.report.v1",
        "diff",
    );
    assert_eq!(policy_changes(&matching_output).len(), 1);
    fs::remove_file(&template_path).unwrap_or_else(|err| {
        std::panic::panic_any(format!("remove completed template fixture: {err}"))
    });

    write_revision_note(&weakening_root, "sha256:v1:stale", &after_fingerprint);
    let stale_output = weakening_root.join("target/cargo-allow/weakening-stale.json");
    let stale = run_diff_with_note_requirement(
        &weakening_root,
        &weakening_base,
        &weakening_head,
        &stale_output,
    );
    assert_status("weakening with stale note", &stale, false);
    let stale_rendered = run_diff_rendered(&weakening_root, "human", true);
    assert_status("weakening with stale note (human)", &stale_rendered, false);
    assert!(
        String::from_utf8_lossy(&stale_rendered.stderr).contains("change note required"),
        "stale fingerprint should reopen the note obligation"
    );
    remove_temp_root(weakening_root);

    let improvement_root = create_policy_change_fixture("policy-improvement", "src/lib.rs");
    let improvement_base = policy_with_occurrence_limit(3);
    fs::write(
        improvement_root.join("policy/allow.toml"),
        &improvement_base,
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write improvement base policy: {err}")));
    git(&improvement_root, &["add", "policy/allow.toml"]);
    git(
        &improvement_root,
        &["commit", "--no-gpg-sign", "-m", "set improvement base"],
    );
    let improvement_head = policy_with_occurrence_limit(1);
    fs::write(
        improvement_root.join("policy/allow.toml"),
        &improvement_head,
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write improvement policy: {err}")));
    let improvement_output = improvement_root.join("target/cargo-allow/improvement.json");
    let improvement = run_diff(&improvement_root, &improvement_output, false);
    assert_status("policy improvement", &improvement, true);
    assert_saved_json_artifact(
        &improvement_output,
        "policy improvement",
        "cargo-allow.report.v1",
        "diff",
    );
    assert_eq!(policy_changes(&improvement_output).len(), 1);
    assert_policy_change_fields(
        &improvement_output,
        "occurrence_limit_tightened",
        "allow-transition",
        "improvement",
        "retained",
        "improved",
    );
    remove_temp_root(improvement_root);

    let formatting_root = create_policy_change_fixture("policy-formatting", "src/lib.rs");
    let formatting_output = formatting_root.join("target/cargo-allow/formatting.json");
    let formatting_policy = policy_with_scope("src/lib.rs").replace(
        "reason = \"fixture transition\"",
        "reason = \"fixture transition\"\n\n",
    );
    fs::write(formatting_root.join("policy/allow.toml"), formatting_policy)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write formatting policy: {err}")));
    let formatting = run_diff(&formatting_root, &formatting_output, true);
    assert_status("formatting-only policy edit", &formatting, true);
    assert_eq!(policy_changes(&formatting_output).len(), 0);
    remove_temp_root(formatting_root);
}

#[test]
fn policy_change_projections_agree_across_human_markdown_and_json() {
    // #2248: one weakening and one improvement must be classified once and
    // projected identically across the human, markdown, and json renders — and
    // the improvement must not raise a weakening change-note obligation. The
    // existing note-contract test asserts only the json projection, so this
    // pins the human/markdown counts and identities to the same transition.

    // --- Weakening: occurrence_limit 1 -> 3 ---
    let weakening_root = create_policy_change_fixture("policy-projection-weakening", "src/lib.rs");
    fs::write(
        weakening_root.join("policy/allow.toml"),
        policy_with_occurrence_limit(1),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write weakening base: {err}")));
    git(&weakening_root, &["add", "policy/allow.toml"]);
    git(
        &weakening_root,
        &["commit", "--no-gpg-sign", "-m", "weakening base"],
    );
    fs::write(
        weakening_root.join("policy/allow.toml"),
        policy_with_occurrence_limit(3),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write weakening head: {err}")));

    // json is the projection the corpus already trusts: exactly one worsened
    // occurrence_limit_loosened transition.
    let weakening_json = weakening_root.join("target/cargo-allow/projection-weakening.json");
    let weakening = run_diff(&weakening_root, &weakening_json, false);
    assert_status("weakening json", &weakening, false);
    assert_eq!(
        policy_changes(&weakening_json).len(),
        1,
        "weakening json must record exactly one policy change"
    );
    assert_policy_change_fields(
        &weakening_json,
        "occurrence_limit_loosened",
        "allow-transition",
        "fail",
        "retained",
        "worsened",
    );

    // markdown must describe the same single transition, count, and posture.
    let weakening_md = run_diff_rendered(&weakening_root, "markdown", false);
    let weakening_md_text = String::from_utf8_lossy(&weakening_md.stdout);
    assert!(
        weakening_md_text.contains("`occurrence_limit_loosened`")
            && weakening_md_text.contains("`allow-transition`"),
        "markdown must name the weakening transition identity: {weakening_md_text}"
    );
    assert!(
        weakening_md_text.contains("| Policy failures | 1 |"),
        "markdown count must agree with the single json weakening: {weakening_md_text}"
    );
    assert!(
        weakening_md_text.contains("**Net posture:** `worse`"),
        "markdown net posture must agree with the json worsened delta: {weakening_md_text}"
    );
    assert!(
        !weakening_md_text.contains("occurrence_limit_tightened"),
        "a weakening must never render as an improvement: {weakening_md_text}"
    );

    // human must describe the same single transition and posture.
    let weakening_human = run_diff_rendered(&weakening_root, "human", false);
    let weakening_human_text = String::from_utf8_lossy(&weakening_human.stdout);
    assert!(
        weakening_human_text.contains("occurrence_limit_loosened")
            && weakening_human_text.contains("allow-transition"),
        "human must name the weakening transition identity: {weakening_human_text}"
    );
    assert!(
        weakening_human_text.contains("net_posture: worse")
            && weakening_human_text.contains("posture_delta=worsened"),
        "human net posture must agree with the json worsened delta: {weakening_human_text}"
    );
    assert!(
        !weakening_human_text.contains("occurrence_limit_tightened"),
        "a weakening must never render as an improvement: {weakening_human_text}"
    );
    remove_temp_root(weakening_root);

    // --- Improvement: occurrence_limit 3 -> 1 ---
    let improvement_root =
        create_policy_change_fixture("policy-projection-improvement", "src/lib.rs");
    fs::write(
        improvement_root.join("policy/allow.toml"),
        policy_with_occurrence_limit(3),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write improvement base: {err}")));
    git(&improvement_root, &["add", "policy/allow.toml"]);
    git(
        &improvement_root,
        &["commit", "--no-gpg-sign", "-m", "improvement base"],
    );
    fs::write(
        improvement_root.join("policy/allow.toml"),
        policy_with_occurrence_limit(1),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write improvement head: {err}")));

    let improvement_json = improvement_root.join("target/cargo-allow/projection-improvement.json");
    let improvement = run_diff(&improvement_root, &improvement_json, false);
    assert_status("improvement json", &improvement, true);
    assert_eq!(
        policy_changes(&improvement_json).len(),
        1,
        "improvement json must record exactly one policy change"
    );
    assert_policy_change_fields(
        &improvement_json,
        "occurrence_limit_tightened",
        "allow-transition",
        "improvement",
        "retained",
        "improved",
    );

    let improvement_md = run_diff_rendered(&improvement_root, "markdown", false);
    let improvement_md_text = String::from_utf8_lossy(&improvement_md.stdout);
    assert!(
        improvement_md_text.contains("`occurrence_limit_tightened`")
            && improvement_md_text.contains("`allow-transition`"),
        "markdown must name the improvement transition identity: {improvement_md_text}"
    );
    assert!(
        improvement_md_text.contains("| Policy improvements | 1 |"),
        "markdown improvement count must agree with the single json record: {improvement_md_text}"
    );
    assert!(
        improvement_md_text.contains("**Net posture:** `improved`"),
        "markdown net posture must agree with the json improved delta: {improvement_md_text}"
    );
    assert!(
        !improvement_md_text.contains("occurrence_limit_loosened")
            && !improvement_md_text.contains("### Policy Failures"),
        "an improvement must never render a false weakening: {improvement_md_text}"
    );

    let improvement_human = run_diff_rendered(&improvement_root, "human", false);
    let improvement_human_text = String::from_utf8_lossy(&improvement_human.stdout);
    assert!(
        improvement_human_text.contains("occurrence_limit_tightened")
            && improvement_human_text.contains("allow-transition"),
        "human must name the improvement transition identity: {improvement_human_text}"
    );
    assert!(
        improvement_human_text.contains("net_posture: improved")
            && improvement_human_text.contains("posture_delta=improved"),
        "human net posture must agree with the json improved delta: {improvement_human_text}"
    );
    assert!(
        !improvement_human_text.contains("occurrence_limit_loosened"),
        "an improvement must never render a false weakening: {improvement_human_text}"
    );

    // The improvement must not demand a weakening change note: --require-change-note
    // only gates worsened/review transitions, so this still passes cleanly.
    let improvement_gated =
        improvement_root.join("target/cargo-allow/projection-improvement-gated.json");
    let gated = run_diff(&improvement_root, &improvement_gated, true);
    assert_status("improvement under --require-change-note", &gated, true);
    assert!(
        !String::from_utf8_lossy(&gated.stderr).contains("change note required"),
        "an improvement must not raise a change-note obligation: {}",
        String::from_utf8_lossy(&gated.stderr)
    );
    assert_eq!(
        policy_changes(&improvement_gated).len(),
        1,
        "the gated improvement must still record its single improvement"
    );
    remove_temp_root(improvement_root);
}

fn validate_receipt_count(
    receipt: &Value,
    pointer: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let schema: Value =
        serde_json::from_str(include_str!("../../../docs/schemas/receipt.schema.json"))?;
    let validator = jsonschema::validator_for(&schema)?;
    validator
        .validate(receipt)
        .map_err(|error| error.to_string())?;
    let mut invalid = receipt.clone();
    let count = invalid
        .pointer_mut(pointer)
        .ok_or_else(|| format!("receipt lacks {pointer}"))?;
    if count.as_u64() != Some(1) {
        return Err(format!("expected one {pointer}, got {count}").into());
    }
    *count = json!(-1);
    if validator.is_valid(&invalid) {
        return Err(format!("schema accepted a negative count at {pointer}").into());
    }
    Ok(())
}

#[test]
fn occurrence_headroom_receipt_matches_the_published_schema()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture_dir::FixtureDir(create_fixture("headroom-receipt", true));
    let root = fixture.0.as_path();
    let output = root.join("target/check.json");
    let receipt = root.join("target/check.receipt.json");
    let check = run_command_with_receipt(root, CHECK_NO_NEW_ARGS, &output, &receipt);
    // Other findings in this fixture block the gate. Headroom is advisory.
    assert_status("headroom receipt", &check, false);
    let data: Value = serde_json::from_slice(&fs::read(receipt)?)?;
    validate_receipt_count(&data, "/advisory/occurrence_headroom")?;
    Ok(())
}

#[test]
fn lifecycle_statuses_converge_across_read_artifacts() {
    let root = create_fixture("lifecycle-corpus", true);

    let (list_path, list_result) = run_report(&root, "list", &["list"]);
    assert_status("list", &list_result, true);
    assert_quiet("list", &list_result);
    let list = assert_saved_json_artifact(&list_path, "list", "cargo-allow.list.v1", "list");
    assert_entry_status(&list, "/allow_entries", EXPIRED_ID, "expired");
    assert_entry_status(&list, "/allow_entries", REVIEW_DUE_ID, "review_due");
    assert_entry_status(&list, "/allow_entries", STALE_ID, "stale");
    assert_entry_status(&list, "/allow_entries", DRIFT_ID, "location_drift");
    assert_entry_matches(&list, HEADROOM_ID, 2);
    assert_entry_status(&list, "/allow_entries", MISSING_EVIDENCE_ID, "matched");
    assert_entry_count(&list, MISSING_EVIDENCE_ID, "evidence_count", 0);
    assert_entry_count(&list, BROKEN_EVIDENCE_ID, "broken_evidence_references", 1);
    assert_entry_count(&list, WEAK_EVIDENCE_ID, "weak_evidence_references", 1);
    assert_entry_status(&list, "/allow_entries", BASELINE_DEBT_ID, "baseline_debt");

    let (expired_path, expired_result) =
        run_report(&root, "explain-expired", &["explain", EXPIRED_ID]);
    assert_status("explain expired", &expired_result, true);
    assert_quiet("explain expired", &expired_result);
    let expired = assert_saved_json_artifact(
        &expired_path,
        "explain expired",
        "cargo-allow.explain.v1",
        "explain",
    );
    assert_explain_status(&expired, EXPIRED_ID, "expired");

    let (review_path, review_result) =
        run_report(&root, "explain-review", &["explain", REVIEW_DUE_ID]);
    assert_status("explain review", &review_result, true);
    assert_quiet("explain review", &review_result);
    let review = assert_saved_json_artifact(
        &review_path,
        "explain review",
        "cargo-allow.explain.v1",
        "explain",
    );
    assert_explain_status(&review, REVIEW_DUE_ID, "review_due");

    let (headroom_path, headroom_result) =
        run_report(&root, "explain-headroom", &["explain", HEADROOM_ID]);
    assert_status("explain headroom", &headroom_result, true);
    assert_quiet("explain headroom", &headroom_result);
    let headroom = assert_saved_json_artifact(
        &headroom_path,
        "explain headroom",
        "cargo-allow.explain.v1",
        "explain",
    );
    assert_explain_status(&headroom, HEADROOM_ID, "matched");
    assert_eq!(
        headroom
            .pointer("/allow_entry/occurrence_limit")
            .and_then(Value::as_u64),
        Some(3),
        "explain should expose the configured occurrence limit"
    );
    assert_eq!(
        headroom
            .pointer("/summary/current_matches")
            .and_then(Value::as_u64),
        Some(2),
        "explain should expose the current matched count"
    );

    let (missing_evidence_path, missing_evidence_result) = run_report(
        &root,
        "explain-missing-evidence",
        &["explain", MISSING_EVIDENCE_ID],
    );
    assert_status("explain missing evidence", &missing_evidence_result, true);
    assert_quiet("explain missing evidence", &missing_evidence_result);
    let missing_evidence = assert_saved_json_artifact(
        &missing_evidence_path,
        "explain missing evidence",
        "cargo-allow.explain.v1",
        "explain",
    );
    assert_explain_status(&missing_evidence, MISSING_EVIDENCE_ID, "matched");
    assert_eq!(
        missing_evidence
            .pointer("/evidence_references")
            .and_then(Value::as_array)
            .map(Vec::len),
        Some(0),
        "explain should show that the entry has no evidence references"
    );

    let (baseline_path, baseline_result) = run_report(
        &root,
        "explain-baseline-debt",
        &["explain", BASELINE_DEBT_ID],
    );
    assert_status("explain baseline debt", &baseline_result, true);
    assert_quiet("explain baseline debt", &baseline_result);
    let baseline = assert_saved_json_artifact(
        &baseline_path,
        "explain baseline debt",
        "cargo-allow.explain.v1",
        "explain",
    );
    assert_explain_status(&baseline, BASELINE_DEBT_ID, "baseline_debt");

    for (allow_id, evidence_status) in [
        (BROKEN_EVIDENCE_ID, "local_file_missing"),
        (WEAK_EVIDENCE_ID, "unstructured"),
    ] {
        let (path, result) = run_report(
            &root,
            &format!("explain-{allow_id}"),
            &["explain", allow_id],
        );
        assert_status(&format!("explain {allow_id}"), &result, true);
        assert_quiet(&format!("explain {allow_id}"), &result);
        let explanation = assert_saved_json_artifact(
            &path,
            &format!("explain {allow_id}"),
            "cargo-allow.explain.v1",
            "explain",
        );
        assert_explain_evidence_status(&explanation, evidence_status);
    }

    for (allow_id, status) in [(STALE_ID, "stale"), (DRIFT_ID, "location_drift")] {
        let (path, result) = run_report(
            &root,
            &format!("explain-{allow_id}"),
            &["explain", allow_id],
        );
        assert_status(&format!("explain {allow_id}"), &result, true);
        assert_quiet(&format!("explain {allow_id}"), &result);
        let explanation = assert_saved_json_artifact(
            &path,
            &format!("explain {allow_id}"),
            "cargo-allow.explain.v1",
            "explain",
        );
        assert_explain_status(&explanation, allow_id, status);
    }

    let (worklist_path, worklist_result) = run_report(&root, "worklist", &["worklist"]);
    assert_status("worklist", &worklist_result, true);
    assert_quiet("worklist", &worklist_result);
    let worklist = assert_saved_json_artifact(
        &worklist_path,
        "worklist",
        "cargo-allow.worklist.v1",
        "worklist",
    );
    assert_entry_status(&worklist, "/work_items", EXPIRED_ID, "expired");
    assert_entry_status(&worklist, "/work_items", REVIEW_DUE_ID, "review_due");
    assert_entry_status(&worklist, "/work_items", STALE_ID, "stale");
    assert_entry_status(&worklist, "/work_items", DRIFT_ID, "location_drift");
    assert_work_item_kind(&worklist, HEADROOM_ID, "occurrence_headroom");
    assert_work_item_message(&worklist, HEADROOM_ID, "1 remaining");
    assert_work_item_kind(&worklist, MISSING_EVIDENCE_ID, "missing_evidence");
    assert_work_item_kind(&worklist, BROKEN_EVIDENCE_ID, "broken_evidence_link");
    assert_work_item_kind(&worklist, WEAK_EVIDENCE_ID, "weak_evidence_reference");
    assert_work_item_kind(&worklist, BASELINE_DEBT_ID, "baseline_debt");

    for (command, args, should_succeed) in [
        ("audit", AUDIT_ARGS, true),
        ("check", CHECK_NO_NEW_ARGS, false),
        ("diff", DIFF_ARGS, false),
    ] {
        let (path, result) = run_report(&root, command, args);
        assert_status(command, &result, should_succeed);
        assert_quiet(command, &result);
        let report = assert_saved_json_artifact(&path, command, "cargo-allow.report.v1", command);
        assert_entry_status(&report, "/outcomes", EXPIRED_ID, "expired");
        assert_entry_status(&report, "/outcomes", REVIEW_DUE_ID, "review_due");
        assert_entry_status(&report, "/outcomes", STALE_ID, "stale");
        assert_entry_status(&report, "/outcomes", DRIFT_ID, "location_drift");
        assert_report_advisory_count(&report, "occurrence_headroom", 1);
        assert_report_advisory_count(&report, "policy_missing_evidence", 1);
        assert_report_advisory_count(&report, "broken_evidence_links", 1);
        assert_report_advisory_count(&report, "weak_evidence_references", 1);
        assert_report_advisory_count(&report, "baseline_debt", 1);
        assert_report_summary_count(&report, "policy_baseline_debt", 1);
    }

    remove_temp_root(root);
}

#[test]
fn stale_is_blocking_only_in_strict_while_location_drift_is_advisory() {
    let root = create_fixture("stale-drift-mode", false);
    fs::write(
        root.join("src/lib.rs"),
        "pub fn relocate(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write stale/drift source: {err}")));
    fs::write(root.join("policy/allow.toml"), stale_drift_policy())
        .unwrap_or_else(|err| std::panic::panic_any(format!("write stale/drift policy: {err}")));

    let no_new_output = root.join("target/cargo-allow/no-new.json");
    let no_new = run_command(&root, &["check", "--mode", "no-new"], &no_new_output);
    assert_status("stale/drift no-new", &no_new, true);
    assert_quiet("stale/drift no-new", &no_new);
    let no_new_report = assert_saved_json_artifact(
        &no_new_output,
        "stale/drift no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        no_new_report.pointer("/failed").and_then(Value::as_bool),
        Some(false),
        "stale and location_drift are advisory in no-new mode"
    );
    assert_entry_status(&no_new_report, "/outcomes", STALE_ID, "stale");
    assert_entry_status(&no_new_report, "/outcomes", DRIFT_ID, "location_drift");

    let strict_output = root.join("target/cargo-allow/strict.json");
    let strict = run_command(&root, &["check", "--mode", "strict"], &strict_output);
    assert_status("stale/drift strict", &strict, false);
    assert_quiet("stale/drift strict", &strict);
    let strict_report = assert_saved_json_artifact(
        &strict_output,
        "stale/drift strict",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        strict_report.pointer("/failed").and_then(Value::as_bool),
        Some(true),
        "stale is blocking in strict mode"
    );
    assert_entry_status(&strict_report, "/outcomes", STALE_ID, "stale");
    assert_entry_status(&strict_report, "/outcomes", DRIFT_ID, "location_drift");

    remove_temp_root(root);
}

#[test]
fn review_due_is_advisory_in_no_new_and_blocking_in_strict() {
    let root = create_fixture("review-due-mode", false);

    let no_new_output = root.join("target/cargo-allow/no-new.json");
    let no_new = run_command(&root, &["check", "--mode", "no-new"], &no_new_output);
    assert_status("review-due no-new", &no_new, true);
    assert_quiet("review-due no-new", &no_new);
    let no_new_report = assert_saved_json_artifact(
        &no_new_output,
        "review-due no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        no_new_report.pointer("/failed").and_then(Value::as_bool),
        Some(false),
        "review_due is advisory in no-new mode"
    );
    assert_entry_status(&no_new_report, "/outcomes", REVIEW_DUE_ID, "review_due");

    let strict_output = root.join("target/cargo-allow/strict.json");
    let strict = run_command(&root, &["check", "--mode", "strict"], &strict_output);
    assert_status("review-due strict", &strict, false);
    assert_quiet("review-due strict", &strict);
    let strict_report = assert_saved_json_artifact(
        &strict_output,
        "review-due strict",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        strict_report.pointer("/failed").and_then(Value::as_bool),
        Some(true),
        "review_due is blocking in strict mode"
    );
    assert_entry_status(&strict_report, "/outcomes", REVIEW_DUE_ID, "review_due");

    remove_temp_root(root);
}

#[test]
fn baseline_debt_is_advisory_in_no_new_and_blocking_in_strict() {
    let root = create_fixture("baseline-debt-mode", false);
    fs::write(
        root.join("src/lib.rs"),
        "pub fn baseline(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write baseline source: {err}")));
    fs::write(root.join("policy/allow.toml"), baseline_debt_policy())
        .unwrap_or_else(|err| std::panic::panic_any(format!("write baseline policy: {err}")));

    let no_new_output = root.join("target/cargo-allow/no-new.json");
    let no_new = run_command(&root, &["check", "--mode", "no-new"], &no_new_output);
    assert_status("baseline debt no-new", &no_new, true);
    assert_quiet("baseline debt no-new", &no_new);
    let no_new_report = assert_saved_json_artifact(
        &no_new_output,
        "baseline debt no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        no_new_report.pointer("/failed").and_then(Value::as_bool),
        Some(false),
        "baseline debt is advisory in no-new mode"
    );
    assert_entry_status(&no_new_report, "/outcomes", BASELINE_DEBT_ID, "matched");

    let strict_output = root.join("target/cargo-allow/strict.json");
    let strict = run_command(&root, &["check", "--mode", "strict"], &strict_output);
    assert_status("baseline debt strict", &strict, false);
    assert_quiet("baseline debt strict", &strict);
    let strict_report = assert_saved_json_artifact(
        &strict_output,
        "baseline debt strict",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        strict_report.pointer("/failed").and_then(Value::as_bool),
        Some(true),
        "baseline debt is blocking in strict mode"
    );
    assert_entry_status(
        &strict_report,
        "/outcomes",
        BASELINE_DEBT_ID,
        "baseline_debt",
    );

    remove_temp_root(root);
}

#[test]
fn expired_exact_entry_passes_no_new_and_receipt_marks_lifecycle_posture() {
    // #4238 fixtures (a)/(f) end to end: an expired structural entry no
    // longer blocks no-new (candidate mode), the row stays visible as
    // expired, the receipt names the `candidate-mode` lifecycle posture, and
    // the legacy `calendar_expiry_blocks_no_new` flag restores the
    // pre-#4238 blocking posture with a `calendar-expiry-blocking` marker.
    let root = temp_root("expired-exact-no-new");
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create source directory: {err}")));
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy directory: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write expired source: {err}")));
    fs::write(root.join("policy/allow.toml"), expired_exact_policy(false))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write expired policy: {err}")));
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "--no-gpg-sign", "-m", "expired exact fixture"],
    );

    let output = root.join("target/cargo-allow/check.json");
    let receipt = root.join("target/cargo-allow/check.receipt.json");
    let check = run_command_with_receipt(&root, CHECK_NO_NEW_ARGS, &output, &receipt);
    assert_status("expired exact no-new", &check, true);
    assert_quiet("expired exact no-new", &check);
    let report = assert_saved_json_artifact(
        &output,
        "expired exact no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        report.pointer("/failed").and_then(Value::as_bool),
        Some(false),
        "an expired exact entry must not block no-new in candidate mode"
    );
    assert_entry_status(&report, "/outcomes", EXPIRED_ID, "expired");
    let receipt_value = assert_saved_json_artifact(
        &receipt,
        "expired exact receipt",
        allow_report::RECEIPT_SCHEMA_ID,
        "check",
    );
    assert_eq!(
        receipt_value
            .pointer("/lifecycle_posture")
            .and_then(Value::as_str),
        Some("candidate-mode"),
        "default policy must record the candidate-mode lifecycle posture"
    );

    // The legacy flag restores the pre-#4238 posture and flips the marker.
    fs::write(root.join("policy/allow.toml"), expired_exact_policy(true))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write legacy policy: {err}")));
    let legacy_output = root.join("target/cargo-allow/check-legacy.json");
    let legacy_receipt = root.join("target/cargo-allow/check-legacy.receipt.json");
    let legacy =
        run_command_with_receipt(&root, CHECK_NO_NEW_ARGS, &legacy_output, &legacy_receipt);
    assert_status("expired exact legacy no-new", &legacy, false);
    let legacy_receipt_value = assert_saved_json_artifact(
        &legacy_receipt,
        "expired exact legacy receipt",
        allow_report::RECEIPT_SCHEMA_ID,
        "check",
    );
    assert_eq!(
        legacy_receipt_value
            .pointer("/lifecycle_posture")
            .and_then(Value::as_str),
        Some("calendar-expiry-blocking"),
        "the legacy flag must record the calendar-expiry-blocking posture"
    );
    let legacy_report = assert_saved_json_artifact(
        &legacy_output,
        "expired exact legacy no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        legacy_report.pointer("/failed").and_then(Value::as_bool),
        Some(true),
        "the legacy flag must restore blocking behavior for expired outcomes"
    );

    remove_temp_root(root);
}

#[test]
fn malformed_lifecycle_date_fails_closed_at_load() {
    // #4238 fixture (b) at the repository boundary: the loader rejects
    // malformed dates before evaluation, so a malformed `expires` can never
    // ride the advisory Expired annotation to a silent pass (#1804).
    let root = temp_root("malformed-lifecycle-date");
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create source directory: {err}")));
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy directory: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write malformed source: {err}")));
    let malformed_policy =
        expired_exact_policy(false).replace("expires = \"2020-01-01\"", "expires = \"2026-13-40\"");
    fs::write(root.join("policy/allow.toml"), malformed_policy)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write malformed policy: {err}")));
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &[
            "commit",
            "--no-gpg-sign",
            "-m",
            "malformed lifecycle fixture",
        ],
    );

    let output = root.join("target/cargo-allow/check.json");
    let check = run_command(&root, CHECK_NO_NEW_ARGS, &output);
    assert_status("malformed lifecycle date no-new", &check, false);
    let stderr = String::from_utf8_lossy(&check.stderr);
    assert!(
        stderr.contains("invalid expires date"),
        "malformed expires must fail the run with a visible reason: {stderr}"
    );

    remove_temp_root(root);
}

#[test]
fn expiry_extension_requires_change_note_through_diff_gate() {
    // #4238 fixture (g): a date-only renewal (expires extension) stays a
    // review-severity ExpiryExtended policy change; the diff gate requires a
    // revision note for it before the renewal is authorized.
    let root = temp_root("expiry-extension-diff");
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create source directory: {err}")));
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy directory: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write expiry source: {err}")));
    fs::write(root.join("policy/allow.toml"), expiry_policy("2090-01-01"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write expiry base policy: {err}")));
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "--no-gpg-sign", "-m", "expiry extension base"],
    );

    // Extend expiry with no revision note: the diff gate blocks and names
    // the expiry_extended transition.
    fs::write(root.join("policy/allow.toml"), expiry_policy("2099-01-01"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write expiry head policy: {err}")));
    let missing_output = root.join("target/cargo-allow/expiry-missing-note.json");
    let missing = run_diff_with_note_requirement(&root, "", "", &missing_output);
    assert_status("expiry extension without note", &missing, false);
    let missing_changes = policy_changes(&missing_output);
    assert_eq!(
        missing_changes.len(),
        1,
        "unexpected expiry rows: {missing_changes:?}"
    );
    assert_policy_change_fields(
        &missing_output,
        "expiry_extended",
        "allow-expiry",
        "review",
        "retained",
        "review_required",
    );
    let rendered = run_diff_rendered(&root, "human", true);
    assert_status("expiry extension without note (human)", &rendered, false);
    let stderr = String::from_utf8_lossy(&rendered.stderr);
    assert!(
        stderr.contains("change note required: allow-expiry expiry_extended"),
        "missing-note diagnostic should identify the expiry transition: {stderr}"
    );

    // Writing the revision note authorizes the bounded weakening.
    let (before_fingerprint, after_fingerprint) = expiry_fingerprints();
    let note = format!(
        r#"[[records]]
allow_ids = ["allow-expiry"]
change_kinds = ["expiry_extended"]
before_fingerprint = "{before_fingerprint}"
after_fingerprint = "{after_fingerprint}"
"#
    );
    fs::create_dir_all(root.join(".allow/revisions"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create revisions dir: {err}")));
    fs::write(root.join(".allow/revisions/expiry.toml"), note)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write expiry revision note: {err}")));
    let with_note_output = root.join("target/cargo-allow/expiry-with-note.json");
    let with_note = run_diff_with_note_requirement(&root, "", "", &with_note_output);
    assert_status("expiry extension with note", &with_note, true);

    remove_temp_root(root);
}

#[test]
fn expired_broad_glob_entry_blocks_no_new_and_gates_agree() {
    // Review-demanded gate-level fixture (#4238): an expired glob-only entry
    // (no structural identity, no occurrence_limit) re-raises its matched
    // finding as `New`. The real binary must fail `check --mode no-new` with
    // default requirements, agree with `diff --base`, queue the finding as
    // `new` with a blocking worklist posture, and keep failing under the
    // legacy `calendar_expiry_blocks_no_new` flag. Expired exact/structural
    // entries stay advisory (see
    // `expired_exact_entry_passes_no_new_and_receipt_marks_lifecycle_posture`).
    let root = temp_root("expired-broad-no-new");
    fs::create_dir_all(root.join("generated"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create generated directory: {err}")));
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy directory: {err}")));
    fs::write(root.join("generated/data.txt"), "generated payload\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write broad fixture: {err}")));
    fs::write(root.join("policy/allow.toml"), expired_broad_policy(false))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write broad policy: {err}")));
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "--no-gpg-sign", "-m", "expired broad fixture"],
    );

    // Default candidate-mode requirements: the re-raised `New` blocks no-new.
    let output = root.join("target/cargo-allow/check.json");
    let receipt = root.join("target/cargo-allow/check.receipt.json");
    let check = run_command_with_receipt(&root, CHECK_NO_NEW_ARGS, &output, &receipt);
    assert_status("expired broad no-new", &check, false);
    assert_quiet("expired broad no-new", &check);
    let report = assert_saved_json_artifact(
        &output,
        "expired broad no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        report.pointer("/failed").and_then(Value::as_bool),
        Some(true),
        "the re-raised broad-expiry finding must fail the no-new gate"
    );
    assert_outcome_row(
        &report,
        BROAD_EXPIRED_ID,
        "new",
        "broad-matcher authority ends at expiry",
    );
    let receipt_value = assert_saved_json_artifact(
        &receipt,
        "expired broad receipt",
        allow_report::RECEIPT_SCHEMA_ID,
        "check",
    );
    assert_eq!(
        receipt_value
            .pointer("/lifecycle_posture")
            .and_then(Value::as_str),
        Some("candidate-mode"),
        "default policy must record the candidate-mode lifecycle posture"
    );

    // The diff gate counts the same re-raised `New`: the gates agree.
    let diff_output = root.join("target/cargo-allow/diff.json");
    let diff = run_diff(&root, &diff_output, false);
    assert_status("expired broad diff", &diff, false);
    let diff_report = assert_saved_json_artifact(
        &diff_output,
        "expired broad diff",
        "cargo-allow.report.v1",
        "diff",
    );
    assert_eq!(
        diff_report.pointer("/failed").and_then(Value::as_bool),
        Some(true),
        "diff --base must agree with the blocking no-new check"
    );
    assert_outcome_row(
        &diff_report,
        BROAD_EXPIRED_ID,
        "new",
        "broad-matcher authority ends at expiry",
    );

    // The worklist queues the finding as `new` and the summary posture is
    // blocking, not advisory.
    let (worklist_path, worklist_summary_path, worklist_result) =
        run_report_with_common_summary(&root, "broad-worklist", &["worklist"]);
    assert_status("expired broad worklist", &worklist_result, true);
    assert_quiet("expired broad worklist", &worklist_result);
    let worklist = assert_saved_json_artifact(
        &worklist_path,
        "expired broad worklist",
        "cargo-allow.worklist.v1",
        "worklist",
    );
    let reraised_item = worklist
        .pointer("/work_items")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("/work_items should be an array"))
        .iter()
        .find(|item| {
            item.get("allow_id").and_then(Value::as_str) == Some(BROAD_EXPIRED_ID)
                && item.get("status").and_then(Value::as_str) == Some("new")
        })
        .unwrap_or_else(|| {
            std::panic::panic_any(
                "the re-raised broad-expiry finding must be queued with status `new`",
            )
        })
        .clone();
    assert!(
        reraised_item
            .get("message")
            .and_then(Value::as_str)
            .is_some_and(|message| message.contains("broad-matcher authority ends at expiry")),
        "the queued item keeps the broad-expiry message: {reraised_item}"
    );
    let worklist_summary: Value = serde_json::from_str(
        &fs::read_to_string(&worklist_summary_path)
            .unwrap_or_else(|err| std::panic::panic_any(format!("read worklist summary: {err}"))),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("parse worklist summary: {err}")));
    assert_eq!(
        worklist_summary.pointer("/posture").and_then(Value::as_str),
        Some("blocking"),
        "the worklist summary must treat the re-raised finding as blocking"
    );

    // The legacy flag restores the pre-#4238 posture and still blocks.
    fs::write(root.join("policy/allow.toml"), expired_broad_policy(true))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write legacy broad policy: {err}")));
    let legacy_output = root.join("target/cargo-allow/check-legacy.json");
    let legacy_receipt = root.join("target/cargo-allow/check-legacy.receipt.json");
    let legacy =
        run_command_with_receipt(&root, CHECK_NO_NEW_ARGS, &legacy_output, &legacy_receipt);
    assert_status("expired broad legacy no-new", &legacy, false);
    let legacy_report = assert_saved_json_artifact(
        &legacy_output,
        "expired broad legacy no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        legacy_report.pointer("/failed").and_then(Value::as_bool),
        Some(true),
        "the legacy flag must keep the broad-expiry re-raise blocking"
    );
    let legacy_receipt_value = assert_saved_json_artifact(
        &legacy_receipt,
        "expired broad legacy receipt",
        allow_report::RECEIPT_SCHEMA_ID,
        "check",
    );
    assert_eq!(
        legacy_receipt_value
            .pointer("/lifecycle_posture")
            .and_then(Value::as_str),
        Some("calendar-expiry-blocking"),
        "the legacy flag must record the calendar-expiry-blocking posture"
    );

    remove_temp_root(root);
}

fn assert_outcome_row(value: &Value, allow_id: &str, status: &str, message_fragment: &str) {
    let outcomes = value
        .pointer("/outcomes")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("/outcomes should be an array"));
    let row = outcomes
        .iter()
        .find(|row| {
            row.get("allow_id").and_then(Value::as_str) == Some(allow_id)
                && row.get("status").and_then(Value::as_str) == Some(status)
        })
        .unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "no {status} outcome row for {allow_id}: {outcomes:?}"
            ))
        });
    assert!(
        row.get("message")
            .and_then(Value::as_str)
            .is_some_and(|message| message.contains(message_fragment)),
        "{allow_id} {status} row should contain {message_fragment:?}: {row}"
    );
}

#[test]
fn linked_new_finding_keeps_the_entry_and_explains_the_actual_blocker()
-> Result<(), Box<dyn std::error::Error>> {
    for bounded in [false, true] {
        let fixture = fixture_dir::FixtureDir(temp_root("linked-new"));
        let root = fixture.0.as_path();
        fs::create_dir_all(root.join("generated"))?;
        fs::create_dir_all(root.join("policy"))?;
        fs::write(root.join("generated/z.txt"), "retained\n")?;
        let mut policy = expired_broad_policy(false);
        let (kind, guidance, cause) = if bounded {
            fs::write(root.join("generated/a.txt"), "earlier in scan order\n")?;
            policy = policy.replace("[allow.selector]", "occurrence_limit = 1\n[allow.selector]");
            (
                "occurrence_limit_exceeded",
                "unchanged",
                "occurrence_limit = 1",
            )
        } else {
            (
                "new_unreceipted_finding",
                "expired",
                "expired on 2020-01-01",
            )
        };
        let ledger = root.join("policy/allow.toml");
        fs::write(&ledger, &policy)?;
        git(root, &["init"]);
        git(root, &["add", "generated", "policy"]);

        let read = |name, args: &[&str]| -> Result<(Value, Value), Box<dyn std::error::Error>> {
            let (path, summary, result) = run_report_with_common_summary(root, name, args);
            assert_status(name, &result, true);
            Ok((
                serde_json::from_slice(&fs::read(path)?)?,
                serde_json::from_slice(&fs::read(summary)?)?,
            ))
        };
        let (queue, queue_summary) = read("new", &["worklist", "--status", "new"])?;
        let item = queue
            .pointer("/work_items/0")
            .ok_or("missing new finding")?;
        let action = item
            .pointer("/suggested_actions/0")
            .and_then(Value::as_str)
            .ok_or("missing action")?;
        if item.get("item_kind").and_then(Value::as_str) != Some(kind)
            || item.get("path").and_then(Value::as_str) != Some("generated/z.txt")
            || item.get("allow_id").and_then(Value::as_str) != Some(BROAD_EXPIRED_ID)
            || !action.contains(guidance)
            || queue_summary
                .pointer("/primary_action/title")
                .and_then(Value::as_str)
                != Some(action)
            || item
                .pointer("/proof_commands/0")
                .and_then(Value::as_str)
                .is_none()
            || item
                .get("proof_commands")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .any(|text| text.contains("cargo-allow add "))
        {
            return Err(format!("wrong guidance for bounded={bounded}: {item}").into());
        }
        let (_, all) = read("all", &["worklist"])?;
        if !all
            .pointer("/reason/message")
            .and_then(Value::as_str)
            .is_some_and(|s| s.contains(kind) && s.contains("generated/z.txt"))
        {
            return Err(format!("ranked summary hid the blocker: {all}").into());
        }
        let (_, explain) = read("entry", &["explain", BROAD_EXPIRED_ID])?;
        if explain
            .pointer("/primary_action/title")
            .and_then(Value::as_str)
            != Some(action)
        {
            return Err(format!("explain overlooked the new finding: {explain}").into());
        }
        let (why, summary) = read(
            "linked",
            &[
                "why",
                "--kind",
                "generated",
                "--path",
                "generated/z.txt",
                "--line",
                "1",
            ],
        )?;
        if !summary
            .pointer("/reason/message")
            .and_then(Value::as_str)
            .is_some_and(|s| {
                s.contains(BROAD_EXPIRED_ID) && s.contains(cause) && !s.contains("no allow entry")
            })
            || summary
                .pointer("/primary_action/write_posture")
                .and_then(Value::as_str)
                != Some("read_only")
            || why
                .pointer("/next/proof_plans/0/args/0")
                .and_then(Value::as_str)
                != Some("explain")
            || why
                .pointer("/next/proof_plans/0/args/1")
                .and_then(Value::as_str)
                != Some(BROAD_EXPIRED_ID)
            || !why
                .pointer("/next/proof_plans/0/args")
                .and_then(Value::as_array)
                .is_some_and(|args| args.iter().any(|v| v == "--config"))
            || fs::read_to_string(ledger)? != policy
        {
            return Err(format!("why lost the selected entry: {summary} {why}").into());
        }
        for report in [queue_summary, all, explain, summary] {
            if report.get("posture").and_then(Value::as_str) != Some("blocking") {
                return Err(format!("new finding lost blocking posture: {report}").into());
            }
        }
    }
    Ok(())
}

#[test]
fn linked_finding_summaries_follow_the_configured_lane() -> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture_dir::FixtureDir(temp_root("linked-lane"));
    let root = fixture.0.as_path();
    fs::create_dir_all(root.join("generated"))?;
    fs::create_dir_all(root.join("policy"))?;
    fs::write(root.join("generated/a.txt"), "within limit\n")?;
    fs::write(root.join("generated/z.txt"), "over limit\n")?;
    let ledger = root.join("policy/allow.toml");
    let policy = expired_broad_policy(true)
        .replace("[allow.selector]", "occurrence_limit = 1\n[allow.selector]");
    fs::write(&ledger, &policy)?;
    git(root, &["init"]);
    git(root, &["add", "generated", "policy"]);

    for mode in ["blocking", "shadow", "advisory"] {
        // Both expiry and the overrun fail a blocking lane. Neither should
        // be promoted to an enforcing result in the other two lanes.
        let configured = format!("{policy}\n[lanes.generated_code]\nmode = \"{mode}\"\n");
        fs::write(&ledger, &configured)?;
        let expected = if mode == "blocking" {
            "blocking"
        } else {
            "advisory"
        };
        for (name, args) in [
            ("check", CHECK_NO_NEW_ARGS),
            ("entry", &["explain", BROAD_EXPIRED_ID]),
            (
                "finding",
                &[
                    "why",
                    "--kind",
                    "generated",
                    "--path",
                    "generated/z.txt",
                    "--line",
                    "1",
                ],
            ),
            ("queue", &["worklist", "--status", "new"]),
        ] {
            let label = format!("{mode}-{name}");
            let (path, sidecar, result) = run_report_with_common_summary(root, &label, args);
            let exit = i32::from(name == "check" && mode == "blocking");
            let summary: Value = serde_json::from_slice(&fs::read(sidecar)?)?;
            if result.status.code() != Some(exit)
                || summary.get("posture").and_then(Value::as_str) != Some(expected)
            {
                return Err(format!("{label} disagrees with the selected lane: {summary}").into());
            }
            if name == "queue" {
                let queue: Value = serde_json::from_slice(&fs::read(path)?)?;
                if queue
                    .pointer("/work_items/0/item_kind")
                    .and_then(Value::as_str)
                    != Some("occurrence_limit_exceeded")
                {
                    return Err(format!("lost the overrun on the {mode} lane: {queue}").into());
                }
            }
        }
        if fs::read_to_string(&ledger)? != configured {
            return Err(format!("a {mode} query changed the policy").into());
        }
    }
    Ok(())
}

#[test]
fn queue_posture_uses_the_listed_items_and_their_actual_gate_rules()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture_dir::FixtureDir(create_fixture("queue-posture", true));
    let root = fixture.0.as_path();
    let ledger = root.join("policy/allow.toml");
    let configured =
        policy(true).replace("stale_entries_fail = false", "stale_entries_fail = true");
    let cases: &[(&str, &str, &[&str])] = &[
        (
            "missing",
            "advisory",
            &["worklist", "--item-kind", "missing_evidence"],
        ),
        (
            "weak",
            "advisory",
            &["worklist", "--item-kind", "weak_evidence_reference"],
        ),
        (
            "broken",
            "blocking",
            &["worklist", "--item-kind", "broken_evidence_link"],
        ),
        ("stale", "blocking", &["worklist", "--status", "stale"]),
        ("entry", "blocking", &["explain", STALE_ID]),
    ];
    for &(name, expected, args) in cases {
        for shadow in [false, true] {
            let mut text = configured.clone();
            if shadow {
                text.push_str("\n[lanes.panic]\nmode = \"shadow\"\n");
            }
            fs::write(&ledger, text)?;
            let label = format!("{name}-shadow-{shadow}");
            let (_, sidecar, result) = run_report_with_common_summary(root, &label, args);
            assert_status(&label, &result, true);
            let summary: Value = serde_json::from_slice(&fs::read(sidecar)?)?;
            // Broken local links still fail the check independently of the
            // source lane. A stale entry follows that lane's enforcement.
            let posture = if shadow && matches!(name, "entry" | "stale") {
                "advisory"
            } else {
                expected
            };
            if summary.get("posture").and_then(Value::as_str) != Some(posture)
                || summary.get("result_class").and_then(Value::as_str) != Some("findings")
            {
                return Err(format!("wrong {label} posture: {summary}").into());
            }
        }
    }
    Ok(())
}

fn expired_broad_policy(calendar_expiry_blocks_no_new: bool) -> String {
    let flag = if calendar_expiry_blocks_no_new {
        "\ncalendar_expiry_blocks_no_new = true\n"
    } else {
        ""
    };
    format!(
        r#"schema_version = "0.1"
policy = "cargo-allow"

[workspace]
ignored = ["policy/**", "target/**"]

[requirements]{flag}

[[allow]]
id = "{BROAD_EXPIRED_ID}"
kind = "generated_code"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture pins broad-matcher expiry authority for a glob-only entry."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
expires = "2020-01-01"

[allow.selector]
glob = "generated/**"
"#
    )
}

fn expired_exact_policy(calendar_expiry_blocks_no_new: bool) -> String {
    let flag = if calendar_expiry_blocks_no_new {
        "\ncalendar_expiry_blocks_no_new = true\n"
    } else {
        ""
    };
    format!(
        r#"schema_version = "0.1"
policy = "cargo-allow"

[workspace]
ignored = ["policy/**", "target/**"]

[requirements]{flag}

[[allow]]
id = "allow-expired"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture pins candidate-mode lifecycle authority for an expired structural entry."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
expires = "2020-01-01"

[allow.selector]
ast_kind = "method_call"
container = "load"
callee = "unwrap"
"#
    )
}

fn expiry_policy(expires: &str) -> String {
    format!(
        r#"schema_version = "0.1"
policy = "cargo-allow"

[workspace]
ignored = ["policy/**", "target/**"]

[[allow]]
id = "allow-expiry"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture pins the change-note law for date-only renewals."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
expires = "{expires}"

[allow.selector]
ast_kind = "method_call"
container = "load"
callee = "unwrap"
"#
    )
}

fn expiry_fingerprints() -> (String, String) {
    let base = allow_policy::parse_policy(&expiry_policy("2090-01-01"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("parse expiry base policy: {err}")));
    let head = allow_policy::parse_policy(&expiry_policy("2099-01-01"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("parse expiry head policy: {err}")));
    let base_entry = base
        .allow
        .first()
        .unwrap_or_else(|| std::panic::panic_any("expiry base policy has no entry"));
    let head_entry = head
        .allow
        .first()
        .unwrap_or_else(|| std::panic::panic_any("expiry head policy has no entry"));
    (
        allow_entry_content_fingerprint(base_entry),
        allow_entry_content_fingerprint(head_entry),
    )
}

fn check_mirror_guidance(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    // All source findings match. The only item requiring review is in
    // federation metadata, outside the list of match outcomes.
    for (name, args) in [("audit", AUDIT_ARGS), ("check", CHECK_NO_NEW_ARGS)] {
        let (path, summary, result) = run_report_with_common_summary(root, name, args);
        assert_status(name, &result, true);
        let report: Value = serde_json::from_slice(&fs::read(path)?)?;
        let sidecar: Value = serde_json::from_slice(&fs::read(summary)?)?;
        assert_report_advisory_count(&report, "mirror_divergence", 1);
        assert_report_advisory_count(&report, "review_items", 1);
        if sidecar.get("posture").and_then(Value::as_str) != Some("advisory")
            || sidecar.get("result_class").and_then(Value::as_str) != Some("findings")
        {
            return Err(format!("{name} hid the mirror finding: {sidecar}").into());
        }
        let argv = sidecar
            .pointer("/primary_action/args")
            .and_then(Value::as_array)
            .ok_or("missing mirror inspection command")?
            .iter()
            .map(|arg| arg.as_str().ok_or("non-string argument"))
            .collect::<Result<Vec<_>, _>>()?;
        if argv.first() != Some(&"worklist") {
            return Err(format!("unexpected mirror guidance: {argv:?}").into());
        }
        let replay = cargo_allow_command().args(argv).output()?;
        assert_status("inspect mirror", &replay, true);
        let queue = serde_json::from_slice(&replay.stdout)?;
        assert_work_item_ledger(
            &queue,
            "mirror_divergence",
            MIRROR_LEDGER_ID,
            MIRROR_LEDGER_PATH,
            "mirror",
            "advisory",
        );
    }
    Ok(())
}

#[test]
fn mirror_divergence_projects_across_check_worklist_and_doctor()
-> Result<(), Box<dyn std::error::Error>> {
    let fixture = fixture_dir::FixtureDir(create_mirror_divergence_fixture());
    let root = fixture.0.as_path();
    let config = root.join(".allow/config.toml");
    let registry = fs::read_to_string(&config)?;
    let expiry = registry
        .lines()
        .find(|line| line.starts_with("expiry = "))
        .ok_or("missing mirror deadline")?;
    // The example's literal date must not turn the advisory control red
    // as the calendar advances. Keep the same mirror on both sides.
    let today = allow_core::SimpleDate::today_utc_approx();
    let deadline =
        |days| registry.replace(expiry, &format!("expiry = \"{}\"", today.add_days(days)));
    fs::write(&config, deadline(30))?;
    let check_output = root.join("target/cargo-allow/check.json");
    let check_receipt = root.join("target/cargo-allow/check.receipt.json");
    let check = run_command_with_receipt(root, CHECK_NO_NEW_ARGS, &check_output, &check_receipt);
    assert_status("mirror divergence no-new", &check, true);
    assert_quiet("mirror divergence no-new", &check);
    let check_report = assert_saved_json_artifact(
        &check_output,
        "mirror divergence no-new",
        "cargo-allow.report.v1",
        "check",
    );
    assert_eq!(
        check_report.pointer("/failed").and_then(Value::as_bool),
        Some(false),
        "mirror divergence remains advisory in no-new mode"
    );

    let check_receipt = assert_saved_json_artifact(
        &check_receipt,
        "mirror divergence receipt",
        allow_report::RECEIPT_SCHEMA_ID,
        "check",
    );
    assert_eq!(
        check_receipt
            .pointer("/federation/divergence_summary/counts_by_kind/0/kind")
            .and_then(Value::as_str),
        Some("mirror_divergence"),
        "check receipt should retain the divergence kind"
    );
    assert_eq!(
        check_receipt
            .pointer("/federation/divergence_summary/counts_by_kind/0/count")
            .and_then(Value::as_u64),
        Some(1),
        "check receipt should retain the divergence count"
    );
    assert_eq!(
        check_receipt
            .pointer("/advisory/mirror_divergence")
            .and_then(Value::as_u64),
        Some(1),
        "check receipt should report mirror divergence as advisory"
    );
    validate_receipt_count(&check_receipt, "/advisory/mirror_divergence")?;
    check_mirror_guidance(root)?;

    let (worklist_path, worklist_result) = run_report(root, "mirror-worklist", &["worklist"]);
    assert_status("mirror divergence worklist", &worklist_result, true);
    assert_quiet("mirror divergence worklist", &worklist_result);
    let worklist = assert_saved_json_artifact(
        &worklist_path,
        "mirror divergence worklist",
        "cargo-allow.worklist.v1",
        "worklist",
    );
    assert_work_item_ledger(
        &worklist,
        "mirror_divergence",
        MIRROR_LEDGER_ID,
        MIRROR_LEDGER_PATH,
        "mirror",
        "advisory",
    );

    let (doctor_path, doctor_result) = run_report(root, "mirror-doctor", &["doctor"]);
    assert_status("mirror divergence doctor", &doctor_result, true);
    assert_quiet("mirror divergence doctor", &doctor_result);
    let doctor = assert_saved_json_artifact(
        &doctor_path,
        "mirror divergence doctor",
        "cargo-allow.doctor.v1",
        "doctor",
    );
    assert_eq!(
        doctor
            .pointer("/federation/divergences/0/kind")
            .and_then(Value::as_str),
        Some("mirror_divergence"),
        "doctor should report the runtime divergence kind"
    );
    let ledger_ids = doctor
        .pointer("/federation/divergences/0/ledger_ids")
        .and_then(Value::as_array)
        .unwrap_or_else(|| {
            std::panic::panic_any("doctor divergence ledger IDs should be an array")
        });
    assert!(
        ledger_ids
            .iter()
            .any(|id| id.as_str() == Some(MIRROR_LEDGER_ID)),
        "doctor should retain mirror ledger provenance: {doctor}"
    );
    let schema: Value =
        serde_json::from_str(include_str!("../../../docs/schemas/doctor.schema.json"))?;
    let validator = jsonschema::validator_for(&schema)?;
    validator
        .validate(&doctor)
        .map_err(|error| error.to_string())?;
    let mut invalid = doctor;
    *invalid
        .pointer_mut("/federation/divergences/0/ledger_ids")
        .ok_or("missing doctor ledger IDs")? = json!([42]);
    if validator.is_valid(&invalid) {
        return Err("doctor schema accepted a numeric ledger ID".into());
    }

    for (name, expected) in [("active", "advisory"), ("expired", "blocking")] {
        if name == "expired" {
            fs::write(&config, deadline(-30))?;
            let receipt = root.join("target/drain.receipt.json");
            let result = run_command_with_receipt(
                root,
                CHECK_NO_NEW_ARGS,
                &root.join("target/drain.json"),
                &receipt,
            );
            if result.status.code() != Some(1) {
                return Err(format!("expired drain did not fail no-new: {result:?}").into());
            }
            let data: Value = serde_json::from_slice(&fs::read(receipt)?)?;
            validate_receipt_count(&data, "/counts/blocking_divergence")?;
            if data.pointer("/advisory/blocking_divergence").is_some() {
                return Err("blocking divergence appeared in the advisory tally".into());
            }
        }
        let (_, sidecar, result) = run_report_with_common_summary(
            root,
            name,
            &["worklist", "--item-kind", "mirror_divergence"],
        );
        assert_status(name, &result, true);
        let summary: Value = serde_json::from_slice(&fs::read(sidecar)?)?;
        if summary.get("posture").and_then(Value::as_str) != Some(expected)
            || summary.get("result_class").and_then(Value::as_str) != Some("findings")
        {
            return Err(format!("wrong {name} drain posture: {summary}").into());
        }
    }
    Ok(())
}

fn create_fixture(label: &str, include_expired: bool) -> PathBuf {
    let root = temp_root(label);
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create source directory: {err}")));
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy directory: {err}")));
    let source = if include_expired {
        "pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\npub fn reload(value: Option<u8>) -> u8 { value.unwrap() }\npub fn relocate(value: Option<u8>) -> u8 { value.unwrap() }\npub fn reserve(value: Option<u8>) -> u8 { let first = value.unwrap(); first + value.unwrap() }\npub fn missing_evidence(value: Option<u8>) -> u8 { value.unwrap() }\npub fn broken_evidence(value: Option<u8>) -> u8 { value.unwrap() }\npub fn weak_evidence(value: Option<u8>) -> u8 { value.unwrap() }\npub fn baseline(value: Option<u8>) -> u8 { value.unwrap() }\n"
    } else {
        "pub fn reload(value: Option<u8>) -> u8 { value.unwrap() }\n"
    };
    fs::write(root.join("src/lib.rs"), source)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write source fixture: {err}")));
    fs::write(root.join("policy/allow.toml"), policy(include_expired))
        .unwrap_or_else(|err| std::panic::panic_any(format!("write policy fixture: {err}")));

    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "--no-gpg-sign", "-m", "lifecycle corpus fixture"],
    );
    root
}

fn create_mirror_divergence_fixture() -> PathBuf {
    let root = temp_root("mirror-divergence");
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create source directory: {err}")));
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy directory: {err}")));
    fs::create_dir_all(root.join(".allow/mirror"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create mirror directory: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write source fixture: {err}")));
    fs::write(root.join("policy/allow.toml"), mirror_canonical_policy())
        .unwrap_or_else(|err| std::panic::panic_any(format!("write canonical policy: {err}")));
    fs::write(
        root.join(MIRROR_LEDGER_PATH),
        "schema_version = \"0.1\"\npolicy = \"cargo-allow\"\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write mirror policy: {err}")));
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/federation/canonical-mirror-drain-config.toml"),
        root.join(".allow/config.toml"),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("copy federation config: {err}")));

    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "--no-gpg-sign", "-m", "mirror divergence fixture"],
    );
    root
}

fn create_policy_change_fixture(label: &str, base_scope: &str) -> PathBuf {
    let root = temp_root(label);
    fs::create_dir_all(root.join("src"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create source directory: {err}")));
    fs::create_dir_all(root.join("policy"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create policy directory: {err}")));
    fs::write(
        root.join("src/lib.rs"),
        "pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\n",
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("write transition source: {err}")));
    let policy = if base_scope.contains('*') {
        policy_with_glob(base_scope)
    } else {
        policy_with_scope(base_scope)
    };
    fs::write(root.join("policy/allow.toml"), policy)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write transition policy: {err}")));
    git(&root, &["init"]);
    git(
        &root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(&root, &["config", "user.name", "cargo-allow test"]);
    git(&root, &["add", "."]);
    git(
        &root,
        &["commit", "--no-gpg-sign", "-m", "policy transition fixture"],
    );
    root
}

fn policy_with_scope(scope: &str) -> String {
    transition_policy(&format!("path = \"{scope}\""))
}

fn policy_with_glob(glob: &str) -> String {
    transition_policy(&format!("glob = \"{glob}\""))
}

fn policy_with_occurrence_limit(limit: u32) -> String {
    policy_with_scope("src/lib.rs").replace(
        "reason = \"fixture transition\"",
        &format!("occurrence_limit = {limit}\nreason = \"fixture transition\""),
    )
}

fn transition_policy(scope: &str) -> String {
    format!(
        r#"schema_version = "0.1"
policy = "cargo-allow"

[workspace]
ignored = ["policy/**", "target/**"]

[[allow]]
id = "allow-transition"
kind = "panic"
family = "unwrap"
{scope}
owner = "core"
classification = "reviewed_exception"
reason = "fixture transition"
evidence = ["test:lifecycle_corpus"]
created = "2026-06-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "load"
callee = "unwrap"
"#
    )
}

fn transition_fingerprints(base_policy: &str, head_policy: &str) -> (String, String) {
    let base = allow_policy::parse_policy(base_policy).unwrap_or_else(|err| {
        std::panic::panic_any(format!("parse base transition policy: {err}"))
    });
    let head = allow_policy::parse_policy(head_policy).unwrap_or_else(|err| {
        std::panic::panic_any(format!("parse head transition policy: {err}"))
    });
    let base_entry = base
        .allow
        .first()
        .unwrap_or_else(|| std::panic::panic_any("base transition policy has no entry"));
    let head_entry = head
        .allow
        .first()
        .unwrap_or_else(|| std::panic::panic_any("head transition policy has no entry"));
    (
        allow_entry_content_fingerprint(base_entry),
        allow_entry_content_fingerprint(head_entry),
    )
}

fn write_revision_note(root: &Path, before_fingerprint: &str, after_fingerprint: &str) {
    let note = format!(
        r#"[[records]]
allow_ids = ["allow-transition"]
change_kinds = ["occurrence_limit_loosened"]
before_fingerprint = "{before_fingerprint}"
after_fingerprint = "{after_fingerprint}"
"#
    );
    fs::write(root.join(".allow/revisions/transition.toml"), note)
        .unwrap_or_else(|err| std::panic::panic_any(format!("write revision note: {err}")));
}

fn run_diff_with_note_requirement(
    root: &Path,
    _base_policy: &str,
    _head_policy: &str,
    output: &Path,
) -> Output {
    run_diff(root, output, true)
}

fn run_diff_with_template(
    root: &Path,
    _base_policy: &str,
    _head_policy: &str,
    output: &Path,
    template: &Path,
) -> Output {
    let mut command = cargo_allow_command();
    command
        .args(["diff", "--base", "HEAD"])
        .arg("--root")
        .arg(root)
        .arg("--config")
        .arg(root.join("policy/allow.toml"))
        .args(["--format", "json", "--output"])
        .arg(output)
        .args([
            "--require-change-note",
            "--revisions-dir",
            ".allow/revisions",
        ])
        .arg("--write-change-note-template")
        .arg(template);
    command
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run template diff: {err}")))
}

fn run_diff(root: &Path, output: &Path, require_change_note: bool) -> Output {
    let mut command = cargo_allow_command();
    command
        .args(["diff", "--base", "HEAD"])
        .arg("--root")
        .arg(root)
        .arg("--config")
        .arg(root.join("policy/allow.toml"))
        .args(["--format", "json", "--output"])
        .arg(output);
    if require_change_note {
        command
            .arg("--require-change-note")
            .args(["--revisions-dir", ".allow/revisions"]);
    }
    command
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run transition diff: {err}")))
}

/// Run `diff` in a non-JSON render format, capturing stdout. Unlike
/// [`run_diff`], no `--output` file is written, so the human/markdown render is
/// returned on stdout for cross-format agreement checks.
fn run_diff_rendered(root: &Path, format: &str, require_change_note: bool) -> Output {
    let mut command = cargo_allow_command();
    command
        .args(["diff", "--base", "HEAD"])
        .arg("--root")
        .arg(root)
        .arg("--config")
        .arg(root.join("policy/allow.toml"))
        .args(["--format", format]);
    if require_change_note {
        command
            .arg("--require-change-note")
            .args(["--revisions-dir", ".allow/revisions"]);
    }
    command
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run {format} diff: {err}")))
}

fn policy_changes(output: &Path) -> Vec<Value> {
    let text = fs::read_to_string(output)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read diff output: {err}")));
    let value: Value = serde_json::from_str(&text)
        .unwrap_or_else(|err| std::panic::panic_any(format!("parse diff output: {err}")));
    value
        .pointer("/diff/policy_changes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| std::panic::panic_any("diff policy_changes should be an array"))
}

fn assert_policy_change_fields(
    output: &Path,
    kind: &str,
    allow_id: &str,
    severity: &str,
    movement: &str,
    posture_delta: &str,
) {
    let changes = policy_changes(output);
    let change = changes
        .first()
        .unwrap_or_else(|| std::panic::panic_any("expected one policy change"));
    assert_eq!(change.get("kind").and_then(Value::as_str), Some(kind));
    assert_eq!(
        change.get("allow_id").and_then(Value::as_str),
        Some(allow_id)
    );
    assert_eq!(
        change.get("severity").and_then(Value::as_str),
        Some(severity)
    );
    assert_eq!(
        change.get("movement").and_then(Value::as_str),
        Some(movement)
    );
    assert_eq!(
        change.get("posture_delta").and_then(Value::as_str),
        Some(posture_delta)
    );
}

fn mirror_canonical_policy() -> &'static str {
    r#"schema_version = "0.1"
policy = "cargo-allow"
owner = "core/policy"
status = "active"

[workspace]
root = "."
inventory = "git-tracked"
ignored = [".allow/**", "policy/**", "target/**"]
generated = ["target/**", "vendor/**"]

[requirements]
owner_required = true
reason_required = true
classification_required = true
evidence_required = false
expires_or_review_after_required = true
allow_bare_allow_attributes = false
lint_policy_id_required = false
stale_entries_fail = false

[requirements.unsafe]
evidence_required = true
safety_comment_required = false

[[allow]]
id = "canonical-only"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The canonical fixture entry is intentionally absent from the mirror."
evidence = ["test:lifecycle_corpus"]
created = "2026-07-14"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "load"
callee = "unwrap"
"#
}

fn policy(include_expired: bool) -> String {
    // The baseline_debt entry must stay live and matched in the corpus
    // outcomes, so its lifecycle dates are computed relative to today
    // instead of hardcoded calendar days the test would eventually sail
    // past. baseline_debt expiry is validated against the 120-day window
    // from creation, so created moves with the computed expiry.
    let baseline_created = allow_core::SimpleDate::today_utc_approx().add_days(-30);
    let baseline_expires = allow_core::SimpleDate::today_utc_approx().add_days(30);
    let expired = if include_expired {
        format!(
            r#"
[[allow]]
id = "{EXPIRED_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture intentionally unwraps after callers provide Some values."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
expires = "2020-01-01"

[allow.selector]
ast_kind = "method_call"
container = "load"
callee = "unwrap"
"#
        )
    } else {
        String::new()
    };
    let additional = if include_expired {
        format!(
            r#"
[[allow]]
id = "{STALE_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture keeps one stale policy entry for lifecycle review."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "gone"
callee = "unwrap"

[[allow]]
id = "{DRIFT_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture moves one allow entry away from its recorded location."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "relocate"
callee = "unwrap"

[allow.last_seen]
line = 99
column = 1

[[allow]]
id = "{HEADROOM_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture reserves one additional occurrence for a later match."
evidence = ["test:lifecycle_corpus"]
occurrence_limit = 3
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "reserve"
callee = "unwrap"

[[allow]]
id = "{MISSING_EVIDENCE_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture keeps one matched entry without evidence for lifecycle repair."
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "missing_evidence"
callee = "unwrap"

[[allow]]
id = "{BROKEN_EVIDENCE_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture keeps one broken local evidence reference for lifecycle repair."
evidence = ["doc:docs/missing-evidence.md"]
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "broken_evidence"
callee = "unwrap"

[[allow]]
id = "{WEAK_EVIDENCE_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture keeps one weak evidence reference for lifecycle repair."
evidence = ["spreadsheet:manual-review"]
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "weak_evidence"
callee = "unwrap"

[[allow]]
id = "{BASELINE_DEBT_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "generated"
classification = "baseline_debt"
reason = "The fixture keeps generated baseline debt for human review."
created = "{baseline_created}"
expires = "{baseline_expires}"

[allow.selector]
ast_kind = "method_call"
container = "baseline"
callee = "unwrap"
"#
        )
    } else {
        String::new()
    };
    format!(
        r#"schema_version = "0.1"
policy = "cargo-allow"
owner = "core/policy"
status = "active"

[workspace]
root = "."
inventory = "git-tracked"
ignored = ["policy/**", "target/**"]
generated = ["target/**", "vendor/**"]

[requirements]
owner_required = true
reason_required = true
classification_required = true
evidence_required = false
expires_or_review_after_required = true
allow_bare_allow_attributes = false
lint_policy_id_required = false
stale_entries_fail = false

[requirements.unsafe]
evidence_required = true
safety_comment_required = false
{expired}
{additional}
[[allow]]
id = "{REVIEW_DUE_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture intentionally unwraps after callers provide Some values."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
review_after = "2020-01-01"

[allow.selector]
ast_kind = "method_call"
container = "reload"
callee = "unwrap"
"#
    )
}

fn stale_drift_policy() -> String {
    format!(
        r#"schema_version = "0.1"
policy = "cargo-allow"
owner = "core/policy"
status = "active"

[workspace]
root = "."
inventory = "git-tracked"
ignored = ["policy/**", "target/**"]
generated = ["target/**", "vendor/**"]

[requirements]
owner_required = true
reason_required = true
classification_required = true
evidence_required = false
expires_or_review_after_required = true
allow_bare_allow_attributes = false
lint_policy_id_required = false
stale_entries_fail = false

[requirements.unsafe]
evidence_required = true
safety_comment_required = false

[[allow]]
id = "{STALE_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture keeps one stale policy entry for lifecycle review."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "gone"
callee = "unwrap"

[[allow]]
id = "{DRIFT_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "core"
classification = "reviewed_exception"
reason = "The fixture moves one allow entry away from its recorded location."
evidence = ["test:lifecycle_corpus"]
created = "2019-01-01"
review_after = "2099-01-01"

[allow.selector]
ast_kind = "method_call"
container = "relocate"
callee = "unwrap"

[allow.last_seen]
line = 99
column = 1
"#
    )
}

fn baseline_debt_policy() -> String {
    // The entry must stay live and advisory in no-new mode, so its lifecycle
    // dates are computed relative to today; baseline_debt expiry is
    // validated against the 120-day window from creation, so created moves
    // with the computed expiry.
    let created = allow_core::SimpleDate::today_utc_approx().add_days(-30);
    let expires = allow_core::SimpleDate::today_utc_approx().add_days(30);
    format!(
        r#"schema_version = "0.1"
policy = "cargo-allow"
owner = "core/policy"
status = "active"

[workspace]
root = "."
inventory = "git-tracked"
ignored = ["policy/**", "target/**"]
generated = ["target/**", "vendor/**"]

[requirements]
owner_required = true
reason_required = true
classification_required = true
evidence_required = false
expires_or_review_after_required = true
allow_bare_allow_attributes = false
lint_policy_id_required = false
stale_entries_fail = false

[[allow]]
id = "{BASELINE_DEBT_ID}"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "generated"
classification = "baseline_debt"
reason = "Generated baseline debt remains for human review."
created = "{created}"
expires = "{expires}"

[allow.selector]
ast_kind = "method_call"
container = "baseline"
callee = "unwrap"
"#
    )
}

fn run_report(root: &Path, name: &str, args: &[&str]) -> (PathBuf, Output) {
    let output = root.join(format!("target/cargo-allow/{name}.json"));
    let result = run_command(root, args, &output);
    (output, result)
}

fn run_report_with_common_summary(
    root: &Path,
    name: &str,
    args: &[&str],
) -> (PathBuf, PathBuf, Output) {
    let output = root.join(format!("target/cargo-allow/{name}.json"));
    let summary = root.join(format!("target/cargo-allow/{name}-common.json"));
    let result = cargo_allow_command()
        .arg("--command-summary-output")
        .arg(&summary)
        .args(args)
        .arg("--root")
        .arg(root)
        .arg("--config")
        .arg(root.join("policy/allow.toml"))
        .arg("--format")
        .arg("json")
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow {args:?}: {err}")));
    (output, summary, result)
}

fn run_command(root: &Path, args: &[&str], output: &Path) -> Output {
    cargo_allow_command()
        .args(args)
        .arg("--root")
        .arg(root)
        .arg("--config")
        .arg(root.join("policy/allow.toml"))
        .arg("--format")
        .arg("json")
        .arg("--output")
        .arg(output)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow {args:?}: {err}")))
}

fn run_command_with_receipt(root: &Path, args: &[&str], output: &Path, receipt: &Path) -> Output {
    cargo_allow_command()
        .args(args)
        .arg("--root")
        .arg(root)
        .arg("--config")
        .arg(root.join("policy/allow.toml"))
        .arg("--format")
        .arg("json")
        .arg("--output")
        .arg(output)
        .arg("--receipt")
        .arg(receipt)
        .output()
        .unwrap_or_else(|err| {
            std::panic::panic_any(format!("run cargo-allow {args:?} with receipt: {err}"))
        })
}

fn assert_quiet(command: &str, result: &Output) {
    assert_stdout_empty(command, result, "--output should not emit report JSON");
    assert_stderr_empty(command, result, "--output should not emit status text");
}

fn assert_explain_status(value: &Value, allow_id: &str, status: &str) {
    assert_eq!(
        value.pointer("/allow_entry/id").and_then(Value::as_str),
        Some(allow_id),
        "explain should retain the allow ID"
    );
    assert_eq!(
        value
            .pointer("/summary/current_status")
            .and_then(Value::as_str),
        Some(status),
        "{allow_id} explain status"
    );
}

fn assert_entry_status(value: &Value, collection_pointer: &str, allow_id: &str, status: &str) {
    let entries = value
        .pointer(collection_pointer)
        .and_then(Value::as_array)
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("{collection_pointer} should be an array"))
        });
    let entry = entries
        .iter()
        .find(|entry| {
            entry.get("allow_id").and_then(Value::as_str) == Some(allow_id)
                || entry.get("id").and_then(Value::as_str) == Some(allow_id)
        })
        .unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "{allow_id} missing from {collection_pointer}: {entries:?}"
            ))
        });
    assert_eq!(
        entry.get("status").and_then(Value::as_str),
        Some(status),
        "{allow_id} status in {collection_pointer}"
    );
}

fn assert_entry_matches(value: &Value, allow_id: &str, matches: u64) {
    let entries = value
        .pointer("/allow_entries")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("/allow_entries should be an array"));
    let entry = entries
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(allow_id))
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("{allow_id} missing from /allow_entries"))
        });
    assert_eq!(
        entry.get("matches").and_then(Value::as_u64),
        Some(matches),
        "{allow_id} current match count"
    );
}

fn assert_entry_count(value: &Value, allow_id: &str, field: &str, count: u64) {
    let entries = value
        .pointer("/allow_entries")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("/allow_entries should be an array"));
    let entry = entries
        .iter()
        .find(|entry| entry.get("id").and_then(Value::as_str) == Some(allow_id))
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("{allow_id} missing from /allow_entries"))
        });
    assert_eq!(
        entry.get(field).and_then(Value::as_u64),
        Some(count),
        "{allow_id} {field}"
    );
}

fn assert_explain_evidence_status(value: &Value, status: &str) {
    assert_eq!(
        value
            .pointer("/evidence_references/0/status")
            .and_then(Value::as_str),
        Some(status),
        "explain evidence status"
    );
}

fn assert_work_item_kind(value: &Value, allow_id: &str, kind: &str) {
    let items = value
        .pointer("/work_items")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("/work_items should be an array"));
    let item = items
        .iter()
        .find(|item| item.get("allow_id").and_then(Value::as_str) == Some(allow_id))
        .unwrap_or_else(|| std::panic::panic_any(format!("{allow_id} missing from /work_items")));
    assert_eq!(
        item.get("kind").and_then(Value::as_str),
        Some(kind),
        "{allow_id} work item kind"
    );
}

fn assert_work_item_ledger(
    value: &Value,
    kind: &str,
    ledger_id: &str,
    ledger_path: &str,
    role: &str,
    mode: &str,
) {
    let items = value
        .pointer("/work_items")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("/work_items should be an array"));
    let item = items
        .iter()
        .find(|item| item.get("kind").and_then(Value::as_str) == Some(kind))
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("{kind} missing from /work_items: {items:?}"))
        });
    assert_eq!(
        item.get("ledger_id").and_then(Value::as_str),
        Some(ledger_id)
    );
    assert_eq!(
        item.get("ledger_path").and_then(Value::as_str),
        Some(ledger_path)
    );
    assert_eq!(item.get("role").and_then(Value::as_str), Some(role));
    assert_eq!(item.get("mode").and_then(Value::as_str), Some(mode));
}

fn assert_work_item_message(value: &Value, allow_id: &str, fragment: &str) {
    let items = value
        .pointer("/work_items")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("/work_items should be an array"));
    let item = items
        .iter()
        .find(|item| item.get("allow_id").and_then(Value::as_str) == Some(allow_id))
        .unwrap_or_else(|| std::panic::panic_any(format!("{allow_id} missing from /work_items")));
    let message = item
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or_else(|| std::panic::panic_any(format!("{allow_id} work item has no message")));
    assert!(
        message.contains(fragment),
        "{allow_id} work item message should contain {fragment:?}: {message}"
    );
}

fn assert_report_advisory_count(value: &Value, advisory: &str, count: u64) {
    assert_eq!(
        value
            .pointer(&format!("/trend/{advisory}"))
            .and_then(Value::as_u64),
        Some(count),
        "report trend should expose {advisory} count"
    );
}

fn assert_report_summary_count(value: &Value, field: &str, count: u64) {
    assert_eq!(
        value
            .pointer(&format!("/summary/{field}"))
            .and_then(Value::as_u64),
        Some(count),
        "report summary should expose {field} count"
    );
}

fn git(root: &Path, args: &[&str]) {
    let output = isolated("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("git {args:?}: {err}")));
    if !output.status.success() {
        std::panic::panic_any(format!(
            "git {args:?} failed: stdout=`{}` stderr=`{}`",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }
}

#[test]
fn repair_routes_converge_into_refresh_and_prune_mutation_previews() {
    let root = create_fixture("repair-route-convergence", true);
    let policy_path = root.join("policy/allow.toml");
    let policy_text = fs::read_to_string(&policy_path)
        .unwrap_or_else(|err| std::panic::panic_any(format!("read repair policy: {err}")));
    fs::write(
        &policy_path,
        policy_text.replace(
            "evidence = [\"doc:docs/missing-evidence.md\"]",
            "evidence = [\"test:lifecycle_corpus\"]",
        ),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("prepare repair policy: {err}")));

    let (worklist_path, worklist_result) = run_report(&root, "repair-worklist", &["worklist"]);
    assert_status("repair route worklist", &worklist_result, true);
    assert_quiet("repair route worklist", &worklist_result);
    let worklist = assert_saved_json_artifact(
        &worklist_path,
        "repair route worklist",
        "cargo-allow.worklist.v1",
        "worklist",
    );
    let stale_item = worklist
        .pointer("/work_items")
        .and_then(Value::as_array)
        .and_then(|items| {
            items
                .iter()
                .find(|item| item.get("allow_id").and_then(Value::as_str) == Some(STALE_ID))
        })
        .unwrap_or_else(|| std::panic::panic_any("stale work item should be projected"));
    assert_eq!(
        stale_item.get("status").and_then(Value::as_str),
        Some("stale")
    );
    assert!(
        stale_item
            .pointer("/proof_commands")
            .and_then(Value::as_array)
            .is_some_and(|commands| {
                commands.iter().any(|command| {
                    command
                        .as_str()
                        .is_some_and(|command| command.contains("prune --stale --dry-run"))
                })
            }),
        "stale work item should route to prune preview"
    );

    let (refresh_preview_path, refresh_preview_result) = run_report(
        &root,
        "refresh-preview",
        &["refresh", "--allow-id", DRIFT_ID, "--dry-run"],
    );
    assert_status("refresh preview", &refresh_preview_result, true);
    assert_quiet("refresh preview", &refresh_preview_result);
    let refresh_preview = assert_saved_json_artifact(
        &refresh_preview_path,
        "refresh preview",
        "cargo-allow.refresh.v1",
        "refresh",
    );
    assert_eq!(
        refresh_preview
            .pointer("/summary/entry_id")
            .and_then(Value::as_str),
        Some(DRIFT_ID)
    );
    assert_eq!(
        refresh_preview
            .pointer("/mode/write_requested")
            .and_then(Value::as_bool),
        Some(false)
    );
    assert_eq!(
        refresh_preview
            .pointer("/mutation_receipt/changed_allow_ids/0")
            .and_then(Value::as_str),
        Some(DRIFT_ID)
    );

    let (refresh_write_path, refresh_write_result) = run_report(
        &root,
        "refresh-write",
        &["refresh", "--allow-id", DRIFT_ID, "--write"],
    );
    assert_status("refresh write", &refresh_write_result, true);
    assert_quiet("refresh write", &refresh_write_result);
    let refresh_write = assert_saved_json_artifact(
        &refresh_write_path,
        "refresh write",
        "cargo-allow.refresh.v1",
        "refresh",
    );
    assert_eq!(
        refresh_write
            .pointer("/mutation_receipt/result")
            .and_then(Value::as_str),
        Some("written")
    );
    assert_eq!(
        refresh_write
            .pointer("/mutation_receipt/after_fingerprints/0")
            .and_then(Value::as_str)
            .map(|fingerprint| fingerprint.starts_with("sha256:v1:")),
        Some(true)
    );

    let (prune_preview_path, prune_preview_summary_path, prune_preview_result) =
        run_report_with_common_summary(&root, "prune-preview", &["prune", "--stale", "--dry-run"]);
    assert_status("prune preview", &prune_preview_result, true);
    assert_quiet("prune preview", &prune_preview_result);
    let prune_preview = assert_saved_json_artifact(
        &prune_preview_path,
        "prune preview",
        "cargo-allow.prune.v1",
        "prune",
    );
    let stale_entries = prune_preview
        .pointer("/stale_entries")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("prune preview should list stale entries"));
    assert!(
        stale_entries
            .iter()
            .any(|entry| { entry.get("id").and_then(Value::as_str) == Some(STALE_ID) }),
        "prune preview should select the stale worklist subject"
    );
    assert!(
        prune_preview
            .pointer("/mutation_receipt/changed_allow_ids")
            .and_then(Value::as_array)
            .is_some_and(|ids| ids.iter().any(|id| id.as_str() == Some(STALE_ID))),
        "prune receipt should retain the stale worklist subject identity"
    );

    let prune_preview_summary: Value = serde_json::from_str(
        &fs::read_to_string(&prune_preview_summary_path).unwrap_or_else(|err| {
            std::panic::panic_any(format!("read prune preview summary: {err}"))
        }),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("parse prune preview summary: {err}")));
    assert_eq!(
        prune_preview_summary
            .get("schema_id")
            .and_then(Value::as_str),
        Some("cargo-allow.core-command-summary.v1")
    );
    assert_eq!(
        prune_preview_summary
            .pointer("/operation")
            .and_then(Value::as_str),
        Some("prune")
    );
    assert_eq!(
        prune_preview_summary
            .pointer("/posture")
            .and_then(Value::as_str),
        Some("advisory")
    );
    assert_eq!(
        prune_preview_summary
            .pointer("/primary_action/args/0")
            .and_then(Value::as_str),
        Some("prune")
    );

    let (prune_write_path, prune_write_summary_path, prune_write_result) =
        run_report_with_common_summary(&root, "prune-write", &["prune", "--stale", "--write"]);
    assert_status("prune write", &prune_write_result, true);
    assert_quiet("prune write", &prune_write_result);
    let prune_write = assert_saved_json_artifact(
        &prune_write_path,
        "prune write",
        "cargo-allow.prune.v1",
        "prune",
    );
    assert_eq!(
        prune_write
            .pointer("/mutation_receipt/result")
            .and_then(Value::as_str),
        Some("written")
    );
    let prune_write_summary: Value = serde_json::from_str(
        &fs::read_to_string(&prune_write_summary_path).unwrap_or_else(|err| {
            std::panic::panic_any(format!("read prune write summary: {err}"))
        }),
    )
    .unwrap_or_else(|err| std::panic::panic_any(format!("parse prune write summary: {err}")));
    assert_eq!(
        prune_write_summary
            .pointer("/posture")
            .and_then(Value::as_str),
        Some("satisfied")
    );
    assert_eq!(
        prune_write_summary
            .pointer("/operation_effects/writes_repository")
            .and_then(Value::as_bool),
        Some(true)
    );
    assert_eq!(
        prune_write_summary
            .pointer("/next_proof/args/0")
            .and_then(Value::as_str),
        Some("check")
    );

    let (final_list_path, final_list_result) = run_report(&root, "repair-final-list", &["list"]);
    assert_status("repair final list", &final_list_result, true);
    assert_quiet("repair final list", &final_list_result);
    let final_list = assert_saved_json_artifact(
        &final_list_path,
        "repair final list",
        "cargo-allow.list.v1",
        "list",
    );
    assert_entry_absent(&final_list, STALE_ID);
    assert_entry_status(&final_list, "/allow_entries", DRIFT_ID, "matched");

    remove_temp_root(root);
}

fn assert_entry_absent(value: &Value, allow_id: &str) {
    let entries = value
        .pointer("/allow_entries")
        .and_then(Value::as_array)
        .unwrap_or_else(|| std::panic::panic_any("allow_entries should be an array"));
    assert!(
        entries
            .iter()
            .all(|entry| { entry.get("id").and_then(Value::as_str) != Some(allow_id) }),
        "{allow_id} should be absent after its repair mutation"
    );
}
