use allow_core::{
    AllowConfig, AllowEntry, CargoAllowError, CargoAllowErrorKind, CargoAllowResult, Finding,
    FindingKind, LastSeen, Lifecycle, MatchStatus, Selector, SimpleDate,
    case_insensitive_path_alias, normalize_path,
};
use allow_match::score_match;
use std::path::Path;

use crate::{KindFilter, selector_from_finding};

fn path_retry(hit: &str) -> String {
    let mut args = Vec::new();
    allow_report::push_option_value(&mut args, "--path", hit);
    let option = args
        .split_first()
        .and_then(|(flag, rest)| allow_report::try_render_argv_for_display(flag, rest).ok());
    match option {
        Some(option) => format!("retry with `{option}`"),
        None => "pass the exact tracked spelling to --path manually".to_string(),
    }
}

/// The #4678 case-alias remediation for the kind-inference failure path:
/// when `add` without `--kind` finds no finding at the exact spelling, name
/// the tracked spelling so the advice is reachable without `--kind`.
pub(super) fn case_alias_hint_for_inference(findings: &[Finding], path: &Path) -> Option<String> {
    let scanned_paths = findings
        .iter()
        .map(|finding| finding.path.to_string_lossy().to_string())
        .collect::<Vec<_>>();
    case_insensitive_path_alias(&path.to_string_lossy(), &scanned_paths).map(|hit| {
        let retry = path_retry(&hit);
        format!(". The tracked finding `{hit}` differs only by letter case. To match it, {retry}.")
    })
}

pub(super) enum FindingMiss {
    Missing,
    Ambiguous(usize),
}

// Direct calls can correct their selectors. A saved plan owns its coordinates.
// Keep the lookup identical and let each caller describe a valid recovery.
pub(super) fn nearest_finding<'a>(
    findings: &'a [Finding],
    kind: KindFilter,
    path: &Path,
    line: u32,
) -> Result<(usize, &'a Finding), FindingMiss> {
    let normalized_path = normalize_path(path);
    let mut candidates = findings
        .iter()
        .enumerate()
        .filter(|(_, finding)| kind.matches_finding(finding))
        .filter(|(_, finding)| normalize_path(&finding.path) == normalized_path)
        .filter_map(|(index, finding)| {
            finding
                .span
                .as_ref()
                .map(|span| (span.line.abs_diff(line), index, finding))
        })
        .collect::<Vec<_>>();
    candidates.sort_by_key(|(distance, _, finding)| (*distance, normalize_path(&finding.path)));
    let Some((distance, index, finding)) = candidates.first().copied() else {
        return Err(FindingMiss::Missing);
    };
    let tied = candidates
        .iter()
        .filter(|(candidate_distance, _, _)| *candidate_distance == distance)
        .count();
    if tied > 1 {
        return Err(FindingMiss::Ambiguous(tied));
    }
    Ok((index, finding))
}

// A refused add has no candidate to inspect. Reuse the original checkout,
// policy and inventory, including when --write selected another path.
fn check_input(scope: crate::core_command_summary::CommandScope<'_>, kind: FindingKind) -> String {
    let command = scope.display_command(vec![
        "check".to_string(),
        "--kind".to_string(),
        kind.to_string(),
        "--format".to_string(),
        "json".to_string(),
    ]);
    match command {
        Some(command) => format!("run `{command}`"),
        None => "use the same root, policy and inventory for a manual JSON check".to_string(),
    }
}

/// Direct and plan-based add must reject the proposed attribute before full
/// validation can name an entry that was never saved. Unsafe evidence keeps
/// its own existing validation and diagnostics.
pub(super) fn validate_lint_receipt(
    requirements: &allow_core::Requirements,
    entry: &AllowEntry,
    scope: crate::core_command_summary::CommandScope<'_>,
) -> CargoAllowResult<()> {
    if entry.kind == FindingKind::LintException
        && let Some(reason) = allow_policy::generated_entry_rejection(requirements, entry)
    {
        let check = check_input(scope, entry.kind);
        return Err(CargoAllowError::with_kind(CargoAllowErrorKind::InvalidPolicy, reason)
            .with_next_step(format!(
                "remove the suppression or review a reasoned #[expect(...)] in source, then {check}.",
            )));
    }
    Ok(())
}

