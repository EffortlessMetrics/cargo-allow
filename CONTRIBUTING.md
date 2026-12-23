# Contributing to cargo-allow

Thank you for helping improve `cargo-allow`. This project is a source-tree
exception ledger for Rust repositories, so contributions should preserve its
core promise: exceptions are visible, durable, reviewable, and removable.

## Before You Start

- Read the [README](README.md) for product scope and current commands.
- Review the [design](docs/design.md) and [claim boundaries](docs/claim-boundaries.md)
  before changing scanner behavior, report wording, or policy semantics.
- Check the [roadmap](docs/roadmap.md) for the preferred PR-sized sequence of
  work.
- Keep changes focused. One pull request should have a clear purpose,
  non-goals, validation plan, claim boundary, and rollback path.

## Community and Triage Surfaces

Project participation is covered by the [Code of Conduct](CODE_OF_CONDUCT.md).
Use the GitHub issue templates for bug reports, feature requests, and policy or
scanner gaps so triage starts from a reproducible source-tree surface. Use the
pull request templates to record source-exception ledger impact, validation,
claim boundaries, and follow-up risks before review.

## Development Setup

This workspace uses Rust 2024 and the workspace `rust-version` declared in
`Cargo.toml`. Install a recent stable Rust toolchain, then run commands from the
repository root. `rust-toolchain.toml` pins the `stable` channel plus the
`rustfmt` and `clippy` components, so `rustup` installs a matching toolchain
automatically the first time you run a `cargo` command here.

That file pins the channel, not the MSRV, so your stable must already be at or
above the declared `rust-version`; an older stable fails the build with a
`rustc … is not supported` error rather than downloading the MSRV for you. CI
proves the MSRV separately in its own job — see [SUPPORT.md](SUPPORT.md).

Building the workspace also needs a C toolchain for tree-sitter. For the
repository checks, have Git, Bash and Python 3.11+ on PATH. Some test
fixtures call `python` and others call `python3`. If only `python3` is
available, activating a Python 3.11+ virtual environment provides both
commands on Unix. These are contributor tools. Scanning a repository
with the built CLI does not require its build tools.

