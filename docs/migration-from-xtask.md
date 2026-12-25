# Migration From xtask

Many source repositories already enforce source exceptions through bespoke xtasks.
cargo-allow should replace those lanes gradually, with side-by-side evidence.

## Migration Principles

- Do not remove an xtask until cargo-allow reports equivalent or better
  findings.
- Do not suppress findings just to reach parity.
- Preserve existing IDs, owners, reasons, evidence, and review history when
  practical.
- Document every known delta.
- Start with the lowest-parser-risk lane.

The recommended first lane is non-Rust file policy because it does not depend on
deep Rust syntax identity.

## Side-By-Side Flow

Run the existing check:

```bash
cargo xtask check-file-policy
```

Run cargo-allow in the closest compatible mode:

```bash
cargo-allow check --compat --kind non-rust
```

For a shiplog-style `policy/non-rust-allowlist.toml`, compat mode expands the
legacy glob/path entries against the current scanned non-Rust findings and
creates exact in-memory cargo-allow entries for the check. This avoids treating
overlapping legacy globs as cargo-allow selector ambiguity during the
side-by-side proof run.

Broad legacy `glob` entries must still carry a non-empty
`broad_glob_reason`. cargo-allow rejects missing or whitespace-only scope
justifications instead of treating a broad glob as a fully reviewed exception.
Existing legacy `evidence` or `covered_by` fields are preserved in migrated
non-Rust entries. Entries without legacy evidence use `legacy-policy:<id>` as
typed traceability evidence so generated receipts still point back to the
source policy without inventing proof.

Then classify deltas:

- same finding.
- cargo-allow stricter and correct.
- cargo-allow weaker and needs implementation work.
- xtask stale or intentionally different.

Only replace the xtask when the remaining deltas are documented and acceptable.

Compat mode is a bridge, not the final policy shape. It provides side-by-side
proof for current compatibility lanes, but the canonical replacement should
still be a deliberate migration to `policy/allow.toml`.

References to "shiplog-style" describe a legacy policy file shape that
cargo-allow can read. They are not a standing instruction to leave this
repository or open replacement PRs in shiplog; target-repo dogfood should be
selected explicitly.

Generated-file compat is also available for shiplog-style
`policy/generated-allowlist.toml`:

```bash
cargo-allow check --compat --kind generated
```

That mode reads generated file findings from `.gitattributes` entries marked
`linguist-generated=true` and compares them against exact paths in
`policy/generated-allowlist.toml`, preserving both missing-policy and stale
policy drift.
Existing legacy `evidence` or `covered_by` fields are preserved alongside
`legacy-policy:<id>` traceability and generated-file facts such as `generator:`
and `cargo:` regenerate commands.

Executable-bit compat is available for shiplog-style
`policy/executable-allowlist.toml`:

```bash
cargo-allow check --compat --kind executable
```

That mode reads current executable-file findings from `git ls-files --stage`
entries with tree mode `100755` and compares them against exact paths in
`policy/executable-allowlist.toml`. In canonical output, these entries are
represented as `policy_exception.executable_file` because executable bits are a
file-policy exception surface rather than Rust syntax.
Existing legacy `evidence` or `covered_by` fields are preserved alongside
`legacy-policy:<id>` traceability and source-tree facts such as the script
interpreter.

Workflow compat is available for shiplog-style `policy/workflow-allowlist.toml`:

```bash
cargo-allow check --compat --kind workflow
```

That mode reads current workflow findings from `.github/workflows/*.yml` and
`.github/workflows/*.yaml`, extracts `uses:` action references, and compares
both the workflow files and external-action references against
`policy/workflow-allowlist.toml`. In canonical output, these entries are
represented as `policy_exception.github_workflow` and
`policy_exception.workflow_external_action`.
Existing legacy `evidence` or `covered_by` fields are preserved alongside
`legacy-policy:workflow:<path>` traceability and workflow facts such as
permissions, secrets, duplicate-lane notes, and external action references.

Dependency-surface compat is available for shiplog-style
`policy/dependency-surface-allowlist.toml`:

```bash
cargo-allow check --compat --kind dependency-surface
```

