# Performance Budgets

cargo-allow's value depends on the edit → check → fix loop being fast enough
that it does not materially slow ordinary repository work. These budgets make
"fast enough" a measured, tracked quantity — not a subjective claim.

## Measurement methodology

`scripts/perf-budget-smoke.sh` measures end-to-end wall-clock elapsed time for
the critical operator-loop commands against the cargo-allow repository itself.
It runs against a debug build locally and a release build in the hosted Linux
`operator-latency` CI job.

The receipt (`target/perf-budget/operator-latency.receipt.json`) records the
tested binary digest and profile, host/toolchain, repository fixture counts,
ordered argv, per-sample elapsed milliseconds, artifact and semantic-artifact
byte sizes, artifact digests, and semantic result checks. The receipt follows
[`cargo-allow.operator-latency.v4`](schemas/operator-latency.v4.schema.json), a
supporting harness contract rather than a governed cargo-allow command
artifact. The generated command artifacts are uploaded with the receipt in
CI. Per-sample payload byte sizes, semantic-artifact byte sizes, and the
#4366 agentic-surface samples (`agent_loop` phase: the four-command repair
composite plus paired `hooks run` overhead) are recorded under the same
contract.

The hosted receipt consumer requires nonnegative integer durations for samples,
agent-loop steps and totals, and wrapped/bare hook timings, and requires
nonnegative per-sample artifact and semantic-artifact byte counts that match
the byte size of the retained uploaded files. It independently recomputes both
artifact SHA-256 digests, so a same-size substitution also refuses. Derived hook
overhead remains signed. These are targeted contract checks, not full JSON
Schema validation.

The `why_fast_path` sample queries a matched release script at line 1.
Its selector glob requires `full_fallback` evaluation, as in the historical
sample. In a disposable clone, the harness stages `scripts/perf-why-release-probe.sh`
and leaves a synthetic allowance in `policy/allow.toml` as an unstaged working-tree
edit. Neither change is in the measured `HEAD`. Setup and the timed command use
the same private home and isolated Git configuration. They retain the caller's
executable and library search paths and explicit CLI settings such as
`CARGO_ALLOW_REDACT_IDENTITY`. The receipt's repository counts describe the
source checkout.
The fixture allowance expires on 9999-12-31 and remains active on that day.
Clone and fixture setup are outside the timer. Earlier receipts measured the
live release-install allowance on a warmed checkout. Timings from the fresh
clone can differ because of filesystem cache state.

The current hosted matrix requires 22 samples: 2 cold, 4 warm, 6 targeted,
6 agent-loop, 1 cadence, 2 delta and 1 incremental rows. Its explicit cache
modes are 3 on and 1 off; the other 18 rows do not explicitly select a cache
mode. `full_check_json` adds one warm `check --mode no-new --format json`
invocation to the earlier 17 rows. It retains `artifacts/full-check.json` as
the measured report and `artifacts/full-check.receipt.json` as its separate
semantic artifact. The #4339 families add one explicit-date `cadence` row at
full-ledger scale, two committed base/head manifest+lockfile
`dependency-graph-delta compile` rows (one moved pair whose receipt must name
the committed probe package, one unchanged pair), and one one-file
incremental row measured as a comment-only edit followed by a warm
cache-on no-new check inside the agent-loop fixture.

Before recording that row as passed, the harness parses the report and receipt,
rejects duplicate keys and malformed JSON, checks the report's array lengths
and outcome counts against its summary and receipt, and checks their shared
inventory and source context. It compares the entire receipt with the preceding
Markdown `warm_check` receipt after removing only `run_id` and `started_at`.

Counts alone cannot prove that report details survived. The harness also uses
the already retained `first-audit.json` as a full-content control. Finding and
outcome objects in both reports must preserve the required fields and field
types from the existing report schema. The complete check report must then
match the audit report after excluding the command name and the audit-only
remediation roadmap; no finding/outcome fields, array order, links, messages or
scanner context are discarded for comparison. A comparable attempt adds no
further command invocation or sample row. Missing controls, malformed details, substituted content or an
exceeded ceiling produce an instrument-failure receipt. A missing field
already fails the instrument this way; the retained NonBlocking follow-up
under #4374 is that an explicit exception type in the refusal path would
improve triage, changing no measured row, ceiling or admission rule. These checks and
artifact hashing occur after the timed child exits; the sample measures command
execution and output production.