Run these commands from the checkout.

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p cargo-allow -- audit --format human
cargo run -p cargo-allow -- check --mode no-new
```

Before pushing, run `bash scripts/pre-push-meta-gate.sh` or `just pre-push`
with a warm Cargo cache. It stops at the first failing check, names the
matching CI step and prints a command to reproduce the failure. See
[Local pre-push checks](docs/ci.md#local-pre-push-checks) for setup,
which files count and how to handle stale evidence.

### Choosing a local check

[`just`](https://github.com/casey/just) is optional. Run `just --list` to
see the recipes. Here are the usual starting points.

| Goal | Recipe |
| --- | --- |
| Check one integration suite | `just test-one spec_precommit_conformance` |
| Check binary unit tests | `just test-fast` |
| Run the local checks that catch common CI failures | `just pre-push` |
| Run formatting checks, Clippy, package and workspace tests, docs, audit and no-new | `just ci` |
| Inspect a specific policy or alternate index selected by your environment | `just audit` or `just check` |

`just ci` runs in the checkout containing the Justfile, even when invoked
from a subdirectory. Its tests and reports use that checkout's ordinary
index and policy selection. After the final steps, look in
`target/cargo-allow/` for `audit.json`, `check.md` and `check.receipt.json`.
A failing step stops the recipe, so check the exit status before relying
on files from a previous run. Hosted CI also checks other platforms,
package contents and the actual merge candidate.

## Changelog

User-facing changes require a Changie fragment. The repository compatibility
contract is pinned to Changie `1.25.2`; install that exact source version and
run `changie new` before merging a PR that changes user-visible behavior:

```bash
go install github.com/miniscruff/changie@v1.25.2
changie new
```

Before review or merge, validate all selected fragments and preview the next
version note without modifying the repository:

```bash
changie batch <next-version> --dry-run
```

Mutating `changie batch` and `changie merge` require release authorization.
See [Manage the Changelog](docs/how-to/manage-changelog.md#history-corpus-and-proven-round-trip)
for the retained history corpus and isolated round-trip harness. Checking corpus
currency is distinct from running that harness; neither establishes release
qualification nor authorizes mutation of the live repository.

Keep generated build output, cargo-allow review artifacts, backup files, and
proposed policy drafts out of commits unless a PR explicitly promotes them to
reviewed source-tree artifacts.

When developing the repository before installing the binary, invoke the CLI
through the local package:

```bash
cargo run -p cargo-allow -- <subcommand>
```

## Code Organization

- `cargo-allow` is the user-facing CLI package.
- First-party libraries use the `allow-*` crate namespace.
- Do not create a parallel `cargo-allow-*` library namespace for integrations or
  plugins.
- Read the [crate namespace policy](docs/crate-namespace.md) before adding a new
  public crate.
- Keep command tests in sibling `*_tests.rs` modules referenced from the crate
  root so command modules remain reviewable.

## Product Boundaries

`cargo-allow` scans repository files directly. It must not silently expand its
claims to depend on a successful build, Cargo metadata, rustc, Clippy, build
scripts, proc macros, dependency policy tools, unsafe-proof tools, or coverage
systems.

When changing scanners, reports, or schemas:

- State exactly what source-tree surface is scanned.
- Preserve fail-closed behavior for ambiguous policy matches.
- Keep line and column values as review hints rather than identity anchors.
- Avoid wording that claims absence of exceptions outside the scanned surface.
- Update documentation and schemas together when machine-readable contracts
  change.

## Policy and Report Changes

Policy entries are receipts, not suppressions. Changes that affect policy
loading, matching, rendering, or lifecycle classification should include tests
for both the accepted path and the fail-closed path.

For report and artifact changes:

- Keep JSON schemas in `docs/schemas/` synchronized with emitted artifacts.
- Update schema contract tests when adding or renaming fields, enum values, or
  artifact versions.
- Prefer stable vocabulary for automation-facing fields.
- Keep Markdown and HTML reports human-review oriented; use JSON for automation.

## Pull Request Checklist

Before opening a pull request, make sure the PR description includes:

- Purpose: what problem the change solves.
- Non-goals: what the change intentionally does not solve.
- Validation: tests and commands run locally.
- Claim boundary: any scanner, report, schema, or policy claim affected.
- Rollback path: how the change can be reverted or disabled if needed.

Run the standard checks:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

For cheaper iteration on the `cargo-allow` package, use the explicit proof
classes:

```bash
cargo test -p cargo-allow --bins --locked
cargo test -p cargo-allow --tests --locked
```

The first command runs the binary tests, including parser, rendering and
schema checks. The second runs them again alongside the integration tests
for temporary repositories, saved artifacts, lifecycle and first-hour use.
Hosted CI retains both classes and the full workspace run. Release
qualification still requires the complete gate.

For a quick feedback loop, run one integration target by its file name
under `crates/cargo-allow/tests/`, without the `.rs` extension. For example,
to check staged snapshots, run this from the checkout.

```bash
just test-one spec_precommit_conformance
```

If you run tests from a Git hook or a shell with a custom index, use
`just test-one <suite>`, `just test-fast`, `just test-contract` or `just test`.
The test process starts without inherited Git repository or cargo-allow policy
settings. `just ci` uses the same isolation for its whole run. `just pre-push`
also resolves `origin/main` in this checkout. These
commands leave the calling shell unchanged. Raw Cargo tests inherit your environment,
including when the test calls the snapshot library in process. To run a
focused test without Just, use a subshell in Bash or Git Bash.

```bash
(
  unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR
  unset GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES
  unset GIT_CONFIG GIT_CONFIG_PARAMETERS GIT_CONFIG_COUNT GIT_IMPLICIT_WORK_TREE
  unset GIT_GRAFT_FILE GIT_NO_REPLACE_OBJECTS GIT_REPLACE_REF_BASE GIT_PREFIX GIT_SHALLOW_FILE
  unset CARGO_ALLOW_ROOT CARGO_ALLOW_CONFIG CARGO_ALLOW_MODE CARGO_ALLOW_QUIET
  cargo test -p cargo-allow --locked --test spec_precommit_conformance
)
```

When a test creates a Git repository, isolate both the setup commands and the
CLI under test. A hook can pass `GIT_INDEX_FILE` to its children. Changing the
current directory alone can still stage the fixture in the caller's index.
`GIT_CONFIG` can also redirect writes to the caller's Git configuration.
Use `support::isolated("git")` and `support::cargo_allow_command()`, or import
[`isolated_command`](crates/cargo-allow/tests/support/isolated_command.rs)
in a standalone test. The [shared builder](crates/cargo-allow/src/isolated_command.rs)
also protects the RepoEdit parity fixture. Its synthetic Git commands
ignore global and system configuration and the caller's template override.
A fixture commit can run even if you sign your own commits. Set intentional
overrides on the returned command or inside the temporary repository.

For a cargo-allow unit test that reads Git or writes hooks in process, call
[`reran_isolated()`](crates/cargo-allow/src/fixture_test_support.rs) before
creating the fixture. Return early if it ran the test in a clean child.
Changing the parent environment can affect tests running in parallel.
The hook and inventory tests in that module exercise real fixtures under
another repository's settings and verify that its files stay unchanged.

If the change affects CLI output or source-tree posture, also run the relevant
local `cargo run -p cargo-allow -- ...` command and include any generated
review artifacts in the PR discussion when useful.

## Current-Head Review and Merge Readiness

Reviewers and agents should follow the canonical
[`review-current-head` skill](.agents/skills/review-current-head/SKILL.md).
The source-exception posture guide in
[`docs/how-to/review-pr-posture.md`](docs/how-to/review-pr-posture.md) is one
review input; it is not a substitute for correctness, architecture,
integration, test-oracle, security, simplification, or release review.

For [directed review](.agents/skills/review-current-head/SKILL.md#directed-review),
stay in the same active thread. Pause editing, work through the questions
one at a time, and follow the evidence into the relevant owners and tests.
Record the reviewer's relationship to the change. An author can carry out
this review without claiming independent approval.

A substantive review must:

- record the exact current head, base SHA/ref, and effective merge base;
- reconstruct the controlling issue/specification and compare it to the actual
  diff;
- inspect every changed file plus relevant owners, callers, consumers, schemas,
  fixtures, docs, packages, and release surfaces;
- inspect existing review threads before posting and avoid duplicate comments;
- verify bot claims against current code and primary contracts;
- post one bounded actionable review rather than streaming generic comments;
- leave repair to one writer.

Any author or repair commit makes the affected review evidence stale. A material
base or merge-base change can also change the effective patch and invalidates
the affected review dimensions. Re-review the new exact pair, verify prior
dispositions against current code, inspect repair- or base-created edge cases,
and inspect exact-pair CI and receipts again. A reviewer who pushes a fix is an
author of the new head and cannot count the old review as independent
verification.

A PR is merge-ready only when the final reviewed head, base SHA/ref, and merge
base still equal the live effective PR pair, the PR is non-draft and mergeable,
substantive conversations are resolved with current-pair evidence, and all
required checks are terminal and green or explicitly not applicable under
repository policy. Pending, cancelled, stale, malformed, action-required, and
silently skipped evidence are not green. Green CI alone is not merge readiness.
Use the [native merge queue](docs/ci/merge-queue-cutover.md) with the reviewed
head pinned. Check the actual merge group and reconcile the landing, main
checks, issue, branch and worktree.

## Documentation

Documentation changes are first-class contributions. Update the README for
user-facing workflows, `docs/README.md` for new documentation entries, and the
specific design or schema document that owns the changed behavior.
