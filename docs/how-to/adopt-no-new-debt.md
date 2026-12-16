# Adopt No-New-Debt

Use this flow when a repository already has exception history and you want to
stop new unreceipted findings before fixing all existing debt.

> Maturity: `propose` is Stable in published `0.1.11` and Stabilizing on
> current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## Steps

Start at the repository root. If you already have a policy, run
`cargo-allow check --mode no-new` and review the findings before changing
it. With no ledger yet, inspect the findings and preview a baseline.

```bash
cargo-allow audit
cargo-allow propose
```

Review the proposed owners, reasons, evidence and expiry dates. The default
limit is 50 new findings. For a larger baseline, [preview all eligible
entries](../getting-started.md#propose--existing-debt-preview-then-write)
with `--max 0` and repeat that flag when writing. To save the default
proposal and a separate JSON summary, run

```bash
cargo-allow propose \
  --write policy/allow.toml \
  --summary-format json \
  --summary-output target/cargo-allow/propose.json
```

Review the saved policy. In Git, stage it with `git add -- policy/allow.toml`
so the default scan includes it. Run the gate and check any remaining
findings, including skipped entries and files outside the original preview.

```bash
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

A passing no-new check means no new unreceipted findings were found in scanned
source-tree inventory. It does not prove the project is safe, buildable,
type-checked, or free of all possible exceptions.

See [Getting Started](../getting-started.md) for the full workflow.
