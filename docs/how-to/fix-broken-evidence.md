# Fix Broken Evidence

Use this flow when an entry has no evidence, a local file is unavailable,
or a reference needs a type. A passing `check --mode no-new` can still
leave evidence to review.

## Find Broken Evidence

```bash
cargo-allow list --broken-evidence
cargo-allow worklist --broken-evidence --format json
```

If a local file is missing or outside the source tree, restore it or
correct the path. For empty evidence and weak references, check the other
two queues separately.

```bash
cargo-allow list --missing-evidence
cargo-allow worklist --missing-evidence --format json
cargo-allow list --weak-evidence
cargo-allow worklist --weak-evidence --format json
```

Match the work item's `allow_id` to the ledger. For a weak reference,
look for `evidence_reference.raw` in either `evidence` or `links`.

When `[requirements] evidence_required = true`, put at least one typed
reference such as `test:...`, `doc:...`, or `issue:...` in `evidence`.
An entry with only `links` still fails that requirement. Generated
`baseline_debt` entries remain eligible for their explicitly marked migration
placeholder evidence until they are reviewed.

## Repair

For an empty field, find the test or decision that supports the exception
before editing it. If the finding is gone, [review the stale entry](prune-stale-allows.md).

A bare GitHub URL counts as weak because `https` is an unknown evidence
prefix. For example, this repository's `allow-2925-consumed-checksum-driver`
entry preserves the issue and comment IDs and points to the implementation
and its test. Use references you have checked for your own entry.

```toml
# https://github.com/EffortlessMetrics/cargo-allow/issues/2886#issuecomment-6311577396
evidence = ["issue:2886#comment:6311577396", "pr:4649", "test:scripts/test-exact-candidate-index-checksum.py"]
```

Keep any valid references in place. A `doc:` path must resolve to a
regular file under the source root. Changing its prefix to `issue:`
would lose that local check.

## Verify the repair

Substitute your allow ID and rerun the filter that found the item.
For the example above, `explain` shows `traceability_only` and the
filtered `work_items` array should be empty.

```bash
cargo-allow explain allow-2925-consumed-checksum-driver
cargo-allow worklist --allow-id allow-2925-consumed-checksum-driver --weak-evidence --format json
cargo-allow check --mode no-new
```

## Claim Boundary

cargo-allow validates local evidence paths it can see. It does not run tests,
ripr, unsafe-review, coverage tools, GitHub APIs, or network checks.

See the [source exception ledger](../source-exception-ledger.md) for the
list of supported reference types.
