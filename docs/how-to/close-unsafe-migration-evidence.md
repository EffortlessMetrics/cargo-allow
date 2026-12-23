# Close Unsafe Migration Evidence

Use this flow to review a migrated unsafe allowlist before replacing the
active ledger.

Unsafe migration closeout is stricter than ordinary evidence cleanup. A retained
unsafe exception should end with a specific owner, reason, classification,
lifecycle, selector, and evidence reference that explains the exact unsafe
boundary.

## Read Unsafe Signals

Start at the source repository root. Keep `root` and `policy` set in the
same shell through the final check.

**Reviewing a saved summary** — Skip the migration block. Set
`root="$(pwd -P)"` and set `policy` to the absolute path of the draft
that migration actually wrote. Check these paths against `--root` and
`--config` in the saved follow-up commands. If the path is relative or
the directory has moved, verify the intended draft before proceeding.
An older file at the example path could give you different queues.

**Creating a fresh draft** — Use the next block only when both output
paths are unused.

```bash
root="$(pwd -P)"
policy="$root/target/cargo-allow/migrated-allow.toml"
cargo-allow migrate --root "$root" \
  --repo-policy "$root/policy" \
  --out "$policy" \
  --summary-format json \
  --summary-output "$root/target/cargo-allow/migrate-summary.json"
```

Inspect the following fields. Zero-count broken and weak evidence fields
can be absent.

- `summary.unsafe_entries`: migrated unsafe receipts.
- `summary.unsafe_broken_evidence_links`: unsafe entries with local evidence or
  traceability links that no longer resolve.
- `summary.unsafe_weak_evidence_references`: unsafe entries with unstructured,
  empty, TODO, or unknown-prefix evidence.
- `summary.baseline_debt`: generated migration debt that still needs human
  review before it can become an approval.

## Classify Unsafe Evidence

Preserved review context:

- legacy IDs, paths, families, structural selector fields, and line or column
  hints.
- legacy owner, reason, classification, created, review-after, and expiry
  fields when present.
- legacy `evidence` or `covered_by` values.
- `legacy-policy:<id>` traceability back to the source policy.

Weak unsafe evidence:

- generated TODO evidence such as a missing unsafe-review or boundary-test
  reference.
- unstructured strings or unknown prefixes.
- derived facts that describe migration lineage but do not prove the unsafe
  boundary is still correct.

Broken unsafe evidence:

- local references such as `unsafe-review:`, `doc:`, `spec:`, `adr:`, `ripr:`,
  or `coverage:` where the target path is missing or invalid in the scanned
  source tree.

Generated unsafe baseline debt:

- `classification = "baseline_debt"` remains temporary.
- `owner = "unowned"` or generated reasons remain a review marker, not
  approval.
- do not normalize baseline debt into reviewed unsafe approval without replacing
  owner, reason, lifecycle, selector, and evidence with reviewed values.

## Run Focused Queues

Run the focused queues before removing a legacy unsafe gate. The commands
below use the draft from the migration step. After installing a reviewed
ledger, substitute its actual path. Default discovery can select a different
policy or fail if none exists.

```bash
cargo-allow worklist --root "$root" --config "$policy" --kind unsafe --item-kind broken_evidence_link --format json
cargo-allow worklist --root "$root" --config "$policy" --kind unsafe --item-kind weak_evidence_reference --format json
cargo-allow worklist --root "$root" --config "$policy" --kind unsafe --item-kind baseline_debt --format json
```

Use the generic queues only when closing the whole migrated policy:

```bash
cargo-allow worklist --root "$root" --config "$policy" --item-kind broken_evidence_link --format json
cargo-allow worklist --root "$root" --config "$policy" --item-kind weak_evidence_reference --format json
cargo-allow worklist --root "$root" --config "$policy" --item-kind baseline_debt --format json
```

## Close One Unsafe Item

For each work item:

1. Replace `allow-0042` with an ID from the migrated ledger and inspect it.

```bash
cargo-allow explain allow-0042 --root "$root" --config "$policy"
cargo-allow list --root "$root" --config "$policy" --allow-id allow-0042 --format json
```

2. Choose the smallest honest repair:

- restore or retarget a broken local unsafe evidence file.
- replace TODO or weak evidence with a typed local reference.
- link the entry to the reviewed unsafe boundary, design note, boundary test, or
  equivalent local evidence artifact.
- keep `baseline_debt` until the unsafe receipt has reviewed owner, reason,
  classification, lifecycle, selector, and evidence.
- remove the retained exception if the unsafe finding is gone.

3. Re-run the item queue and the gate.

```bash
cargo-allow worklist --root "$root" --config "$policy" --allow-id allow-0042 --format json
cargo-allow check --root "$root" --config "$policy" --mode no-new
```

## Claim Boundary

cargo-allow validates source-tree references and routes unsafe evidence work. It
does not run rustc, Clippy, build scripts, proc macros, unsafe-review, coverage
tools, tests, Cargo metadata, GitHub APIs, or network checks, and it does not
prove unsafe code is correct.

Reference: [Migration evidence cookbook](migration-evidence-cookbook.md).