That mode preserves the legacy checker's boundary: it verifies that configured
dependency-surface patterns still match scanned source-tree inventory files,
then reports those matched surfaces as `policy_exception.dependency_surface`.
It does not yet perform full unlisted-manifest discovery across every
dependency manifest or lockfile in the scanned source tree.
Existing legacy `evidence` or `covered_by` fields are preserved alongside
`legacy-policy:<id>` traceability and dependency-surface facts such as surface
type and baseline dependency count.

Process-policy compat is available for shiplog-style
`policy/process-allowlist.toml`:

```bash
cargo-allow check --compat --kind process
```

That mode preserves the legacy checker's boundary: it validates retained
process policy entries and reports them as matched
`policy_exception.process_spawn` entries. It does not scan Rust, shell,
workflow, or script source for process-spawn discovery and does not validate
runtime process behavior.

Migration records `legacy-policy:<id>` as typed traceability evidence for each
process policy entry, preserves existing `evidence` or `covered_by` fields, and
keeps legacy facts such as `binary:`, `argv_shape:`, `network_reach:`, and
`called_by:` as weak evidence references until the entry is reviewed and linked
to stronger proof.

Network-policy compat is available for shiplog-style
`policy/network-allowlist.toml`:

```bash
cargo-allow check --compat --kind network
```

That mode preserves the legacy checker's boundary: it validates retained
network policy entries and reports them as matched
`policy_exception.network_destination` entries. It does not scan source code,
workflow logs, or runtime traffic for outbound network discovery.

Migration records `legacy-policy:<id>` as typed traceability evidence for each
network policy entry, preserves existing `evidence` or `covered_by` fields, and
keeps legacy facts such as `destination:`, `lane:`, `auth_required:`, and
`auth_secret:` as weak evidence references until the entry is reviewed and
linked to stronger proof.

No-panic allowlist migration is available for legacy
`policy/no-panic-allowlist.toml` files:

```bash
cargo-allow check --compat --kind no-panic-allowlist
cargo-allow migrate --from policy/no-panic-allowlist.toml --out target/no-panic.allow.toml
```

Compat maps retained panic-family entries to canonical `panic` receipts.
Legacy `explanation` fields become `reason`, `selector.kind` becomes
`selector.ast_kind`, existing `evidence` or `covered_by` fields are preserved,
and `last_seen` line/column values remain hints only. It does not run Cargo,
rustc, Clippy, macro expansion, type analysis, control flow, or data flow.

No-panic baseline migration is available for shiplog-style
`policy/no-panic-baseline.toml`:

```bash
cargo-allow check --compat --kind panic
cargo-allow migrate --from policy/no-panic-baseline.toml --out target/no-panic-baseline.allow.toml
```

Compat check loads the generated baseline and compares it with current
source-syntax panic-family findings. The scanner surface may be broader than a
legacy xtask; extra findings should be treated as scanner-boundary or migration
scope deltas, not suppressed by broadening the baseline.

Migration converts generated baseline records into temporary
`classification = "baseline_debt"` entries with `occurrence_limit` set from the
legacy `count` field. The occurrence limit is important: a counted baseline
entry must not approve unlimited future panic-family findings.

Legacy baseline lifecycle dates must already satisfy canonical policy
validation: a `baseline_debt` entry's `expires` must be within 120 days of its
`created` date. Migration runs that validation before writing, so a legacy
baseline with an over-long span aborts through both `migrate --from` and
`--repo-policy` with `E0003_INVALID_POLICY ... baseline_debt expires must be
within 120 days` and no output is written. The recovery is in the legacy file:
edit the entry's `created`/`expires` dates to a span of 120 days or less, then
re-run the migration.

Clippy exception compat is available for legacy
`policy/clippy-exceptions.toml` files:

```bash
cargo-allow check --compat --kind lint-exception
cargo-allow migrate --from policy/clippy-exceptions.toml --out target/clippy.allow.toml
```

Compat maps retained lint suppression entries to canonical
`lint_exception` receipts and compares them with current source-syntax lint
attribute findings. It does not run Clippy, rustc, Cargo metadata, macro
expansion, or type analysis, so findings are limited to visible source
attributes such as `#[allow]`, `#![allow]`, `#[expect]`, and `#![expect]`.
Only `path` and `lint` are required in the legacy entry; missing owner,
reason, classification, or lifecycle metadata is migrated as temporary
`baseline_debt` requiring human review. Existing legacy `evidence` or
`covered_by` fields are preserved. Entries without legacy evidence use
`legacy-policy:<id>` as recognized traceability evidence rather than inventing
an unrecognized lint evidence prefix.

