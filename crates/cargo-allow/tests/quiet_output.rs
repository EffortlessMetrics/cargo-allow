#[path = "support/repository_environment.rs"]
mod repository_environment;

// Each test binary compiles `support` separately, so the helpers this one
// does not call would otherwise warn as dead code under `-D warnings`.
#[expect(
    dead_code,
    reason = "policy:allow-0494 shared test support module; this binary uses a subset"
)]
mod support;

use std::fs;
use std::path::Path;

use support::{assert_status, cargo_allow_command, isolated_command, remove_temp_root, temp_root};

#[test]
fn quiet_output_uses_the_fixture_settings() -> Result<(), String> {
    repository_environment::require_isolated_fixture_test(
        "quiet_drops_matched_inventory_listing_and_claim_boundary",
    )
}

/// `--quiet` promises to suppress the claim boundary, matched inventory, and
/// non-matched advisory outcomes, showing only result and counts.
///
/// It shipped without a test, and only the claim boundary was actually
/// suppressed: the per-file matched inventory listing and the advisory
/// outcomes both printed regardless. These tests pin each half of the
/// contract — what quiet drops, and what it must never drop (#2785).
#[test]
fn quiet_drops_matched_inventory_listing_and_claim_boundary() {
    let root = temp_root("quiet-suppresses");
    init_fixture_repo(&root);

    let loud = run_check(&root, false);
    let quiet = run_check(&root, true);

    // Counts survive in both: they are the "result + counts" quiet promises.
    assert!(
        loud.contains("Non-Rust file inventory:") && quiet.contains("Non-Rust file inventory:"),
        "quiet should keep the non-Rust counts block\nquiet:\n{quiet}"
    );

    // The per-file listing is the matched inventory quiet exists to drop.
    assert!(
        loud.contains("  files:\n"),
        "fixture should produce a per-file listing without --quiet\nloud:\n{loud}"
    );
    assert!(
        !quiet.contains("  files:\n"),
        "quiet should drop the per-file matched inventory listing\nquiet:\n{quiet}"
    );

    assert!(
        loud.contains("Claim boundary:"),
        "claim boundary should print without --quiet\nloud:\n{loud}"
    );
    assert!(
        !quiet.contains("Claim boundary:"),
        "quiet should drop the claim boundary\nquiet:\n{quiet}"
    );

    assert!(
        quiet.lines().count() < loud.lines().count(),
        "quiet should be shorter than the default report"
    );

    remove_temp_root(root);
}

/// Blocking outcomes are the reason a run failed. Suppressing them would leave
/// an operator with a bare non-zero exit and no explanation, so `--quiet` must
/// keep them even though they are non-matched.
#[test]
fn quiet_keeps_blocking_outcomes_and_failure_reason() {
    let root = temp_root("quiet-keeps-blocking");
    init_fixture_repo(&root);

    // A tracked file outside every receipted glob is `new`, which fails the
    // check. `.sh` rather than `.md` so it is genuinely unreceipted rather
    // than an occurrence-limit overflow on the fixture's `**/*.md` baseline.
    fs::write(root.join("run.sh"), "#!/usr/bin/env bash\necho hi\n")
        .unwrap_or_else(|err| std::panic::panic_any(format!("write run.sh: {err}")));
    git(&root, &["add", "."]);

    let quiet = run_check_expecting(&root, true, false);

    assert!(
        quiet.contains("new: unreceipted"),
        "quiet must keep blocking `new` outcomes\nquiet:\n{quiet}"
    );
    assert!(
        quiet.contains("Result: failed"),
        "quiet must keep the failure result line\nquiet:\n{quiet}"
    );

    remove_temp_root(root);
}

