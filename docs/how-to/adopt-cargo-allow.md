# Adopting cargo-allow in a new repository

> Maturity: `init`, `audit`, and `doctor` are Stable in published `0.1.11` and
> Stabilizing on current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

This guide is the **repeatable rollout recipe** for adopting cargo-allow from
an empty or existing repository. It records the exact bootstrap, CI, and
no-new-debt enforcement path — the same path cargo-allow dogfoods on itself.

## Inspect before writing

From the target repository, use `cargo-allow doctor` and `cargo-allow audit`
to inspect setup and findings. If you have the **source candidate**, the
experimental `cargo-allow adopt` command recommends one next step. It leaves
policy unchanged and never runs the suggested step. The scan can cache
results under `target/cargo-allow/`.

If the repository has no policy, preview a starter ledger with
`cargo-allow init --dry-run` or preview existing debt with `cargo-allow propose`.
Plain `init` creates a ledger with no generated debt. Use `propose --write` after reviewing
the proposed entries. Choose [one bootstrap path](../getting-started.md#4-choose-one-bootstrap-path)
before enabling `cargo-allow check --mode no-new`. You can skip the hook
instructions and [go straight to the first check](#step-1-bootstrap-a-policy-first-hour).

## Prerequisites

- Rust 1.88.0+ for a [fresh locked build of `0.1.11`](../getting-started.md#1-install-prerequisites)
  or Rust 1.95+ for the source candidate
- C toolchain (GCC/Clang on Unix-like systems or MSVC on Windows) to compile
  cargo-allow's tree-sitter parser dependency
- `cargo-allow` installed: `cargo install cargo-allow --version 0.1.11 --locked`
- A git repository (cargo-allow scans git-tracked files)

## Optional pre-commit integration

cargo-allow ships two pre-commit framework hooks. Both deliberately use
`language: system`: install the `cargo-allow` binary in the environment that
runs pre-commit, then pin the repository revision in the consumer's
`.pre-commit-config.yaml`.

The exact hook is a source-candidate surface and requires a matching
source-candidate binary. Select one reviewed immutable cargo-allow commit and
use it for both the installed binary and the pre-commit manifest:

```bash
cargo install --git https://github.com/EffortlessMetrics/cargo-allow \
  --rev <reviewed-cargo-allow-commit> --locked cargo-allow
```

Use the `cargo-allow-worktree` hook with Published `0.1.11`, or until the exact
staged hook reaches a tagged release.

The default `cargo-allow` hook evaluates the exact Git index candidate,
including partially staged files. It never falls back to dirty worktree bytes
and is registered only for the `pre-commit` stage. The hook runs the supported
closed command:

```bash
cargo-allow check --staged --phase precommit --mode no-new
```

It is a local blocking gate over the bytes currently staged for commit. A
successful hook does not replace hosted enforcement: `--no-verify` can bypass a
local hook, and CI remains the authoritative merge backstop.

For the current unreleased candidate, pin the same reviewed source commit in
the consumer configuration:

```yaml
repos:
  - repo: https://github.com/EffortlessMetrics/cargo-allow
    rev: <reviewed-cargo-allow-commit>
    hooks:
      - id: cargo-allow
```

Replace the source commit with the first release tag that contains these hooks
before adopting them as a stable consumer contract. The exact hook ignores
filenames passed by pre-commit because cargo-allow resolves and evaluates the
Git index as one candidate. Run it manually with `pre-commit run cargo-allow
--all-files`.

The separate `cargo-allow-worktree` hook retains fast tracked-worktree
feedback. It may inspect unstaged bytes, so it is advisory for the bytes a
commit or push will contain. It is available at both `pre-commit` and
`pre-push`:

```yaml
repos:
  - repo: https://github.com/EffortlessMetrics/cargo-allow
    rev: <reviewed-cargo-allow-commit>
    hooks:
      - id: cargo-allow-worktree
        stages: [pre-push]
```

Use the worktree hook when exact staged evaluation fails closed for a repository
shape that is not yet supported, or as an additional pre-push reminder. Keep CI
as the enforcing merge backstop rather than presenting worktree evidence as the
staged or pushed commit/tree subject.

If pre-commit is not part of the repository workflow, the equivalent local
commands are:

```bash
# Subject: exact Git index candidate.
cargo-allow check --staged --phase precommit --mode no-new

# Subject: current tracked worktree; advisory for commit/push bytes.
cargo-allow check --mode no-new
```

The exact source-exception path reads staged bytes, records the staged source
identity in JSON reports and receipts, and can retain a machine-readable result
when invoked directly:

```bash
cargo-allow check --staged --phase precommit --mode no-new --format json \
  --receipt target/cargo-allow/staged-receipt.json
```

Exact staged evaluation currently fails closed when the policy uses
worktree-derived companion families such as workflow extraction, executable
bits, or `.gitattributes` generated-file metadata. It also fails closed when
federated `.allow` inputs are configured, or when `--mode no-new`/`strict`
would require product-move ledger enforcement that is not yet staged-aware.
Use the worktree hook for those repositories until the corresponding staged
adapters exist. The staged source-exception path does not invoke the separate
`spec-system`/cargo-intent compatibility profile or self-hosted tool-selection
flags.

### Direct Git hooks (experimental, source candidate)

Use the matching source candidate for the rest of this section. Published
`0.1.11` has neither `hooks` nor `tool`. These direct Git hooks work
independently of the pre-commit framework above. Preview a plan with

```bash
cargo-allow hooks plan --stage pre-commit
cargo-allow hooks plan --stage pre-push --format json
```

The default plan is read-only and reports the exact `cargo-allow check
--mode no-new` argv, the `tracked_worktree` subject, and the current
ambient-PATH binary resolution. It is a worktree advisory: it does not prove
exact staged-index or pushed-tree bytes, install or overwrite a hook, write a
receipt, contact the network, or mutate policy. CI remains the enforcing merge
backstop. Safe installation and rollback apply to this tracked-worktree plan;
exact-index support for the direct managed-hook planner is a separate
capability and is not implied by the pre-commit framework hook.

When evaluating a direct hook's binary choice, verify an explicitly selected
executable rather than relying on ambient PATH. The verifier invokes only the
selected binary's offline `tool identity` command, checks the expected digest,
and checks the current capability generations. The default `installed-pinned`
mode rejects preview builds. For a source candidate, use
`explicit-tool-under-test` and treat the result as preview evidence.

```bash
cargo-allow tool identity --format json
```

Set `binary` to the absolute path of the candidate you reviewed. Set `digest`
to its complete `executable_digest` value, including the `sha256:v1:` prefix.
Keep both fixed for the following commands.

```bash
binary='/absolute/path/to/cargo-allow'
digest='sha256:v1:replace-with-reviewed-digest'
cargo-allow hooks verify \
  --binary "$binary" --digest "$digest" \
  --mode explicit-tool-under-test \
  --format human
```

`hooks verify` is an offline preflight report. It does not install a binary or
rewrite an existing plan. The closed runtime seam can be exercised explicitly:

```bash
cargo-allow hooks run \
  --binary "$binary" --digest "$digest" \
  --mode explicit-tool-under-test \
  -- check --mode no-new
```

`hooks run` rejects any command other than the exact offline check, requires an
absolute executable path, verifies the selected tool before launch and after
exit, and inherits the check's output and failure posture. It does not invoke a
shell or mutate the policy ledger.

To install a generated hook that uses this verified runtime, pass the same
explicit binary and digest to `hooks plan`. Planning verifies the selected
binary's identity and capability generations, then records the exact runtime
argv in the plan identity:

```bash
cargo-allow hooks plan --stage pre-commit --format json \
  --binary "$binary" --digest "$digest" \
  --mode explicit-tool-under-test \
  --output target/cargo-allow/pre-commit-verified-hook-plan.json
```

Review the saved plan. To install that hook in this repository, run

```bash
cargo-allow hooks apply \
  --plan target/cargo-allow/pre-commit-verified-hook-plan.json \
  --accept
cargo-allow hooks status --stage pre-commit \
  --plan target/cargo-allow/pre-commit-verified-hook-plan.json
```

The resulting managed block invokes `hooks run` with the selected absolute
binary, digest, and closed `check --mode no-new` command. The wrapper verifies
the binary before launch and after exit. This still observes tracked worktree
bytes rather than the exact staged index; CI remains the authoritative merge
backstop.

For a hook that resolves the binary from `PATH`, choose this alternative
plan before installing any hook. Review the plan and current status first.

```bash
cargo-allow hooks plan --stage pre-commit --format json \
  --output target/cargo-allow/pre-commit-hook-plan.json
cargo-allow hooks status --stage pre-commit
```

To accept the plan and install the hook, run

```bash
cargo-allow hooks apply --plan target/cargo-allow/pre-commit-hook-plan.json --accept
```

`hooks status` is read-only. Without `--plan`, it reports the default ambient
plan; pass the exact JSON plan when inspecting a verified hook. Run anywhere —
including outside a Git repository, where it exits `0` with
`disposition: Missing` against the start directory (no repository means no
hook to inspect, which is a status result, not an error). `hooks apply`
resolves the repository's Git hooks directory, validates the plan schema and
identity, and atomically creates the selected hook only when it is absent. It
never overwrites an existing hook:
unmanaged or mismatched managed content is reported as `ManualMerge` or
`Conflict`; a single exact cargo-allow block inside otherwise unrelated hook
content is reported as `Composed` and is left unchanged. These dispositions
are recorded in the apply receipt. The generated wrapper invokes either the
ambient exact offline `cargo-allow check --mode no-new` command or, for a
verified plan, the selected `hooks run` runtime over the tracked worktree; it
does not claim exact staged-index evidence or install a binary.

Keep the apply receipt and the JSON plan together. To remove the managed
hook or block, choose the command that matches how you installed it.

**Hook resolved from `PATH`.** The apply receipt is enough. You can also
pass the original plan with `--plan`.

```bash
cargo-allow hooks remove \
  --receipt target/cargo-allow/hooks/pre-commit.apply.receipt.json \
  --accept
```

**Hook with a verified binary.** Pass the same plan you used for `hooks apply`.

```bash
cargo-allow hooks remove \
  --receipt target/cargo-allow/hooks/pre-commit.apply.receipt.json \
  --plan target/cargo-allow/pre-commit-verified-hook-plan.json \
  --accept
```

Removal is fail-closed: it recomputes the current stage, plan identity, and Git
common hook path from the receipt. An exact standalone hook is removed as a
file; a `Composed` hook removes only its exact managed identity — the managed
`#!/bin/sh` and managed-hook header lines plus the BEGIN..END block — and
preserves unrelated bytes. When nothing user-authored remains, the hook file is
removed so a later `hooks apply` can recreate the managed hook cleanly.
Changed, malformed, unmanaged, or symbolic-link content is
refused. It writes a separate
`cargo-allow.local-hook-remove-receipt.v1`; the receipt records the exact
recreate route through `hooks plan` and `hooks apply`. Existing hook
composition remains supported; exact staged-index support for this direct
managed-hook planner remains a separate follow-up capability.

Removal saves the result before printing it. The default path is
`target/cargo-allow/hooks/<stage>.remove.receipt.json` under the repository
root. For a separate record, pass `--result-receipt <path>` with a fresh
filename. A relative path starts in your current directory. Avoid reusing
the path of an untracked plan. If you omit `--plan`, the result can
overwrite that file.

- If printing fails, compare `plan_identity` in the saved result with the
  apply receipt. Check `operation` and `removed` before retrying.
- If saving fails, the hook may already have changed. Keep the apply
  receipt. Run `cargo-allow hooks status --stage <stage>` in the same
  repository, replacing `<stage>` with the receipt’s `stage` value
  (`pre-commit` or `pre-push`). For a verified hook, add `--plan` with
  the original plan. A shared hook can still contain your own commands
  after the managed block is gone.

### Root resolution and fixture testing

The hooks commands take no `--root` flag, and only `hooks run` honors the
`CARGO_ALLOW_ROOT` environment variable (#3230). `hooks plan` is
repo-independent: it resolves no Git root and no hook path, so it renders the
same plan from any directory, including outside a repository; plan performs no
repository action until `hooks apply`. The repo-scoped commands (`hooks
status`, `hooks apply`, `hooks remove`) resolve the Git root from the current
directory only (#4362); run them from the repository that owns the hook. When
they cannot resolve a hook path, the error names this current-directory rule.

`hooks run` is the exception on the environment: its child `check --mode
no-new` inherits the ambient environment, so setting
`CARGO_ALLOW_ROOT=<fixture-root>` is the supported way to exercise an
installed hook against a fixture root without touching the host repository:

```bash
CARGO_ALLOW_ROOT=/tmp/hook-fixture cargo-allow hooks run \
  --binary /abs/path/cargo-allow --digest sha256:v1:... \
  --mode explicit-tool-under-test -- check --mode no-new
```

## Optional reusable GitHub Action

For hosted Linux CI, cargo-allow also provides a read-only composite Action.
Pin an exact published version; moving channels such as `latest` are rejected.
The current source-install route installs that exact version with Cargo and
verifies the installed binary before running one closed capability (`check`,
`diff`, `audit`, or `doctor`). It does not mutate the ledger, push GitHub
state, or accept arbitrary shell commands.

```yaml
jobs:
  cargo-allow:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
      - uses: EffortlessMetrics/cargo-allow@<immutable-action-commit>
        with:
          version: '0.1.11'
          command: check
          mode: no-new
          upload-artifacts: 'true'
```

Use an immutable Action commit or a reviewed release reference in a consumer
workflow. The Action uploads its bounded JSON report and, for `check`/`diff`,
receipt under `target/cargo-allow-action`; an analysis failure remains a failed
step even when diagnostics are uploaded. The source-install Action currently
supports Linux runners only. Prebuilt installation and a moving supported
Action tag require separate release/provenance evidence. For `diff`, use a
full-history checkout (`fetch-depth: 0`) and pass an exact `base` revision; the
Action does not fetch or infer a revision on the consumer's behalf.

## Step 1: Bootstrap a policy (first hour)

Choose **one** baseline. This step records individual findings. For a
counted rule instead, skip this step and start with step 2.

From the repository root, inspect the findings and preview a baseline.
This example focuses on panics.

```bash
cargo-allow audit --kind panic
cargo-allow propose --kind panic
```

Review the proposed entries. Check the [50-finding limit](../getting-started.md#propose--existing-debt-preview-then-write)
before saving. If you choose this baseline and have no ledger yet, write
it and run the gate with the same scope.

```bash
cargo-allow propose --kind panic --write policy/allow.toml
cargo-allow check --mode no-new --config policy/allow.toml --kind panic
```

Review and stage just `policy/allow.toml`. Run `cargo-allow check --mode no-new`
to see everything the full CI gate will check, including the policy itself.
Other kinds of findings can still need review. Try adding a second
`.unwrap()` in a tracked file and confirm the check fails. Undo that test
edit, then go directly to step 3.

## Step 2: Broad-scope baseline (optional)

**Alternative to step 1.** Use a counted rule only for a scope with no
overlapping receipts. An individual entry can match the original call,
leaving the counted rule free to accept a new one. If you already used
`propose` for these findings, keep the individual entries and skip this step.

For this example, use the **source candidate** with a starter ledger from
[`init`](../getting-started.md#4-choose-one-bootstrap-path). Review and
stage the ledger first. Suppose `src/lib.rs` has one unreceipted `.unwrap()`.
In Bash, choose a cleanup date within the next 120 days and preview a
temporary rule for that file. Adjust the owner and reason for your project.

```bash
read -r -p 'Cleanup deadline (YYYY-MM-DD) ' expires
cargo-allow add --kind panic --family unwrap --callee unwrap \
  --glob 'src/lib.rs' --owner core --reason 'Remove legacy unwrap calls' \
  --classification baseline_debt --review-after "$expires" --expires "$expires" \
  --config policy/allow.toml
```

Look for `occurrence_limit = 1`. If you accept that temporary debt, rerun
the `add` command with `--update`, inspect the diff and run
`cargo-allow check --mode no-new`. Add a second `.unwrap()` to the same
file. Expect exit 1 and `occurrence_limit exceeded`. Undo the test edit
and check again. A count limits the number of calls, so replacing a call
without increasing the count can still pass. Strict mode rejects baseline debt.

## Step 3: CI integration

This example uses the published `0.1.11` binary and checks the entire
repository. Verify your policy with that version before enabling the job.
Add this to `.github/workflows/cargo-allow.yml`.

```yaml
name: cargo-allow
on: [pull_request]
jobs:
  no-new-debt:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0  # required for diff
      - uses: dtolnay/rust-toolchain@stable
      - run: cargo install cargo-allow --version 0.1.11 --locked
      - run: cargo-allow check --mode no-new --config policy/allow.toml --format markdown --receipt target/cargo-allow/check.receipt.json --output target/cargo-allow/check.md
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: cargo-allow-reports
          path: target/cargo-allow/
```

This fails the PR if new exception debt is added beyond the baseline.

## Step 4: Diff posture (optional, for policy-review enforcement)

To require a revision note for weakening policy edits:

```bash
cargo-allow diff --base origin/main --require-change-note
```

This fails if a policy change (e.g. scope broadening) lacks a matching
revision note in `.allow/revisions/`.

## Step 5: Doctor (health check)

```bash
cargo-allow doctor
```

Reports: config validity, inventory source, deleted-tracked files, git
inventory errors, skipped paths, submodule detection, broken evidence links.

## Self-adoption evidence

cargo-allow dogfoods itself on `main` — the repo's own CI runs:

```bash
cargo-allow check --mode no-new --format markdown \
  --receipt target/cargo-allow/check.receipt.json \
  --output target/cargo-allow/check.md
```

This guard passes with 0 new findings on every merge to `main`. The
`policy/allow.toml` ledger receipts every scanned file.

## Known limitations

- Submodule contents are not scanned; run cargo-allow inside each submodule.
- Non-UTF-8 filenames are not yet handled (planned).
- The spec-system governance profile is advisory until portability is proven.
- `--recurse-submodules` for inventory is not supported.