Unsafe allowlist compat is available for legacy `policy/unsafe-allowlist.toml`
files:

```bash
cargo-allow check --compat --kind unsafe
cargo-allow migrate --from policy/unsafe-allowlist.toml --out target/unsafe.allow.toml
```

Compat maps retained unsafe entries to canonical `unsafe` receipts and compares
them with current source-syntax unsafe findings. It does not run rustc, build
scripts, proc macros, or unsafe-review. Legacy owner, reason, and
classification metadata are preserved as written: an entry that already
carries `classification = "reviewed_unsafe_boundary"` keeps that classification
after migration. Only missing evidence falls back — the migrated receipt gains
`legacy-policy:<id>` traceability plus a `TODO: add unsafe-review or
boundary-test evidence` placeholder. That TODO stays weak evidence, so the
summary counts it under `weak_evidence_references` and the unsafe
weak-evidence worklist queue still routes the entry for human review; the
entry itself is not demoted to `baseline_debt`.

## Canonical Policy Flow

The target state is:

```bash
cargo-allow migrate --repo-policy policy/ --out policy/allow.toml
cargo-allow check --mode no-new
```

Expect the first gate run to stay red. The migrated ledger receipts the legacy
exceptions, but the legacy `policy/*.toml` files themselves are still tracked
source files, and so are the repo's manifests, workflows, scripts, and
`.gitattributes`. `check --mode no-new` therefore typically reports new
non-Rust findings for those paths immediately after migration; the companion
kinds carried by migrated entries do not cover those plain non-Rust findings.
Route the residue and retire the legacy files before treating the flow as
green:

```bash
cargo-allow worklist --status new --format json
```

`closeout.legacy_retirement` in the migration summary lists which legacy
sources are still `blocked` and why. To compare a second migration, use a
fresh `--out` path and inspect the diff against `policy/allow.toml`. Once the
legacy files are removed and the remaining infrastructure findings are
receipted on their own merits, the same `check --mode no-new` passes.

`--repo-policy` combines the supported legacy files in a policy directory into
one canonical cargo-allow policy. It currently includes the shiplog-style
non-Rust, generated, no-panic allowlist, no-panic baseline, Clippy exception,
unsafe allowlist, executable, workflow, dependency-surface, process, and
network allowlists.

### Check overlapping non-Rust file rules

Choose how to handle files that may appear after the migration.

- `--repo-policy` expands the legacy non-Rust rules against the current
  inventory. It writes an exact entry for each covered finding, with a
  generated ID such as `non-rust-rule-0--0001`. A rule that covers no
  current finding can disappear from this output. If `docs/guide.md` is
  the only file under `docs/**`, a later `docs/new.md` can still be new.
- `--from` keeps the paths, globs and IDs in a single non-Rust allowlist.
  On the source candidate, `docs/guide.md` and `docs/**` can then tie
  for the same file even when the compatibility check passed.

Check the new ledger before switching gates. From the repository root,
use a fresh output path and inspect the JSON report.

```bash
cargo-allow migrate --from policy/non-rust-allowlist.toml --out target/non-rust.allow.toml
cargo-allow check --config target/non-rust.allow.toml --kind non-rust --mode no-new --format json
```

If the check exits 1 with `ambiguous`, look up both `candidate_ids`
in the output ledger. Review their owners, reasons and evidence. Narrow
the overlapping scope in a separate candidate and rerun the check.
Keep the original rules and the old gate until you have checked the
current files and agreed how to handle future files. Reordering entries
does not break a tie.

The migration writer:

- keeps source IDs for direct imports and assigns distinct IDs to expanded entries.
- preserves owners, reasons, classifications, evidence, and links.
- validates the combined canonical policy before writing.
- lets canonical `cargo-allow check` collect the current generated,
  executable, workflow, dependency-surface, process, and network companion
  findings needed by migrated policy entries, without re-entering `--compat`
  mode.
- stops if the output already exists unless you request an update or replacement.
- writes stable formatting.