Audit and check evaluate lifecycle dates independently. The harness brackets
each of these three subprocesses with UTC-day observations and admits their
comparison only when all observations share one day. A crossed-day attempt
retains its artifacts, stdout/stderr, day observations and measurement rows in
an exclusively created `utc-rollover-attempt-N` directory beside the receipt.
Each archive records all three successful children as `observed_not_admitted`,
with their actual argv, elapsed times, hashes and byte counts. Its artifact
paths resolve from that archive's root, while argv retains the paths originally
dispatched. CI uploads both bounded attempt directories with the receipt.
The harness then retries all three controls once, replacing only their rows
and current artifacts; the successful receipt still has 22 unique sample rows.
Its limitations record the retry and that its `first_audit` timing may benefit
from warmer filesystem caches. A second crossover refuses. Command failures,
exceeded ceilings and same-day content mismatches still fail immediately;
lifecycle statuses and messages are never normalized away.

Run the local smoke with the default debug profile, or select release to match
the hosted profile:

```bash
bash scripts/perf-budget-smoke.sh
PROFILE=release bash scripts/perf-budget-smoke.sh
```

Writing the receipt requires Python 3. `PYTHON3` selects the preferred command
(default `python3`), with a Python 3 `python` fallback. Interpreter selection
precedes disposable fixture allocation, so refusal for a missing interpreter
leaves no new fixture directory behind.

For an already-built executable, `CARGO_ALLOW_BIN` skips the build. Relative
overrides resolve against the repository root before the harness enters its
fixture clone; absolute paths are also accepted.

On Unix, selection prefers an executable regular file at the literal override
and uses an executable `.exe` fallback only when that literal path is unusable.
Unusable files and directories refuse before sample dispatch. MINGW, MSYS and
Cygwin retain literal `.exe` selection for Windows-native path consumers.

```bash
PROFILE=release CARGO_ALLOW_BIN=target/release/cargo-allow bash scripts/perf-budget-smoke.sh
```

To compare builds, run the following from the repository root. Use a
fresh label for each run, for example `before` and `after`. The explicit
binary path matters if Cargo uses a custom target directory. The harness
otherwise looks in the checkout's `target/release` for a release build.

```bash
label=before
build_dir="$PWD/target/build-$label"
cargo build --locked --release -p cargo-allow --bin cargo-allow --target-dir "$build_dir" &&
  PROFILE=release CARGO_ALLOW_BIN="$build_dir/release/cargo-allow" \
  OUTPUT_DIR="$PWD/target/perf-$label" bash scripts/perf-budget-smoke.sh
```

Compare the two receipts' `binary.sha256`, `repository.commit` and
`samples` fields. Keep the measurements inside the checkout while running.
An external `OUTPUT_DIR` can pass the first audit and then fail at
`warm_check`. The check requires its report and receipt to stay inside
the selected source tree. To archive a successful run elsewhere, copy the
whole output directory so the receipt's relative artifact paths still work.

Each measured command must remain at or below the conservative 60,000 ms
catastrophic-regression ceiling. Advisory product targets below are tracked
separately and are not asserted by this harness. Per-sample payload byte
sizes are recorded in the receipt, and catastrophic payload ceilings for the
emitted machine artifacts are asserted by the harness; the advisory
agent-read target (≤ 65,536 B per machine read, ~16k tokens) is tracked
separately and is not asserted.

## Initial baseline (2026-07-18, Windows debug build)

These are the first measured numbers — the starting point, not the target.
The hosted receipt is the comparable Linux release observation; it is not a
universal hardware baseline.

