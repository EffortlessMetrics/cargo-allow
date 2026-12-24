# Migrate from bare `#[allow]` and clippy attributes

This guide shows how to adopt cargo-allow when your codebase already has
scattered `#[allow(clippy::xxx)]` and `#[allow(warnings)]` attributes.

Run `cargo-allow audit` to inspect the tree before creating a policy.
The following steps use the source candidate. The `--compat` lint bridge
is for repositories with a shiplog-style `policy/clippy-exceptions.toml`.
Bare attributes alone need no bridge.

## Step 1: Generate a starter policy

Start in a Git checkout with the source files tracked. Check the selected
policy with `cargo-allow doctor`. If a ledger or federation already exists,
keep it and use [the single-entry workflow](manage-an-exception.md).
To preview the starter without writing, run `cargo-allow init --strict --dry-run`.

```bash
cargo-allow init --strict
```

This creates `policy/allow.toml` with strict defaults (owner required, reason
required, evidence required for unsafe) and seeds a self-receipt for the
ledger file itself. Review it, then run `git add -- policy/allow.toml`
so the ledger is visible to the default scan.

## Step 2: See what you have

Expect exit 1 if the gate finds unreceipted attributes.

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
`error[E0003_INVALID_POLICY]: failed to read legacy policy` when the repo has
none. For the ledger from step 1, omit `--compat`.

## Step 3: Generate baseline entries

Preview the proposed changes before replacing the starter ledger.

```bash
cargo-allow propose --kind lint-exception
```

**Decide how to handle bare attributes before writing.** See
[step 6](#step-6-decide-how-to-handle-bare-allow-attributes) and preview
again after any change. If there are no entries to propose, skip the write
and check the remaining findings.

On the source candidate, the write saves the original at
`policy/allow.toml.bak`. Keep the backup out of the commit. If that path
already exists, the command stops with exit 2. Keep the backup. Use the audit
in step 5 to find the remaining locations and check for lints that share a line.

On published `0.1.11`, skip the replacement command below. The `--force`
flag can overwrite an existing backup. To compare a proposal on that version,
use a fresh `--write` path without `--force`.

Read the summary even on exit 0. The proposal contains eligible findings
as temporary `baseline_debt`. With the starter setting
`requirements.allow_bare_allow_attributes = false`, two bare
`#[allow(...)]` findings produce this warning.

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

- To keep an exception, review its scope, assign an owner, and supply the
  reason, evidence and lifecycle dates before changing its classification.
- To remove one, fix the source first. [Check for stale entries](prune-stale-allows.md)
  and review the proposed removal.

## Step 5: Diagnose and receipt specific findings

Use the coordinates of a remaining `new` finding. If it is a bare
`#[allow]`, address step 6 before trying to receipt it. Supply the
reviewed owner, reason and evidence for your specific attribute.

```bash
# Optional. Use jq to print the path, line and family for each new outcome.
cargo-allow audit --kind lint-exception --format json |
  jq -r '.findings as $findings | .outcomes[] |
    select(.status == "new" and .finding_index != null) |
    $findings[.finding_index] | [.path, .line, .family] | @tsv'
```

**Check for repeated locations.** For example,
`#[allow(dead_code, unused_variables)]` produces two `allow_attribute`
findings on one line. On the source candidate, `why` and `add` report an
ambiguous location because the kind, path and line match both findings.

If the policy forbids receipts for bare attributes, follow step 6. If it
permits them and you need to review each lint separately, put the attributes
on separate lines above the same item.

```rust
#[allow(dead_code)]
#[allow(unused_variables)]
```

Run the project checks, preview the proposal again and repeat the audit.
Use the new line numbers. Keep any existing backup and review one finding
at a time without replacing the ledger.

For example, inspect a single finding at line 42 and preview an entry. Replace
the location, owner, reason and test reference with your reviewed values.

```bash
cargo-allow why --kind lint-exception --path src/lib.rs --line 42
cargo-allow add --kind lint-exception --path src/lib.rs --line 42 --owner core \
  --reason "Fixture documents an intentionally unused parameter." \
  --evidence "test:coverage_path"
```

If the policy forbids receipts for this bare attribute, even the preview
stops with `E0003_INVALID_POLICY` (exit 1). No ledger entry was created.
Review the source and policy choices in step 6 before trying again.

After a successful preview, review the proposed entry and use `--update`
to edit the live ledger.

```bash
cargo-allow add --kind lint-exception --path src/lib.rs --line 42 \
  --owner "core" --reason "Fixture documents an intentionally unused parameter." \
  --evidence "test:coverage_path" --update
```

The update repeats the policy checks. If the policy now forbids the
attribute, the command leaves the ledger unchanged.

## Step 6: Decide how to handle bare `#[allow]` attributes

- Remove suppressions that are no longer necessary. Use `#[expect]` only
  where the lint really is expected. Review the result with the normal
  project checks.
- If the repository intentionally permits receipts for bare attributes,
  review the policy change with the owner before setting
  `allow_bare_allow_attributes = true` under `[requirements]`. This affects
  the entire policy. A setting change alone creates no receipts.

Preview again with `cargo-allow propose --kind lint-exception`. If you still
have the starter, return to step 3. If you already saved a proposal, use step 5
for each remaining decision and keep the recovery copy.

## Step 7: Verify the gate

Review `git diff -- policy/allow.toml` against the staged starter. Run the
full gate and check for expired or invalid entries as well as new findings.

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

Run `cargo-allow vocabulary` to list finding kinds, evidence prefixes
and match statuses. The [command maturity table](../status/SUPPORT_TIERS.md#command-maturity)
marks `vocabulary` as Experimental on the source candidate. Published
`0.1.11` does not include it.
