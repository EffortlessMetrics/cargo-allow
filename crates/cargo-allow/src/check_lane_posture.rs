use allow_core::{
    AllowConfig, Finding, FindingKind, LaneEnforcementMode, MatchOutcome, MatchStatus,
};
use allow_match::CheckMode;

/// A kind's effective enforcement and lifecycle settings, captured from
/// the policy already loaded for this command. Queries can use the same
/// status decision as the gate without reloading policy or matching again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OutcomeGate {
    lane: LaneEnforcementMode,
    stale_entries_fail: bool,
    calendar_expiry_blocks_no_new: bool,
}

impl OutcomeGate {
    pub(crate) fn for_kind(cfg: &AllowConfig, kind: Option<FindingKind>) -> Self {
        Self {
            lane: kind
                .map(|kind| cfg.lane_enforcement_mode_for_kind(kind))
                .unwrap_or_default(),
            stale_entries_fail: cfg.requirements.stale_entries_fail,
            calendar_expiry_blocks_no_new: cfg.requirements.calendar_expiry_blocks_no_new,
        }
    }

    pub(crate) fn fails(self, status: MatchStatus, mode: CheckMode) -> bool {
        if !self.lane.blocks_check_failure() {
            return false;
        }
        if status == MatchStatus::Stale && self.stale_entries_fail {
            return true;
        }
        // Legacy calendar-expiry posture (#4238): `calendar_expiry_blocks_no_new
        // = true` restores the pre-candidate-mode law where any Expired outcome
        // fails no-new regardless of match tier. The projected read-model status
        // is checked so an entry whose dates have passed blocks even when its
        // outcome row was evaluated before the boundary.
        if status == MatchStatus::Expired && self.calendar_expiry_blocks_no_new {
            return true;
        }
        mode.fails(status)
    }
}

pub(crate) fn check_outcome_fails(
    outcome: &MatchOutcome,
    status: MatchStatus,
    findings: &[Finding],
    cfg: &AllowConfig,
    mode: CheckMode,
) -> bool {
    OutcomeGate::for_kind(cfg, outcome_kind(outcome, findings, cfg)).fails(status, mode)
}

/// Keep each blocking row and the exact status the gate used. Reports can
/// then name a strict-only or policy-specific failure without guessing from
/// the status counts of enforcing and advisory lanes combined.
pub(crate) fn check_outcome_failures(
    outcomes: &[MatchOutcome],
    findings: &[Finding],
    cfg: &AllowConfig,
    mode: CheckMode,
) -> std::collections::BTreeMap<usize, MatchStatus> {
    let projected_statuses = allow_report::ledger_read_statuses(
        cfg,
        outcomes,
        allow_core::SimpleDate::today_utc_approx(),
    );

    outcomes
        .iter()
        .enumerate()
        .filter_map(|(index, outcome)| {
            // A finding-level `New` (e.g. the broad-expiry re-raise) must not be
            // downgraded to the date-first entry-level `Expired` annotation, or
            // the no-new gate silently passes what `diff --base` blocks (#4238).
            let status = allow_report::ledger_outcome_status(&projected_statuses, outcome);
            check_outcome_fails(outcome, status, findings, cfg, mode).then_some((index, status))
        })
        .collect()
}

fn outcome_kind(
    outcome: &MatchOutcome,
    findings: &[Finding],
    cfg: &AllowConfig,
) -> Option<FindingKind> {
    if let Some(index) = outcome.finding_index
        && let Some(finding) = findings.get(index)
    {
        return Some(finding.kind);
    }
    if let Some(allow_id) = &outcome.allow_id
        && let Some(entry) = cfg.allow.iter().find(|entry| entry.id == *allow_id)
    {
        return Some(entry.kind);
    }
    None
}

#[cfg(test)]
#[path = "check_lane_posture_tests.rs"]
mod tests;
