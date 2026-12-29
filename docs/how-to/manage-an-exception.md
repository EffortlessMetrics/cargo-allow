# Manage an exception

Use this guide when a finding may need a deliberate, bounded source-tree
exception. Start with the controlling GitHub issue or PR. The issue owns the
decision and live work identity; cargo-allow reports findings and applies only
the explicit mutation requested by the operator.

Sibling references (do not duplicate every flag here):
[Explain an allow entry](explain-an-allow.md),
[Explain why a finding is unreceipted](explain-why-a-finding.md),
[Fix broken evidence](fix-broken-evidence.md),
[Prune stale allows](prune-stale-allows.md),
[Review PR posture](review-pr-posture.md).

> Maturity: `add`, `refresh`, and `propose` are Stable in published `0.1.11`
> and Stabilizing on current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## 1. Understand the finding

Start at the root of a Git checkout. These examples use the default
policy and tracked files. Use the same checkout, policy and inventory
throughout. A new finding without a ledger entry appears in
`worklist --status new`. Only retained entries appear in `list`.

```bash
cargo-allow audit --format json --output target/cargo-allow/audit.json
cargo-allow worklist --status new --format json
cargo-allow list --format json
```

Run the gate separately. A new finding can make it fail. The Markdown
report can omit some outcomes. Use the JSON reports to locate a finding.

```bash
cargo-allow check --mode no-new --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
```

For an **existing entry**, replace `allow-0042` with its ID from `list`.

```bash
cargo-allow explain --format json -- allow-0042
```

For a **new panic finding**, look in `work_items` for an item with
`exception_kind` set to `panic`.

- On current source builds, use its `path` and `line` when present.
- Published `0.1.11` omits `line` from worklist items. Open
  `target/cargo-allow/audit.json` from the successful audit above. Look in
  `findings` for the corresponding `panic` finding and use its path and line.

Check the location against the source. If the line is missing or the
match is unclear, stop. Otherwise, replace `src/lib.rs` and `42` below.
Quote the path as a single shell argument.

```bash
cargo-allow why --kind panic --path 'src/lib.rs' --line 42 --format json
```

Confirm the exact allow ID or finding location, source path, selector, current
status, evidence references, owner and review date. `review_due`,
`baseline_debt`, and advisory work items are signals, not approval. A partial
or incomplete inventory is a reason to investigate before editing policy.

## 2. Decide whether policy is appropriate

Use this decision boundary:

```text
code defect or obsolete exception  -> fix code or remove policy
accepted bounded exception         -> add or update one exact entry
uncertain architecture or product -> stop and resolve the issue/spec first
```

cargo-allow does not author rationale, approve an exception, or turn a failing
check into permission to broaden policy. The repository owner supplies the
reason, scope, evidence, review date, and claim boundary.

## 3. Add or propose safely

Use `propose` for generated `baseline_debt` candidates and review them as
temporary debt. Use `add` for one deliberate entry after the issue decision is
accepted. Keep the policy change, source/evidence repair, tests, and issue or
PR context atomic.

Preview is the default: omit `--write`/`--update` to inspect the candidate
entry or summary first.

```bash
cargo-allow propose \
  --kind panic \
  --summary-format json \
  --summary-output target/cargo-allow/propose-summary.json
```

### Receipt one finding (source candidate / current `main`)

The supported route for an existing ledger is plan-then-apply. `why --plan`
writes a versioned, read-only plan for one `New` finding; `add --from-plan
--update` re-verifies every binding in that plan against the live tree before
one atomic write.

Replace the example coordinates, owner, reason and evidence with your
reviewed values. Create and track the supporting document in Git **before**
generating the plan. Tracking a file changes the inventory and can
invalidate an existing plan.

```bash
cargo-allow why \
  --kind panic --path src/lib.rs --line 42 \
  --plan target/cargo-allow/add-plan.json
```

If the plan command failed, stop. An older file may still exist at that
path. Use a fresh path for `--plan` when you retry.

Open the file written by the successful `why --plan` command. Check the
repository, policy, path and line against the finding. Pass that exact
file to `--from-plan` below, replacing the example path if it changed.

After review, supply your own owner, reason and evidence. This step
updates the ledger.