On the source candidate, `--update` appends a validated batch to an in-tree
canonical ledger with matching settings. Duplicate IDs stop the update.
`--force` replaces the whole ledger after saving a sibling backup (for example,
`allow.toml.bak`). An existing backup stops replacement. Keep the backup until
you have reviewed the result.

On published `0.1.11`, choose a **fresh `--out` path** and omit both
`--force` and `--update`. On that version, `--force` can overwrite an
existing `allow.toml.bak` and `--update` can replace the whole ledger,
dropping unrelated entries. Compare the new file with the original before
adopting it.

`--summary-format json --summary-output <path>` writes a
`cargo-allow.migrate.v1` receipt for the conversion. The summary records the
input mode, output path, source-tree inventory context when repo-policy
migration collected one, allow-entry counts, baseline-debt counts, unsafe-entry
counts, lint-exception counts, evidence-bearing entry counts, total evidence
reference counts, weak-evidence reference counts when present, and the same
migration notes shown by the human summary. When migrated policy contains
`baseline_debt`, the summary routes follow-up work through
`cargo-allow worklist --item-kind baseline_debt --format json`. The `count`
beside each routed queue is a classification count of migrated entries, not
the number of items the routed command returns: the worklist lists an entry
only while its selector matches a current finding. When a sibling retained
entry already claims that finding, or the entry's selector no longer matches
the current tree, the routed command can return zero items while the count is
nonzero. Treat a zero-item queue as a prompt to close the entry in the ledger
(`cargo-allow list --classification baseline_debt --format json`, then
`cargo-allow explain <id>`), not as proof the debt is resolved. The closeout
commands read the canonical policy: run them after installing
`policy/allow.toml`, or pass `--config <migrated output>`. When migrated
policy contains broken local evidence links or weak evidence references, the
summary also routes repair work to the corresponding
`cargo-allow worklist --item-kind ... --format json` queue. Unsafe-specific
evidence gaps include an additional `--kind unsafe` route so reviewers and
agents can focus on retained unsafe exceptions first. The canonical policy
output remains TOML.

After reviewing the migration summary, run the closeout queues that match the
reported debt before removing the legacy gate:

```bash
cargo-allow worklist --item-kind baseline_debt --format json
cargo-allow worklist --item-kind broken_evidence_link --format json
cargo-allow worklist --item-kind weak_evidence_reference --format json
cargo-allow worklist --kind unsafe --item-kind broken_evidence_link --format json
cargo-allow worklist --kind unsafe --item-kind weak_evidence_reference --format json
```

Broken evidence means a local `doc:`, `spec:`, `adr:`, `ripr:`,
`unsafe-review:`, or `coverage:` reference no longer resolves in the source
tree. Weak evidence means the migrated policy retained an unstructured string,
unknown prefix, or empty typed target. `baseline_debt` remains generated
migration debt until a reviewer replaces it with real owner, reason,
classification, lifecycle, selector, and evidence.

Migration is still a bridge. The combined policy carries retained legacy
receipts forward; it does not prove that stale legacy entries are removable and
does not add source discovery beyond the compatibility lanes already listed.
Process and network companion findings still come from retained policy entries,
not source-code or runtime discovery.

## Legacy Inputs

Repo-policy directory migration currently accepts these legacy files:

- `policy/non-rust-allowlist.toml`
- `policy/generated-allowlist.toml`
- `policy/no-panic-allowlist.toml`
- `policy/no-panic-baseline.toml`
- `policy/clippy-exceptions.toml`
- `policy/unsafe-allowlist.toml`
- `policy/executable-allowlist.toml`
- `policy/workflow-allowlist.toml`
- `policy/dependency-surface-allowlist.toml`
- `policy/process-allowlist.toml`
- `policy/network-allowlist.toml`

Adapters should normalize legacy fields into canonical allow entries instead of
carrying old schemas forward indefinitely.

## Replacement Order

Recommended order:

1. Non-Rust file policy.
2. Panic-family policy.
3. Lint suppression policy.
4. Unsafe policy.

Unsafe comes later because its evidence requirements are stronger and should
link to unsafe-review or equivalent boundary-review artifacts.

## Bespoke xtask/ripr Ledger Migration

Use the source candidate for this walkthrough. Published `0.1.11` does
not support the `xtask-ripr` dialect.

