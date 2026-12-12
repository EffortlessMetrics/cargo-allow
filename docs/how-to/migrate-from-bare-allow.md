# Migrate from bare `#[allow]` and clippy attributes

This guide shows how to adopt cargo-allow when your codebase already has
scattered `#[allow(clippy::xxx)]` and `#[allow(warnings)]` attributes.

Run `cargo-allow audit` to inspect the tree before creating a policy.
The following steps use the source candidate. The `--compat` lint bridge
is for repositories with a shiplog-style `policy/clippy-exceptions.toml`.
Bare attributes alone need no bridge.

## Step 1: Generate a starter policy

```bash
cargo-allow init --strict
```

This creates `policy/allow.toml` with strict defaults (owner required, reason
required, evidence required for unsafe) and seeds a self-receipt for the
ledger file itself. Review it, then run `git add -- policy/allow.toml`
so the ledger is visible to the default scan.

## Step 2: See what you have

```bash
cargo-allow check --kind lint-exception --format human
```

The check lists recognized `allow`, `expect`, `deny`, `forbid` and `warn`
attributes by location and family. A tool prefix inside the argument list
works, as in `#[allow(clippy::unwrap_used)]`. A tool prefix on the attribute
name, as in `#[clippy::allow(dead_code)]`, puts it outside the
[current scanner patterns](../status/SUPPORT_TIERS.md#claim-boundaries).

Use `--format json` or `why` (Step 5) for per-occurrence detail. After
`init`, `list` shows the ledger's self-receipt. Unreceipted findings appear
as new in `check`.

Running this with `--compat --kind lint-exception` instead requires a legacy
`policy/clippy-exceptions.toml` file and fails with
`error[E0009_UNKNOWN]: failed to read legacy policy` when the repo has none.

## Step 3: Generate baseline entries

Preview the proposed changes before replacing the starter ledger.

```bash
cargo-allow propose --kind lint-exception
```

`propose` creates `baseline_debt` entries for the unreceipted findings it is
allowed to receipt. Bare `#[allow(...)]` attributes are not: with the strict
default `requirements.allow_bare_allow_attributes = false`, propose skips them
and still exits 0, printing the skip notice:

```text
not receiptable: 2 new findings not proposed; requirements.allow_bare_allow_attributes = false forbids receipting bare #[allow(...)] attributes
  next: set that requirement to true to baseline them, or repair the source so the findings disappear
```

If you accept the temporary debt and are still using the starter ledger
from step 1, write the reviewed result. `--force` replaces that file.
Inspect the diff and avoid overwriting any unrelated changes.

```bash
cargo-allow propose --kind lint-exception --write policy/allow.toml --force
```

A successful write can leave skipped findings or omit entries beyond the
default limit of 50. Inspect the summary before relying on the gate.

## Step 4: Review the worklist

```bash
cargo-allow worklist --baseline-debt --format json
```

The JSON queue includes the full set of matching work items. Human output
can truncate a long queue. For each entry, decide whether to keep it.

- **Keep**: add owner, reason, evidence, and lifecycle dates, then change
  classification from `baseline_debt` to `reviewed_exception`
- **Remove**: delete the `#[allow]` from source and remove the entry from policy

## Step 5: Diagnose and receipt specific findings

Use the coordinates of a remaining `new` finding. If it is a bare
`#[allow]`, address step 6 before trying to receipt it. Supply the
reviewed owner, reason and evidence for your specific attribute.

```bash
# Find the finding coordinates
cargo-allow check --kind lint-exception --format json | jq '.outcomes[] | select(.status == "new")'

# Diagnose why it's unreceipted
cargo-allow why --kind lint-exception --path src/lib.rs --line 42

# Receipt it with reviewed evidence
cargo-allow add --kind lint-exception --path src/lib.rs --line 42 \
  --owner "core" --reason "Fixture documents an intentionally unused parameter." \
  --evidence "test:coverage_path" --update
```

`add` on a bare `#[allow(...)]` finding fails with `E0003` and the safe
recovery while `requirements.allow_bare_allow_attributes` is still `false`:

```text
error[E0003_INVALID_POLICY]: configuration conflict: 1 lint_exception entry/entries receipt bare #[allow(...)] attributes while requirements.allow_bare_allow_attributes = false:
  - allow-0003
Next safe action: set requirements.allow_bare_allow_attributes = true if this repository intentionally receipts bare #[allow(...)] occurrences, or remove/re-scope the listed entries to non-bare selectors.
```

## Step 6: Decide how to handle bare `#[allow]` attributes

Each remaining bare `#[allow(...)]` finding needs one of two decisions:

- **The repository intentionally keeps bare allows**: set
  `requirements.allow_bare_allow_attributes = true` in `policy/allow.toml`,
  then re-run the Step 3 `propose` command to baseline them.
- **The attributes should go**: remove them from source (or convert to
  `#[expect]`, which propose can receipt without the requirement flip).

## Step 7: Verify the gate

```bash
cargo-allow check --mode no-new
```

This passes once every suppression attribute is removed from source or
receipted — bare `#[allow]` occurrences only after the Step 6 decision — and
the remaining finding kinds visible to a full check (panic-family,
non-Rust, and other lanes) are accounted for. An untracked
`policy/allow.toml` leaves its self-receipt stale. Staging it is sufficient
for the local inventory. Commit the reviewed policy with the source changes.

## Vocabulary

Run `cargo-allow vocabulary` to list all accepted kind values, evidence prefixes,
and match statuses.