/// The shared `--quiet` help text promises claim-boundary suppression for
/// every human report, but `explain`, `why`, `worklist`, `doctor`, and
/// `prune` each still printed it (#4630). Each command pins both halves of
/// the contract: the claim boundary disappears under `--quiet`, and the
/// command's essential output (entry fields, counts, next steps) stays.
#[test]
fn quiet_drops_claim_boundary_from_explain_but_keeps_entry_report() {
    let root = temp_root("quiet-explain");
    init_fixture_repo(&root);
    let id = first_entry_id(&root);

    let loud = run_quiet_fixture_command(&root, false, &["explain", &id]);
    let quiet = run_quiet_fixture_command(&root, true, &["explain", &id]);

    assert!(
        loud.contains("Claim boundary:"),
        "explain should print the claim boundary without --quiet\nloud:\n{loud}"
    );
    assert!(
        !quiet.contains("Claim boundary:"),
        "quiet should drop the explain claim boundary\nquiet:\n{quiet}"
    );
    assert!(
        quiet.contains(&format!("{id}\n")) && quiet.contains("current_status:"),
        "quiet must keep the entry fields and posture\nquiet:\n{quiet}"
    );

    remove_temp_root(root);
}

#[test]
fn quiet_drops_claim_boundary_from_why_but_keeps_posture() {
    let root = temp_root("quiet-why");
    init_fixture_repo(&root);

    let args = [
        "why",
        "--kind",
        "non-rust",
        "--path",
        "docs/guide-0.md",
        "--line",
        "1",
    ];
    let loud = run_quiet_fixture_command(&root, false, &args);
    let quiet = run_quiet_fixture_command(&root, true, &args);

    assert!(
        loud.contains("## Claim boundary"),
        "why should print the claim boundary section without --quiet\nloud:\n{loud}"
    );
    assert!(
        !quiet.contains("## Claim boundary"),
        "quiet should drop the why claim boundary section\nquiet:\n{quiet}"
    );
    assert!(
        quiet.contains("## Current posture") && quiet.contains("## Suggested next steps"),
        "quiet must keep the posture and next-step sections\nquiet:\n{quiet}"
    );

    remove_temp_root(root);
}

#[test]
fn quiet_drops_claim_boundary_from_worklist_but_keeps_items() {
    let root = temp_root("quiet-worklist");
    init_fixture_repo(&root);

    let loud = run_quiet_fixture_command(&root, false, &["worklist"]);
    let quiet = run_quiet_fixture_command(&root, true, &["worklist"]);

    assert!(
        loud.contains("Claim boundary:"),
        "worklist should print the claim boundary without --quiet\nloud:\n{loud}"
    );
    assert!(
        !quiet.contains("Claim boundary:"),
        "quiet should drop the worklist claim boundary\nquiet:\n{quiet}"
    );
    assert!(
        quiet.contains("Work items:"),
        "quiet must keep the work item counts\nquiet:\n{quiet}"
    );

    remove_temp_root(root);
}

#[test]
fn quiet_drops_claim_boundary_from_doctor_but_keeps_diagnostics() {
    let root = temp_root("quiet-doctor");
    init_fixture_repo(&root);

    let loud = run_quiet_fixture_command(&root, false, &["doctor"]);
    let quiet = run_quiet_fixture_command(&root, true, &["doctor"]);

    assert!(
        loud.contains("Claim boundary:"),
        "doctor should print the claim boundary without --quiet\nloud:\n{loud}"
    );
    assert!(
        !quiet.contains("Claim boundary:"),
        "quiet should drop the doctor claim boundary\nquiet:\n{quiet}"
    );
    assert!(
        quiet.contains("source tree root:") && quiet.contains("config status:"),
        "quiet must keep the doctor diagnostics\nquiet:\n{quiet}"
    );

    remove_temp_root(root);
}

