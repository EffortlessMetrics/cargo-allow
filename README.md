<p align="center">
  <img src="docs/assets/cargo-allow-checkmark.svg" alt="cargo-allow green checkmark logo" width="96" height="96">
</p>

<h1 align="center">cargo-allow</h1>

<p align="center">
  <a href="https://github.com/EffortlessMetrics/cargo-allow/actions/workflows/ci.yml"><img src="https://github.com/EffortlessMetrics/cargo-allow/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI" /></a>
  <a href="https://github.com/EffortlessMetrics/cargo-allow/releases"><img src="https://img.shields.io/github/v/release/EffortlessMetrics/cargo-allow?display_name=tag&include_prereleases=true" alt="GitHub release" /></a>
  <a href="https://crates.io/crates/cargo-allow"><img src="https://img.shields.io/crates/v/cargo-allow.svg" alt="crates.io" /></a>
  <a href="https://crates.io/crates/cargo-allow"><img src="https://img.shields.io/crates/d/cargo-allow.svg?label=crates.io%20downloads" alt="crates.io downloads" /></a>
  <a href="https://docs.rs/cargo-allow"><img src="https://docs.rs/cargo-allow/badge.svg" alt="docs.rs" /></a>
</p>

<p align="center">
  <a href="https://doc.rust-lang.org/cargo/reference/manifest.html#the-rust-version-field"><img src="https://img.shields.io/badge/MSRV-1.95-blue.svg" alt="MSRV" /></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg" alt="License: MIT OR Apache-2.0" /></a>
</p>

<p align="center">
  <em>Source-tree exception ledger and policy scanner for Rust repositories.</em>
</p>

<!-- cargo-allow badges report repository automation state and package metadata.
They do not prove that no unsafe, panic, lint suppression, generated code, or
non-Rust exception exists outside the scanned source-tree/source-syntax surface.
Current reports may claim only that no new unreceipted findings were found in
scanned source-tree inventory. The GitHub release badge tracks the latest tag;
it does not prove release readiness for unreleased commits. -->

`cargo-allow` is a source-tree exception ledger and policy scanner for Rust repositories. It scans
repository files without executing project code, then checks syntax-visible
exceptions against `policy/allow.toml`.

Use it to find exceptions such as a new `.unwrap()`, see who accepted an
existing exception and why, and keep new unreviewed ones out of CI.

## The First Useful Run

**Published `0.1.11`** (`cargo install cargo-allow --version 0.1.11 --locked`).
Start in the repository you want to inspect. Neither command changes policy.

```bash
cargo-allow doctor
cargo-allow audit
```

With the **source candidate**, run `cargo-allow adopt` to get one next step. This
experimental command has read-only access to policy and explains what the
suggested step would write. The scan can cache results in `target/cargo-allow/`.
From the cargo-allow checkout, use

```bash
cargo run -p cargo-allow -- adopt --root /path/to/your/repo
```

