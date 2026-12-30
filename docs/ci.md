# CI

cargo-allow has two different CI jobs:

- PR CI should run `cargo-allow diff --base <base>` so reviewers can see how a
  pull request changes source-tree exception posture.
- Mainline CI should run `cargo-allow check --mode no-new` so the committed
  policy remains a passing source-tree ledger.

The example workflows are intentionally small and copyable:

- [cargo-allow-diff.yml](../examples/github-actions/cargo-allow-diff.yml)
- [cargo-allow-check.yml](../examples/github-actions/cargo-allow-check.yml)

Primary copy-paste how-to: [Run in CI](how-to/run-in-ci.md).
Troubleshooting: [Troubleshoot cargo-allow](how-to/troubleshoot-cargo-allow.md).
Rollback: [Rollback cargo-allow adoption](how-to/rollback-cargo-allow-adoption.md).

The examples install and run the standalone `cargo-allow` binary before
scanning. Because no published build carries the 0.2 artifact-emission
surface yet, they pin a source-candidate commit by default:

```bash
cargo install cargo-allow \
  --git https://github.com/EffortlessMetrics/cargo-allow \
  --rev 65d76b1494656904c8ce30cf518f2e5bf85a6911 \
  --locked
```

For the published 0.1.11 surface only, the crates.io pin is
`cargo install cargo-allow --version 0.1.11 --locked`. If you are testing
an unreleased branch, replace only the install step with a Git source such
as:

```bash
cargo install --git https://github.com/EffortlessMetrics/cargo-allow cargo-allow --locked
```

`cargo allow ...` remains optional Cargo external subcommand compatibility.

The scan itself is source-tree only. It does not invoke Cargo metadata, Cargo
commands, rustc, Clippy, build scripts, proc macros, external evidence tools,
or repository code. The install step fetches the `cargo-allow` tool; the policy
scan should remain usable even when the checked-out repository does not build.

## Repository CI

### Local pre-push checks

From a cargo-allow **source checkout**, run the local checks before opening
or updating a PR. This is an optional contributor command. It runs repository
builds and tests, so use it only in a trusted checkout. It installs no hook.

```bash
# Preparation requires access to the remote and the Cargo registry.
git fetch origin main
cargo fetch --locked

# Repeat offline after edits. Equivalent shortcut: just pre-push
bash scripts/pre-push-meta-gate.sh
```

Install Git, Bash, Python 3.11+ and stable Rust with rustfmt and Clippy
first. The script prints the selected Rust version and pins the local
`origin/main` commit once per run. It never fetches. Refresh the remote
reference yourself when main moves. Stage new files with `git add -- <path>`
so the tracked inventory sees them. Edits to tracked files are read from
the **working tree**, including unstaged edits. Check `git status` before
pushing to ensure the changes you tested will be in the commit.

