# Shiplog File-Policy Dogfood

The early comparisons below are historical. The [June refresh](https://github.com/EffortlessMetrics/cargo-allow/commit/4db71b3b)
was recorded on 2026-06-05. On 2026-08-13, [#3508](https://github.com/EffortlessMetrics/cargo-allow/pull/3508)
made the legacy reader reject `language` on all 43 non-Rust entries. The
original 496 matched and zero new findings ceased to reproduce.
[#4817](https://github.com/EffortlessMetrics/cargo-allow/issues/4817) separated
read compatibility from strict migration in [#4823](https://github.com/EffortlessMetrics/cargo-allow/pull/4823).
Use the [pinned readback](#2026-12-12-pinned-readback) for current behavior.
Treat the remaining xtask and migration tables as observations at the time
of each comparison.

## Target

Repository:

```text
H:\Code\Rust\shiplog
```

Existing non-Rust gate:

```bash
cargo xtask check-file-policy --mode blocking-allowlist
```

Existing generated-file gate:

```bash
cargo xtask check-generated --mode blocking-allowlist
```

Existing executable-bit gate:

```bash
cargo xtask check-executable-files --mode blocking-allowlist
```

Existing workflow gate:

```bash
cargo xtask check-workflows --mode blocking-allowlist
```

Existing dependency-surface gate:

```bash
cargo xtask check-dependency-surfaces --mode blocking-allowlist
```

Existing process-policy gate:

```bash
cargo xtask check-process-policy --mode blocking-allowlist
```

Existing network-policy gate:

```bash
cargo xtask check-network-policy --mode blocking-allowlist
```

Existing no-panic baseline gate:

```bash
cargo xtask check-no-panic-family --mode blocking-allowlist
```

Legacy policies:

```text
policy/non-rust-allowlist.toml
policy/generated-allowlist.toml
policy/no-panic-baseline.toml
policy/executable-allowlist.toml
policy/workflow-allowlist.toml
policy/dependency-surface-allowlist.toml
policy/process-allowlist.toml
policy/network-allowlist.toml
```

## Non-Rust Result

The existing xtask gate passed:

```text
check-file-policy: no findings.
```

cargo-allow compat mode also passed over the cargo-allow scanned non-Rust
surface:

```bash
cargo-allow check --compat --kind non-rust --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 496
matched: 496
new: 0
```

Inventory breakdown:

```text
ci_declarative:     18
configuration:      79
documentation:     163
release_script:     10
shell_script:         2
test_fixture:       140
unknown_non_rust:    84
```

## Generated Result

The existing generated-file xtask gate passed:

```text
check-generated: no findings.
```

cargo-allow generated compat mode also passed:

```bash
cargo-allow check --compat --kind generated --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 1
matched: 1
new: 0
```

The generated file was:

```text
policy/no-panic-baseline.toml
```

## Executable Result

The existing executable-bit xtask gate passed:

```text
check-executable-files: no findings.
```

cargo-allow executable compat mode also passed:

```bash
cargo-allow check --compat --kind executable --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 8
matched: 8
new: 0
```

Executable compat reads current findings from `git ls-files --stage` tree mode
`100755` and renders legacy entries as
`policy_exception.executable_file` canonical policy entries.

## Workflow Result

The existing workflow xtask gate passed:

```text
check-workflows: no findings.
```

cargo-allow workflow compat mode also passed:

```bash
cargo-allow check --compat --kind workflow --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 84
matched: 84
new: 0
```

Workflow compat reads current workflow files from `.github/workflows/*.yml` and
`.github/workflows/*.yaml`, extracts `uses:` action references, and renders
legacy entries as `policy_exception.github_workflow` and
`policy_exception.workflow_external_action` canonical policy entries.

## Dependency-Surface Result

The existing dependency-surface xtask gate passed:

```text
check-dependency-surfaces: no findings.
```

cargo-allow dependency-surface compat mode also passed:

```bash
cargo-allow check --compat --kind dependency-surface --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 7
matched: 7
new: 0
```

Dependency-surface compat preserves the existing xtask boundary: configured
policy patterns must still match tracked files. It renders matched surfaces as
`policy_exception.dependency_surface` canonical policy entries.

## Process-Policy Result

The existing process-policy xtask gate passed:

```text
check-process-policy: no findings.
```

cargo-allow process compat mode also passed:

```bash
cargo-allow check --compat --kind process --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 9
matched: 9
new: 0
```

Process compat preserves the existing xtask boundary: retained process-policy
entries must have the required legacy fields and are rendered as
`policy_exception.process_spawn` canonical policy entries. It synthesizes
current findings from the retained entries for side-by-side receipt validation;
it does not discover process spawns from source or runtime behavior.

## Network-Policy Result

The existing network-policy xtask gate passed:

```text
check-network-policy: no findings.
```

cargo-allow network compat mode also passed:

```bash
cargo-allow check --compat --kind network --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 10
matched: 10
new: 0
```

Network compat preserves the existing xtask boundary: retained network-policy
entries must have the required legacy fields and are rendered as
`policy_exception.network_destination` canonical policy entries. It synthesizes
current findings from the retained entries for side-by-side receipt validation;
it does not discover outbound calls from source code, workflow logs, or runtime
traffic.

## Canonical Migration Result

cargo-allow can combine the supported shiplog-style file-policy ledgers into one
canonical policy:

```bash
cargo-allow migrate --repo-policy policy/ --out policy/allow.toml
```

Observed migration proof used a target output file rather than overwriting
shiplog's live policy:

```text
allow entries written: 1144
occurrence limits written: 529
```

The migrated policy passed the canonical non-Rust check:

```bash
cargo-allow check --config <migrated-policy> --kind non-rust --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 496
matched: 496
new: 0
stale: 0
ambiguous: 0
```

The migration writer expands non-Rust legacy globs against the current inventory
so the canonical policy does not inherit overlapping-glob ambiguity. The
companion retained-entry ledgers are preserved as `policy_exception.*` entries.

The migrated policy also passed normal canonical checks for the companion file
policy lanes, without `--compat`:

```bash
cargo-allow check --config <migrated-policy> --kind generated --mode no-new
cargo-allow check --config <migrated-policy> --kind executable --mode no-new
cargo-allow check --config <migrated-policy> --kind workflow --mode no-new
cargo-allow check --config <migrated-policy> --kind dependency-surface --mode no-new
cargo-allow check --config <migrated-policy> --kind process --mode no-new
cargo-allow check --config <migrated-policy> --kind network --mode no-new
```

Observed canonical companion results:

```text
generated:           1 scanned, 1 matched, 0 new, 0 stale, 0 ambiguous
executable:          8 scanned, 8 matched, 0 new, 0 stale, 0 ambiguous
workflow:           84 scanned, 84 matched, 0 new, 0 stale, 0 ambiguous
dependency-surface:  7 scanned, 7 matched, 0 new, 0 stale, 0 ambiguous
process:             9 scanned, 9 matched, 0 new, 0 stale, 0 ambiguous
network:            10 scanned, 10 matched, 0 new, 0 stale, 0 ambiguous
```

This keeps `--compat` as the migration and side-by-side validation bridge, while
making the migrated canonical policy checkable for the same retained companion
surfaces.

## 2026-06-04 Non-Rust Closeout Refresh

A fresh non-Rust-only migration closeout was run against the current local
shiplog checkout:

```text
branch: xtask/promotion-body-post-merge-inference
head: b2bf27a xtask: infer promoted swarm PRs from merge parent
status: ahead 1, behind 1, no uncommitted files
```

This refresh did not modify shiplog. The generated policy, summary, check
receipt, and worklist outputs were written under cargo-allow's local
`target/cargo-allow/dogfood/shiplog/` scratch directory.

The full policy-directory migration was not used for this refresh because the
current checkout's `policy/no-panic-allowlist.toml` shape is outside the
repo-policy migrator boundary:

```text
no-panic-allowlist missing allow entries
```

The refreshed proof therefore used a scratch policy directory containing only
shiplog's `policy/non-rust-allowlist.toml` and ran the directory migrator for
that one lane:

```bash
cargo-allow migrate \
  --root H:\Code\Rust\shiplog \
  --repo-policy <scratch-policy-non-rust> \
  --out <scratch-non-rust-allow.toml> \
  --summary-format json \
  --summary-output <scratch-migrate-summary.json> \
  --force
```

Observed migration summary:

```text
allow_entries:         500
baseline_debt:          0
entries_with_evidence: 500
evidence_entries:      500
entries_with_links:    500
link_entries:          500
follow_up_queues:      none
evidence_repair_queues: none
```

The migrated policy passed the current non-Rust no-new check:

```bash
cargo-allow check \
  --root H:\Code\Rust\shiplog \
  --config <scratch-non-rust-allow.toml> \
  --kind non-rust \
  --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 500
files scanned:    799
matched:          500
new:                0
stale:              0
ambiguous:          0
baseline_debt:      0
```

Closeout worklist queues were then inspected:

```bash
cargo-allow worklist \
  --root H:\Code\Rust\shiplog \
  --config <scratch-non-rust-allow.toml> \
  --kind non-rust \
  --item-kind baseline_debt \
  --format json

cargo-allow worklist \
  --root H:\Code\Rust\shiplog \
  --config <scratch-non-rust-allow.toml> \
  --kind non-rust \
  --item-kind broken_evidence_link \
  --format json

cargo-allow worklist \
  --root H:\Code\Rust\shiplog \
  --config <scratch-non-rust-allow.toml> \
  --kind non-rust \
  --item-kind weak_evidence_reference \
  --format json
```

Observed worklist result:

```text
baseline_debt items:          0
broken_evidence_link items:   0
weak_evidence_reference items: 0
```

For contrast, a direct single-file migration from
`policy/non-rust-allowlist.toml` preserved legacy glob scope and produced no new
findings, but it left `30` ambiguous and `11` stale outcomes in the current
checkout. The one-lane directory migration is the useful replacement proof
because it expands legacy non-Rust globs into exact current-file receipts and
removes the ambiguity/staleness class without weakening policy.

## 2026-06-05 Non-Rust Closeout Refresh

The one-lane non-Rust migration closeout was rerun against the current local
shiplog checkout:

```text
branch: codex/share-explain-help-safety-handoff-20260605
head: a435144f cli: teach runs diff comparison handoff in help
status: branch tracks swarm/main; unrelated local changes were present in
  apps/shiplog/src/main.rs
  apps/shiplog/tests/cli_integration.rs
```

This refresh did not modify shiplog. The scratch legacy policy copy, migrated
policy, summary, check receipt, and worklist outputs were written under
cargo-allow's local `target/cargo-allow/dogfood/shiplog/` directory.

The refresh again used a scratch policy directory containing only shiplog's
`policy/non-rust-allowlist.toml`:

```bash
cargo-allow migrate \
  --root H:\Code\Rust\shiplog \
  --repo-policy <scratch-policy-non-rust> \
  --out <scratch-non-rust-allow.toml> \
  --summary-format json \
  --summary-output <scratch-migrate-summary.json> \
  --force
```

Observed migration summary:

```text
allow_entries:         501
baseline_debt:          0
entries_with_evidence: 501
evidence_entries:      501
entries_with_links:    501
link_entries:          501
files_scanned:         800
follow_up_queues:      none
evidence_repair_queues: none
```

The migrated policy passed the current non-Rust no-new check:

```bash
cargo-allow check \
  --root H:\Code\Rust\shiplog \
  --config <scratch-non-rust-allow.toml> \
  --kind non-rust \
  --mode no-new
```

Observed cargo-allow result:

```text
Findings scanned: 501
files scanned:    800
matched:          501
new:                0
stale:              0
ambiguous:          0
baseline_debt:      0
```

Closeout worklist queues were empty:

```text
baseline_debt items:          0
broken_evidence_link items:   0
weak_evidence_reference items: 0
```

The useful dogfood signal is unchanged: the one-lane directory migration turns
Shiplog's retained non-Rust legacy policy into exact current-file receipts, and
the migrated policy checks cleanly without introducing generated baseline debt
or evidence-repair queues. The unrelated Shiplog source changes were outside
this non-Rust migration proof.

## 2026-11-15 Non-Rust Read-Path Observation (#4817)

Shiplog's `policy/non-rust-allowlist.toml` carries `language` on 43 of 43
entries. Before #4817 the compat read path refused that file with
`E0009_UNKNOWN`. This records the read against the real checkout:

```text
repository: H:\Code\Rust\shiplog
head:       0e89da59f61564f85ecf461a1746f9980582fc4f
```

Command:

```bash
cargo-allow check --compat --kind non-rust --mode no-new --root H:\Code\Rust\shiplog
```

Observed result:

```text
status:                    passed
findings scanned:          518
files scanned:             818
matched:                    36
new:                         0
review_due:                482
stale:                       0
ambiguous:                   0
baseline_debt:               0
weak_evidence_references:  518
```

The run did not modify shiplog. `review_due` and `weak_evidence_references` are
advisory outcomes carried by the retained legacy entries; they are not new
findings and do not fail `--mode no-new`.

That run confirmed read compatibility. Its report predated the disclosure
of unmapped fields.

## 2026-12-12 pinned readback

In a disposable checkout of [Shiplog `0e89da59`](https://github.com/EffortlessMetrics/shiplog/tree/0e89da59f61564f85ecf461a1746f9980582fc4f),
run the source candidate from the checkout root without building Shiplog.

```bash
cargo-allow check --compat --kind non-rust --mode no-new --format json
cargo-allow audit --compat --kind non-rust --format json
```

Both commands returned 0. Each scanned 818 tracked files and reported 518
findings, zero new, 518 due for review and 518 weak evidence references.
Review dates explain why the matched and review-due split changes over time.
The checkout remained clean. The SHA-256 of `policy/non-rust-allowlist.toml`
was `b807d3f4ebb332c0b237bf168ce6e091c7fde073fac3f9527b8b9304f743c48e`.

Both reports named `language` once for each of the 43 affected entry IDs
under `legacy_compatibility.unmapped_fields`. They excluded field values.
This readback covers the compatibility reader. Migration still refuses to
discard unmapped fields. No Shiplog gate was replaced.

## No-Panic Baseline Migration Result

The existing no-panic xtask gate passed:

```text
check-no-panic-family: no new panic-family debt.
```

cargo-allow can migrate the generated no-panic baseline:

```bash
cargo-allow migrate --from policy/no-panic-baseline.toml --out target/no-panic.allow.toml
```

Observed migration result:

```text
allow entries written: 529
```

The migrated entries are temporary `baseline_debt` and include
`occurrence_limit` from the legacy `count` field. This preserves the no-new
baseline shape: matching more current findings than the legacy count becomes new
debt instead of silently broadening the exception.

The migrated baseline is not yet parity for cargo-allow's broader panic scanner:

```text
Findings scanned: 7176
matched: 1089
new: 6087
```

Top new-finding families:

```text
unwrap:        3596
indexing:      1332
expect:         588
string_slice:   419
panic_macro:    147
```

That gap is expected at this stage. The shiplog xtask excludes test scope and
does not govern every syntax family cargo-allow currently reports. This is a
scanner-boundary and migration-scope gap, not a reason to broaden the migrated
baseline.

## What This Proves

- cargo-allow can consume a shiplog-style
  `policy/non-rust-allowlist.toml`.
- The compatibility path can expand overlapping legacy globs to exact current
  file entries for a side-by-side no-new check.
- The pinned December check found zero new non-Rust findings with the
  legacy policy. Recheck after changes to either repository.
- cargo-allow can consume a shiplog-style `policy/generated-allowlist.toml`.
- Generated compat preserves the drift shape used by the xtask:
  `.gitattributes` provides current generated findings, while the policy file
  provides retained generated-file receipts.
- cargo-allow can consume a shiplog-style `policy/executable-allowlist.toml`.
- Executable compat preserves the drift shape used by the xtask: git tree mode
  `100755` provides current executable-file findings, while the policy file
  provides retained executable-file receipts.
- cargo-allow can consume a shiplog-style `policy/workflow-allowlist.toml`.
- Workflow compat preserves the drift shape used by the xtask: workflow files
  and `uses:` references provide current findings, while the policy file
  provides retained workflow and external-action receipts.
- cargo-allow can consume a shiplog-style
  `policy/dependency-surface-allowlist.toml`.
- Dependency-surface compat preserves the legacy xtask's pattern-exists check
  for configured dependency-surface entries.
- cargo-allow can consume a shiplog-style `policy/process-allowlist.toml`.
- Process compat preserves the legacy xtask's required-field validation shape
  and renders retained process entries as matched process-spawn policy
  exceptions.
- cargo-allow can consume a shiplog-style `policy/network-allowlist.toml`.
- Network compat preserves the legacy xtask's required-field validation shape
  and renders retained destinations as matched network-destination policy
  exceptions.
- cargo-allow can combine the supported shiplog-style policy files into one
  canonical policy file.
- The migrated canonical policy can pass the non-Rust no-new check without new,
  stale, or ambiguous non-Rust findings.
- The migrated canonical policy can pass generated, executable, workflow,
  dependency-surface, process, and network no-new checks without re-entering
  `--compat`.
- cargo-allow can migrate a generated shiplog-style no-panic baseline into
  temporary count-limited `baseline_debt` entries.

## What This Does Not Prove

- It does not prove a full all-kind check passes for shiplog; panic, unsafe,
  lint, and other source exception lanes still need their own migration proof
  before replacement.
- It does not prove no-panic parity for cargo-allow's panic scanner; scanner
  scope and family coverage still differ from shiplog's xtask.
- It does not validate macro expansion, type information, executable behavior,
  workflow permissions, dependency semantics, or external network reach.
- It does not prove full unlisted-manifest discovery; dependency-surface compat
  intentionally mirrors the existing legacy xtask boundary.
- It does not prove full process-spawn discovery; process compat intentionally
  validates retained policy entries rather than scanning source code or runtime
  behavior.
- It does not prove full outbound network discovery; network compat
  intentionally validates retained policy entries rather than scanning source
  code, workflow logs, or runtime traffic.
- It does not prove stale legacy entries are removable; compat mode expands
  current findings for side-by-side checking.

## Replacement Boundary

The next replacement PR should keep the existing xtasks until the remaining
file-policy companion ledgers either have cargo-allow equivalents or documented
out-of-scope boundaries. Executable compat validates git tree-mode inventory,
not script contents or runtime behavior. Workflow compat validates workflow-file
and `uses:` inventory, not GitHub permission semantics, secret availability, or
action trust. Process compat validates retained process policy entries, not
actual source-level or runtime process spawning. Network compat validates
retained network policy entries, not actual outbound call discovery.
