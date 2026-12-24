---
id: CARGO-ALLOW-DECISION-0001
status: proposed
decided_by:
decided_at:
gate: 3884
implements: 3885
evidence: "docs/audits/default-sensor-burden-2026-09.md (#3883; receipt identity cargo-allow.default-sensor-burden-audit.v1; replay: bash scripts/audit-default-sensor-burden.sh)"
supersedes:
superseded_by:
---

# DECISION-0001 — Smaller default profile proposed for 0.3

## Maintainer choice for 0.2.x

“Keep the current defaults for 0.2.x” is the maintainer's decision for
[#3884 on 24 December 2026](https://github.com/EffortlessMetrics/cargo-allow/issues/3884#issuecomment-8039808381).
The [capability catalogue](../../crates/cargo-allow/src/capabilities.rs)
lists every built-in family. Keep its selection and the existing blocking
rules for every supported family, including in tests. An unaccounted
finding in a blocking lane can fail `no-new`.

| Built-in group | 0.2.x behavior |
| --- | --- |
| 24 Rust syntax families | Keep panic, unsafe and lint checks in all selected Rust code. Test assertions count. |
| 13 file-presence families | Keep all tracked-file checks, including documentation, configuration, manifests, fixtures, editor files and unclassified paths. Preserve custom and generated-file precedence. A path alone establishes no content risk. |
| 3 compatibility adapters and 3 policy-derived families | Keep existing activation conditions. A default scan does not activate every adapter. |
| Experimental Changie sensor and 5 exclusions | Keep explicit opt-in and all exclusions. Do not infer type, macro, runtime or test-adequacy evidence. |

The same rules apply to a new library, an existing project and this
repository. Existing ledgers need no conversion or version marker.
Complete file governance remains the default. A kind filter narrows one
invocation. Explicit advisory and shadow lanes retain their current effect.
See [the first-check example](../getting-started.md#what-the-default-check-counts)
for what this costs. The fixtures are synthetic. No external adoption
or low-friction setup claim follows from them.

## Proposal for 0.3

The smaller profile below is deferred. It remains a **proposal** until
the maintainer ratifies a new default and its migration rules. It grants
no implementation authority for [#3885](https://github.com/EffortlessMetrics/cargo-allow/issues/3885).

The proposal assigns one default posture per
finding family from the gate's `BlockingDefault` / `AdvisoryDefault` /
`InventoryOnly` set. All 24 Rust content-risk families (panic, unsafe,
lint-exception) stay `BlockingDefault`, with exactly the same posture in
production code, `cfg(test)`, test functions, integration tests and
test-named paths — no global test exemption and no cfg, macro-expansion or
path-heuristic discriminator, preserving the source-syntax-only scan
boundary. The ordinary tracked-file presence families `editor_extension`,
`package_metadata`, `test_fixture`, `documentation` and `configuration`
become `AdvisoryDefault` — findings stay visible, but generic presence alone
no longer enters ordinary no-new debt. `unknown_non_rust` becomes
`InventoryOnly` — visible unclassified inventory with no content semantics
claimed. The remaining blocking-presence families (`ci_declarative`,
`release_script`, `shell_script`, `python_tool`, `javascript_tool`,
`ambiguous_file_family`, `generated_code`) stay `BlockingDefault` so no
presence family becomes an implicit bypass. Across the 43 families,
[#3884](https://github.com/EffortlessMetrics/cargo-allow/issues/3884)
proposed 37 `BlockingDefault`, 5 `AdvisoryDefault` and 1 `InventoryOnly`.

## Deciding criteria

- Reduce first-run work for ordinary files. Under the 0.2 default the
  three-file fixture has three findings. The starter policy covers its own
  path and leaves two new findings.
- Measure file registration separately. Six of the ten generated rows on
  the eight-file fixture record file presence, including two policies.
- Rust content-risk findings keep an obvious fix-or-receipt decision at
  exact path/line, and no broad catch-all entry is introduced (measured:
  `propose` generated zero glob rows).
- Test-code assertions stay blocking everywhere for now: a different test
  posture requires its own explicit correction and an implemented
  discriminator, not a silent carve-out.
- Advisory and inventory postures keep findings visible; nothing is
  suppressed to make CI pass, and no posture asserts content safety.

## Expected consequences of the proposal

The smaller default could reduce the number of file receipts. It would
still report the test assertion in the small library. That finding alone
can keep the first check red. A passing first run is not a design assumption.

The five proposed advisory families are coarse.
`package_metadata` includes lockfiles and `configuration` includes `.env`,
`.npmrc`, `.gitattributes` and ordinary JSON/TOML — so a harmful file whose
only signal is its family would not block until a content rule exists;
this record does not reinterpret those classifiers or call those files
harmless.

A future implementation would need a migration path for existing ledgers
and a way to preserve full file governance. The historical measurements
on one loaded Windows host provide no performance budget.

## What would change the call

- A measured clean-subject first run still manufacturing baseline-debt rows
  for ordinary files after [#3885](https://github.com/EffortlessMetrics/cargo-allow/issues/3885)
  implements the advisory surface.
- Observed content risk that surfaces only through one of the five advisory
  presence families (family-as-bypass evidence) — that family returns to
  `BlockingDefault` or gains a content rule.
- A working, reviewed test-context discriminator shipped in the scanner —
  reopens the "same posture everywhere" choice for `rust.panic.assert`,
  `rust.panic.assert_eq` and `rust.panic.assert_ne` inside test code.
- Classifier precedence changes that move files between families (for
  example fixture/documentation path precedence versus extension
  classification), invalidating the per-family package.
- New catalogue families: the closed posture package must be extended by an
  explicit correction to this record (or its superseding ADR), never
  silently.

## Evidence consumed

- [`docs/audits/default-sensor-burden-2026-09.md`](../audits/default-sensor-burden-2026-09.md)
  ([#3883](https://github.com/EffortlessMetrics/cargo-allow/issues/3883)),
  receipt identity `cargo-allow.default-sensor-burden-audit.v1`, replay
  `bash scripts/audit-default-sensor-burden.sh`; harness source subject
  commit `e8347ef57bb0e542711f89bdda4c502bd77d9b05`, tree
  `96c25dded2854cc557660bcd21a6986df45f044b`, tool identity source-built
  `cargo-allow 0.2.0` from that subject.
- [#3884](https://github.com/EffortlessMetrics/cargo-allow/issues/3884) —
  proposed per-family rules and their limits.
- [#3885](https://github.com/EffortlessMetrics/cargo-allow/issues/3885) —
  the named implementation consumer of this record once ratified.