Some repositories enforce source exceptions through bespoke xtask gates that
store semantic selectors in flat fields (`selector`, `container`, `callee`,
`receiver`). cargo-allow imports these ledgers when the file declares
`dialect = "xtask-ripr"`.

Example legacy input (`policy/no-panic-ledger.toml`):

```toml
schema_version = 1
dialect = "xtask-ripr"

[[entries]]
id = "unwrap-after-validate"
kind = "panic"
family = "unwrap"
path = "src/lib.rs"
owner = "parser"
reason = "Pins unwrap on optional after validation."
classification = "reviewed_panic_exception"
evidence = ["test:unwrap_after_validate"]
created = "2026-06-18"
review_after = "2026-12-18"
selector = "method_call"
container = "load"
callee = "unwrap"
receiver = "optional_value"
```

This selector describes a call on the **local variable** `optional_value`.
For example, suppose the tracked `src/lib.rs` begins with this legacy code.

```rust
pub fn load(input: Option<i32>) -> i32 {
    let optional_value = input.filter(|value| *value >= 0);
    if optional_value.is_none() {
        return 0;
    }
    optional_value.unwrap()
}
```

If the call is directly on the first parameter of this free function, the
receiver fingerprint is `param:0`, even if the parameter is named
`optional_value`. Inspect the actual finding before changing the selector.
The match alone cannot establish that the call is safe or the cited test
exists.

If the ledger records an earlier location, keep `last_seen` on the same
entry. Migration ignores the old `line_hint` field. For example, append
these lines to the TOML above.

```toml
[entries.last_seen]
line = 14
column = 8
```

Run this from the repository root. Use fresh paths for both files. The
candidate below is separate from the how-to guide's `bespoke-migrated.toml`.

```bash
cargo-allow migrate \
  --from policy/no-panic-ledger.toml \
  --out target/cargo-allow/bespoke-candidate.toml \
  --summary-format json \
  --summary-output target/cargo-allow/bespoke-migrate-summary.json
```

`migrate --from` auto-detects `dialect = "xtask-ripr"` before legacy or
canonical dispatch. In the JSON summary, check that `input.kind` is
`"bespoke"` and that the source in `closeout.legacy_retirement.sources` has
`compat_kind` set to `"bespoke-ledger"`. If `E0007_ARTIFACT` reports an
existing output, choose a fresh pair of paths and use the new ledger path
for each `--config` below.

Check the call first, then the whole repository. Adjust `--line` to the line
of the `unwrap` in your file.

```bash
cargo-allow why \
  --config target/cargo-allow/bespoke-candidate.toml \
  --kind panic --path src/lib.rs --line 6
cargo-allow check \
  --config target/cargo-allow/bespoke-candidate.toml \
  --mode no-new
```

`why` should link the example call to `unwrap-after-validate`. A near miss
shows which selector field differs. The full check can still fail because
the tracked `policy/no-panic-ledger.toml` itself is a new non-Rust finding.

On and after December 18, 2026, this entry reports `review_due` even if
the call moved. Review the exception and its evidence. A location refresh
cannot clear a due review.

For an otherwise current match, a move of more than three lines or a change
of column on the same line normally produces an advisory `location_drift`.
In `strict` and `release` modes a `baseline_debt` entry keeps that failing
status. The message includes the change of location. Refreshing `last_seen`
cannot clear the debt.

When `why` reports a move, preview the new coordinates.

```bash
cargo-allow refresh \
  --config target/cargo-allow/bespoke-candidate.toml \
  --allow-id unwrap-after-validate --dry-run
```

After reviewing the preview, replace `--dry-run` with `--write` to update
the candidate. Both `location_drift` and `review_due` are advisory in
`no-new` mode.

Characterization fixtures live under
`tests/fixtures/migration/bespoke-ledger-*.toml`. The in-repo ripr-style
multi-family dogfood receipt
(`docs/dogfood/cargo-allow-ripr-style-adoption.md`) documents shiplog-style
batch migration; bespoke ledger import is a separate single-file path today.

### Bespoke Migration Claim Boundary

Migration preserves owner, reason, evidence, semantic selector fields,
`receiver`/`receiver_fingerprint`, and optional `last_seen` coordinates.
It does not execute legacy xtasks, scan with macro expansion or type analysis,
import bespoke ledgers through `--repo-policy` batch mode, or prove external
`ripr` repository cutover.
