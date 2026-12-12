# Migrate From xtask

Use migration when a repository already has bespoke source-exception policy in
an xtask or legacy TOML files.

> Maturity: `migrate` is Stable in published `0.1.11` and Stabilizing on
> current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## Side-By-Side First

Run the old checker and cargo-allow in the closest compatible mode before
removing legacy enforcement.

```bash
cargo xtask check-file-policy
cargo-allow check --compat --kind non-rust
```

Document any differences as scanner-boundary or migration-scope gaps. Do not
suppress cargo-allow findings just to match the old checker.

## Generate Canonical Policy

For a bespoke xtask/ripr ledger file (`dialect = "xtask-ripr"`), migrate the
single file instead of `--repo-policy`:

```bash
cargo-allow migrate \
  --from policy/no-panic-ledger.toml \
  --out target/cargo-allow/bespoke-migrated.toml
```

On the source candidate, `--from` selects the input file's Git checkout.
Outside Git it selects the file's directory, moving up one level for a
`policy/` directory. Likewise, `--repo-policy incoming/policy` selects
`incoming/`. To import into a different repository, pass `--root` for that
tree and check its evidence before updating. A relative `--repo-policy`
then resolves from that root. Relative `--from` and explicit `--out` paths
resolve from the working directory. The default output is
`policy/allow.toml` under the selected root.

Use a fresh output path for each comparison. Keep the input files, output
and summaries separate. The source candidate protects existing files in
three ways.

- Without a write override, an existing output stops migration.
- `--update` appends a validated batch to an in-tree canonical ledger with
  matching policy settings. Existing entries, comments and line endings
  are preserved. Duplicate IDs, incompatible settings or broken local
  evidence stop the update. Review a separate candidate to resolve them.
- `--force` replaces the entire output after moving the previous file to
  its `.toml.bak` sibling. An existing backup stops replacement. Retain it
  until you have inspected the new file and verified the intended gate.

The older published channel can replace unrelated entries during an
update. On that channel, use a separate candidate and review the diff
before adopting it.

See [Bespoke xtask/ripr ledger migration](../migration-from-xtask.md#bespoke-xtaskripr-ledger-migration)
for selector triples, advisory drift, and claim boundary.

For a supported legacy policy directory:

```bash
cargo-allow migrate \
  --repo-policy policy \
  --out target/cargo-allow/migrated-allow.toml \
  --summary-format json \
  --summary-output target/cargo-allow/migrate-summary.json
```

Legacy baseline entries must satisfy canonical policy validation at migration
time: a `no-panic-baseline.toml` entry whose `expires` is more than 120 days
after `created` aborts the migration with `E0003_INVALID_POLICY` before any
output is written. Fix the legacy dates to a span of 120 days or less and
re-run. See [Migration from xtask](../migration-from-xtask.md).

Review the generated output before replacing `policy/allow.toml`.
The source candidate's `mutation_receipt.next_commands` selects the file
just written for `list` and `check`. If `migrate-summary.json` includes
`follow_up_queues` or `evidence_repair_queues`, pass the candidate with
`--config` as shown below while reviewing those queues. Without it, a
worklist may describe a different ledger. Follow-up rows route generated `baseline_debt`;
unsafe evidence repair rows may include a focused `--kind unsafe` command.
The first `check --mode no-new` after replacing the policy still reports new
non-Rust findings for the not-yet-retired legacy policy files and other
unreceipted infrastructure files; the
[canonical policy flow](../migration-from-xtask.md#canonical-policy-flow)
documents the expected residue and its routing.

## Close Out Migration Worklists

Before removing the old xtask gate, run the migration closeout queues that
match the summary counts, against the migrated policy:

```bash
cargo-allow worklist --config target/cargo-allow/migrated-allow.toml --item-kind baseline_debt --format json
cargo-allow worklist --config target/cargo-allow/migrated-allow.toml --item-kind broken_evidence_link --format json
cargo-allow worklist --config target/cargo-allow/migrated-allow.toml --item-kind weak_evidence_reference --format json
cargo-allow worklist --config target/cargo-allow/migrated-allow.toml --kind unsafe --item-kind broken_evidence_link --format json
cargo-allow worklist --config target/cargo-allow/migrated-allow.toml --kind unsafe --item-kind weak_evidence_reference --format json
```

Use the broken-evidence queue for missing or invalid local files, the
weak-evidence queue for unstructured or unknown-prefix references, and the
baseline-debt queue for generated migration debt that still needs real owner,
reason, lifecycle, selector, and evidence review.

Summary queue counts are entry counts, not queue-output counts: a routed
command can return zero items when another migrated entry already matches the
finding. Close those entries through the ledger (`cargo-allow list`, then
`cargo-allow explain <id>`) instead of reading an empty queue as done.

For a step-by-step closeout flow, use the
[migration evidence cookbook](migration-evidence-cookbook.md).

## Claim Boundary

Migration converts policy data. It does not execute legacy xtasks, build the
project, run proof tools, or turn generated baseline debt into approval.

Reference: [Migration from xtask](../migration-from-xtask.md).