#[test]
fn quiet_drops_claim_boundary_from_prune_but_keeps_counts() {
    let root = temp_root("quiet-prune");
    init_fixture_repo(&root);

    let loud = run_quiet_fixture_command(&root, false, &["prune", "--stale", "--dry-run"]);
    let quiet = run_quiet_fixture_command(&root, true, &["prune", "--stale", "--dry-run"]);

    assert!(
        loud.contains("Claim boundary:"),
        "prune should print the claim boundary without --quiet\nloud:\n{loud}"
    );
    assert!(
        !quiet.contains("Claim boundary:"),
        "quiet should drop the prune claim boundary\nquiet:\n{quiet}"
    );
    assert!(
        quiet.contains("stale entries: "),
        "quiet must keep the stale-entry count\nquiet:\n{quiet}"
    );

    remove_temp_root(root);
}

/// Run one fixture subcommand with the shared `--quiet` global flag and
/// return its stdout.
fn run_quiet_fixture_command(root: &Path, quiet: bool, args: &[&str]) -> String {
    let Some((command_name, rest)) = args.split_first() else {
        std::panic::panic_any("quiet fixture command needs at least one argument");
    };
    let mut command = cargo_allow_command();
    command.arg(command_name).arg("--root").arg(root);
    if quiet {
        command.arg("--quiet");
    }
    command.args(rest);
    let output = command
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run {args:?}: {err}")));
    assert_status(command_name, &output, true);
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// The first `[[allow]]` id in the fixture policy, for `explain`.
fn first_entry_id(root: &Path) -> String {
    let policy = fs::read_to_string(root.join("policy/allow.toml"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("read policy: {err}")));
    let id = policy
        .lines()
        .find_map(|line| line.trim().strip_prefix("id = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("fixture policy has no entry id: {policy}"))
        });
    id.to_string()
}

fn run_check(root: &Path, quiet: bool) -> String {
    run_check_expecting(root, quiet, true)
}

fn run_check_expecting(root: &Path, quiet: bool, should_succeed: bool) -> String {
    let mut command = cargo_allow_command();
    command.arg("check").arg("--root").arg(root);
    if quiet {
        command.arg("--quiet");
    }
    let output = command
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run check: {err}")));
    assert_status("check", &output, should_succeed);
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A git repo with enough tracked non-Rust files to produce a per-file
/// listing, all receipted so the default run passes.
fn init_fixture_repo(root: &Path) {
    fs::create_dir_all(root.join("docs"))
        .unwrap_or_else(|err| std::panic::panic_any(format!("create docs dir: {err}")));
    for index in 0..3 {
        fs::write(
            root.join(format!("docs/guide-{index}.md")),
            format!("# guide {index}\n"),
        )
        .unwrap_or_else(|err| std::panic::panic_any(format!("write guide: {err}")));
    }

    git(root, &["init"]);
    git(
        root,
        &["config", "user.email", "cargo-allow@example.invalid"],
    );
    git(root, &["config", "user.name", "cargo-allow test"]);

    let init = cargo_allow_command()
        .arg("init")
        .arg("--root")
        .arg(root)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run init: {err}")));
    assert_status("init", &init, true);

    git(root, &["add", "."]);

    // Receipt every current finding so the default run passes and the only
    // difference between loud and quiet is presentation, not posture. The
    // policy file `init` just wrote is itself a tracked non-Rust file, so it
    // needs a receipt too.
    for glob in ["**/*.md", "policy/*.toml"] {
        receipt_glob(root, glob);
        git(root, &["add", "."]);
    }
}

fn receipt_glob(root: &Path, glob: &str) {
    let added = cargo_allow_command()
        .arg("add")
        .arg("--root")
        .arg(root)
        .arg("--update")
        .arg("--kind")
        .arg("non-rust")
        .arg("--glob")
        .arg(glob)
        .arg("--owner")
        .arg("core/test")
        .arg("--reason")
        .arg("fixture file for quiet-output characterization")
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run add {glob}: {err}")));
    assert_status("add", &added, true);
}

fn git(root: &Path, args: &[&str]) {
    let output = support::isolated("git")
        .current_dir(root)
        .args(args)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run git {args:?}: {err}")));
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
