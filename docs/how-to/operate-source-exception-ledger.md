# Operate the source-exception ledger

Use this guide when setting up a ledger, choosing a check posture, or repairing
one known policy finding. Start with the controlling issue or pull request:
cargo-allow reports source-tree facts and applies only the explicit mutation
requested by the operator.

> Maturity: `init`, `audit`, `check`, `add`, and `refresh` are Stable in
> published `0.1.11` and Stabilizing on current main. See the [command
> maturity table](../status/SUPPORT_TIERS.md#command-maturity).

Source-exception ledger commands in this guide operate on the source-tree
inventory. The `--profile spec-system` path is a separate profile and is outside
this ledger claim. These commands do not execute project code, invoke Cargo
metadata, run rustc or Clippy, expand macros, or prove that a finding is
reachable or can fail at runtime. They do not prove runtime safety.

## Command map

| Command | Use it for | Writes by default |
| --- | --- | --- |
| `audit` | Inspect findings and policy health without enforcing a gate. | No |
| `check` | Evaluate the ledger against a selected enforcement mode. | No |
| `init` | Create the starter `policy/allow.toml`. | Yes, unless `--dry-run` |
| `add` | Record one accepted finding after review. | No, unless `--update` |
| `refresh` | Move `last_seen` for one `location_drift` entry after review. | No, unless `--write` |

For the detailed issue-first decision flow and plan-then-apply receipt route,
see [Manage an exception](manage-an-exception.md).

### Save reports without changing inputs

On the source candidate, run from the checkout root and place reports under
an ignored directory such as `target/cargo-allow/`. Use distinct paths for
`--output`, `--receipt`, `--command-summary-output` and emitted artifacts.
A report and a receipt describe the same run but have different schemas.

```bash
cargo-allow check --mode no-new --format markdown \
  --output target/cargo-allow/check.md \
  --receipt target/cargo-allow/check.receipt.json \
  --command-summary-output target/cargo-allow/check.summary.json
```

- A relative `check` report path starts at the working directory, including
  when `--root` selects another checkout. Both `--output` and `--receipt`
  must stay inside that checkout. For example, from `repo/tools` use
  `--root .. --output ../target/check.json` to write `repo/target/check.json`.
  From outside the checkout, absolute paths under its root are simplest.
- Keep reports away from the policy, backups, plans, and scanner inputs.
  A Git check protects tracked paths and, with `--include-untracked`, the
  additional paths selected for that scan. When a hook uses a temporary Git
  index, both indexes protect their tracked files. Utilities such as
  `reference` protect tracked paths in the invoking checkout and the
  destination checkout. Every enclosing checkout protects its own tracked
  files, even inside a nested repository. An initialized submodule can
  write a new report beside its own files. A submodule waiting for its
  first checkout stays reserved. A separate checkout uses its own index
  even when the caller sets `GIT_INDEX_FILE`. This also protects deleted
  files in a worktree selected with `GIT_DIR` and `GIT_WORK_TREE`.
  Choose an output away from the index, its lock, and any separate Git
  directory, including shared metadata redirected by `commondir`.
  Without Git, use a fresh path or a directory excluded from filesystem
  inventory for repository reports. Standalone exports such as
  `capabilities --provider-contract` can refresh an existing file.
- A successful run can replace a previous report or an unrelated untracked
  file at your chosen destination. Choose a new filename to retain old runs.
- A new policy, bootstrap file or backup cannot occupy a deleted tracked
  path. Restore it first or choose another path. Before replacing a
  tracked ledger or adding its first exception, the writer needs a
  readable policy with `policy = "cargo-allow"` or at least one valid
  exception entry. Older, empty ledgers at conventional discovery paths
  also work when they declare a supported schema version and explicit
  ledger settings in `[workspace]` or `[requirements]`. A workspace root
  alone is insufficient. A file containing only comments can parse as empty
  TOML. Check that it is your ledger and add the explicit `policy` line
  before the first update. If a tracked file
  is malformed or belongs to another tool, create a fresh draft, review
  the diff and preserve the original. Existing spec-system profiles must
  parse before replacement.
- Read the process exit status first. If validation or saving fails, a
  previous file can still exist. A failing policy check can write a complete
  report describing the violations. An error during a later write can leave
  earlier writes in place. Inspect the affected paths before retrying.

## 1. Inspect before enforcing

`audit` is the read-only starting point. It reports findings and advisory
statuses but does not fail because it found an unreceipted exception:

```bash
cargo-allow audit --format human
cargo-allow audit --format json --output target/cargo-allow/audit.json
```

A JSON audit with `"status": "passed"` is still only an advisory report. Read
the `new`, `review_due`, `baseline_debt`, evidence, and inventory fields before
choosing a bootstrap or repair action. A passing audit is not approval.

## 2. Choose the check posture

Use `check` for a reproducible gate or receipt. If there is no ledger yet,
complete the bootstrap in step 3 first.

```bash
cargo-allow check --mode no-new \
  --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
```

Choose a mode based on what should block the check.

- `no-new` fails on new, ambiguous, invalid-selector, missing-required-field
  and missing-evidence outcomes. Published `0.1.11` also fails on expired
  outcomes. On current main, an expired exact match is advisory by default.
  An expired broad matcher can expose new findings that still fail the
  gate. Set `requirements.calendar_expiry_blocks_no_new = true` on current
  main to make expiry itself blocking.
- `check --mode audit` reports findings by default. On a blocking lane,
  `requirements.stale_entries_fail = true` still fails on stale entries and
  `requirements.calendar_expiry_blocks_no_new = true` still fails on expired
  matches. `--deny` also applies. Use `cargo-allow audit` for a separate
  advisory inventory.
- `check --mode strict` fails on every non-matched status except
  `location_drift`.
- `check --mode release` currently uses the same rules as `strict`.

Optional `[lanes.<kind>]` tables declare per-kind enforcement posture without
splitting the ledger. Supported modes are `advisory`, `shadow`, and `blocking`;
unconfigured kinds default to `blocking`. Advisory and shadow lanes report
findings and receipt counts but do not fail check gate modes unless `--deny`
promotes a receipt advisory class. Blocking lanes follow the `no-new` and
`strict` failure rules. Receipts include the effective `lane_posture` for each
configured or scanned kind.

Use repeatable `--deny STATUS` flags to promote advisory receipt counts to
blocking failures. `STATUS` is an advisory field such as `review_due`,
`baseline_debt`, `occurrence_headroom`, or `mirror_divergence`:

```bash
cargo-allow check --mode no-new \
  --deny review_due \
  --format json \
  --receipt target/cargo-allow/check.receipt.json
```

An unknown advisory field fails closed. `mirror_divergence` is an optional
status; use it with `--deny` only when the selected federation context emits
that advisory field. `--deny` does not expand what the source scanner observes;
it changes enforcement posture. It does not prove runtime safety.

## 3. Bootstrap a ledger

Preview the default starter policy before writing it:

```bash
cargo-allow init --root . --dry-run
```

Then create `policy/allow.toml` after reviewing the preview:

```bash
cargo-allow init --root .
```

Use `--strict` for a strict default mode, `--config <path>` for an in-root
alternate destination, and `--force` only when an intentional replacement is
approved. Existing policy is never overwritten implicitly. For an existing
repository with retained findings, prefer the [adoption guide](adopt-cargo-allow.md)
and its `propose` preview/write route instead of manufacturing baseline debt.

`init --profile spec-system` bootstraps the separate spec-system profile. It is
not a second source-exception ledger and cannot be combined with `--strict`.

## 4. Record one accepted finding

Use this source-candidate workflow only after review accepts one bounded
exception. Choose the actual `New` finding coordinates and supply the owner,
reason and evidence. Track the evidence file in Git before planning.

```bash
cargo-allow why --kind panic --path src/lib.rs --line 42 \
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
cargo-allow add --from-plan target/cargo-allow/add-plan.json --update \
  --owner core \
  --reason "bounded fixture exception" \
  --evidence doc:docs/design.md \
  --summary-format json \
  --summary-output target/cargo-allow/add-application.json
```

`why --plan` does not write policy. `add --from-plan --update` rescans and
revalidates the plan before replacing the discovered ledger atomically.
Published `0.1.11` supports manual `add --update` but lacks `why --plan`
and `add --from-plan`. On current main, `add --from-plan` requires `--update`
and conflicts with `--write`. For a manual-selector `add`, omit
`--update` to preview; `--write <new-path>` writes a candidate policy file for
inspection and does not update the live ledger. Recheck the selected finding and
then run the full `check` against the changed head.

## 5. Repair one location drift

`refresh` is only for an existing entry whose status is `location_drift`. Find
the entry first.

```bash
cargo-allow worklist --status location_drift --format json
```

**Why is a moved finding missing?** Current source builds tolerate a shift
of up to three lines in either direction from `last_seen`. A move from line
42 to 45 needs no refresh. A move to line 46 or a column change on line 42
can trigger drift. A scheduled review takes precedence over drift when
`review_after` is due.

Replace `allow-0042` with the entry's ID. Check its status with
`cargo-allow explain -- allow-0042` before previewing the refresh.

```bash
cargo-allow refresh --allow-id=allow-0042 --dry-run \
  --format json --output target/cargo-allow/refresh-preview.json
```

Check the ID and the proposed location in `refresh-preview.json`. To apply
the change, repeat the command with the same ID. Replace `--dry-run` with
`--write` and save the result to `target/cargo-allow/refresh.json`.

Refresh updates the selected entry's source coordinates; it does not change its
owner, reason, evidence, lifecycle, or accepted scope. It rejects matched,
missing, or selector-mismatched entries. For glob or occurrence-limited entries,
`last_seen` is an entry-level review anchor, not proof that every occurrence
moved together.

## 6. Close the loop

After any approved mutation:

1. inspect the mutation receipt and the resulting policy diff;
2. rerun `list`, `explain`, or `why` for the selected subject;
3. run the full `check --mode no-new` or the repository's explicitly selected
   stricter posture;
4. review `diff --base origin/main` when the policy change weakens posture.

A successful final check proves only the selected source-tree ledger contract
for that exact input and head. It does not prove that the repository builds,
that code is safe, or that all runtime paths have been analyzed.
