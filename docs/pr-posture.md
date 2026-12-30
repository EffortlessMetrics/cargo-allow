# PR Posture

Use `cargo-allow diff` to review changes to source exceptions and the
policy that covers them. A PR can introduce a finding that an existing
entry already covers. It can also weaken policy without changing any
source file.

## Command

Fetch the intended base and check out the PR commit. These examples
compare the tip of `origin/main` with the committed `HEAD`. If CI checks
out a test merge, use the PR head SHA instead of `HEAD`. For a reproducible
comparison, record both commit IDs and use them as the two arguments.
Keep the same repository-relative `--config` path if you select a custom
ledger.

```bash
cargo-allow diff \
  --base origin/main --head HEAD \
  --format markdown \
  --output target/cargo-allow/pr-summary.md
```

Save the full JSON report for automation.

```bash
cargo-allow diff \
  --base origin/main --head HEAD \
  --format json \
  --output target/cargo-allow/diff.json
```

## Net Posture

Check the process exit and read the report from this run. If the command
stopped before writing a report, use the diagnostic on stderr. On current
source builds, look for `complete` under **Diff analysis** in Markdown or
in `diff.diff_analysis.result_class` in JSON. Repair incomplete inputs
and rerun before interpreting the counts. Published `0.1.11` omits this
field.

For a complete comparison, read `diff.net_posture` in this order. The
first matching row wins.

| Net posture | What triggered it | Next step |
| --- | --- | --- |
| `worse` | Current failures or a failing policy change | Inspect `diff.summary.current_failures` and the `fail` rows in `diff.policy_changes`. |
| `review-required` | Introduced findings or policy changes marked `review` | Check coverage at the head and review the changed entries. |
| `improved` | Removed findings or policy improvements | Confirm the cleanup preserved the intended scope. |
| `unchanged` | None of those signals | Verify the revisions and inventory before relying on the result. |

### Why a passing diff can need review

Suppose a PR adds a configuration file under an existing glob. The report
can show `diff.summary.new_findings = 1`, `summary.new = 0` and
`diff.summary.current_failures = 0`. The file is new to the comparison.
The head policy already covers it. With no other changes, the command
passes and reports `review-required`. Check the matching entry and decide
whether the glob should cover that file before adding another entry.

Use `diff.finding_changes` for movement. Inspect the head `outcomes` for
the match status and allow ID. An outcome with status `new` needs source
repair or a deliberate exception decision. A failure can also come from
a retained finding or a broken local reference.

### Working trees and revision notes

Omit `--head` to compare the base with local tracked files, including
unstaged edits. Add `--include-untracked` for untracked inputs. Run local
follow-up commands in the same checkout with the same options.

By default a failing policy change blocks the command. With
`--require-change-note`, each `fail` or `review` policy row needs a
matching note. A missing note can block a `review-required` diff. Matching
notes can let a `worse` diff pass while leaving the severity visible.
Current failures always block. Check the exit status and the top-level
`failed` field in the JSON report.

On current source builds, inspect `diff.missing_change_notes` when the
flag is set. With `--head`, only notes in the selected commit count.
Published `0.1.11` reads local notes even with `--head`. See
[reviewing policy changes](source-exception-ledger.md#review-a-policy-change-with-revision-notes)
for the current note format and a template command.

## What Needs Attention

Common attention signals include:

- new unreceipted source findings.
- selector precision decreases.
- source-tree scope broadening.
- occurrence-limit loosening.
- typed evidence removal.
- added or removed evidence and traceability links.
- owner, reason, or classification removal.
- policy requirement loosening.
- new ignored inventory scopes.
- expiry or review-date extension.

See [Policy Weakening](policy-weakening.md) for the detailed weakening model.

## What Counts as Improvement

Common improvement signals include:

- removed source findings.
- removed stale policy.
- narrowed source-tree scope.
- increased selector precision.
- tightened occurrence limits.
- added typed evidence.
- added owner, reason, classification, or lifecycle fields.
- reduced generated `baseline_debt`.

## Examples

Use these examples to route review quickly:

| PR change | Typical posture | Reviewer action |
|---|---|---|
| Typed evidence removed from `allow-0031` | `worse` | Restore the reference or review the exact change and its rationale. |
| `allow-0042` changed from `path = "src/lib.rs"` to `glob = "src/**/*.rs"` | `worse` | Require a narrower scope or a reviewed reason for the broader source-tree surface. |
| `allow-0017.expires` moved from `2026-07-01` to `2026-12-31` | `review-required` | Confirm the lifecycle extension was deliberate and documented. |
| Selector fields were removed, such as `container` or `callee` | `worse` | Restore structural identity fields or justify the lower selector precision. |
| Selector fields were added, such as `container`, `callee`, or snippet identity | `improved` | Keep the narrower receipt if it still matches the intended finding. |
| A stale `allow-0020` entry was removed | `improved` | Confirm the removal is intentional and no current finding needs that receipt. |
| Generated `baseline_debt` was removed because the finding was fixed | `improved` | Confirm the debt was reduced, not reclassified as reviewed approval. |
| Reviewed entry reclassified as `baseline_debt` | `worse` | Investigate why a reviewed exception now counts as debt. |
| Existing `baseline_debt` reclassified as a reviewed exception | `improved` | Verify the scope, owner, rationale, lifecycle and evidence. The label alone cannot establish approval. |

## Claim Boundary

`cargo-allow diff` scans repository files directly. It does not require Cargo
metadata, compilation, rustc, Clippy, build scripts, proc macro expansion,
type analysis, MIR, proof-tool execution, network access, or repository code
execution.

Run `cargo-allow check --mode no-new --format json` on a clean checkout
of the selected head with the same policy and inventory. Advisory and
shadow lanes can report new findings even on a passing check. Verify
that the check passed, covered the selected inventory and reported
`summary.new = 0` before
making this [limited claim](claim-boundaries.md#current-valid-claims).

```text
No new unreceipted findings were found in scanned source-tree inventory.
```

## Related Docs

- [CI](ci.md)
- [Run in CI](how-to/run-in-ci.md)
- [Review PR posture](how-to/review-pr-posture.md)
- [Policy weakening](policy-weakening.md)
- [JSON schemas](schemas/README.md)
