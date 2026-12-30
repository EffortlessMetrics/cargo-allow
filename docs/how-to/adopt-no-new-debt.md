# Adopt No-New-Debt

Use this flow when a repository already has exception history and you want to
stop new unreceipted findings before fixing all existing debt.

> Maturity: `propose` is Stable in published `0.1.11` and Stabilizing on
> current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## If a ledger already exists

Run `cargo-allow check --mode no-new` at the repository root. Keep the same
`--config` throughout if you selected a custom ledger. Inspect new findings
with `cargo-allow why` and [review each proposed exception](manage-an-exception.md)
before editing the ledger. Check the diff and repeat the no-new check.
For existing baseline entries, [review the debt queue](#review-the-generated-policy).
Skip the bootstrap steps below. They create a new file and will stop if
`policy/allow.toml` already exists.

## If the repository has no ledger

Start at the repository root and inspect the findings.

```bash
cargo-allow audit
```

Preview a policy without saving it. The TOML goes to stdout. The JSON
file records the summary for review.

```bash
cargo-allow propose \
  --summary-format json \
  --summary-output target/cargo-allow/propose.json
```

By default, `propose` stops after 50 new debt entries. On current main,
inspect `summary.truncated_new_findings` and
`summary.unreceiptable_new_findings` in the JSON summary. Resolve omitted
findings separately or use the same reviewed `--max` value in both preview
and write. A successful write alone does not establish a passing baseline.

Review the proposed owners, reasons, evidence and expiry dates. To
[preview all eligible entries](../getting-started.md#propose--existing-debt-preview-then-write),
use `--max 0` and repeat that flag when writing. For the default limit,
save the policy and give the new summary a separate filename.

```bash
cargo-allow propose --write policy/allow.toml \
  --summary-format json \
  --summary-output target/cargo-allow/propose-written.json
```

Review the saved file. In Git, stage it so the gate sees the ledger itself.
[Getting started](../getting-started.md#5-run-the-no-new-check) explains the
difference between published and current starter ledgers.

```bash
git add -- policy/allow.toml
cargo-allow check --mode no-new
```

## Review the Generated Policy

Generated entries record temporary debt. Review each one before accepting
it. These commands list the entries and the work they still need.

```bash
cargo-allow list --baseline-debt
cargo-allow worklist --baseline-debt --format json
```

When the JSON summary includes `follow_up_queues`, use those commands to
review the saved entries. On the source candidate, a preview reports counts.
After a write, the commands use the file you saved. For unsafe code, check
the evidence queue for placeholders that still need review.

Close baseline debt by removing the finding, narrowing the selector, adding
owner/reason/lifecycle/evidence, or deleting stale policy. Do not convert
`baseline_debt` into a permanent approval just to pass CI.

## Claim Boundary

Advisory and shadow lanes can report new findings on a passing check.
To report zero new findings, verify that the check passed, covered the
selected inventory and reported `summary.new = 0` in JSON. See
[claim boundaries](../claim-boundaries.md#current-valid-claims).

See [Getting Started](../getting-started.md) for the full workflow.
