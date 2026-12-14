use super::*;

const DOCUMENTED_MODES: [(&str, CheckMode); 4] = [
    ("audit", CheckMode::Audit),
    ("no-new", CheckMode::NoNew),
    ("strict", CheckMode::Strict),
    ("release", CheckMode::Release),
];

#[test]
fn check_mode_parse_round_trips_every_documented_mode() -> Result<(), String> {
    for (text, mode) in DOCUMENTED_MODES {
        let parsed = CheckMode::parse(text).map_err(|error| error.to_string())?;
        if parsed != mode {
            return Err(format!("`{text}` parsed as {parsed:?}, expected {mode:?}"));
        }
        if parsed.as_str() != text {
            return Err(format!(
                "{mode:?} renders `{}`, expected `{text}`",
                parsed.as_str()
            ));
        }
    }
    if ACCEPTED_MODE_STRINGS != DOCUMENTED_MODES.map(|(text, _)| text) {
        return Err(format!(
            "accepted mode strings drifted from the documented modes: {ACCEPTED_MODE_STRINGS:?}"
        ));
    }
    Ok(())
}

#[test]
fn check_mode_parse_rejects_unknown_values_as_usage_errors() -> Result<(), String> {
    for unknown in ["no_new", "Strict", "permissive", ""] {
        let error = match CheckMode::parse(unknown) {
            Ok(mode) => return Err(format!("`{unknown}` silently parsed as {mode:?}")),
            Err(error) => error,
        };
        if error.kind() != allow_core::CargoAllowErrorKind::Usage {
            return Err(format!(
                "`{unknown}` produced kind {:?}, expected the Usage contract",
                error.kind()
            ));
        }
        let message = error.to_string();
        if !message.contains(&format!("`{unknown}`")) {
            return Err(format!(
                "message must echo the rejected value `{unknown}`: {message}"
            ));
        }
        for accepted in ACCEPTED_MODE_STRINGS {
            if !message.contains(accepted) {
                return Err(format!(
                    "message must name accepted mode `{accepted}`: {message}"
                ));
            }
        }
    }
    Ok(())
}

#[test]
fn check_mode_failure_policy_matches_enforcement_levels() {
    assert!(!CheckMode::Audit.fails(MatchStatus::New));
    assert!(CheckMode::NoNew.fails(MatchStatus::New));
    assert!(!CheckMode::NoNew.fails(MatchStatus::Stale));
    // #4238: Expired is annotation-only in no-new (candidate-mode lifecycle
    // law); Strict/Release keep failing it so the calendar never silently
    // downgrades a hard gate.
    assert!(!CheckMode::NoNew.fails(MatchStatus::Expired));
    assert!(CheckMode::Strict.fails(MatchStatus::Expired));
    assert!(CheckMode::Release.fails(MatchStatus::Expired));
    assert!(CheckMode::Strict.fails(MatchStatus::Stale));
    assert!(CheckMode::Release.fails(MatchStatus::BaselineDebt));
    assert!(!CheckMode::Strict.fails(MatchStatus::Matched));
    assert!(CheckMode::Strict.fails(MatchStatus::ReviewDue));
    assert!(CheckMode::Release.fails(MatchStatus::ReviewDue));
    assert!(!CheckMode::Audit.fails(MatchStatus::ReviewDue));
    assert!(!CheckMode::NoNew.fails(MatchStatus::ReviewDue));
}
