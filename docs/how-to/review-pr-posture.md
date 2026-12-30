# Review PR Posture

Use this guide when a pull request changes source exceptions or policy
receipts and you need to decide what a reviewer should do next.

For complete correctness, architecture, integration, test-oracle, security,
simplification, exact-head, and merge-readiness review, follow the canonical
[review-current-head skill](../../.agents/skills/review-current-head/SKILL.md).
This guide supplies the source-exception posture dimension only.

> Maturity: `diff` is Stable in published `0.1.11` and Stabilizing on current
> main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## Generate the Summary

Fetch the intended base and check out the PR commit. The examples use
`--head HEAD` to compare the committed snapshots. Omitting `--head`
evaluates the current tracked worktree, including unstaged edits.

```bash
cargo-allow diff \
  --base origin/main --head HEAD \
  --format markdown \
  --output target/cargo-allow/pr-summary.md
```

For automation, save the JSON report:

```bash
cargo-allow diff \
  --base origin/main --head HEAD \
  --format json \
  --output target/cargo-allow/diff.json
```

## Read Net Posture First

Check the command exit and the revisions first. On current source builds,
require a `complete` result class in Markdown or in the JSON field
`diff.diff_analysis.result_class`. A partial scan can hide movement. Read
[net posture](../pr-posture.md#net-posture) in `diff.net_posture` or the
Markdown summary.

- `worse`: block until current failures or failing policy changes are fixed,
  narrowed, or receipted.
- `review-required`: inspect the listed source or policy changes before
  merging.
- `improved`: verify the cleanup was intentional and keep the narrower posture.
- `unchanged`: no source-exception posture change was detected in the scanned
  source-tree inventory.

The reviewer action is guidance for source-tree ledger posture. It is not a
compiler, build, unsafe-proof, test-adequacy, or coverage claim.

## Check Source Findings

Read `diff.summary.new_findings` and `diff.summary.removed_findings` as
changes to the scanned inventory. A newly introduced finding can already
have a receipt in the PR. Check `diff.summary.current_failures` and the
head `outcomes` to identify unreceipted findings. Review any added receipt
for scope, owner, reason, classification, lifecycle and evidence.

Removed source findings are usually improvements. Confirm they were removed by
the PR and not hidden by a broader ignored path or weaker policy.

When present, `finding_changes[].source_package` is source-derived routing
context. It is not Cargo metadata.

When present, `finding_changes[].line` and `finding_changes[].column` are
review/navigation hints. They are not stable finding identity.

When present, `finding_changes[].identity` shows the source-syntax structural
identity used for posture matching. Human and Markdown summaries show this as a
compact `Identity` column; JSON reports keep the structured object.

## Check Policy Changes

Read policy sections in this order:

1. `Policy Failures`
2. `Policy Review Required`
3. `Policy Improvements`

Read the severity on each row in `diff.policy_changes`. For example,
broadening the scope, loosening an occurrence limit, removing typed
evidence or introducing `baseline_debt` fails. Retargeting a selector
at equal precision or extending a review date calls for review.

When an existing entry moves from `baseline_debt` to a reviewed
classification, `baseline_debt_normalized` counts as an improvement.
Check the actual selector, owner, rationale, lifecycle and evidence before
accepting it. A classification edit alone cannot show who reviewed the
exception. [Policy weakening](../policy-weakening.md) explains how to read
a change that produces several rows.

## Check Structural Deltas

Structural delta counts describe scope and selector movement:

- `scope_broadened`
- `scope_changed`
- `scope_narrowed`
- `selector_changed`
- `selector_precision_decreased`
- `selector_precision_increased`

Use the detailed `policy_changes` rows for before/after scope, selector
identity, and selector precision details. These summary counts are shortcuts for
existing row kinds; they do not replace row-level review.

## Check Evidence Health

Evidence health counts describe the compared head policy:

- `broken_evidence_links`: recognized local evidence or links that do not
  resolve in the source tree.
- `missing_evidence`: retained policy entries that still lack evidence.
- `weak_evidence_references`: unstructured, empty, or unknown-prefix evidence
  and traceability strings.

Evidence delta counts describe what the PR changed:

- `evidence_added`
- `weak_evidence_added`
- `broken_evidence_added`
- `evidence_removed`
- `evidence_removal_failures`
- `evidence_removal_review_items`
- `evidence_removal_improvements`
- `link_added`
- `weak_link_added`
- `broken_link_added`
- `link_removed`
- `link_removal_failures`
- `link_removal_review_items`
- `link_removal_improvements`

Use the detailed `policy_changes` rows for severity, message, and exact
added/removed values. The weak and broken added counts are shortcuts for
review/fail evidence introductions. Removal failure, review, and improvement
counts are shortcuts for existing row severities; they do not replace row-level
review.

## Route Follow-Up Work

When the PR summary reports evidence health or baseline debt, route follow-up
with focused worklists:

```bash
cargo-allow worklist --broken-evidence --format json
cargo-allow worklist --weak-evidence --format json
cargo-allow worklist --missing-evidence --format json
cargo-allow worklist --item-kind baseline_debt --format json
```

For one retained entry:

```bash
cargo-allow explain allow-0042 --format json
cargo-allow worklist --allow-id allow-0042 --format json
```

### Trace a new finding to its cause

On a clean checkout of the PR, use the same policy and inventory as the
failed check. The worklist ranks items by risk, so an advisory item can
appear first. To see the new findings, run

```bash
cargo-allow worklist --status new --format json
```

Read `work_items[].kind`, `path` and `allow_id` together. When an ID is
present, inspect that entry before adding another. Replace `allow-0042`
with the reported ID.

```bash
cargo-allow explain allow-0042
cargo-allow diff --base origin/main --head HEAD --format json
```

- For `occurrence_limit_exceeded`, compare `current_matches` with
  `occurrence_limit` in `explain`. The reported location can be unchanged.
  If a rule covers one file and `generated/a.txt` starts matching before
  `generated/z.txt` in scan order, the check flags `z.txt`. Look for
  `change = "new"` in `diff.finding_changes` to find `a.txt`. Review
  source and policy changes across the selector before raising the limit.
- A `new_unreceipted_finding` can still carry the ID of an expired broad
  entry. Check its expiry and scope. Remove the source exception where
  possible, or review a narrower entry with current evidence.

The command summary describes the listed items. A filtered or paged
worklist can omit a blocker. A stale entry can block when the policy sets
`stale_entries_fail`, and a broken local evidence link can block even on
a shadow lane. Use the original check to verify the whole gate, including
any `--deny` flags.

A failing comparison can exit with status 1 and still produce a complete
report. Check `diff.diff_analysis.result_class` before relying on the rows.

### Inspect a review item when every finding matches

Compare the report's `trend` with the check receipt's `advisory` object.
Both include review items that have no source location to fix.

- `occurrence_headroom` means a matched entry has unused capacity. Run
  `cargo-allow worklist --item-kind occurrence_headroom --format json`
  to review whether the limit can be lowered.
- `mirror_divergence` means a mirror differs from its canonical ledger
  or could not be read during an active drain window. Run
  `cargo-allow worklist --item-kind mirror_divergence --format json`
  to identify the ledgers and the repair. After the window expires,
  `counts.blocking_divergence` in the check receipt explains the failure.

Keep the same repository and policy selection for these commands.
`check --deny` uses fields present in `advisory` for that run. The two
fields above are omitted at zero. Passing an absent field to `--deny`
is a usage error. Use `check --help` for the field names.

## Close the Review

Use a clean checkout of the selected PR commit. Check that
`git rev-parse HEAD` matches its SHA and `git status --porcelain` is
empty. The default check reads working files, including unstaged edits.

Run `cargo-allow check --mode no-new --format json` with the same policy
and inventory. A shadow or advisory lane can report a new finding and
still pass. Require a passing check, complete coverage of the selected
inventory and `summary.new = 0` before making this claim.

```text
No new unreceipted findings were found in scanned source-tree inventory.
```

Do not upgrade that to a claim that no unsafe code, panic-family call, lint
suppression, generated file, or policy exception exists. cargo-allow did not
invoke Cargo metadata, build the project, run rustc or Clippy, expand macros,
analyze types or MIR, execute proof tools, or validate coverage.

Reference: [PR posture](../pr-posture.md).