pub(crate) fn select_add_finding<'a>(
    findings: &'a [Finding],
    kind: KindFilter,
    path: &Path,
    line: u32,
    scope: crate::core_command_summary::CommandScope<'_>,
) -> CargoAllowResult<(usize, &'a Finding)> {
    let miss = match nearest_finding(findings, kind, path, line) {
        Ok(found) => return Ok(found),
        Err(miss) => miss,
    };
    let normalized_path = normalize_path(path);
    let listing = check_input(scope, kind.kind);
    let FindingMiss::Ambiguous(tied) = miss else {
        // #4678: a wrong-case `--path` can never equal a finding path exactly
        // (matching is case-sensitive by law), and the generic advice then
        // claims the file is untracked when it is tracked. When a finding
        // path differs only by letter case, append the correct spelling to
        // the message; matching itself stays exact.
        let missing = format!(
            "no current {} finding found near {normalized_path}:{line}",
            kind.kind
        );
        // Only a spelling the requested kind can select would fix the error.
        let finding_paths = findings
            .iter()
            .filter(|candidate| kind.matches_finding(candidate))
            .map(|candidate| normalize_path(&candidate.path))
            .collect::<Vec<_>>();
        if let Some(hit) = case_insensitive_path_alias(&normalized_path, &finding_paths) {
            // #4693: Fix the spelling before suggesting a different kind or line.
            let retry = path_retry(&hit);
            return Err(CargoAllowError::with_kind(
                CargoAllowErrorKind::Usage,
                format!(
                    "{missing}. The tracked finding `{hit}` differs only by letter case. \
                     For an exact match, {retry}."
                ),
            )
            .with_next_step(format!("{retry}. To list current findings, {listing}.")));
        }
        let untracked = if scope.include_untracked {
            ""
        } else {
            ", or use `--include-untracked` if the source file is not git-tracked"
        };
        return Err(CargoAllowError::with_kind(
            CargoAllowErrorKind::Usage,
            format!("{missing}. To list current findings, {listing}{untracked}."),
        )
        .with_next_step(
            "pass the exact --line of one of the listed findings, \
             or pass a different --kind when the occurrence belongs to another finding class.",
        ));
    };
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::Usage,
        format!(
            "ambiguous finding location: {tied} findings are equally near {}:{}; \
                 specify an exact --line that matches only one finding",
            normalized_path, line
        ),
    )
    // #4610: complement the in-message remedy with the read-only way
    // to find the exact line numbers, not the generic syntax line.
    .with_next_step(format!(
        "{listing} to see the exact line numbers near {normalized_path}:{line}."
    )))
}

pub(super) fn ensure_addable_outcome(status: MatchStatus) -> CargoAllowResult<()> {
    if status == MatchStatus::New {
        return Ok(());
    }
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::Usage,
        format!(
            "selected finding is already receipted or blocked with status `{}`; use list or explain before editing policy",
            status.as_str()
        ),
    ))
}

pub(super) struct AddEntryRequest<'a> {
    pub finding: &'a Finding,
    pub id: String,
    pub owner: String,
    pub classification: String,
    pub reason: String,
    pub evidence: Vec<String>,
    pub review_after: String,
    pub expires: Option<String>,
}

pub(super) fn allow_entry_from_finding(request: AddEntryRequest<'_>) -> AllowEntry {
    let selector = selector_from_finding(request.finding);
    AllowEntry {
        id: request.id,
        kind: request.finding.kind,
        family: request.finding.family.clone(),
        path: Some(request.finding.path.clone()),
        glob: None,
        owner: request.owner,
        classification: request.classification,
        reason: request.reason,
        evidence: request.evidence,
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: Lifecycle {
            created: Some(SimpleDate::today_utc_approx().to_string()),
            review_after: Some(request.review_after),
            expires: request.expires,
        },
        selector,
        last_seen: request.finding.span.as_ref().map(|s| LastSeen {
            line: s.line,
            column: s.column,
        }),
    }
}

pub(super) struct AddBroadRequest {
    pub id: String,
    pub kind: FindingKind,
    pub family: Option<String>,
    pub callee: Option<String>,
    pub glob: String,
    pub owner: String,
    pub classification: String,
    pub reason: String,
    pub evidence: Vec<String>,
    pub review_after: String,
    pub expires: Option<String>,
}

