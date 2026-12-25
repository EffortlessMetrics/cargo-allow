# Getting Started

This tutorial is the executable first-hour journey: choose a product channel,
verify install prerequisites, run `doctor` and `audit`, then take **one**
bootstrap path (`init` **or** `propose`), gate with `check --mode no-new`, and
hand off to list / explain / why / worklist.

`cargo-allow` scans repository files without executing project code. The steps
below do not require Cargo metadata, compilation, rustc, Clippy, build scripts,
proc macro expansion, or proof-tool execution against the **target** repository.

Executable proof for this journey lives in
`crates/cargo-allow/tests/first_hour_adoption.rs` and the checked step inventory
at [`docs/dogfood/fixtures/getting-started/step-inventory.toml`](dogfood/fixtures/getting-started/step-inventory.toml).
Expected-output markers are validated against the just-built binary in that
same test (they are not hand-copied from stale receipts).

The recurring policy and selector terms in this guide are defined in the
[cargo-allow glossary](glossary.md).

## 0. Choose a product channel

| Channel | How you invoke cargo-allow | Commands this guide treats as ordinary |
| --- | --- | --- |
| **Published** `0.1.11` | `cargo install cargo-allow --version 0.1.11 --locked` then `cargo-allow …` | `doctor`, `audit`, `init`, `propose`, `check`, `list`, `explain`, `why`, `worklist`, `diff`, `add`, `refresh`, `prune` |
| **Prerelease** `0.2.0-rc.1` | `cargo install cargo-allow --version 0.2.0-rc.1 --locked` then `cargo-allow …` | Published set plus the adoption-plan workflow (`adopt`) |
| **Source candidate** (this checkout / current `main`) | `cargo run -p cargo-allow -- …` | Prerelease set plus any later explicitly labeled unreleased surfaces (currently `--artifact-dir`/`--emit` artifact emission; verified absent from the published `0.2.0-rc.1` binary, #4567) |

Already have the unpublished 0.2 candidate installed in isolation?
[Try a failing check and fix it](how-to/check-installed-candidate.md)
in a temporary Git repository. The example needs no Cargo project.

Mechanical published-vs-candidate command registry enforcement uses the offline
snapshot
[`published-command-registry.toml`](dogfood/fixtures/getting-started/published-command-registry.toml)
(`cargo-allow.published-quick-start.v1`). Do not copy a source-candidate-only
command into a Published install path. Installed-binary execution of these
snippets remains [#2278](https://github.com/EffortlessMetrics/cargo-allow/issues/2278).

## 1. Install prerequisites

- For a fresh locked install of published `0.1.11`, use **Rust 1.88.0 or
  newer**. The manifest declares 1.85, but the locked version of
  [allow-policy](https://github.com/EffortlessMetrics/cargo-allow/blob/d6b146b21a73613cc722297f21928bbd1ee54062/crates/allow-policy/src/entry_validation.rs#L115-L119)
  uses a let chain. Rust 1.85 through 1.87 reject this syntax with `E0658`.
- For the `0.2.0-rc.1` prerelease and the `0.2.0` source candidate (this
  checkout / current `main`): **Rust 1.95 or newer** (workspace `rust-version`)
  to build, install, or run cargo-allow itself.
- Installing from crates.io or from source may need a **C toolchain** because
  cargo-allow's own parser dependencies compile native code.
- Scanning a target repository still does **not** build or execute that
  repository. Do not conflate cargo-allow's build prerequisites with its
  no-build scan claim.

Published install:

```bash
cargo install cargo-allow --version 0.1.11 --locked
```

Source-candidate invoke (from this repository):

```bash
cargo run -p cargo-allow -- doctor
```

### 2a. Get one current adoption recommendation (source candidate)

With the source-candidate binary, run `cargo-allow adopt` in the target
repository for one recommendation. This experimental command has read-only
access to policy and never executes the suggested step. Scans may cache
results under `target/cargo-allow/`. Use `cargo-allow --help` to find the
commands that preview or write policy and `cargo-allow reference` to see
the full command groups and options.

From the cargo-allow checkout, the following examples inspect the checkout
itself. Add `--root /path/to/your/repo` to select a different target.

```bash
cargo run -p cargo-allow -- adopt
cargo run -p cargo-allow -- adopt --format json --output target/cargo-allow/adoption-plan.json
```

Human output opens with the summary frame — `Outcome:`, `Why:`, `Subject:`,
`Coverage:`, `Next:`, `Writes:`, `Then:`, and `Not proven:` — followed by the
plan body, which carries `Repository state:` (the disposition of the scanned
tree), exactly one `Recommended next step:`, an explicit `Writes:` line
for the plan's own target, and a rollback statement.

On the source candidate, `Run:` repeats the executable command from
`Next:`. It includes the inspected `--root` and any explicit `--config`.
Use the same binary for the next step. From the cargo-allow checkout,
replace the leading `cargo-allow` with `cargo run -p cargo-allow --`
and keep all the arguments. A `propose` preview might look like this.

```bash
cargo run -p cargo-allow -- propose --root /path/to/your/repo
```

When the plan needs a choice, read `Input needed:`. Use the read-only
`Inspect:` command, when shown, to find the entry or location. For a
new finding, that runs `cargo-allow worklist --status new` against the
same repository. Choose a location for
[`why`](#receipt-one-finding-source-candidate-plan-then-apply).

For strict defaults on a clean tree without a policy, run
`cargo-allow adopt --strict`. On the source candidate, the suggested
`init --dry-run --strict` previews the starter policy. Review the target
and defaults, then follow `Next:` to write it. The write keeps `--strict`
and the selected target. In Git, stage the reviewed file before running
`check --mode strict` so the scan can see the policy's own receipt.
If Git tracks a missing `policy/allow.toml`, review the deletion with
`git status -- policy/allow.toml` before deciding whether to restore it.
If the default location is occupied or unusable, inspect it with
`cargo-allow doctor --require-clean` or select an existing policy with
`--config`. A manual preview that says `would keep` leaves the file unchanged.
For a custom `--config`, choose a trackable file inside the repository,
such as `policy/team.toml`. The source candidate uses the scanner's file
family for a new ledger's own receipt. `init` checks that the rule can
match before offering or writing the policy. If it rejects a path under
`target/`, a Rust source path or a name containing a glob pattern, retry
the preview with a simple path under `policy/`. For a nested checkout, set
`--root` to that checkout. The outer repository cannot stage its ledger.
If Git ignores a new policy, review the ignore rule or choose a path Git
can track before running the gate.

The JSON artifact `cargo-allow.core-adoption-plan.v1` is portable across
checkout paths. Its action templates can contain placeholders. For local
execution, use a `command` action in the
[command summary](schemas/README.md#common-command-summary) and pass its
argument array directly to the program. The `0.2.0-rc.1`
prerelease also has `adopt`. With published `0.1.11`, skip to `doctor`.

The `0.2.0-rc.1` prerelease is published on crates.io; you can install it
directly. Do not copy unreleased source-candidate crate versions into install
commands until they are published.

## 2. Check setup (`doctor`)

Run from the repository root (or pass `--root`):

```bash
cargo-allow doctor
```

With **no policy yet**, look for these markers across channels.

```text
config: not found
inventory: source_tree/source_syntax
Claim boundary: scanned source-tree/source syntax only
```

On the source candidate, `doctor` and the missing-policy error from
`check` offer `cargo-allow init --dry-run --root …` when discovery finds
no ledger. Check the root before copying the preview. An older binary may
suggest `init` without `--dry-run`, which writes a policy. Use
`cargo-allow audit` from the repository root to see findings first.

If discovery skips a file in another policy format, leave it in place.
Pass `--config` with the path to a cargo-allow policy. Relative paths
start at the selected root. If the selected policy fails to parse,
inspect the reported file before trying setup again.

Scripts and the first-hour test use the JSON identity below.

```text
"schema_id": "cargo-allow.doctor.v1"
"command": "doctor"
```

`doctor` reports the source-tree root, inventory mode, policy path, scanner
limitations, and local evidence-health diagnostics. It does not build the
project.

## 2b. Inspect scanner capabilities

Before choosing a policy or interpreting a finding, inspect the capability
matrix that the current source-candidate binary carries:

```bash
cargo run -p cargo-allow -- capabilities
cargo run -p cargo-allow -- capabilities --format json
cargo run -p cargo-allow -- capabilities --class not-included
cargo run -p cargo-allow -- capabilities --root . --config policy/allow.toml --format json
```

Run these Cargo commands from the cargo-allow source checkout. The first
three examples need no policy ledger. The fourth reads this checkout's
`policy/allow.toml`. To inspect another repository, replace `--root .` with
`--root /path/to/your/repo`. If that repository has no ledger, the fourth
command reports `error[E0003_INVALID_POLICY]` (exit 1). Choose a bootstrap
path in §4 and rerun it after creating the policy.

This is a current source-candidate command; the published `0.1.11` binary
predates this matrix and does not expose it yet.

The JSON form is `cargo-allow.sensor-capabilities.v1` and lists the owning
module, selected input, analysis class, completeness model, limitations,
supported claims, excluded claims, fixtures, and documentation anchors for
each built-in finding family. `not_included` rows are explicit exclusions, not
clean-scan results. This command describes source-tree observations; it does
not add compilation, type, macro-expansion, MIR, runtime, or test-adequacy
analysis.

When a repository defines custom file-family rules in its policy, provide the
source-tree root and policy path to include them in the JSON projection. These
rows appear under `configured_file_families` and identify the rule id, family,
glob, and configured path-presence support. They do not claim file-content
safety or any compilation, type, flow, runtime, or test-adequacy behavior. If
no root or policy is supplied, the command reports the static catalog only;
when a supplied policy is invalid, the command fails instead of presenting a
partial configured catalog.

## 3. Audit current exceptions

```bash
cargo-allow audit
```

`audit` is advisory. It surfaces syntax-visible exception surfaces (unsafe,
panic-family, indexing/slicing, lint suppressions, non-Rust tracked files,
stale/expired policy rows, broad selectors, `baseline_debt`, and evidence-health
issues) without failing the process for unreceipted findings alone.

### Expected audit output

The full report contains additional inventory and claim-boundary fields. These
stable JSON excerpts show the markers to look for when checking the first run:

Clean audit:

```json
{
  "command": "audit",
  "status": "passed",
  "summary": { "findings": 0, "new": 0 }
}
```

Audit with one unreceipted finding:

```json
{
  "command": "audit",
  "status": "passed",
  "summary": { "new": 1 }
}
```

An advisory audit can pass while reporting findings. Choose a bootstrap path
only after reviewing what the audit found; do not treat `status: "passed"` as
approval of an unreceipted exception.

The clean example uses a repository with only a tracked Rust source file.
With a tracked `Cargo.toml`, the default audit also reports a
`non_rust_file.package_metadata` finding. A starter ledger from `init`
leaves that manifest for you to review. A full `propose` preview can
include it as temporary `baseline_debt`.

### Choose a report format

`audit`, `check`, and `diff` support these report formats:

| Format | Use it for |
| --- | --- |
| `human` (default) | Readable terminal output. |
| `markdown` or `md` | Reviewer summaries and checked-in or uploaded reports. |
| `json` | Scripts, automation, and versioned receipts. |
| `html` | A static report for maintainers or auditors. |
| `sarif` | Code-scanning integrations; it contains source-tree outcomes, not build or proof-tool results. |

Save a report with `--output`. The second example requires a policy from
[step 4](#4-choose-one-bootstrap-path) or an existing ledger.

```bash
cargo-allow audit --format html --output target/cargo-allow/audit.html
cargo-allow check --mode no-new --format sarif --output target/cargo-allow/check.sarif
```

Use the full `markdown` spelling in shared documentation; `md` is a supported
CLI alias for interactive use.

### What the default check counts

In 0.2.x the default covers Rust syntax **and** tracked files. A test
assertion, a manifest and a Markdown file can each need a decision.
A file finding tells you which path was added and how cargo-allow classified
it. It cannot tell you whether the contents are safe. The same defaults
apply to new and existing ledgers. No profile migration is required.

Here is the first check on a small synthetic library after `init` and
staging the starter policy. All three files are tracked.

| Path | What the check found | Why |
| --- | --- | --- |
| `src/lib.rs` | 1 new | An `assert!` inside a test counts as a panic finding. |
| `Cargo.toml` | 1 new | The manifest needs a decision about file presence. |
| `policy/allow.toml` | 1 matched | The starter policy records its own path. |

Expect **two new findings** and exit code 1 from `check --mode no-new`.
This is a working check. Use `worklist` to inspect the rows. Review the
test assertion in context and decide whether the manifest belongs in the
repository. If you need to focus on one kind, try `check --kind panic`.
Run the full check again before treating the repository as passing.

In the [larger synthetic example](audits/default-sensor-burden-2026-09.md),
the starter policy leaves eight new findings across eight files. A fresh
tracked Markdown note still produces a new finding after the existing
files have been accounted for. A passing baseline can contain temporary
debt or stale entries. Review ownership, reason, scope and expiry before
keeping a proposed row.

### Branch A — clean / zero findings

When the audit summary shows no findings (JSON markers including
`"command": "audit"`, `"findings": 0`, and `"new": 0`), **do not manufacture baseline debt**.
Wire CI later with `check --mode no-new` only after you deliberately create a
policy (`init` for a starter ledger, or keep scanning advisory until you
need a gate).

### Branch B — retained findings

Continue to step 4 and choose **one** bootstrap path. Fixture markers for one
unreceipted finding include `"command": "audit"`, `"new": 1`, and
`"status": "passed"`.

The claim is scoped to scanned source-tree inventory. It is not a proof that no
exception exists outside the syntax-visible surface cargo-allow scanned.

## 4. Choose ONE bootstrap path

```text
Choose ONE bootstrap path:
- init: small/strict repository (starter ledger, no generated debt)
- propose: existing repository with retained debt (preview, then reviewed write)
```

### `init` — small / strict repository

Preview the starter policy with `cargo-allow init --dry-run`. When you are
ready to create the ledger, run

```bash
cargo-allow init --root .
```

This creates `policy/allow.toml` with workspace defaults and no generated
debt. Use `init --strict` for strict defaults. Choose this path when the
tree is clean or you want to receipt findings one by one with `add` later.

**Expect a failed first check if the audit found existing exceptions.**
After `init`, those findings still appear as `new: unreceipted`. Fix or
review them one by one. To start with a temporary baseline, choose
`propose` before creating a ledger.

### `propose` — existing debt (preview, then write)

Run `propose` on its own and omit `--write` to preview the proposed ledger.

```bash
cargo-allow propose
```

The default limit is 50 new findings. Compare the preview with your audit.
On the source candidate, a `truncated` message tells you how many more
findings remain. Run `cargo-allow propose --max 0` to preview all eligible
entries. Check for skipped findings too. Removing the limit leaves policy
exclusions in place.

Review the owner, scope and expiry. Use the same flags when saving the
baseline that you used for the preview. For the default limit, run

```bash
cargo-allow propose --write policy/allow.toml
```

If you reviewed all entries with `--max 0`, include `--max 0` on the
write too. In Git, stage the reviewed ledger before checking it. On the
source candidate both `init` and `propose --write` require a filename
they can record exactly. Use UTF-8 and avoid literal backslashes on Unix.
Give the file's name without a trailing slash. Neither command replaces a
symbolic link to a file, even with `--force`. For a path through an in-tree
directory link, `init` shows the real file to stage with Git.

Run the examples from your target repository. If you run the source
candidate from another directory, `--write` resolves relative to that
directory. Use an absolute path inside the selected `--root`. After a
write, review the candidate first. The `Then:` check uses the written
policy and keeps `--include-untracked` if you supplied it. A kind filter
limits the proposal only. The gate checks all kinds.

For automation, write the machine-readable summary separately from the policy
candidate:

```bash
cargo-allow propose \
  --summary-format json \
  --summary-output target/cargo-allow/propose.json
```

Omitting `--write` keeps the policy in preview mode. The JSON file records
the result for review. Use separate filenames for preview and write reports,
especially when `--include-untracked` can pick up the first report.

On the source candidate, the preview reports counts. Save the policy first
to get worklist commands for its entries. The follow-up commands in the
terminal and JSON use the file you wrote, even if `--config` selected a
different input. They keep the inspected root and `--include-untracked` when
requested. If a path cannot be quoted safely, use the structured arguments
in [the command summary](schemas/README.md#common-command-summary) when
available, or select the same paths manually.

Generated entries use `classification = "baseline_debt"`. Treat that as a queue
for review, narrowing, evidence, or removal. Do not convert generated debt into
approval just to pass CI.

`check` needs a policy path (default discovery or `--config`). Running
`check --mode no-new` with no policy fails closed and tells you to `init` or
pass `--config`.

When `--config` is omitted, discovery starts at the requested source-tree root
and walks upward. At each directory it checks `Cargo.toml` source text first:
`[package.metadata.cargo-allow] config = "..."` wins over
`[workspace.metadata.cargo-allow] config = "..."` in the same manifest. The
metadata path must be a non-empty relative path without `..`. If no metadata
path is selected, cargo-allow retains its conventional order:
`policy/cargo-allow.toml`, `policy/allow.toml`, `.cargo/allow.toml`, then
`allow.toml`. This reads committed manifest text; it does not invoke Cargo
metadata or infer workspace membership. The complete source-exception,
spec-system profile, and federation precedence contract is in
[Configuration Discovery](source-exception-ledger.md#configuration-discovery).

### Keep a custom policy in follow-up commands

If your ledger lives at `review/team.toml`, pass that path explicitly.
For example, from the repository root with the source candidate on your path, run

```bash
cargo-allow audit --config review/team.toml --include-untracked
```

Read `Next:` for the suggested review step. With complete coverage and
a usable ledger, `Then:` shows the full no-new check. Without a ledger, a complete
audit points you to `adopt` for a read-only preview. The worklist and check
commands carry the selected root, policy override and `--include-untracked`,
so you can run them from another directory. When discovery succeeds,
the follow-up check names the selected ledger even if your shell sets
`CARGO_ALLOW_CONFIG`. These commands read the files as they exist when
you run them. If the root or policy path cannot be represented as UTF-8,
review the report with the original paths. Even a clean audit leaves the
choice of command to you in that case.

Before you have a ledger, you can save a single report with
`cargo-allow audit --format markdown --output target/cargo-allow/first.md`.
An artifact set requested with `--emit` needs a policy identity. Without one,
the command fails even if individual reports were written.

If the registry in `.allow/config.toml` is invalid, a fallback ledger can
match every finding while the normal gate still fails. Repair the registry,
clear `CARGO_ALLOW_CONFIG` and run `cargo-allow check --mode no-new` from
the repository root. Passing `--config` to force the fallback ledger can
hide the registry error. A comparison between commits (`diff --head`)
cannot establish which ledger your checkout selects. Confirm the checkout
before running its gate. If you intentionally compared a specific ledger
with `--config`, the suggested check keeps that choice.

For a staged failure, review `git diff --cached` in the selected repository.
The worklist reads the working tree, which can contain different changes.
Keep the requested policy, kind and inventory together when you investigate.
Markdown and HTML reports show the selected next step when the usual
repair commands would use different inputs. This includes files saved
with `--emit markdown,html`. A check that writes only a receipt to the
requested path still keeps stdout quiet when it saves those reports.

### Find what failed in a long report

When a check fails, look at the first non-matched rows. The terminal,
Markdown and HTML reports show explicitly denied rows first, then blocking
findings, then routine reminders. That order applies before each display limit.

- The terminal shows up to 80 distinct rows and Markdown shows up to 100.
  Both group identical messages with the same status and give a count.
- HTML shows up to 100 individual rows, including repeated messages.
- For the full list, use `--format json` and read the `outcomes` array.

For a shorter terminal report, add `--quiet`. A stale entry can be advisory
in `no-new` and still block a strict or release check. Quiet mode keeps
blocking rows and explicitly denied statuses, such as `--deny stale`.
With `--deny review_items`, it also keeps the rows that contribute to
the review count. Some policy checks add to that count without a separate
finding. The same display limit applies.

If all findings match but the check reports an invalid federation
configuration, review `.allow/config.toml` and the registered ledgers.
The fallback ledger alone cannot establish that the registry is valid.

### Save the next step for CI

For a working-tree check in the default human format, `--receipt <file>`
without `--output` keeps stdout empty and sends a short status to stderr.
Add `--command-summary-output <file>` to save the suggested action. Use
separate, fresh paths for these files.

```bash
cargo-allow check --mode no-new --config review/team.toml \
  --receipt target/cargo-allow/review.receipt.json \
  --command-summary-output target/cargo-allow/review.summary.json
```

Use the process exit status for the gate. When the summary contains a
command in `primary_action`, review its `program` and `args` together.
Pass each argument separately so spaces in the repository and policy paths
survive. To also stream the detailed report as JSON, add `--format json`.

## 5. Run the no-new check

Prerequisite: `policy/allow.toml` must exist from step 4's `init` or
`propose --write` path, unless you pass an explicit `--config` path.

If you use Git, review and stage the file with `git add -- policy/allow.toml`.
The default scan can then see the ledger itself. Check again after staging
any other files that you plan to commit.

On the **source candidate**, both bootstrap paths include a receipt for the
new ledger. It has `classification = "source_exception_policy"` and a
`review_after` date with no expiry. Until Git tracks it, this entry can appear
stale. Published `0.1.11` does not seed this entry. If the check reports
the policy file itself, review it like any other tracked file.

```bash
cargo-allow check --mode no-new
```

A passing check after `propose --write` or `init` on a clean tree includes

```text
Result: passed (enforcing)
```

JSON markers: `"command": "check"`, `"status": "passed"`, and summary `"new": 0`.

In the source candidate, the first `Outcome:` line on the terminal gives
the enforcing check's verdict. `Outcome: passed — advisory findings remain`
means the gate passed and there is still work to review. Run
`cargo-allow worklist` to see those items. The `--quiet` flag keeps the
summary, result and counts while hiding inventory and advisory details.
If coverage is incomplete, read `Why:` and `Coverage:` before drawing
conclusions about the rest of the repository.

When you use a custom policy on the source candidate, keep the
`--config` and `--root` options shown in `Next:` and `Then:`. For example,
`cargo-allow audit --config policy/team.toml --include-untracked` suggests
a no-new check that includes the same untracked files. The follow-up
worklist also uses that policy and inventory. `doctor` checks setup with
the default inventory and takes no `--include-untracked` flag.
The detailed report's remediation commands are examples. Run them from
the selected repository and keep any `--config` and `--include-untracked`
options from the original check.

Failing after one new in-scope exception includes:

```text
new: unreceipted …
Result: failed
```

JSON marker: `"status": "failed"`.

A passing check means the configured gate passed. Advisory and shadow
lanes can still report new findings. Before reporting no new unreceipted
findings, verify the [scan scope](claim-boundaries.md#current-valid-claims)
and confirm `summary.new = 0` in the JSON report from
`cargo-allow check --mode no-new --format json`. Keep the same policy and
inventory. The scan covers source syntax only.

### Check exactly what you staged

The default check reads working-tree edits. In the source candidate, run
`cargo-allow check --phase precommit --staged --mode no-new` to check
the Git index, including the staged policy, without later unstaged edits.

If the staged check fails, review the staged source and policy together.
`worklist` and `doctor` read the working tree, so they can look clean while
the staged check fails. Stage any fixes and repeat the same staged check.

For a handoff, review `git diff --cached` and record the `staged_identity`
from `cargo-allow check --staged-identity-only --format json`. Supply
`--expect-staged-identity <reviewed-identity>` alongside both staged flags.
If the identity changes, inspect the staged changes again before retrying.

## 6. Understand and repair

When a check failure or audit finding needs a deliberate decision, follow the
issue-first lifecycle in [Manage an exception](how-to/manage-an-exception.md):

| Intent | Command | Preview vs write |
| --- | --- | --- |
| Create a starter policy | `init` | Preview with `--dry-run`. Plain `init` writes `policy/allow.toml`. Use `--strict` for strict defaults. |
| Generate a baseline for review | `propose` | Preview by default. Save with `--write <path>`. |
| Preview a manually selected entry | `add` | Save a separate policy with `--write <new-path>` or edit the ledger with `--update`. |
| Receipt one new finding (source candidate) | `why --plan` then `add --from-plan --update` | Review the plan file before applying it. `--from-plan` requires `--update` and conflicts with `--write`. |
| Refresh one location | `refresh --allow-id=allow-0001 --dry-run` | Use the ID of the entry that moved. Keep that ID and replace `--dry-run` with `--write` after review. |
| Refresh all drifted locations (source candidate) | `refresh --all` | Preview with `--dry-run`. Apply with `--write`. |
| Remove stale entries | `prune --stale` | Preview with `--dry-run`. Apply with `--write`. |
| Repair the source | Edit the code, then rerun `check` | Leaves policy unchanged. |

Start with `list` or `worklist`. For `explain`, replace the example ID
with one from `list`. For `why`, use the kind, path and line from your
actual finding.

```bash
cargo-allow list
cargo-allow explain allow-0001
cargo-allow worklist --format json
```

Keep the option separators in copied commands. For a policy called
`-team.toml` and an entry called `--help`, run
`cargo-allow explain --config=-team.toml -- --help`. The final argument
is the entry ID.

To diagnose a new panic finding, use its path and line. On published
`0.1.11`, worklist items omit the line. Find the matching entry in
`findings` from `cargo-allow audit --format json`. Confirm the location
in the source before running `why`.

```bash
cargo-allow why --kind panic --path src/lib.rs --line 1
```

On the **source candidate**, a manual `add` without `--write` or `--update`
prints a candidate to stdout. To save it for review, give `--write` a new
path. The suggested check uses that file. If you included untracked files,
keep `--include-untracked` when you inspect, refresh or prune an entry.

### Receipt one finding: source-candidate plan-then-apply

Use the **source candidate** binary in the repository you want to change.
Published `0.1.11` lacks the plan flags. This example assumes an existing
ledger and a new panic finding at `src/lib.rs:1`. Use the coordinates you
confirmed above. Before planning, make sure `docs/design.md` exists, is
tracked by Git and documents the exception, or choose relevant evidence
for your finding.

```bash
cargo-allow why \
  --kind panic --path src/lib.rs --line 1 \
  --plan target/cargo-allow/add-plan.json
```

If planning fails, stop. A previous plan may still exist at that path.
Retry with an unused `--plan` path. Open the file the successful command
wrote and verify the repository, policy and finding.

The `add` example in the explanation and in `proof_plans` uses `--dry-run`.
It previews the example values and leaves the ledger unchanged. The next
command **updates the ledger**. Pass the exact file you reviewed to
`--from-plan`, replacing the example path if it changed. Supply your own
owner, reason and evidence.

```bash
cargo-allow add \
  --from-plan target/cargo-allow/add-plan.json \
  --update \
  --owner core \
  --reason "bounded fixture exception" \
  --evidence doc:docs/design.md \
  --summary-format json \
  --summary-output target/cargo-allow/add-application.json
```

Recheck the individual finding and the whole repository.

```bash
cargo-allow why --kind panic --path src/lib.rs --line 1

cargo-allow check --mode no-new \
  --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
```

**If the plan fails to apply**

- For the ledger, `why --plan` is read-only and `New`-only. It writes a plan file.
  `add --from-plan --update` checks the plan against the live tree before
  one atomic ledger write. A stale plan leaves the ledger unchanged.
- If the same finding moved and the CLI can identify it, review the suggested
  `why --plan` command. If the finding is gone, ambiguous or replaced, inspect
  `cargo-allow audit --format json` before choosing a target. Keep the same
  `--root`, `--config` and `--include-untracked` settings. Review any new
  plan before applying it.
- With the default inventory, a missing or untracked `doc:` file causes
  `error[E0007_ARTIFACT]`. Check the path before creating or tracking a file.
  For existing ledger entries, use `cargo-allow worklist --broken-evidence`
  to locate the reference. In the source candidate, `local_file_missing`
  means the file is absent. `local_file_not_inventoried` means it exists
  outside the default inventory. Inspect it locally with
  `cargo-allow explain --include-untracked -- allow-0001` using the ID from
  `list`. On the source candidate, `doctor --require-clean`
  exits 1 for a broken local reference and points to the affected entries
  in the selected policy. After repairing the path or tracking the file,
  run it again with the same `--root` and `--config`.
  Tracking a file can invalidate an existing plan.

**After a successful write**

The targeted recheck with `why` should show `status: matched` for that
finding. Run `check --mode no-new` for the CI-grade repository proof. If it reports
`docs/design.md` as a new `non_rust_file.documentation` finding, review and
account for that file in the same change.

Full lifecycle detail, including the expert `add --update` shortcut, is in
[Manage an exception](how-to/manage-an-exception.md).

## 7. Reset / uninstall

To undo a cargo-allow adoption, restore or delete `policy/allow.toml` with
Git, revert any adoption-specific CI changes, and remove generated
`target/cargo-allow/` reports if they are no longer needed. Remove optional
`.allow/` profile files only when cargo-allow installed them and nothing
else uses them.

To remove the installed binary from your machine:

`cargo uninstall cargo-allow`

The binary uninstall does not change repository policy or CI files. For the
ownership map and a safe order of operations, see [Rollback cargo-allow
adoption](how-to/rollback-cargo-allow-adoption.md).

## Terminology (first use)

- **`baseline_debt`**: generated adoption classification; a review queue, not
  approval.
- **selector / structural identity**: how a ledger row matches a syntax-visible
  finding (AST kind, path, fingerprints) rather than a fragile line-only guess.
- **`review_after` / `expires`**: live lifecycle thresholds. Once the current
  date reaches `review_after`, the entry is `review_due`; after an `expires`
  date passes, it is `expired`. These statuses surface in `list` / `worklist` /
  check summaries; they do not auto-extend or mutate the policy.
  The candidate/unreleased `cargo-allow cadence --as-of <YYYY-MM-DD>` surface
  is the read-only lifecycle counterpart of `worklist`: it classifies every
  entry into exactly one of `current`, `review_due_soon`, `review_overdue`,
  `expiring`, `expired`, or `invalid` at that one date (default: the ambient
  UTC day), reusing the same match-engine boundaries, and states the required
  disposition per row. It schedules owner work; it never gates `check`/`diff`
  and never mutates policy.
- **stale vs location drift**: unused or unmatched receipts versus matched
  findings whose `last_seen` location moved.
- **evidence reference**: `doc:`, `test:`, `issue:`, … pointers checked for
  presence or reported as traceability without running external tools.
  Local-file pointers (`doc:`, `spec:`, …) are checked against the default
  source-tree inventory, so an `add --evidence doc:<path>` reference
  requires the file to exist and be git-tracked when the plan is applied.
- **occurrence headroom**: how many matching findings a receipt may still cover;
  prefer narrowing or source repair over silently widening.

More detail: [source-exception-ledger.md](source-exception-ledger.md) and the
[cargo-allow glossary](glossary.md).

## Policy entry shape

**Illustrative only** — the `allow-0042` / `crates/parser/src/span.rs` example
below is not a runnable path in this repository. For a live bootstrap that
creates a real allow ID, run the first-hour test fixture
(`crates/cargo-allow/tests/first_hour_adoption.rs`) or follow
[Manage an exception](how-to/manage-an-exception.md) against your own tree.

Always use forward slashes in `path` and `glob` values, even on Windows.

```toml
[[allow]]
id = "allow-0042"
kind = "panic"
family = "indexing_slicing"
path = "crates/parser/src/span.rs"
owner = "parser"
classification = "validated_span_invariant"
reason = "Parser validates TextRange before slicing."
created = "2026-06-01"
review_after = "2026-09-01"
evidence = [
  "doc:docs/safety/parser-spans.md",
  "test:parser_rejects_invalid_text_range",
]

[allow.selector]
ast_kind = "index_expr"
container = "slice_checked_text_range"
```

Local-file evidence such as `doc:`, `spec:`, `adr:`, `ripr:`,
`unsafe-review:`, and `coverage:` can be checked for presence. Traceability
references such as `test:`, `cargo:`, `issue:`, `pr:`, and `legacy-policy:` are
reported without running tools or contacting services.

## Next workflows

- Review a pull request: `cargo-allow diff --base origin/main`
- Generate agent work: `cargo-allow worklist --format json`
- Schedule lifecycle review work (source-candidate-only, not in `0.1.11`):
  `cargo-allow cadence --as-of <YYYY-MM-DD> --format json`
  ([agent cadence prompt](agents/cargo-allow-cadence.md))
- Read claim boundaries: [claim-boundaries.md](claim-boundaries.md)
- Read the ledger model: [source-exception-ledger.md](source-exception-ledger.md)
- Channel synchronization follow-up: keep
  [`published-command-registry.toml`](dogfood/fixtures/getting-started/published-command-registry.toml)
  in sync when promoting the next crates.io release ([#2364](https://github.com/EffortlessMetrics/cargo-allow/issues/2364))
- Installed-package journey: [#2278](https://github.com/EffortlessMetrics/cargo-allow/issues/2278)

## Checked step inventory

Stable step IDs shared with
[`step-inventory.toml`](dogfood/fixtures/getting-started/step-inventory.toml)
and `crates/cargo-allow/tests/first_hour_adoption.rs` (consumable by #2278):

| Step ID | Stage |
| --- | --- |
| `channel_select` | Choose published vs source-candidate channel |
| `install_prereqs` | Rust 1.88.0+ (`0.1.11`) or Rust 1.95+ (`0.2.0-rc.1` / source candidate) / C toolchain for installing cargo-allow |
| `doctor_no_policy` | Healthy doctor with no policy yet |
| `adoption_plan` | Source-candidate read-only recommendation before `init` or `propose` |
| `audit_clean` | Clean audit; no manufactured baseline debt |
| `audit_with_finding` | Audit with retained findings → bootstrap choice |
| `bootstrap_init` | Strict `init` path |
| `bootstrap_propose_preview` | `propose` without `--write` |
| `bootstrap_propose_write` | `propose --write` baseline debt |
| `check_no_new_pass` | Passing baseline no-new check |
| `check_no_new_fail` | Failing no-new after new debt |
| `list_explain_worklist` | Published diagnosis commands |
| `why_published` | Published diagnosis with `cargo-allow why` |
| `receipt_plan` | Source-candidate `why --plan` (read-only plan artifact) |
| `receipt_apply` | Source-candidate `add --from-plan --update` (atomic write) |
| `receipt_targeted_recheck` | Source-candidate recheck of the one finding |
| `receipt_full_check` | Source-candidate full `check --mode no-new` proof |

## Per-product surfaces

This guide covers `cargo-allow`, the supported product. The optional
experimental products have their own independent documentation surfaces:

- [cargo-intent](products/cargo-intent/getting-started.md) — opt-in
  experimental intent and obligation compiler; not installed by default.
- [cargo-proof](products/cargo-proof/getting-started.md) — opt-in
  experimental exact-snapshot evidence orchestrator; not installed by
  default.

Their commands and artifacts are separate products with separate claim
boundaries; this guide does not describe them.
