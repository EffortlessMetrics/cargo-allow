# Migration Evidence Cookbook

Use this guide after `cargo-allow migrate` writes a canonical policy and a
`cargo-allow.migrate.v1` summary.

## Read the Summary

Read the saved migration summary or generate a fresh one if the output
paths are unused.

```bash
cargo-allow migrate \
  --repo-policy policy \
  --out target/cargo-allow/migrated-allow.toml \
  --summary-format json \
  --summary-output target/cargo-allow/migrate-summary.json
```

The writer refuses to overwrite an existing policy without `--force`
(`E0007_ARTIFACT`). Preserve edits to an existing draft by using fresh
output paths if you need to rerun migration.

Read `closeout` first. It answers the migration handoff questions without chat
memory:

- `closeout.preserved`: migrated allow entries, reviewed entries, and carried
  evidence/link counts.
- `closeout.baseline_debt.entries`: generated `baseline_debt` still needing
  human review.
- `closeout.evidence_debt`: broken, weak, or missing evidence still visible in
  the migrated policy.
- `closeout.next_queues`: phased worklist and no-new commands to run next.
- `closeout.legacy_retirement`: which legacy source files were imported, whether
  retirement is `ready` or `blocked`, and the blocker signals.

Inspect the following fields. Zero-count broken and weak evidence fields
can be absent.

- `summary.entries_with_evidence`: migrated allow entries that have at least
  one evidence value.
- `summary.evidence_entries`: total evidence values carried into the migrated
  policy.
- `summary.entries_with_links`: migrated allow entries that have at least one
  canonical traceability link.
- `summary.link_entries`: total canonical traceability link values carried into
  the migrated policy.
- `summary.broken_evidence_links`: local evidence or link references that no
  longer resolve in the source tree.
- `summary.weak_evidence_references`: unstructured, empty, or unknown-prefix
  evidence and link references.
- `summary.baseline_debt`: generated migration debt that still needs human
  review.

## Classify Evidence

Treat migrated evidence as review context, not proof cargo-allow generated.

Preserved evidence usually comes from legacy `evidence` or `covered_by` fields.
Keep it when the reference still describes the retained exception.
The migration fixture matrix covers both legacy spellings for non-Rust,
generated, executable, Clippy, no-panic, unsafe, workflow, dependency-surface,
process, and network policy adapters.
The metadata matrix covers representative owner, reason, classification, and
lifecycle preservation for migration adapters that carry review context.

Derived traceability such as `legacy-policy:<id>` points back to the source
policy. It is useful lineage, but it is not proof that the exception remains
correct.

Weak evidence includes unstructured notes and unknown-prefix facts such as
`generator:`, `interpreter:`, `binary:`, `argv_shape:`, `called_by:`,
`destination:`, `lane:`, or `auth_required:`. Replace these with recognized
local evidence or traceability when review closes the item.

Broken evidence uses recognized local prefixes such as `doc:`, `spec:`,
`adr:`, `ripr:`, `unsafe-review:`, or `coverage:`, but the target is missing or
invalid in the scanned source tree.

## Run Closeout Queues

Use the queue that matches the summary signal. On the source candidate,
the suggested commands select the migrated draft with `--config` and its
source repository with `--root`. The final no-new command prints its
result without overwriting any earlier reports. Add missing selectors
to older suggestions. If you move the reviewed ledger, update the path
before running the command.

Keep the repository and output paths representable in UTF-8. Migration
refuses a path it cannot reproduce in the summary before writing a
candidate or backup. On Unix a backslash in a directory name is literal.
Keep the quoting on the suggested command so the shell preserves it.

```bash
policy=target/cargo-allow/migrated-allow.toml
cargo-allow worklist --config "$policy" --item-kind baseline_debt --format json
cargo-allow worklist --config "$policy" --item-kind broken_evidence_link --format json
cargo-allow worklist --config "$policy" --item-kind weak_evidence_reference --format json
```

For unsafe-specific evidence debt:

```bash
cargo-allow worklist --config "$policy" --kind unsafe --item-kind broken_evidence_link --format json
cargo-allow worklist --config "$policy" --kind unsafe --item-kind weak_evidence_reference --format json
```

The `--broken-evidence` and `--weak-evidence` shortcuts route to the same
generic worklist queues. Prefer `--item-kind` in migration notes and agent
handoffs so the queued work item type is explicit.

Queue counts in the migration summary are entry counts, not queue-output
counts. The worklist lists an entry only while its selector matches a current
finding, so when a sibling retained entry already claims that finding — or the
selector no longer matches the current tree — the routed command can return
zero items while the summary count is nonzero. Treat a zero-item queue as a
prompt to close the entry in the ledger instead of proof the debt is gone:

```bash
cargo-allow list --config "$policy" --format json
cargo-allow explain allow-0042 --config "$policy"
```

Replace `allow-0042` with an ID from `allow_entries`. Start with the
unfiltered list because `--classification baseline_debt` can return a
usage error when the draft has no entries of that classification.

For unsafe migration closeout, use the
[unsafe migration evidence guide](close-unsafe-migration-evidence.md).

## Close One Item

For each work item:

1. Inspect the retained entry.

```bash
cargo-allow explain allow-0042 --config "$policy"
cargo-allow list --config "$policy" --allow-id allow-0042 --format json
```

2. Choose the smallest honest repair:

- restore or retarget a broken local evidence file.
- replace a weak string with a recognized evidence or traceability prefix.
- keep `baseline_debt` until owner, reason, classification, lifecycle,
  selector, and evidence are reviewed.
- remove the retained exception if the finding is gone.

3. Re-run the focused queue and the no-new gate.

```bash
cargo-allow worklist --config "$policy" --allow-id allow-0042 --format json
cargo-allow check --config "$policy" --mode no-new
```

## Claim Boundary

Migration evidence closeout is ledger work. cargo-allow does not execute legacy
xtasks, build the project, invoke Cargo metadata, run rustc or Clippy, expand
macros, run unsafe-review, check coverage, or validate external proof tools.

Reference: [Migration from xtask](../migration-from-xtask.md).