/// Build a broad-scope allow entry: a selector keyed on `glob` (+ optional
/// `callee`) with **no** `normalized_snippet_hash`, so it matches every current
/// in-scope occurrence. The caller pins the current in-scope count as
/// `occurrence_limit` so the entry is a ratchet floor, not an unlimited waiver
/// (#2056).
pub(super) fn allow_entry_broad(request: AddBroadRequest) -> AllowEntry {
    let selector = Selector {
        callee: request.callee,
        glob: Some(request.glob.clone()),
        ..Selector::default()
    };
    AllowEntry {
        id: request.id,
        kind: request.kind,
        family: request.family,
        path: None,
        glob: Some(request.glob),
        owner: request.owner,
        classification: request.classification,
        reason: request.reason,
        evidence: request.evidence,
        links: Vec::new(),
        // Pinned by the caller via `count_in_scope_findings`; None here is only
        // a default that `cmd_add` overwrites before validation.
        occurrence_limit: None,
        lifecycle: Lifecycle {
            created: Some(SimpleDate::today_utc_approx().to_string()),
            review_after: Some(request.review_after),
            expires: request.expires,
        },
        selector,
        last_seen: None,
    }
}

/// Count how many current findings match `entry`'s selector, using the same
/// match test `evaluate` applies (`score_match` returns `Some` iff every hard
/// gate — kind, family, path/glob, structural identity, exact selector fields
/// — passes). This is the baseline count pinned as `occurrence_limit` so the
/// N+1th in-scope occurrence fails `check --mode no-new`.
pub(super) fn count_in_scope_findings(findings: &[Finding], entry: &AllowEntry) -> u32 {
    findings
        .iter()
        .filter(|finding| score_match(entry, finding).is_some())
        .count() as u32
}

/// #4603: a broad `add --glob` re-run against a scope the live ledger already
/// baselines with an identical broad selector must not append a duplicate
/// entry. Two entries with the same kind, family, glob, and callee match every
/// in-scope finding at the same [`allow_match::MatchStrength`] tier, so the
/// evaluation ties them and flips the scope to `Ambiguous`, silently
/// converting a satisfied ledger into an ambiguous/blocking one. The refusal
/// carries the same typed Usage posture the `--path`/`--line` branch applies
/// via [`ensure_addable_outcome`], and names the entry that already covers
/// the scope.
///
/// #4603 judgment — what stays writable:
///
/// * Coverage by a *differently-shaped* entry (an anchored self-receipt or a
///   `--path`/`--line` receipt) does not refuse: an anchored selector
///   outscores a broad one (`ExactOccurrence` > `Structural`/`ScopedFamily`),
///   so the winner stays unique and no tie is created. This is the documented
///   adoption flow where `init` self-receipts the ledger and a later broad
///   `--glob` baseline extends coverage over the rest of the scope.
/// * A partially-matched scope with no identical baseline keeps the current
///   write behavior, pinning the full in-scope count as `occurrence_limit`
///   ([`count_in_scope_findings`]): the #2056 ratchet floor is defined over
///   the scope, not over the unmatched remainder. Only an identical broad
///   shape would immediately duplicate, and that is exactly the refused case.
pub(super) fn ensure_broad_scope_addable(
    cfg: &AllowConfig,
    entry: &AllowEntry,
) -> CargoAllowResult<()> {
    // Same selector shape means the same match set at the same tier, so an
    // existing shape-identical entry already receipts every finding this add
    // would baseline — re-running the same broad add is the defect scenario.
    let duplicate = cfg.allow.iter().find(|existing| {
        existing.kind == entry.kind
            && existing.family == entry.family
            && existing.glob.as_deref() == entry.glob.as_deref()
            && existing.selector.callee == entry.selector.callee
    });
    let Some(existing) = duplicate else {
        return Ok(());
    };
    Err(CargoAllowError::with_kind(
        CargoAllowErrorKind::Usage,
        format!(
            "broad scope `{scope}` is already baselined by existing entry `{id}` with the same \
             broad selector (kind {kind}, family, glob, callee); appending another identical \
             baseline would match the same findings with equal score and flip them to \
             `ambiguous`; use list or explain before editing policy",
            scope = entry.path_or_glob(),
            id = existing.id,
            kind = entry.kind,
        ),
    ))
}

pub(super) fn next_allow_id(cfg: &AllowConfig) -> String {
    let mut index = cfg.allow.len() + 1;
    loop {
        let candidate = format!("allow-{index:04}");
        if !cfg.allow.iter().any(|entry| entry.id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

#[cfg(test)]
#[path = "add_entry_tests.rs"]
mod tests;