| Command | Debug (Windows) | Notes |
| --- | ---: | --- |
| `audit` (full scan) | ~22,600 ms | Full tree-sitter parse + classify + evaluate |
| `check --mode no-new` | ~17,500 ms | Same scan, no-new gate |
| `why` (single-file fast path) | ~240 ms | One-file scan (#2425) |
| `diff --base HEAD~1` | receipt | Requires two revisions; see hosted artifact |
| `audit` (warm repeat) | receipt | After process/filesystem cache warm |

## Budget targets (0.2.0)

To be set after CI measurements on Linux with release builds. The conceptual
gate from the design docs:

> A narrow source edit must not trigger an expensive full-product ceremony.

Initial targets (revised per the 2026-10-16 hosted re-baseline, #4495/#4496):

| Budget | Target | Rationale |
| --- | ---: | --- |
| `why` on one finding | < 2,000 ms (re-baselined from < 500 ms) | historical hosted sample measured 1,173 ms; this matched release-script fixture requires full evaluation |
| `check --mode no-new` (this repo) | < 5,000 ms | met on the hosted reference (4,509 ms) |
| One-file incremental | < 2,000 ms (0.3 aspiration) | not met at self-hosted scale; matching, not parsing, dominates — see the #4339 section |

## Agentic-surface budgets (#4366)

The agentic loop — route a work item, diagnose it, receipt it, re-run the
gate — is the loop agents run dozens of times per session. These budgets
guard its end-to-end cost at the self-hosted ledger's realistic denominator
(~2,575 tracked files, ~1,049 policy entries, ~16,170 findings, ~158
worklist items). The harness measures the read surfaces on the repository and
the repair composite in its `agent_loop` phase against a disposable full-scale
clone with a fresh unreceipted probe finding. It records `payload_bytes` and
`semantic_payload_bytes` for every sample.

### Baseline caveat

Measured baselines below are from #4366's design session (2026-10-04,
Windows debug host, loaded machine, pair `f4321d19`; per-surface min-of-6
across two passes, composite min-of-3). They are **indicative debug-host
observations, not universal hardware claims**. The hosted Linux release
receipt is the comparable observation and has now re-baselined them: see
the hosted re-baseline section below (#4495/#4496, 2026-10-16, 22-sample
matrix at main `07491e39`). The catastrophic ceilings (60,000 ms latency;
payload ceilings in the tables) remain the only harness-enforced gates, and
every advisory target here is non-blocking.

### Hosted re-baseline (2026-10-16, #4339 matrix — #4495/#4496)

The hosted Linux release receipt (ubuntu-latest, 22/22 samples pass,
repository commit `07491e39`) is now the authoritative reference. Every
advisory target the #4495/#4496 observations missed on the loaded debug
host is met on the hosted reference, and the targets are restated against
it. One pass per sample; the retained receipt ships with the CI run.

| Surface | Hosted release (this re-baseline) | Restated advisory target | Prior target (retained as history) |
| --- | ---: | ---: | ---: |
| `worklist --format json` (targeted) | 1,620 ms | < 4,000 ms | < 8,000 ms |
| `agent_loop_worklist` (in-loop) | 4,817 ms | < 8,000 ms (retained) | < 8,000 ms |
| `why --plan` on one new finding | 126 ms | < 2,000 ms (retained) | < 2,000 ms |
| Targeted `why` (matched release script) | 1,173 ms | < 2,000 ms (re-baselined) | < 500 ms (0.2.0 aspiration) |
| `add --from-plan --update` | 1,078 ms | < 6,000 ms (re-baselined) | < 12,000 ms |
| `check --mode no-new` (warm) | 4,509 ms | < 5,000 ms — now met on the hosted reference | < 5,000 ms |
| `audit --format json` (warm) | 1,757 ms | < 4,000 ms (re-baselined) | < 8,000 ms |
| `hooks run` wrapper overhead | 65 ms | ≤ 2,000 ms (retained) | ≤ 2,000 ms |
| `cadence --as-of` (full-ledger) | 38 ms | < 2,000 ms (retained from #4339) | < 2,000 ms |
| `dependency-graph-delta compile` (moved pair) | 8 ms | < 2,000 ms (retained from #4339) | < 2,000 ms |
| One-file incremental (cache on) | 4,482 ms | see the #4339 note — matching dominates | < 2,000 ms aspiration |

### Agent-loop composite (advisory target)

`worklist` → `why --plan` → `add --from-plan --update` → `check --mode
no-new`: **≤ 15,000 ms end-to-end** for one receipted repair at self-hosted
scale — restated from ≤ 30,000 ms now that the hosted reference measures
**10,660 ms** (the ≤ 30,000 ms form and the 28,627 ms loaded-debug
measurement behind it date from the pre-#4339 matrix and are retained as
history). Per-step rows plus a derived composite total are recorded in the
receipt so a regression in any step is attributable. #4495's loaded-debug
miss (36,645 ms) and #4496's spurious 93,140 ms catastrophic-ceiling trip
both predate this matrix; the 60,000 ms per-command ceiling stays the
blocking gate and the retained-run methodology (receipt commit pinning,
UTC-day controls, payload ceilings) excludes UTC-rollover attempts from
admission and preserves their evidence — a new sample above the ceiling
still fails.

### Payload budgets

An agent pays token cost on every machine read; the advisory agent-read
target is ≤ 65,536 B (64 KiB ≈ ~16k tokens) per machine read. Catastrophic
payload ceilings are harness-asserted for the listed artifacts, including the
captured stdout of both paired hooks samples; advisory targets are not.

| Machine artifact | Catastrophic ceiling (asserted) | Advisory agent-read target | Measured (2026-10-04, Windows debug) |
| --- | ---: | ---: | ---: |
| `worklist.json` (~159 items) | 524,288 B | 65,536 B (exceeded ~4.4×; needs paging/`--limit` or summary-first guidance) | 290,023 B |
| `audit.json` (~16,170 findings) | 8,388,608 B | not agent-readable today; read `--command-summary-output` instead | 6,919,136 B |
| Full `check --format json` report | 8,388,608 B | read the receipt or command summary for a bounded gate result | 7,124,531 B (2026-10-10 Linux observation below) |
| `check` receipt | 16,384 B | 65,536 B | 9,520 B |
| Paired `hooks_wrapped_check` / `hooks_bare_check` captured stdout | 524,288 B each | 65,536 B | hosted receipt (human check output, not the JSON receipt) |
| `why.json` (targeted, matched) | 8,192 B | 65,536 B | 3,165 B |
| `why --plan` plan artifact | 12,288 B | 65,536 B | 7,328 B |
| `add` summary JSON | 4,096 B | 65,536 B | 2,448 B |
| `--command-summary-output` (any supported command) | 4,096 B | ≤ 4,096 B (already compliant) | 2,099–2,901 B |

Choose the artifact that supplies the needed evidence:

| Consumer | Artifact | Contents |
| --- | --- | --- |
| Inspect every finding and matching outcome | Full `check --format json` report | Complete emitted findings/outcomes arrays, summary and scanner context; its size grows with the source inventory |
| Enforce or retain the no-new gate result | `check --receipt` JSON | Gate posture, counts, source/policy identity and claim boundaries; no full findings array |
| Route an agent's next action | `--command-summary-output` JSON | Bounded command result and next-action projection; follow its artifact references when detailed evidence is needed |

The bounded command-summary projection (2.1–2.9 KB in the retained historical
baseline) is already available. A small receipt or summary does not imply that
the full report is small, or that the command avoided the full scan. Worklist
paging/`--limit` is a separate UX slice and is intentionally not part of #4366.

### Full check JSON source observation (#4374, 2026-10-10)

The [retained measurement](https://github.com/EffortlessMetrics/cargo-allow/issues/4374#issuecomment-6099859619)
used source `30ac92bfb9dfa340cde0ac15383d63f0668a79ec` (tree
`43aea14efcdee956d84256054e3c285b109d103d`) and the verified release executable
with SHA-256 `52adb4defb9e36adaee7e2edb86fa3775fed01d8e7a1499c0ad8130d99937b3b`.
The executable came from hosted CI; these measurements ran on a shared Linux
host with warmed filesystem/cache state and separate command processes. They
are source-only observations, not an execution of the new hosted 18-row matrix.

Four serialized calls in JSON/Markdown/Markdown/JSON order produced:

| Output format | End-to-end elapsed time (two samples) | Report bytes | Receipt bytes |
| --- | ---: | ---: | ---: |
| Full JSON | 4,763.1–4,902.0 ms | 7,124,531 B | 9,163–9,164 B |
| Markdown | 4,843.4–5,008.3 ms | 12,245 B | 9,164 B |

All four calls returned the same normalized receipt, with zero new findings;
the two full JSON reports were byte-identical and retained 16,661 findings and
16,683 outcomes. Each call wrote zero stdout and stderr bytes: these sizes are
the output files. The full JSON report was about 108.7 times the 65,536 B
advisory agent-read target. The unchanged V4 harness separately measured a
2,183 B check command summary on this source.

The timing ranges overlap, so this observation does not establish that JSON
serialization dominates command time. The new sample applies the existing
60,000 ms catastrophic time ceiling, the audit-sized 8,388,608 B report ceiling
and the 16,384 B check receipt ceiling. A current hosted release baseline and
cost attribution remain follow-through under #4374.

## Cadence, dependency-delta and one-file incremental families (#4339, 2026-10-15)

The harness now measures the three command families the original matrix
predated. First retained observation: Windows debug build at main
`8004f02b` on a loaded shared host, inside the disposable full-scale clone
(~2,575 tracked files, ~1,049 ledger entries, ~16,170 findings), one pass
per sample against the 60,000 ms catastrophic ceiling. These are
**indicative debug-host observations**; the hosted Linux release receipt
re-baselines them, and every advisory target below is non-blocking.

| Sample (phase) | Measured (this observation) | Payload bytes | Advisory target | Basis |
| --- | ---: | ---: | ---: | --- |
| `cadence_explicit_date` (cadence) | 364 ms | 762,788 B | < 2,000 ms | policy parse + inventory listing; no finding scan |
| `incremental_one_file_check` (incremental, cache on) | 6,242 ms | 9,599 B | see note | one cached file invalidated by a comment-only edit |
| `delta_compile_moved_pair` (delta) | 321 ms | 1,958 B | < 2,000 ms | committed pair whose receipt must name the added probe package |
| `delta_compile_unchanged_pair` (delta) | 280 ms | 1,618 B | < 2,000 ms | same-commit pair compiles zero movement rows |

The one-file incremental row **does not meet the earlier < 2,000 ms
"Edit → re-check loop" aspiration** at this denominator: 6,242 ms with a
warm cache sits inside the run's own host-noise band around the full warm
check (6,613 ms `warm_check`, 6,064 ms `agent_loop_check`; one pass per
sample, so this is an observed overlap, not a distributional claim).
Skipping the tree-sitter parse of one file produced no measurable fast
path because findings × entries matching dominates the command. The
< 2,000 ms target stays a 0.3-scale optimization goal (bucketed matching,
#2514 incremental evaluation), not a met budget; the harness-enforced gate
remains the 60,000 ms ceiling and the 16,384 B receipt ceiling.

`cadence` on this ledger emits a 762,788 B JSON report — about 11.6× the
65,536 B advisory agent-read target. Agents should treat full cadence JSON
as a batch-analysis artifact (or filter by `--as-of` horizon downstream),
not a per-loop machine read. The delta-compile receipts are small because
they carry movement rows, not the package inventory.

## What drives the cost

### Complete worklists and bounded reads (#4643 / #4374)

The full queue remains a retained population and scale oracle. On 2026-10-21,
the earlier hosted full worklist was 1,195,286 bytes for 693 items and failed
the 524,288-byte bound. That observation remains a failure of the full-payload
read; pagination does not make those bytes smaller or discard due findings.

The `worklist` and `agent_loop_worklist` samples now invoke actual CLI pages
with `--limit 25 --offset 0,25,...`, without filters. Every page and the coverage
companion must fit the unchanged 524,288-byte cap. The full artifact has no
bounded-payload pass claim. Full item objects, global IDs, order, totals,
context, summaries and exact coverage must match the retained full queue.
A single oversized page fails. The CI consumer rehashes every referenced
member and reruns these comparisons, including original byte counts.

The ordinary sample measures the first page. Agent routing measures the wall
time through the first page that actually contains the unreceipted probe,
including every preceding page. Its artifact points at that observed page;
its semantic artifact is the complete coverage companion. The 22-row operator
matrix is unchanged. Each actual command and the measured routing operation
remain subject to the 60,000 ms ceiling. Full traversal and qualification
elapsed times are recorded separately; they are not relabeled as a bounded
single-read pass. The agent-loop composite wall clock conservatively includes
the complete population/coverage qualification as well as routing and repair.

Every command's exact argv, cwd, exit, bytes, digest and elapsed time are
retained. Tracked source bytes, policy bytes, binary identity, Git head and UTC
day are checked before and after the full/page sequence. A date or source
change fails that attempt with its original artifacts retained. This is
before/after stability evidence, not an atomic snapshot or universal tracing
of concurrent filesystem changes. An explicit-date production-evaluator test
covers the inclusive `review_after` boundary without changing the host clock,
policy dates or CLI semantics.

The `audit`/`check` cost is dominated by:
1. Full `git ls-files` inventory walk
2. Tree-sitter parse of every `.rs` file
3. File classification of every non-Rust file
4. Findings × entries matching (O(n×m))

The `why` fast path (#2425) eliminates items 1-3 when locality is proven. The matched release-script
benchmark records `evaluation.scope = full_fallback` and includes the repository scan.
Future optimization targets: bucket policy entries by kind/family/path before
matching, compile globs once, and add bounded parallelism for independent file
parses.

## Persistent scan facts (#2571)

Ordinary source-tree checks can reuse Rust syntax facts from
`target/cargo-allow/cache/`. Run `cargo-allow check --persistent-cache off`
to skip both reading and writing that store. This option applies to the
working tree. Staged checks and the spec-system profile reject it.

Keep this directory local, disposable and untracked. The CLI excludes it
from inventory. It scans in memory if the directory overlaps a tracked
path or Git metadata, or if it cannot verify Git ownership. This includes
files tracked by an enclosing checkout and deleted locally. A warning goes
to stderr. If you see
`unrecognized_cache_file`, inspect the directory for a policy, other user
file or damaged header. Move your inputs outside the cache before retrying.
The CLI leaves unrecognized contents in place and proceeds in memory.
The checksum detects accidental corruption. Only use a cache whose writers
you trust.

An interrupted writer can leave a file named
`scan-cache.v2.bin.tmp-<pid>-<counter>`. Cleanup considers only this exact
name pattern after an hour. It checks age and contents on the same open
file and verifies its identity before removal. The file must be empty or
have a recognizable store header. A saved copy with another suffix stays
in place. Keep your files outside the cache, even if they are empty.

The library's `ScanCache::scan_file` keeps facts in the current process.
`scan_file_with_store` can also reuse them across processes. Both read each
file within the scanner's size limit and hash the UTF-8 text after removing
a leading BOM. Reuse requires the same path, text digest and identity
redaction mode. A skipped input evicts old facts. The CLI still evaluates
inventory, evidence, lifecycle, selectors and occurrence limits on each run.

When a Rust file is skipped, read the warning on stderr. For example, a file
over the size limit reports its byte count and the cap. Invalid UTF-8 reports
the decoding error. Disabling persistent caching keeps the same diagnostic.
In a partial scan, a skipped file can still contain findings.

For example, if the warning names a tracked `src/lib.rs`, run this from
the repository root. If the check selected a policy with `--config`, pass
that same option and path to `why` as well.

```sh
cargo-allow why --kind panic --path src/lib.rs --line 1 --format json
```

Read `target.status` and `target.reason` when the status is `skipped`.
A successful `why` means the inspection completed. In this case it could
not evaluate the requested line. The enforcing `check --mode no-new`
fails on incomplete coverage even if no findings are listed. Correct the
encoding or split an oversized source, then rerun the original check.
Its JSON report counts skipped Rust files in `rust_scanner.files_skipped`.

**Changing the scanner.** The author of a change to findings, identity or
parse status must bump the semantic epoch in
[`scan_cache_generation`](../crates/allow-rust/src/lib.rs), even between
releases. The generation also records the crate version, syntax feature,
grammar metadata and ABI, and the source read limit in bytes. Bump the epoch
when a grammar's behavior changes under unchanged metadata. Update the
previous-epoch fixture in `scanner_generation_change_invalidates_every_entry`.

### How to check reuse

| Question | Reproducible check | Scope |
|---|---|---|
| Was parsing actually skipped? | `persistent_store_round_trips_findings_across_instances` | Test counters distinguish a parse, a reopened-store hit and a memory hit. They do not measure elapsed time. |
| Can a timestamp hide an edit? | `memory_scans_revalidate_equal_length_edits_even_after_a_durable_scan`, `preserved_mtime_cannot_mask_changed_content`, `mtime_churn_without_content_change_keeps_facts_valid` | Equal-size edit, timestamp-only change and unreadable replacement. |
| Do skipped files keep their reasons? | `cached_scan_exposes_typed_status_for_each_rust_file` | Compare findings, statuses and read errors for a mix of readable, missing, oversized, non-UTF-8 and malformed sources. |
| Does the gate explain a skipped source? | `skipped_rust_keeps_its_reason_across_cache_modes` | Replace a warm source with invalid UTF-8 and then an oversized file. Compare the warning with the reason in `why` and check for the original finding after repair. |
| Can stale identities leak? | `redaction_cache_cli`, `scanner_generation_change_invalidates_every_entry` | Both redaction directions and a changed epoch at the same crate version. |
| Does the gate agree across processes? | `persistent_cache_cli` | Compare exit status, ordered findings, inventory, outcomes and receipt fields except run ID and start time across cold, warm, removed and off runs. Tighten and restore an occurrence limit. |
| Can a cached fact outlive its path or evidence? | `persistent_cache_cli` | Rename, untrack and re-add the source. Separately, leave Rust and policy bytes alone and change only whether the referenced document is in Git. The matched finding stays matched while the evidence gate blocks, passes and blocks again. |
| Will the CLI touch a tracked cache? | `tracked_scan_cache_is_neither_replaced_nor_restored` | Staged store, alternate index and a tracked file deleted from the working tree. |
| Can the cache write inside Git metadata or an outer checkout's tracked paths? | `a_separate_git_directory_must_not_become_a_scan_cache`, `a_nested_scan_must_respect_the_outer_index` | A redirected Git directory and a deleted file owned by an enclosing checkout. Both scans keep the expected finding without creating the store or lock. |
| What about an untracked policy? | `a_cache_filename_does_not_grant_permission_to_replace_a_selected_policy` | An explicit policy at a store, lock or stale temporary path must survive two scans unchanged. |
| What happens on failure? | `persistent_scan_cache`, `scan_cache_store`, `world::tests` | Skips, corrupt and oversized stores, stale temporary files, contending writers and admission fallback. |
| Can a named pipe stall cache access on Unix? | `cache_opens_do_not_wait_for_a_fifo_writer` | A child checks the header, bounded read and identity paths without a writer. The parent enforces a deadline and verifies the pipe survives. |
| Can a writer recover after a process exits mid-flush? | `killed_lock_holder_releases_os_lock`, `killed_child_after_temp_sync_preserves_destination_and_allows_next_flush` | A killed helper releases its lock. Interrupting a flush after temp-file sync leaves the old store intact and the next writer can persist a new entry. |
| Which paths can use persistence? | `cache_root_alias` | The suite checks aliases above the repository, in-root redirects, and changes of root and destination identity. It includes a hosted macOS temp-root check and a Windows junction case. See the [platform limits](dogfood/root-bound-scan-cache-safety-analysis.md#prevention-and-detection-boundary) and [CI coverage](ci.md) from #3915. |
| Does this improve latency? | `PROFILE=release bash scripts/perf-budget-smoke.sh` | Separate cold, warm, disabled and one-file-edit observations. The host and filesystem cache matter. The two-second aspiration remains under #2514. |

Run the focused tests from the workspace root.

```sh
cargo test --locked -p allow-rust --lib
cargo test --locked -p cargo-allow --bins world::tests
cargo test --locked -p cargo-allow --test persistent_cache_cli --test redaction_cache_cli
```

These checks exercise a source build. For #2571, record the exact run,
platform and toolchain for each result. Passing on one filesystem gives no
guarantee for other mount layouts. Replaying the same cases with an installed
binary on each supported platform requires separate release evidence.