The gate clears Git's repository-local settings before resolving the base,
including inherited worktree, index, object-store and configuration overrides.
It also clears cargo-allow root, config,
mode and quiet overrides. This keeps a hook or another checkout from selecting
the wrong files. The calling shell keeps its settings. For a focused test in
the same situation or a broader `just ci` run, see
[Choosing a local check](../CONTRIBUTING.md#choosing-a-local-check).
Standalone `just audit` and `just check` keep the caller's settings.

| Hosted step | Local coverage |
| --- | --- |
| `pregate` | Merge-group checkout refs, formatting, the no-new guard and the four retained dependency-floor receipts |
| `package-smoke` | Recompute the package candidate baseline without packaging |
| `test` | Source-tree no-exec invariant, workflow construction, release identity consumers, release-set Clippy across all targets, Changie lint and the change-note check against the pinned base |
| `proof-route` | Check script classifications and CI routing rules using local fixtures |

The first failure prints the matching CI step, its output and a reproduction
command. For a missing cache entry, run `cargo fetch --locked` while online.
If Rust sources, manifests or the lockfile changed, follow the
[direct-floor proof procedure](ci/direct-floor-proof.md) to regenerate and
review stale receipts against the actual source. For package drift, review
the derived candidate against the committed baseline before updating it.
Neither check rewrites evidence.

Workflow syntax normally stays in CI. To include the existing offline
syntax check, set `ACTIONLINT_BIN` to the absolute path of the executable
from the [official actionlint 1.7.12 release](https://github.com/rhysd/actionlint/releases/tag/v1.7.12).
Use Linux or Windows x86-64, or macOS on Intel or Apple silicon.
[`check-workflow-syntax.sh`](../scripts/check-workflow-syntax.sh) verifies the
downloaded archive before extraction and the executable before running it.
A local build with the same version can have different bytes. If the digest
check fails, use the matching official archive. When updating the tool, check
the archive digests against the release checksums and update the extracted
executable digests for all four hosts together with the CI and inventory pins.

The syntax report covers workflows and checked examples. It lists each local
action once with a reason for excluding it. A missing workflow, a repeated
action or a blank reason makes the run incomplete. If the CLI reports
`instrument_failure`, rerun the script against the same checkout and check
the named paths, arguments and tool version before using the report.

Run `python3 scripts/test-pre-push-meta-gate.py` after editing the mirror.

### Hosted checks

[`ci.yml`](../.github/workflows/ci.yml) runs on PR open, synchronize and
reopen events (including drafts), pushes to main and merge-group requests.
The local check uses your installed toolchain and a working tree. Hosted
qualification covers the actual merge group, the full test matrix and
packaged artifacts. See the [queue cutover guide](ci/merge-queue-cutover.md)
for required contexts and how to verify the landing.

cargo-allow's own GitHub Actions workflow is split into product-scoped lanes
(#3358) so one product's experimental failure cannot block an unrelated
cargo-allow patch or release lane. The checked authority for the topology and
gating posture is [ci-lanes.toml](ci-lanes.toml), validated against the
workflow by `ci_lane_topology_tests.rs` (including the seeded-failure proof:
no required lane depends on, shares a job with, or references an experimental
product except through a declared cross-product reference).

Lane applicability on a pull request is `scripts/ci-proof-route.py`
(#2569/#4332), not a workflow `paths:` filter and not a second registry
beside feature-configuration row selection or release-impact. A successor
diff that is only `.allow/review-dispositions/` records narrows the heavy
lanes that are not ruleset contexts only when the effective diff is
source-bearing or shared impact and the predecessor's proof is exact,
terminal, and admissible for the same source paths and base. That
successor route is the one that reuses predecessor proof. An effective
diff that is entirely `.allow/review-dispositions/` records, with no
other paths, narrows those lanes on its own and does not claim that
missing source proof is reusable. A source-bearing successor does not
use that route. A successor that reverts a source change remains
source-bearing, so the plan stays wide even when the effective diff
contains only those ledger records. Missing, stale,
wrong-source, failed, pending, cancelled, skipped, ambiguous, or
base-moved proof stays wide and is not reused. An effective diff that is
provably docs-only also records those lanes NotApplicable. Paths under
`docs/schemas/` and any `*.schema.json` are source, so an
operator-latency schema change keeps that lane. Markdown is the only
prose under `docs/` that narrows. Markdown a guarded `test` step reads
is pinned in `scripts/ci-proof-route.py` and stays source, so a change
to that file is not `docs_only` and the heavy `test` steps still run.
The release contract tests compare the Markdown they render from JSON
with `docs/release/evidence/next-release-qualification.md` and
`docs/release/evidence/release-v2-acceptance-map.v1.md`.
`scripts/test-ci-proof-route.py` fails when a guarded step reads a
`docs/*.md` path the pin does not name. That recompute is the 77-path
markdown pin. `docs/ci.md` stays on that pin because guarded tests embed
it. The 92-path fold is not restored: a counted equality set that lists
architecture docs fails again when the next reader appears. A companion
set, checked in `path_kind` before the docs rule and before `ROOT_DOCS`,
holds repository-root markdown embedded with `include_str!`. It includes
`CHANGELOG.md`, `README.md`, `SECURITY.md` and `SUPPORT.md`. The support
matrix tests read these files and `docs/release/README.md` directly.
The config scan still reads
`policy/product-move-ledger.toml`
(`projection = "docs/architecture/product-move-map.md"`) and
`policy/extraction-parity.toml`, and it still fails when that projection
disappears. It cannot see every reader form (`format!`, `concat!`, a
non-`join` path, another config key, or a reader outside the guarded
set). Every `docs/architecture/*.md` path is therefore source, including
prose no guarded test reads and a path that is not on disk yet. A new
architecture reader stays wide without a pin edit.
`docs/architecture/product-move-map.md` forces a wide plan. The tradeoff
is that a docs-only pull request cannot narrow on an architecture doc,
even when nothing reads that file. Other markdown under `docs/` still
narrows when it is not pinned.
`docs/ci/receipts/direct-floor-proof-cargo-allow-v1.selection.md` is the
unread prose sample. A guarded test can also pass a `docs/*.md` literal,
or a same-file `&str` constant, to a function whose body does
`fs::read_to_string(root.join(param))` or `fs::read` of that join.
`scripts/test-ci-proof-route.py` derives that helper form. Paths the
77-path pin and the root companion do not already name stay in
`HELPER_CONSUMED_MARKDOWN`: `docs/how-to/run-changie-sensor.md`,
`docs/release/0.1.10.md` and `docs/release/0.1.11.md`.
`docs/how-to/run-changie-sensor.md` forces a wide plan. The same audit
found no helper read of `docs/templates/*.md`,
`docs/identity.md`, `docs/design.md`, `docs/adr/README.md`, or
`docs/source-of-truth/README.md`. Other `docs/release/*.md` files a
guarded test reads, including `docs/release/README.md`,
`docs/release/0.2.0.md` and `docs/release/github/v0.2.0.md`, stay on the
77-path pin. A new helper literal fails that recompute until the pin
names it. `.changes/` stays source because `.changie.yaml` sets
`changesDir: .changes`, and the guarded Changie sensor self-dogfood step
lints that tree, so a fragment-only diff is not `docs_only`.
The feature-configuration matrix,
`docs/ci-lanes.toml`, `docs/support-matrix.toml`, receipt JSON, and any
other non-markdown path under `docs/` stay source, so those changes
keep `feature-configuration-proof` and the other heavy lanes. An
unrecognized docs payload is source, not prose. GitHub skips a heavy lane only
when the plan succeeds with `narrow=true`. A `test_only` plan does not
set that flag: it records `product-candidates-interop`,
`operator-latency`, `integrated-dogfood`, and `compat-delegation`
NotApplicable, and it still runs `msrv`, `test-core-platforms`, and
`coverage`. `package-smoke` is NotApplicable only for `docs_only` and
`test_only`. A skip is not a green
execution. Unknown, malformed, and shared ledger impact stay wide. A
test path mixed with any other kind stays wide. Ordinary crate tests under
`crates/<crate>/tests/` are test-only.
`crates/cargo-allow/tests/intent_staged_precommit_delegate.rs` stays source,
because only `compat-delegation` runs that test with a candidate.
A `fixtures` path segment outside `docs/` is test-only except
`tests/compat/fixtures/`, which stays source for the same lane, and except
fixture paths that a test_only-skipped lane reads. `package-smoke` and the
four test_only product lanes contribute those paths from their steps, plus
one callee hop. `docs/dogfood/fixtures/` is already source or docs and is
not part of that set. An unreadable or unparsed job map keeps every fixture
path source.
A `scripts/test-*` file is test-only only when the ci.yml job map shows
that no test_only-skipped lane runs it, or an explicit decision records
that fact. `package-smoke` and the four test_only product lanes contribute
their `scripts/test-*` steps, plus one callee hop, to the source set.
Every `scripts/test-exact-candidate-*` file stays source.
A new `scripts/test-*` file with neither a job-map hit nor an explicit
decision stays source, and `scripts/test-ci-proof-route.py` fails until
that decision is recorded. There is no bare `scripts/test-*` prefix. A
docs-only last commit on a source-bearing pull request stays wide.
`push`, `workflow_dispatch`, `merge_group`, and release events stay wide.
The ruleset contexts are `pregate`, `test`, `review-readiness`, and
`frozen-subject-lock`. Proof routing never skips `pregate` or `test`.
`pregate` runs its current assertions, including the no-new guard, on
every workflow run. The change-note guard (`--require-change-note`)
belongs to `test` and runs only when `test` executes. `test` also runs
no-new when it executes. `test` needs `pregate`, `package-smoke`, and
`proof-route`. A failed `pregate` or a failed `package-smoke` skips
`test`, and the change-note guard with it.
That skip is a dependency failure, not a green execution and not a
narrow plan. A skipped `package-smoke` does not skip `test`. A successful `docs_only`
plan skips the heavy steps inside `test`. Those steps keep `success()`,
so an earlier failure in `test` still stops the later ones. A diff that
includes pinned machine-consumed markdown, a companion indirect reader, a helper-mediated markdown path, any `docs/architecture/*.md` path, or a `.changes/` path is not
`docs_only`, and the heavy steps run. Even on `docs_only`, `test` keeps
[the schema catalog check](schemas/README.md#how-to-resolve-a-schema), the
inventory guard, fmt, audit, no-new and the change-note guard. `docs_only`
and `test_only` leave the cutover receipt restore and status unrun,
because those receipts are produced only by `package-smoke`. The
change-note guard stays in `test` and runs whenever `test` runs. A
pregate failure remains a failure. `cargo-deny` stays on every plan.
The release graph (`release-impact`, `release-rehearsal`,
`release-rehearsal-required`) is NotApplicable only when `proof-route`
succeeds for a `docs_only` plan with `narrow=true` whose paths are all
provably unrelated under the release-impact denominator. `docs/release/`, `CHANGELOG.md`,
and any other release-sensitive or unknown path keep those three jobs
executing, including on a ledger narrow plan.
`review-readiness` and `frozen-subject-lock` are separate workflows and
are not path-filtered. `cargo-deny` and `proof-route` stay on a narrow
plan. The release graph is not a ruleset context.
`package-smoke` stays for a ledger narrow plan and for every wide plan.
It does not run for `docs_only` or `test_only`.

The `test` job also checks relative links and images in tracked Markdown
at the repository root and under `docs/`, including on narrow plans.
Run `python3 -B scripts/test-doc-links.py` from the repository root with
Python 3.9+ and `rustdoc` on PATH. Stage new files in this checkout's
normal index so Git can see them. The check ignores repository and index
overrides from a calling hook and reads the working copies of tracked files.
The check renders Markdown in a temporary directory, skips external URLs
and checks each relative path against tracked files and directories.
For Markdown targets it checks fragments against heading text using
GitHub-style slugs and duplicate suffixes, plus explicit HTML anchors.
It does not fetch URLs, run code examples or verify the claims on a page.
If a link fails, open the reported source, resolve the path from that
file's directory and check the destination heading for a rename.

Measurement receipts in `docs/ci/receipts/` are admitted one file at a time.
Each has an exact-path `non_rust_file` allow in `policy/allow.toml`.
`allow-11245` names
`docs/ci/receipts/direct-floor-proof-cargo-allow-v1.json`, and the selector
glob is that same path. There is no directory glob, so a new receipt needs
its own allow. That addition is an `added_allow` change of severity Review,
so the change-note guard also requires a revision note. Receipt JSON stays
source, so a receipt pull request stays wide. Issue #4332 accepts a receipt
or a run record for the docs-only measurement. A docs-only pull request's
own narrow run is admissible evidence for that record.

### Reading event-specific decisions

The `ci-proof-plan` artifact records which jobs apply to this event.
Check both the plan and the actual results before relying on an earlier run.

| Job or check | Pull request | Merge group | Push to main | Manual CI run |
| --- | --- | --- | --- | --- |
| `queue-qualification` | Out of scope | Runs | Out of scope | Out of scope |
| `frozen-subject-lock` | Runs | Runs | Out of scope | Out of scope |
| `review-readiness` | Runs | Runs | Refreshes open PRs | Out of scope |

When a PR update adds only review records, the router can reuse proof
for the same source and base. The earlier CI, review publisher and lock
runs must all come from a pull request. The earlier wide PR plan must
list every lane once and mark only `queue-qualification` as
`not_applicable`. GitHub must show that job as skipped.

The review publisher must succeed. There must be exactly one
`review-readiness` check on the earlier commit, published by GitHub
Actions with a successful result. CI runs the full checks if the review
is neutral, a platform is missing or skipped, or the earlier plan
expected the queue job to run.

Each workflow must supply its jobs from one run attempt on that commit.
The plan archive must match the CI run, commit and GitHub artifact
digest. A partial rerun that mixes attempts keeps the full checks.
In a chain of review updates, each plan must identify the same base and
source paths.

The [merge queue](ci/merge-queue-cutover.md) always qualifies its own commit.

#### Why a passing job can report a release mismatch

A green `release-rehearsal-required` job confirms that CI followed the
release-impact decision for the expected commits. Inspect the rehearsal
result separately. For example, `aggregate` can be `passed` while
`harness_aggregate_status` is `Mismatch` and the `shared_prerequisites`
phase needs attention.

When the release jobs run, download the `release-rehearsal-required` and
`release-rehearsal-observation` artifacts from the same run and attempt.
Extract both JSON files into a fresh directory and run these commands there.

```bash
jq '{expected_base_sha, expected_head_sha, expected_merge_base_sha,
     aggregate, failure_reasons, rehearsal_required, rehearsal_outcome,
     harness_aggregate_status}' release-rehearsal-required.json
jq '{base_sha, head_sha, merge_base_sha, outcome, harness_commit_sha,
     harness_aggregate_status, harness_phase_statuses}' release-rehearsal-observation.json
```

Match the base, head and merge base to the run under review. If
`rehearsal_required` is true, check for `executed`, verify the harness
commit against the head and investigate any incomplete or mismatched
phases before claiming readiness. If false, a passing routing result
can record that no rehearsal was needed. Neither result authorizes a release.

#### When the queue still expects `review-readiness`

If GitHub refuses an entry even though the required check passed, first
confirm the PR head and whether it is already queued. For an unqueued
head, substitute its full SHA below. These read-only GitHub CLI commands
use a previously refused head from #4890 as an example.

```bash
repo=EffortlessMetrics/cargo-allow
sha=ba1c8c4f6f8f4199454adb2b614bd4a830ee134d
gh api --paginate "repos/$repo/commits/$sha/check-runs?check_name=review-readiness&filter=all&per_page=100" \
  --jq '.check_runs[] | [.check_suite.id, .id, .conclusion, .html_url] | @tsv'
gh api --paginate "repos/$repo/actions/runs?head_sha=$sha&per_page=100" \
  --jq '.workflow_runs[] | [.check_suite_id, .path, .event, .conclusion, .html_url] | @tsv'
```

Match the suite IDs in the first column. On #4890 the check belonged to
an older run of a workflow that ran again on that SHA. A title or body
edit can start a new publisher without updating the readiness check.
Treat the suite match as a diagnostic clue. A green check alone cannot
confirm queue admission.

Where possible, finish description edits before publishing the final
review record. Mark the PR ready only after a clean review. If the queue
still refuses the entry, recheck the current head, base, review and
required results. A new review record needs fresh checks on its own
commit. Use the protected queue with that exact SHA and verify the entry.

### Measured lane reduction

One docs-only pull request was measured before `#4771` landed.
[PR #4770](https://github.com/EffortlessMetrics/cargo-allow/pull/4770)
head `6b33aa12b72922e782164be863b4499e68783f01`,
[ci.yml run 42980600013](https://github.com/EffortlessMetrics/cargo-allow/actions/runs/42980600013)
(`pull_request`, 2026-11-11T07:35:25Z through 2026-11-11T08:14:38Z).
The hosted plan class was `docs_only` and `narrow` was true.
The effective path was `docs/ci.md`. That classification is the record
from before machine-consumed markdown was pinned. Guarded tests embed
`docs/ci.md`, so a later edit of that file is source. That record does not
cover later source pins: root `include_str!` markdown, every
`docs/architecture/*.md` path, and `.changes/`.
Seventeen lane rows were
NotApplicable, and GitHub skipped those jobs: `msrv`,
`product-candidates-interop`, `operator-latency`, `integrated-dogfood`,
`test-core-platforms`, `compat-delegation`, `test-intent-experimental`,
`test-proof-experimental`, `test-shared-protocol`, `coverage`,
`workflow-syntax`, `workflow-security`, `workflow-construction`,
`dependency-graph-delta`, `collect-performance-fixtures`,
`shallow-diff-smoke`, and `feature-configuration-proof`.
`package-smoke` was still `execute` on that plan, with reason
"test restores this lane's cutover receipts", because the `#4771`
skip had not landed.

| Job | Started (UTC) | Finished (UTC) | Duration |
| --- | --- | --- | --- |
| `package-smoke` | 2026-11-11T07:37:51Z | 2026-11-11T07:55:13Z | 17m22s |
| `test` | 2026-11-11T07:55:15Z | 2026-11-11T08:14:38Z | 19m23s |

`#4771` landed as `b815604f806b39fba39fbf1215cfffd93e274aa9`.
`package-smoke` is NotApplicable for `docs_only` and `test_only`.
`test` runs when `package-smoke` succeeds or is skipped. The cutover
receipt restore and status steps run only when `package-smoke`
succeeds. `msrv`, the four `test-core-platforms` matrix rows, and
`coverage` still run for `test_only`, because that class does not set
`narrow=true`. Unknown, malformed, and non-`pull_request` plans stay
wide.

After `#4771`, a successful `docs_only` plan (`narrow=true`) ran
`pregate`, `test`, `proof-route`, `cargo-deny`, and the release graph
(`release-impact`, `release-rehearsal`, `release-rehearsal-required`).
That release graph is now NotApplicable only when every path is
provably unrelated under the release-impact denominator. `docs/release/`,
`CHANGELOG.md`, and any other release-sensitive or unknown path keep
the three jobs executing. `review-readiness` and `frozen-subject-lock`
stay in their own workflows. Heavy lanes skip only when `proof-route`
succeeds with `narrow=true`. `package-smoke` is NotApplicable when
that plan's class is `docs_only` or `test_only`. A failed or missing
plan stays wide.

This is one observed run, not a distribution. The live docs-only
demonstration is this pull request's own run record. The orchestrator
records that record on issue #4332.

Required lanes (gate cargo-allow patch and release on wide pull-request and
full-boundary runs; `test` and `cargo-deny` also stay on a narrow plan, and
`package-smoke` stays unless the class is `docs_only` or `test_only`):

- **`msrv`**: cargo-allow release-set `cargo check --all-targets` on the
  declared `rust-version` (`1.95`). cargo-allow-scoped by policy — cargo-intent
  and cargo-proof claim no toolchain yet.
- **`package-smoke`**: candidate packaging, release-binary contract, exact
  candidate package set, cutover build receipts, install journey.
- **`test`**: rustfmt (workspace-wide, repo hygiene), release-set Clippy,
  tests, doc tests, docs, audit, no-new check, cutover status chain.
- **`feature-configuration-proof`**: routed feature-configuration matrix
  proof (#3905). Derives the affected configuration rows from the changed
  files — wide by default — via `scripts/feature-config-routing.py` reading
  the checked-in projection
  `docs/assets/feature-configuration-matrix-v1.json`, then proves exactly
  those rows through `allow-report`'s `#[ignore]`d recursive cargo proof
  suite; docs-only changes select no rows. The explicitly requested
  **`feature-configuration-qualification`** workflow proves the full selected
  union for a separately admitted deep qualification.
- **`test-core-platforms`**: complete release-set suite on Linux, Windows,
  Apple Silicon macOS, and Intel macOS, including allow-rust's persistent
  scan-cache tests (#3915 PR C); a contract test drift-guards the rows
  against reintroducing platform-wide cache exclusions.
- **`compat-delegation`**: the staged precommit delegation e2e
  (#2601-B) — Linux against the exact installed cargo-intent
  candidate, Windows against a fresh build. Core lanes carry no
  cargo-intent edge; this lane owns the compatibility contract
  (#3369).
- **`coverage`**: release-set Tarpaulin coverage.
- **`shallow-diff-smoke`**, **`operator-latency`**, **`cargo-deny`**:
  cargo-allow-specific lanes and the workspace supply-chain audit.

Experimental and integrated lanes (never gate cargo-allow):

- **`test-intent-experimental`** / **`test-proof-experimental`**: each
  product's Clippy, tests, and doc tests on stable.
- **`test-shared-protocol`**: the namespace-rail shared crate
  (`effortless-rust-source-index`) outside the cargo-allow release set.
- **`product-candidates-interop`**: intent and proof candidate smokes plus
  the three-product interop matrix.
- **`integrated-dogfood`**: governance validation, three-product dogfood,
  and the simplification audit — where cross-product contracts change.

## Pull Requests

The PR example checks out with `fetch-depth: 0` so `origin/<base>` is available.
Shallow checkouts often make `diff --base` fail closed; do not silently
substitute `HEAD` or an empty comparison. See [Run in CI](how-to/run-in-ci.md).

Use the diff workflow for pull requests:

```bash
cargo-allow diff \
  --base origin/main \
  --format markdown \
  --output target/cargo-allow/pr-summary.md
```

For focused review lanes, add `--kind <kind>`. That narrows source finding
changes and allow-entry policy changes to the selected governed kind while
still preserving ledger-level policy contract signals.

If CI passes an explicit `--head <rev>`, cargo-allow reads policy and source
posture from the compared git revisions rather than from the working tree.
Default policy paths are discovered from the head revision first, then from
the base revision, so current PR posture stays tied to the head snapshot if the
policy file moved. A relative `--config` is treated as a source-tree path in
the compared revisions and fails closed if neither side contains it.

The Markdown output starts with a PR Summary section. That section reports:

- net posture: `unchanged`, `improved`, `review-required`, or `worse`;
- current check failures, including no-new and broken local evidence signals;
- new and removed source findings;
- policy failures, policy review items, and policy improvements;
- the reviewer action implied by those signals.

This is reviewer guidance for source-syntax and policy-ledger posture. It does
not claim macro expansion, type information, build awareness, proof adequacy, or
coverage.

### Why review readiness can change after a push

A push to `main` rechecks every open PR. The job can start or retry after
you have reviewed a newer head. For each PR, the
[review publisher](../scripts/project-review-readiness.sh) reads the live
base and head and checks the merge base and diff digest again. It reads
the review records from the fetched **PR head**. The push checkout supplies
the publisher and projector. The job never checks out the PR to read its
records.

Keep the disposition in a regular JSON file directly under
`.allow/review-dispositions/`. Use one JSON object per file and a full
commit ID in `head_sha`. A branch name such as `main` can move and cannot
identify the reviewed source. The push reader rejects links and checks
the entire list before copying files. Each record can be at most 8 MiB.
The per-PR limits are 4,096 records, 32 MiB of record contents and 4 MiB
of tree listing. Two names for one blob count twice. For large failures,
the check shows counts and up to two example paths per group. Projected
reasons longer than 8,192 characters carry a shortening notice. The pair
and verdict stay visible.

An over-limit ledger or a missing, stale, malformed or ambiguous review
fails the PR check. Run `git ls-tree -l <head-sha> -- .allow/review-dispositions/`
to check sizes and find the path for a temporary name like
`record-2-<object-id>.json`. Compare the base, merge base and digest in the check summary
with the reviewed pair. If the source or base moved, review the new pair
and retain the updated decision. A fresh record alone cannot make a stale
review current.

A green push job means the publisher completed its work. Check the
`review-readiness` result on the exact PR head before enqueue. If the
publisher could not read the inputs or observed the PR changing, it can
leave an older check in place. An incomplete tree listing or a blob whose
length differs from its tree entry also stops publication for that PR.
Verify the current head and the most recent publisher run before relying
on the result.

To check both parts locally without writing a GitHub check, run the
adapter tests and the digest test. The first uses stubbed services. The
second makes commits in a temporary repository, with Git's repository
settings cleared so that a hook cannot redirect writes into your checkout.

```bash
bash scripts/test-project-review-readiness.sh
bash scripts/test-review-readiness-digest-stability.sh
```

## Mainline

The `dependency-graph-delta` job compares the commit before a push to the
commit that landed. Pull requests and merge groups use their own event bases.
If no manifest, lockfile, topology, feature or dependency policy changed,
the job reports `not applicable` and skips the upload. For a changed input,
download the `dependency-graph-delta` artifact to review the JSON delta
and Markdown evidence summary.

The PR job takes its comparison script from the same merge commit as the
workflow. For an older branch, GitHub can test a merge with a newer `main`
while the event still names an earlier comparison base. The job verifies
the exact merge checkout, the submitted head as its second parent, and
the event base as the first parent or one of its ancestors. It then runs
the script at the submitted head against the original event base. This
keeps changes made only on `main` out of the PR report. A merge group
compares its base with the entire queued change.

For a single-commit push, check out the landed commit and replay the job locally.

```bash
GITHUB_BASE_SHA="$(git rev-parse HEAD^)" bash scripts/check-dependency-graph-delta.sh
```

For multiple commits, set `GITHUB_BASE_SHA` to the push event's `before` SHA.
A local run without a base uses the merge base with `origin/main`, which may
already point to the same commit.

Use the check workflow on `main`:

```bash
cargo-allow audit \
  --format json \
  --output target/cargo-allow/audit.json

cargo-allow audit \
  --format html \
  --output target/cargo-allow/audit.html

cargo-allow check \
  --mode no-new \
  --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md

cargo-allow check \
  --mode no-new \
  --format sarif \
  --output target/cargo-allow/check.sarif
```

The JSON audit is useful for machines and future trend reporting. The HTML
audit is a static human-readable artifact for maintainers and auditors. The
receipt is the durable CI claim for the current source exception ledger. SARIF
output contains non-matched source-tree outcomes for code-scanning surfaces; it
does not include proof-tool results or build-derived findings. SARIF run
properties may include advisory policy/evidence-health counts such as
`policy_missing_evidence`, `broken_evidence_links`, and
`weak_evidence_references`, but those counts are run context rather than
synthetic code-scanning results. When repair work exists, SARIF run properties
may also include an `evidence_repair_queues` array with the matching
`cargo-allow worklist ... --format json` commands.
Finding-backed SARIF results also include `partialFingerprints` derived from
the normalized snippet, normalized path, source line, and structural finding
identity so code-scanning consumers can deduplicate stable findings while still
detecting movement. Each run includes a stable `automationDetails.id` for the
command and an `invocations` record with execution status and UTC start/end
timestamps. These fingerprints identify scanner observations; they do not
prove that an unsafe construct or policy exception is correct.

For cargo-allow's own repository, CI also emits opt-in spec-system profile
artifacts:

```bash
cargo test --doc --workspace
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
```

These docs gates are part of cargo-allow's self-hosting proof surface. They
verify crate documentation and rustdoc warnings, but they do not broaden the
source-tree scan or make cargo-allow execute proof providers.

```bash
cargo-allow check \
  --profile spec-system \
  --mode audit \
  --format json \
  --output target/cargo-allow/spec-system.json

cargo-allow check \
  --profile spec-system \
  --mode audit \
  --format markdown \
  --output target/cargo-allow/spec-system.md
```

This is dogfood for the repo's source-of-truth graph. The profile currently
runs in blocking posture for selected structural findings in this repo. That
does not make spec-system validation part of default cargo-allow behavior, and
it does not execute proof commands.

For adoption details, see
[Run the spec-system profile in CI](how-to/run-spec-system-in-ci.md).

## Release

Tag pushes matching `v*` trigger the [Release
workflow](../.github/workflows/release.yml). The workflow runs preflight checks,
processes and verifies the topology-derived thirteen-row cargo-allow candidate,
and creates a GitHub Release from `docs/release/github/vX.Y.Z.md` when that file
exists. The release identity — including the GitHub prerelease posture — comes
from the typed `cargo-allow release-identity` projection validated in the
preflight job, so an `-rc.N` tag publishes as a prerelease and a stable tag
publishes as a full release; no workflow step infers the channel itself.
Before any cargo-allow upload, the workflow derives the
three selected shared rows from the V2 topology and enforces a shared-first,
commit/tree/topology-bound read-only registry preflight proving
`AlreadyPublishedExact` and checksum equality. A missing or malformed result
fails closed. With that precondition
satisfied, the expected missing uploads are the ten cargo-allow-family rows.
The distinct publication of twelve `0.1.0` namespace rows is historical
([reconciliation](release/README.md#historical-namespace-publication)).
No main push can authorize or restart it.

See [Release Operations](release/README.md) for Trusted Publishing setup, manual
dry-run via workflow dispatch, and the manual publish fallback.

Copy-paste shape for an optional profile artifact:

```yaml
- name: cargo-allow spec-system artifact
  run: |
    cargo-allow check \
      --profile spec-system \
      --mode audit \
      --format json \
      --output target/cargo-allow/spec-system.json
    cargo-allow worklist \
      --profile spec-system \
      --format json \
      --output target/cargo-allow/spec-system-worklist.json

- uses: actions/upload-artifact@v7.0.1
  if: always()
  with:
    name: cargo-allow
    path: target/cargo-allow/
```

## Artifacts

Upload `target/cargo-allow/` even on failure. The report and receipt explain
which exception changed, whether the change was unmatched or stale, and the
claim boundary for the command.

Broken local evidence links should be treated as failing gate signals, not as
missing artifacts. `cargo-allow check` fails closed when retained policy points
to missing, symlinked, directory, or out-of-tree local evidence. Reporting
commands such as `audit`, `diff`, `list`, `explain`, `worklist`, `propose`, and
`prune --stale` dry-run can still emit artifacts that identify the broken links
so maintainers can repair them in the next PR.
