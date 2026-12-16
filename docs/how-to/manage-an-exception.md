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

Run the cheapest useful read first:

```bash
cargo-allow audit --format json --output target/cargo-allow/audit.json
cargo-allow check --mode no-new --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
cargo-allow worklist --status new --format json
cargo-allow list --format json
cargo-allow explain <allow-id> --format json
cargo-allow why --kind <kind> --path <path> --line <line> --format json
cargo-allow worklist --format json
```

`list` projects retained allow entries only: a new finding with no allow entry
never appears there, even while `check` reports it. Use `worklist --status new`
to discover unreceipted findings and `list`/`explain` for entries already in
the ledger.

Confirm the exact allow ID or finding location, source path, selector, current
status, evidence references, owner, and review date. Use `explain` for a
retained entry and `why` for an unreceipted path/line. `review_due`,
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

cargo-allow add \
  --from-plan target/cargo-allow/add-plan.json \
  --update \
  --owner core \
  --reason "bounded fixture exception" \
  --evidence doc:docs/design.md \
  --summary-format json \
  --summary-output target/cargo-allow/add-application.json

cargo-allow why --kind panic --path src/lib.rs --line 42

cargo-allow check --mode no-new \
  --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
```

### If the plan no longer matches

The CLI leaves the ledger and the original plan untouched when it refuses
a stale plan. Check the repository and policy in the printed command
before running it.

- If the same unique `New` finding moved within the file, the printed
  `cargo-allow why --plan` command uses its current line and an unused
  filename such as `add-plan.retry-1.json`. Read the new plan before using
  its path with `add --from-plan`. Generating a plan leaves policy unchanged.
- If a finding disappeared, was replaced, is ambiguous or already has a
  receipt, `Next:` suggests a read-only `audit`. The audit uses the live
  root, policy and untracked-file setting. A different root or policy
  path also calls for inspection. If the shell cannot safely represent
  the paths, the CLI gives manual instructions.
- If the plan file itself is invalid, check its producer and format.
  Changing the command's selectors cannot repair a plan. The
  `--from-plan` route reads its selectors from the plan.

For CI, add `--command-summary-output target/cargo-allow/add-status.json`
to the invocation and use a fresh path for each run. The
[error contract](../error-codes.md#rejected-add-plans) distinguishes
`stale_input` from `malformed_input` even though both exit with status
`2`. Reserve `--summary-output` for the application receipt.

### What a successful apply changes

- Both `add --from-plan --update` and the expert `add --update` shortcut append
  only the new canonical entry. Existing policy bytes, comments, quoting, order,
  BOM and mixed line endings are preserved. A policy shape that cannot accept
  the append without rewriting (such as a root `allow = []`) is rejected with
  the policy unchanged; there is no whole-ledger normalization fallback. Entry
  paths that cannot be represented as UTF-8 are rejected before rendering.
  The complete appended policy must fit the existing 8 MiB loader limit. An
  oversized result refuses before replacement, leaving the original policy
  readable and unchanged; a result exactly at that byte limit is accepted.
- The third command rechecks the selected finding. Look for
  `status: matched` and the new `allow_id`. Use `list` or `explain` to
  inspect its receipt.
- The final `check` verifies the full repository. Other findings can
  still block this check after a successful targeted recheck.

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

Use the read model to distinguish the repair route:

- location drift: inspect `explain`, then run `refresh --allow-id <id> --dry-run`;
  after review, use `--write` for that selected ID. For a glob or counted
  entry, treat `last_seen` as an entry-level review anchor: one occurrence at
  the anchor may suppress sibling drift advisories, so this signal does not
  prove exact per-occurrence movement. See [#2508](https://github.com/EffortlessMetrics/cargo-allow/issues/2508).
- missing, broken, or weak evidence: repair the source reference or evidence
  first, then rerun `check` and the relevant read model;
- review due: review the exception before refreshing dates;
- occurrence headroom: narrow, split, or reduce the exception rather than
  automatically increasing its limit;
- baseline debt: keep it explicitly advisory or normalize it deliberately;
- mirror divergence: identify the authoritative ledger before repairing a
  mirror.

For a refresh, the supported shape is:

```bash
cargo-allow refresh --allow-id <allow-id> --dry-run \
  --format json --output target/cargo-allow/refresh-preview.json
cargo-allow refresh --allow-id <allow-id> --write \
  --format json --output target/cargo-allow/refresh.json
```

The preview and write must name the same subject. Verify the receipt and then
rerun `list`, `explain`, and `check` against the changed head.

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

Never prune only because an entry is old. Select stale subjects explicitly and
inspect the preview first:

```bash
cargo-allow prune --stale --dry-run \
  --format json --output target/cargo-allow/prune-preview.json
cargo-allow prune --stale --write \
  --format json --output target/cargo-allow/prune.json
```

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
