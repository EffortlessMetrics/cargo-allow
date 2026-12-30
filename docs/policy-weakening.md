# Policy Weakening

Policy weakening is a change that makes a retained source exception easier to
hide, harder to review, or less strongly evidenced.

Many governance failures are not new `unsafe` blocks or new panic-family calls.
They are policy edits that silently broaden approval. cargo-allow treats those
as PR posture changes.

## Failing Weakening Signals

Each of these changes produces a `fail` row in `diff.policy_changes`.
A single edit can produce several rows. Check them all, then use the
[net posture](pr-posture.md#net-posture) to decide what to review next.

- `scope_broadened`: exact paths or narrow globs become broader source-tree
  scopes.
- `selector_precision_decreased`: structural selector fields such as
  `container`, `callee`, `macro_name`, `lint`, `symbol`, or snippet identity are
  removed.
- `occurrence_limit_loosened`: a capped baseline allows more occurrences or
  becomes unlimited.
- `evidence_removed` when a typed reference is removed, even if another
  typed reference remains.
- `link_removed` when a local file link is removed.
- `created_removed` when the creation date is removed.
- `owner_removed` or `owner_unassigned`: concrete ownership is removed.
- `reason_removed`: rationale is removed.
- `classification_removed`: classification is removed.
- `baseline_debt_added` when a new entry carries generated baseline debt.
- `baseline_debt_introduced` when a retained entry changes from another
  classification to `baseline_debt`.
- `requirement_loosened`: policy requirements such as owner, reason,
  classification, lifecycle enforcement, or
  `requirements.unsafe.verified_evidence_required` are relaxed.
- `workspace_ignored_added`: source-tree inventory scopes are hidden from the
  scan.

## Review-Required Changes

The following changes usually produce a `review` row.

- `scope_changed`: the retained exception is retargeted to a different exact
  source-tree surface.
- `selector_changed`: equal-precision structural selector identity changes.
- `owner_changed`, `reason_changed`, or `classification_changed`.
- `created_changed`.
- `expiry_extended`: `expires` is pushed out or removed.
- `review_after_extended`: review is pushed out or removed.
- weak evidence or traceability changes that cannot be validated locally.
- generated scope changes.

## Improvement Signals

These changes usually improve posture:

- stale allow removed.
- source finding removed.
- source-tree scope narrowed.
- selector precision increased.
- occurrence limit tightened.
- expiry or review date shortened.
- typed evidence added.
- concrete owner, reason, classification, or lifecycle added.
- ignored inventory scope removed.
- `baseline_debt_normalized` when an existing `baseline_debt` entry
  changes to a different, nonempty classification.

For that last case, inspect the retained entry and the review behind it.
The tool compares the two classification values. It cannot verify that
someone actually reviewed the exception. A simultaneous weakening such
as removing the owner still produces its own failure.

## Evidence and link changes

For each retained entry, `diff` groups additions to `evidence` into one
`evidence_added` row. It groups additions to `links` separately in a
`link_added` row. Each list also has its own removal row when values
are removed. Use the first matching rule for each row.

| Values in one row | Severity |
| --- | --- |
| Add any broken local reference | `fail` |
| Add any weak value, even alongside a typed reference | `review` |
| Add only valid typed references | `improvement` |
| Remove any typed evidence or any local file link | `fail` |
| Remove only weak values and leave a typed value in the same list | `improvement` |
| Any other removal | `review` |

A free-form string, unknown prefix or empty target is weak. Adding both
`test:parser` and `manual review` produces one `review` row. Removing one
of two weak references also requires review when no typed value remains.
Removing a nonlocal typed link requires review. Removing a local file
link such as `doc:docs/parser.md` fails.

Read the added and removed values separately. Replacing a local evidence
path can produce both an improvement and a failure. Verify the new target
and review the loss of the old reference.

## Why Selector Precision Matters

Line and column are hints only. Durable receipts should match source exceptions
by structural identity where possible:

```text
kind + path + AST kind + container + callee/macro/lint/symbol + snippet identity
```

Removing structural fields makes a receipt easier to match accidentally, so
cargo-allow reports precision loss separately from ordinary text edits.

## Evidence Boundary

cargo-allow validates local evidence references it can see, such as `doc:`,
`spec:`, `adr:`, `ripr:`, `unsafe-review:`, and `coverage:` paths. It does not
run tests, ripr, unsafe-review, coverage tools, GitHub APIs, or network checks.
The optional `[requirements.unsafe] verified_evidence_required = true` setting
requires at least one such local-file reference for unsafe entries;
traceability-only references remain supplementary and unresolved.

## Related Docs

- [PR posture](pr-posture.md)
- [Source exception ledger](source-exception-ledger.md)
- [Claim boundaries](claim-boundaries.md)
- [JSON schemas](schemas/README.md)