```bash
cargo-allow add \
  --from-plan target/cargo-allow/add-plan.json \
  --update \
  --owner core \
  --reason "bounded fixture exception" \
  --evidence doc:docs/design.md \
  --summary-format json \
  --summary-output target/cargo-allow/add-application.json
```

Recheck the same finding, then run the full gate.

```bash
cargo-allow why --kind panic --path src/lib.rs --line 42

cargo-allow check --mode no-new \
  --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
```

For `why` or a manual `add`, two findings can be equally close to the
requested line. Run the suggested read-only check. Inspect `path` and
`line` in the JSON `findings` array, then retry with the exact line if it
identifies one finding. The check can exit with status 1 when the findings
fail the gate. It uses the same root, input policy and inventory, even if
`add --write` would save a new file.

**If a saved plan fails**, leave the file untouched. The plan supplies its
own selectors. `add --from-plan` rejects `--kind`, `--path` and `--line`.

| What happened | Next step |
| --- | --- |
| The plan is missing, malformed or unsupported | Check the path and run `cargo-allow why --help`. For a current `New` finding, use `why --plan` with its kind, path and line and an unused output path. |
| The plan names a different checkout or ledger | Verify `--root` and `--config`. Use a plan made for that checkout and policy. |
| The finding is gone, ambiguous or replaced | Run the suggested `cargo-allow audit --format json`. Inspect `findings` before deciding whether to plan a different target. New findings alone do not make an audit fail. |
| The same `New` finding moved | Review the suggested `why --plan` command. It uses the current line and an unused output path. Apply the new plan only after checking its contents. |
| The finding is already covered | Inspect the ledger with `list` or `explain`. Only a `New` finding can be planned. |

Keep the same `--root`, `--config` and `--include-untracked` settings. If
the CLI cannot safely print a command, select those inputs manually.

