//! Help-vs-law agreement for the check-mode documentation (#4236): the
//! rendered `check --help` no-new block must describe the #4238
//! annotation-only expiry law instead of listing expired as a failure
//! status, and the asserted semantics must match the allow-match mode
//! table directly.

use std::process::Command;

use allow_core::MatchStatus;
use allow_match::CheckMode;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn staged_help_pairs_the_flags_and_shows_how_to_obtain_the_identity() -> TestResult {
    for flag in ["-h", "--help"] {
        let output = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
            .args(["check", flag])
            .output()?;
        let help = String::from_utf8(output.stdout)?;
        if !output.status.success()
            || !help.contains("--phase precommit --staged")
            || !help.contains("check --staged-identity-only --format json")
        {
            return Err(
                format!("missing staged check instructions in check {flag}: {help}").into(),
            );
        }
    }
    Ok(())
}

#[test]
fn deny_help_lists_the_receipt_fields_and_explains_optional_counts() -> TestResult {
    let output = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
        .args(["check", "--help"])
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    let block = text
        .split_once("--deny <STATUS>")
        .and_then(|(_, tail)| tail.split_once("--phase <PHASE>"))
        .map(|(help, _)| help.split_whitespace().collect::<Vec<_>>().join(" "))
        .ok_or("missing --deny help")?;
    if !output.status.success()
        || !block.contains("present in this run")
        || !block.contains(&allow_report::ADVISORY_DENY_FIELD_NAMES.join(", "))
    {
        return Err(format!("deny help and receipt fields disagree: {block}").into());
    }
    Ok(())
}

#[test]
fn no_new_help_documents_annotation_only_expiry() -> TestResult {
    // The mode table is the authority; assert its semantics directly so the
    // help-text assertions below cannot drift away from the behavior.
    assert!(!CheckMode::NoNew.fails(MatchStatus::Expired));
    assert!(CheckMode::NoNew.fails(MatchStatus::New));
    assert!(CheckMode::Strict.fails(MatchStatus::Expired));

    let output = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
        .args(["check", "--help"])
        .output()?;
    assert!(output.status.success());
    let help = String::from_utf8_lossy(&output.stdout);
    let kind_help = help
        .split_once("--kind <KIND>")
        .and_then(|(_, tail)| tail.split_once("--include-untracked"))
        .map(|(block, _)| block.split_whitespace().collect::<Vec<_>>().join(" "))
        .ok_or("expected a --kind section in check --help")?;
    for phrase in [
        "Rust test assertions",
        "Cargo.toml",
        "Markdown docs",
        "without --kind",
    ] {
        if !kind_help.contains(phrase) {
            return Err(
                format!("missing {phrase} in the kind filter guidance: {kind_help}").into(),
            );
        }
    }
    let mode_help = help
        .split_once("--mode <MODE>")
        .and_then(|(_, tail)| tail.split_once("--deny <STATUS>"))
        .map(|(block, _)| block)
        .ok_or("expected a --mode section in check --help")?;
    let audit_help = mode_help
        .lines()
        .map(str::trim_start)
        .skip_while(|line| !line.starts_with("audit "))
        .take_while(|line| !line.starts_with("strict "))
        .collect::<String>();
    for rule in [
        "stale_entries_fail",
        "calendar_expiry_blocks_no_new",
        "--deny",
    ] {
        if !audit_help.contains(rule) {
            return Err(format!("check audit help omitted {rule}: {audit_help}").into());
        }
    }
    for mode in allow_match::ACCEPTED_MODE_STRINGS {
        if !mode_help
            .lines()
            .any(|line| line.split_whitespace().next() == Some(mode))
        {
            return Err(format!("expected a separate help line for {mode}: {mode_help}").into());
        }
    }
    assert!(
        !help.contains("new/expired/"),
        "no-new help must not list expired as a failure status; got:\n{help}"
    );
    assert!(
        help.contains("expired is annotation-only"),
        "no-new help must state the #4238 annotation-only law; got:\n{help}"
    );
    assert!(
        help.contains("calendar_expiry_blocks_no_new"),
        "no-new help must name the gate-layer restoration knob; got:\n{help}"
    );
    assert!(
        help.contains("stale/review_due/baseline_debt/expired"),
        "strict help must keep expired in its failure set; got:\n{help}"
    );
    Ok(())
}
