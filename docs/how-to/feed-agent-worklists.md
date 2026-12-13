# Feed Agent Worklists

Use worklists to give humans or agents bounded, proof-carrying cleanup work.

> Maturity: `worklist` is Stable in published `0.1.11` and Stabilizing on
> current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

## Generate a Queue

```bash
cargo-allow worklist \
  --format json \
  --output target/cargo-allow/worklist.json
```

For narrower queues:

```bash
cargo-allow worklist --risk high --difficulty small --format json
cargo-allow worklist --baseline-debt --format json
cargo-allow worklist --broken-evidence --format json
cargo-allow worklist --allow-id allow-0042 --format json
```

On the source candidate, `--limit` caps the emitted slice and `--offset`
skips ahead in the ranked queue. Published `0.1.11` lacks these paging
flags. Use the filters above on that channel.

```bash
cargo-allow worklist --limit 10 --offset 20 --format json
```

The JSON `paging` block and the human output both name the applied window and
the pre-paging filtered total, so an empty or short page never reads as a
clean queue.

## Filters Narrow Payload, Not Scan Cost

Every `worklist` filter — `--risk`, `--kind`, `--item-kind`, `--status`,
`--path`, `--allow-id` — pays the full-tree scan before filtering. A filter
narrows the emitted payload; it does not shorten or skip the scan that
produces it, and no filter makes the command a bounded-latency read.

In the retained #4374 observation (2026-10-04, loaded Windows debug host,
indicative — not a universal hardware claim), `worklist --item-kind
baseline_debt` returned zero items (1,918 B) and was still the slowest
measured variant (minimum 10,258.5 ms, slower than the unfiltered queue's
minimum 2,281.5 ms). A filter that matches most of the queue gives little
payload relief either: `--kind panic` matched 145 of 160 items and still
emitted 265,198 B, about 4× the 64 KiB advisory agent-read target documented
in [performance budgets](../performance-budgets.md#payload-budgets). The
intended cheap targeted reads are `--status new` (2 items, 4,862 B measured)
and `--allow-id` for one entry's queue. To bound any queue's payload, page it
with `--limit`/`--offset` as shown above.

## Follow a suggestion

On the source candidate, `worklist` and `explain` show commands for the
resolved checkout. They carry an explicit `--config` and the selected
`--include-untracked` mode when those options were used. A full check
can still report findings outside the queue filters.

Read `proof_commands` as display text. A suggestion can be absent when the
shell cannot safely represent a filename. For automation, select the
finding from its typed fields and use `why --format json`. Inspect
`next.proof_plans` and supply the owner, reason and evidence before you
approve any write. For a delayed decision, save a plan with `why --plan`
and apply it with `add --from-plan` and `--update` against the same ledger.

The `review_due` work item can represent a calendar review or a moved
location. Check the item's `status`. For `location_drift`, preview the
location change with `cargo-allow refresh --allow-id allow-0042 --dry-run`,
using the entry's actual ID. A calendar review requires a decision on the
exception itself. Refreshing a location does not renew that exception.

## Route Migration Closeout

On the source candidate, the `command` and `unsafe_command` fields in
`follow_up_queues`, `evidence_repair_queues` and `closeout.next_queues`
select the migrated file and its repository. Verify those paths before
assigning the command. For older summaries, add any missing `--config` and
`--root` arguments when reviewing a [migration candidate](migration-evidence-cookbook.md#run-closeout-queues).
The examples below assume the migrated ledger is already active.

For migrated workflow, executable, dependency, process and network
exceptions, run `cargo-allow check --kind policy-exception --mode no-new`
with the same root and configuration. This checks the canonical families
together. Use the item's `family` to narrow the results. Legacy selectors
such as `--kind workflow` belong to `audit --compat` or `check --compat`
against the original allowlist.

```bash
cargo-allow worklist --item-kind baseline_debt --format json
cargo-allow worklist --item-kind broken_evidence_link --format json
cargo-allow worklist --item-kind weak_evidence_reference --format json
cargo-allow worklist --kind unsafe --item-kind broken_evidence_link --format json
cargo-allow worklist --kind unsafe --item-kind weak_evidence_reference --format json
```

Use the unsafe-scoped queues first when the summary reports unsafe evidence
debt. Use the generic queues when closing the whole migrated policy. These
queues do not approve the migrated entries; they route the next repair,
narrowing, removal, or evidence review task.

## Assignment Rule

Ask the agent to pick one item, inspect the referenced allow entry, fix or
prove that exact seam, and run the item proof commands. Good closeouts include:

- remove stale policy.
- repair a broken local evidence link.
- narrow a broad selector.
- add missing owner, reason, lifecycle, or evidence.
- change source so the finding disappears.

Reject changes that only make policy quieter.

## Claim Boundary

Worklists route source-tree/source-syntax policy work. They do not authorize
suppression, execute proof tools, or prove retained exceptions are safe.

Reference: [Agent worklist prompt](../agents/cargo-allow-worklist.md).