For scripts, save the command summary at a fresh path inside the selected
repository, separate from the plan and application receipt. For example,
add `--command-summary-output target/cargo-allow/add-result.json` when
running from the repository root. A stale target and a malformed plan
both exit 2 with `E0001_USAGE`. Read [the summary's `result_class`](../error-codes.md#rejected-add-plans)
to distinguish `stale_input` from `malformed_input`. If the plan is stale,
review the current findings before creating a new one.

**What the workflow verifies**

- `why --plan` leaves policy unchanged. It never overwrites an existing plan.
- `add --from-plan --update` re-scans and checks the repository, inventory,
  policy, source, finding and selector before it writes. A stale binding
  stops the write. Regeneration advice for a moved finding requires a
  unique match with the same semantic identity and selector.
- Both `add --from-plan --update` and the expert `add --update` shortcut append
  only the new canonical entry. Existing policy bytes, comments, quoting, order,
  BOM and mixed line endings are preserved. A policy shape that cannot accept
  the append without rewriting (such as a root `allow = []`) leaves the
  policy unchanged. Entry paths must be valid UTF-8.
  The complete appended policy must fit the existing 8 MiB loader limit. An
  oversized result leaves the original policy intact. An entry that brings
  the file to exactly 8 MiB is accepted.
- The third command is a **targeted recheck**. It verifies that the selected
  finding reports `status: matched` with its new `allow_id`.
- The final full `check` is the CI-grade repository proof. A passing targeted
  recheck does not imply a passing check.

A missing or untracked `doc:` file causes `add` to refuse the write.
A newly tracked document can itself need a separate receipt. See the
[worked example](../getting-started.md#6-understand-and-repair).

Two variants exist and are deliberately not the tutorial path:

- `add --update` with `--kind/--path/--line` is an expert shortcut that skips
  the plan artifact;
- `add --write <new-path>` emits a **candidate policy file** for inspection.
  It is not the way to mutate a live ledger — do not point it at
  `policy/allow.toml`.

Every mutation should leave a mutation receipt when the repository workflow
requires one. Commands that offer `--dry-run` (for example `refresh` and
`prune`) must be previewed before `--write`. Recover by reverting the scoped
PR change or using the receipt's recorded subject and path; do not rerun a
broad mutation until its selection is understood.

## 4. Repair lifecycle and evidence

Replace `allow-0042` with the entry ID from `list` and run
`cargo-allow explain -- allow-0042`. In the
[worklist](feed-agent-worklists.md#follow-one-item), check the item's
`status`. The `review_due` queue includes both moved findings
and scheduled reviews. A scheduled review takes precedence when both apply.

| What you see | What to do |
| --- | --- |
| `location_drift` | Verify the move and preview the new location before writing it. |
| `review_due` | Reassess the exception and its evidence. Check the status again after your review. |
| Missing, broken or weak evidence | [Repair the reference](fix-broken-evidence.md), then rerun `explain` and `check`. |
| Occurrence headroom | Compare the actual count with the limit. Narrow or split the entry if possible. |
| Baseline debt | Review each exception. Remove the cause or record a deliberate decision with evidence. |
| Mirror divergence | Identify the authoritative ledger before repairing the mirror. |

Only `location_drift` permits a refresh. It updates `last_seen` and leaves
review dates unchanged. For a glob or counted entry, one occurrence at the
recorded location can hide movement of other occurrences. Inspect all matches
before applying the change. See [#2508](https://github.com/EffortlessMetrics/cargo-allow/issues/2508).

Preview the change, inspect the JSON, then use `--write` for the same ID.

```bash
# Replace allow-0042 with the ID of the entry that moved.
cargo-allow refresh --allow-id=allow-0042 --dry-run \
  --format json --output target/cargo-allow/refresh-preview.json
```

Check the ID and the proposed location in `refresh-preview.json`. To apply
the change, repeat the command with the same ID. Replace `--dry-run` with
`--write` and save the result to `target/cargo-allow/refresh.json`.

Verify the receipt, then rerun `list`, `explain` and `check` against the
changed head.

## 5. Handle a weakening

A weakening increases accepted scope or relaxes policy. Run the diff with
note enforcement against the tracked worktree, or supply `--head HEAD` to
review the committed change.

```bash
cargo-allow diff --base origin/main --require-change-note \
  --write-change-note-template .allow/revisions/next.toml \
  --format json --output target/cargo-allow/diff.json
```

The command blocks when the transition has no exact note and reports the allow
ID, change kind, and before/after fingerprints. The generated file is only a
starter. The generated fingerprints can satisfy the matching check on a
rerun even before anyone reviews the change. Author and review the
rationale separately.

Inspect the transition, author the repository-owned decision in the revision
record, and rerun the same comparison with `--require-change-note` and
without `--write-change-note-template`. For a retained entry, the note
must match the exact transition.

```toml
[[records]]
allow_ids = ["<allow-id>"]
change_kinds = ["<change-kind>"]
before_fingerprint = "<exact-before-fingerprint>"
after_fingerprint = "<exact-after-fingerprint>"
```

Changing the allow ID, change kind, fingerprint, or tested head must make the
old note stale or nonmatching. A passing current proof establishes only that
the exact intended transition has a matching note; it does not approve future
edits.

## 6. Remove obsolete policy

Age alone is no reason to remove an entry. On a current source build,
replace `allow-0042` with one stale ID and inspect its proposed removal.

```bash
cargo-allow prune --allow-id=allow-0042 --dry-run \
  --format json --output target/cargo-allow/prune-preview.json
```

Check the ID and removed TOML in `prune-preview.json`. To remove that
entry, keep `--allow-id` and replace `--dry-run` with `--write`. Use
`target/cargo-allow/prune.json` for the result so you retain the preview.
Omitting `--allow-id` selects **all stale entries**. See
[Prune stale allows](prune-stale-allows.md#preview-first) for the bulk
workflow, including published `0.1.11`.

Review the selected IDs, mutation receipt, and post-write `list`/`explain`
results. Keep source evidence and the controlling issue or closeout when the
policy is removed for historical reasons.

## 7. Final PR checklist

- the controlling issue or accepted requirement is linked and current;
- policy, source/evidence repair, tests, and revision note are atomic;
- every mutation was previewed and its receipt was retained when required;
- the final head has current no-new and relevant diff proof;
- no partial-inventory or advisory warning was hidden;
- review and CI findings were addressed on the current head;
- the final claim says what was proven and what remains unproven.

## For agents

> Go issue first. Use agents for independent reconnaissance, test-oracle
> design, and review when useful. Keep one writer per worktree/PR. Do not let
> an agent invent exception rationale, broaden policy to quiet CI, or
> self-certify its own repaired head.

This guide describes the supported exception-ledger workflow. cargo-allow
scans repository files directly; it does not execute repository code, Cargo
metadata, rustc, Clippy, build scripts, proc macros, or external proof tools
for its own scan.
