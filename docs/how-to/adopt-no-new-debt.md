# Adopt No-New-Debt

Use this flow when a repository already has exception history and you want to
stop new unreceipted findings before fixing all existing debt.

> Maturity: `propose` is Stable in published `0.1.11` and Stabilizing on
> current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## Steps

Audit the current source-tree surface:

```bash
cargo-allow audit
```

Preview the policy for a repository without an existing ledger. Review
retained findings before generating any debt entries.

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

Write the reviewed policy, then stage it so the gate sees the ledger itself.
[Getting started](../getting-started.md#5-run-the-no-new-check) explains the
difference between published and current starter ledgers.

```bash
cargo-allow propose --write policy/allow.toml
git add -- policy/allow.toml
cargo-allow check --mode no-new
```

## Review the Generated Policy

Generated entries are adoption scaffolding, not approval. Review entries with:

```bash
cargo-allow list --baseline-debt
cargo-allow worklist --baseline-debt --format json
```

When `propose` writes a JSON summary, use `follow_up_queues` to route the next
work. Generated unsafe baseline entries are also routed toward weak-evidence
cleanup because the TODO evidence placeholder is not proof.

Close baseline debt by removing the finding, narrowing the selector, adding
owner/reason/lifecycle/evidence, or deleting stale policy. Do not convert
`baseline_debt` into a permanent approval just to pass CI.

## Claim Boundary

Advisory and shadow lanes can report new findings on a passing check.
To report zero new findings, verify that the check passed, covered the
selected inventory and reported `summary.new = 0` in JSON. See
[claim boundaries](../claim-boundaries.md#current-valid-claims).

Next: [Getting Started](../getting-started.md).