The source candidate includes the inspected root and any explicit
`--config` in the suggested command. If it shows `Input needed:`,
[choose a finding or entry](docs/getting-started.md#2a-get-one-current-adoption-recommendation-source-candidate)
before making a change.

**Before writing policy**, review the findings. Preview a starter ledger with
`cargo-allow init --dry-run` or preview existing debt with `cargo-allow propose`.
Choose [one bootstrap path](docs/getting-started.md#4-choose-one-bootstrap-path).
Once a policy is in place, run `cargo-allow check --mode no-new` and use
`cargo-allow worklist` to investigate failures.

**What can make the first check fail?** The 0.2 source candidate keeps
the broad defaults. An assertion inside a test counts. So does the
presence of a tracked file such as `Cargo.toml` or a new Markdown guide.
File findings identify paths for review and say nothing about whether the
contents are safe. See [a three-file example](docs/getting-started.md#what-the-default-check-counts)
before deciding what to keep.

The [getting started guide](docs/getting-started.md) explains the channels,
prerequisites and expected output. See the
[published command registry](docs/dogfood/fixtures/getting-started/published-command-registry.toml)
for the exact `0.1.11` command set. The candidate's `cargo-allow --help` groups
commands by task and `cargo-allow reference` lists their options and maturity.

If a local or CI run fails closed, use the
[troubleshooting guide](docs/how-to/troubleshoot-cargo-allow.md) for the
symptom, meaning, and safest next command before changing policy.

## The Problem

Most repositories accumulate exceptions:

- `unsafe`
- `unwrap` / `expect` / `panic!`
- indexing and slicing
- `#[allow]` / `#[expect]`
- generated code
- scripts, workflows, docs, config, and other non-Rust tracked files

The hard part is not finding one exception. The hard part is keeping retained
exceptions owned, scoped, evidenced, reviewable, and difficult to silently
broaden.

`cargo-allow` is the ledger layer.

## What cargo-allow Does

`cargo-allow` scans source-tree inventory and compares findings to policy
receipts. The durable policy file is `policy/allow.toml`.

Core workflows (Published `0.1.11` and source candidate):

> Command maturity is channel-specific. See the [command maturity table](docs/status/SUPPORT_TIERS.md#command-maturity)
> before wiring a command into long-lived automation.

Choose a command for your task. Replace `allow-0042` with an ID from
`cargo-allow list`. For a new panic finding, use its actual file and line
in place of `src/lib.rs` and `42`.

```bash
cargo-allow doctor                    # validate local setup
cargo-allow audit                     # inventory exceptions and policy health
cargo-allow check --mode no-new       # CI gate for the exception ledger
cargo-allow diff --base origin/main   # PR-oriented report with git changed files
cargo-allow list                      # list allow entries
cargo-allow explain -- allow-0042     # explain one allow entry
cargo-allow why --kind panic --path src/lib.rs --line 42  # diagnose an unreceipted finding
cargo-allow add --kind panic --path src/lib.rs --line 42 --owner core --reason "reviewed invariant"  # preview
cargo-allow worklist --format json    # actionable work items
```

The source candidate and the `0.2.0-rc.1` prerelease include `adopt`.
Published `0.1.11` starts with `doctor` and `audit`.

Preview policy maintenance on either channel. Review the changes before
using `add --update`, `propose --write <path>`, `refresh --write` or
`prune --write`. Migration writes by default. Choose a new file with
`migrate --from <file> --out <new-file>` and review it separately.

```bash
cargo-allow propose                  # preview temporary baseline_debt entries
cargo-allow prune --stale            # preview stale entries
# Replace allow-0042 with the ID of an entry whose location changed.
cargo-allow refresh --allow-id=allow-0042 --dry-run
```

With the **source candidate**, you can also page long worklists and inspect
the experimental lifecycle review queue. These examples require features
absent from published `0.1.11`.

```bash
cargo-allow worklist --limit 10 --offset 20 --format json
cargo-allow cadence --as-of 2026-10-19 --format markdown  # lifecycle review queue at one as-of date
```

## What cargo-allow Does Not Claim

`cargo-allow` scans repository files directly. It may be installed as a Cargo
external subcommand, but the primary UX is the standalone `cargo-allow` binary.
`cargo allow ...` remains compatibility syntax for users who invoke it through
Cargo.

`cargo-allow` does not compile the project or execute repository code.
It does **not** require a successful build and does **not** invoke
Cargo metadata, Cargo commands, rustc, Clippy, build scripts, proc macros,
`cargo-deny`, `cargo-vet`, `ripr`, `unsafe-review`, or coverage tooling.
It does not require network access or GitHub APIs for its own scan.
`Cargo.toml` and `Cargo.lock` are files in the scanned source tree, not required
build metadata.

That no-build claim applies to the target repository. cargo-allow's own build
may compile native dependencies such as tree-sitter, so installing from source
or crates.io can require a C toolchain.

It does not require:

- Cargo metadata
- `cargo check` or `cargo test`
- rustc
- Clippy
- build scripts
- proc macro expansion
- dependency resolution
- type analysis
- MIR
- control-flow or data-flow analysis
- proof that unsafe code is correct
- proof that tests are adequate
- coverage proof
- network access
- GitHub API access

Other tools can provide evidence. `cargo-allow` owns the durable
source-exception ledger.

Advisory and shadow lanes can report new findings on a passing check.
Reviewers can make the following [claim](docs/claim-boundaries.md#current-valid-claims)
when `cargo-allow check --mode no-new --format json` passed, covered the
intended inventory and reported `summary.new = 0`.

```text
No new unreceipted findings were found in scanned source-tree inventory.
```

They must not claim that no unsafe, panic, lint suppression, or other exception
exists outside the syntax-visible surface that was scanned.

## Where cargo-allow Fits

`cargo-allow` is a source-syntax policy linter and durable exception ledger.
It is not a compiler wrapper, dependency-policy tool, type-aware analyzer, or
unsafe proof system.

```text
Clippy:
  flags code patterns.

cargo-deny / cargo-vet:
  govern dependency and supply-chain policy.

ripr / unsafe-review / coverage:
  can provide evidence for retained exceptions.

cargo-allow:
  owns the source-exception ledger: what is allowed, why, by whom, where,
  with what evidence, until when, and whether this PR weakened posture.
```

Other tools can provide evidence. `cargo-allow` owns the durable receipt.

## Quick Start

Most users start from the surface they already own.

| User type | First action | Main doc |
| --- | --- | --- |
| Maintainer | Run `cargo-allow doctor`, then `cargo-allow audit`. | [Getting started](docs/getting-started.md) |
| New adopter | Choose the closest path: source exceptions, no-new, spec-system, CI, or cross-repo rollout. | [Onboarding](docs/onboarding.md) |
| CI owner | Add `cargo-allow check --mode no-new` and upload the receipt. | [CI guide](docs/how-to/run-in-ci.md) |
| Reviewer | Run `cargo-allow diff --base origin/main`. | [PR posture](docs/pr-posture.md) |
| Auditor | Run `cargo-allow list`, `cargo-allow explain <id>`, and `cargo-allow why --kind <kind> --path <path> --line <line>` on Published `0.1.11`. | [Explain an allow](docs/how-to/explain-an-allow.md), [Explain why a finding](docs/how-to/explain-why-a-finding.md) |
| Migrator | Save a draft with `migrate --from <old-file> --out <new-file>`. | [Migration](docs/how-to/migrate-from-xtask.md) |
| Agent operator | Run `cargo-allow worklist --format json`. | [Agent worklists](docs/how-to/feed-agent-worklists.md) |
| Shell user | Generate experimental completions with the source candidate. | [Install shell completions](docs/how-to/install-shell-completions.md) |

## First Run

For a fresh locked build of published `0.1.11`, use Rust 1.88.0 or newer.
The [prerequisites](docs/getting-started.md#1-install-prerequisites) explain
why the manifest's 1.85 is too old. The source candidate requires Rust 1.95+.
Both require a C toolchain (GCC/Clang on Unix-like
systems or MSVC on Windows) for the tree-sitter parser. You can scan a
repository without building it.

Install:

```bash
cargo install cargo-allow --locked
```

For a specific published release:

```bash
cargo install cargo-allow --version 0.1.11 --locked
```

Use the latest published version shown on crates.io. Do not copy
release-candidate versions until they are published.

Check setup:

```bash
cargo-allow doctor
```

Inventory current exceptions:

```bash
cargo-allow audit
```

Choose **one** bootstrap path:

For a clean tree, preview the starter policy with `cargo-allow init --dry-run`.
To create it, run

```bash
cargo-allow init --root .
```

For an existing repo with retained findings, inspect `cargo-allow propose`.
By default it proposes up to 50 findings. For a larger baseline,
[preview all eligible entries](docs/getting-started.md#propose--existing-debt-preview-then-write)
with `--max 0` and repeat that flag when writing. If the default preview
covers what you want to keep and you have no ledger yet, run

```bash
cargo-allow propose --write policy/allow.toml
```

Both examples write to the same policy path. `init` creates a starter ledger
without accepting existing debt. Use `init --strict` to set strict defaults.
`propose --write` saves the generated baseline for review.

Review the ledger and stage it if you use Git (`git add -- policy/allow.toml`).
Then run the gate. A tracked `Cargo.toml` can be a finding even if your
Rust files are clean.

```bash
cargo-allow check --mode no-new
```

Review each remaining finding before accepting it. Narrow generated entries,
add evidence or remove the underlying debt.

For one new finding, follow [Manage an exception](docs/how-to/manage-an-exception.md).
With the **source candidate**, [plan the change and review it before applying](docs/getting-started.md#receipt-one-finding-source-candidate-plan-then-apply).
`why --plan` writes a plan file without changing policy. Track any local
evidence in Git before planning. After review, `add --from-plan --update`
rechecks the plan before writing the ledger. Repeat `why` for that finding
and `check --mode no-new` for the repository.

## CI

For pull requests:

```bash
cargo-allow diff \
  --base origin/main \
  --format markdown \
  --output target/cargo-allow/pr-summary.md
```

For mainline:

```bash
cargo-allow check \
  --mode no-new \
  --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
```

Upload `target/cargo-allow/` as a CI artifact, especially on failure.

## Example Review Signal

**Illustrative only** — `allow-0042`, `crates/parser/src/span.rs`, and the
evidence path below are placeholder values, not a runnable fixture in this
repository. For a live first-hour journey, follow
[Getting started](docs/getting-started.md) or
[Manage an exception](docs/how-to/manage-an-exception.md) against your own
tree.

```text
REVIEW REQUIRED allow-0042

kind: panic
family: indexing_slicing
path: crates/parser/src/span.rs
owner: parser
classification: validated_span_invariant

Evidence:
  ✓ doc:docs/safety/parser-spans.md exists
  ? test:parser_rejects_invalid_text_range not validated offline

Current match:
  ast_kind: index_expr
  container: slice_checked_text_range
  selector precision: high

Claim boundary:
  source-tree/source-syntax only; no macro expansion, type analysis, MIR,
  control-flow, data-flow, or proof-tool execution.
```

A matching policy receipt is intentionally specific:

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
evidence = ["doc:docs/safety/parser-spans.md"]

[allow.selector]
ast_kind = "index_expr"
container = "slice_checked_text_range"
```

## Evidence Diagnostics

Evidence references can point to local files or traceability handles.

Locally checked examples:

```text
doc:docs/safety.md
spec:docs/specs/parser.md
adr:docs/adr/0001.md
ripr:target/ripr/span-gap.json
unsafe-review:target/unsafe-review/ffi.json
coverage:target/coverage/receipt.json
```

Traceability-only examples:

```text
test:parser_rejects_invalid_text_range
issue:#123
pr:#456
legacy-policy:no-panic-baseline
```

`cargo-allow` does not run those tools. It classifies what it can see and
reports what is missing.

## Worklists for Humans and Agents

```bash
cargo-allow worklist --format json
```

On the current main candidate (not yet in published `0.1.11`), `worklist`
also supports paging:

```bash
cargo-allow worklist --format json --limit 10 --offset 20  # source candidate
```

`--limit` caps the emitted slice and `--offset` skips ahead in the ranked
queue; the JSON `paging` block and the human output both name the applied
window and the pre-paging total.

Worklist items are intended for bounded human or agent work:

```text
broken_evidence_link
weak_evidence_reference
baseline_debt
stale_allow
broad_scope
unsafe_missing_evidence
new_unreceipted_finding
```

Use the suggested actions and proof commands. Do not suppress findings just to
pass CI.

## Current Scope

| Surface | Current state |
| --- | --- |
| Source inventory | Git-tracked files first, filesystem fallback when needed. |
| Rust scanning | Source-syntax unsafe, panic-family, indexing/slicing, and lint suppressions. |
| Non-Rust scanning | Tracked scripts, workflows, docs/config, generated files, and other governed surfaces. |
| Policy | `policy/allow.toml` receipts with owner, reason, classification, lifecycle, selector, and evidence. |
| Evidence | Local evidence path checks plus traceability-only references. No proof-tool execution. |
| PR posture | `diff --base ...` reports new, removed, broadened, weakened, and improved exception posture. |
| Worklists | JSON queues for humans and agents to close retained-risk seams. |
| Migration | Legacy policy adapters for replacing bespoke xtask/TOML allowlists. |

## Support

We maintain the latest patch of the current stable minor. For 0.2, support
covers x86-64 Linux GNU and Windows MSVC while CI and exact installation
evidence are current. macOS is CI only. Rust 1.95 is the minimum for 0.2.
An increase requires a minor release and explicit notice.

See [support and rollback](SUPPORT.md) for the 0.1.11 transition and
[private security reporting](SECURITY.md) for best-effort response without
time commitments.

## Supporting Docs

| Need | Doc |
| --- | --- |
| Choose an adoption path | [Onboarding](docs/onboarding.md) |
| First hour | [Getting started](docs/getting-started.md) |
| Claim boundaries | [Claim boundaries](docs/claim-boundaries.md) |
| Run in CI | [CI guide](docs/how-to/run-in-ci.md) |
| Explain retained exceptions | [Explain an allow](docs/how-to/explain-an-allow.md) |
| Explain unreceipted findings | [Explain why a finding](docs/how-to/explain-why-a-finding.md) |
| Repair evidence | [Fix broken evidence](docs/how-to/fix-broken-evidence.md) |
| Feed agents work | [Agent worklists](docs/how-to/feed-agent-worklists.md) |
| Migrate legacy policy | [Migration from xtask](docs/how-to/migrate-from-xtask.md) |
| Understand the model | [Source exception ledger](docs/source-exception-ledger.md) |
| Understand PR posture | [PR posture](docs/pr-posture.md) |
| Understand policy weakening | [Policy weakening](docs/policy-weakening.md) |
| JSON artifacts | [JSON schemas](docs/schemas/README.md) |
| Crate responsibilities | [Crates](docs/crates.md) |
| Changelog | [CHANGELOG.md](CHANGELOG.md) |

## Crates

Most users only need `cargo-allow`.

The workspace uses `allow-*` crates for implementation layers:

- `allow-core`
- `allow-policy`
- `allow-policy-legacy`
- `allow-inventory`
- `allow-files`
- `allow-rust`
- `allow-match`
- `allow-diff`
- `allow-report`

These crates are public because the workspace is split cleanly, but their
primary purpose is supporting `cargo-allow`. See the
[crate responsibility guide](docs/crates.md) and
[crate namespace policy](docs/crate-namespace.md) before adding new public
crates.

## Development

Use nearby project patterns, keep changes narrow, and validate source-tree
posture before publishing a README or policy change:

```bash
cargo test -p cargo-allow readme
cargo run -p cargo-allow -- check --mode no-new --format markdown --receipt target/cargo-allow/check.receipt.json --output target/cargo-allow/check.md
```

## License

MIT OR Apache-2.0
