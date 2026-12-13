# Adopting cargo-allow in a new repository

> Maturity: `init`, `audit`, and `doctor` are Stable in published `0.1.11` and
> Stabilizing on current main. See the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).

This guide is the **repeatable rollout recipe** for adopting cargo-allow from
an empty or existing repository. It records the exact bootstrap, CI, and
no-new-debt enforcement path — the same path cargo-allow dogfoods on itself.

## Prerequisites

- Rust 1.88.0+ for a fresh [published `0.1.11` install](../../SUPPORT.md#rust-version)
- Rust 1.95+ for `0.2.0-rc.1` and current main
- C toolchain (GCC/Clang on Unix-like systems or MSVC on Windows) to compile
  cargo-allow's tree-sitter parser dependency
- `cargo-allow` installed: `cargo install cargo-allow --version 0.1.11 --locked`
- A git repository (cargo-allow scans git-tracked files)

For a first adoption, start at [Step 1](#step-1-bootstrap-a-policy-first-hour).
Return to the optional hooks once your repository passes its gate.

## Preview the next step on the source candidate

Run `cargo-allow adopt --format json` in the prospective repository to see
the recommended next step without changing the policy. Use
`cargo-allow tool identity --format json` to identify the executable that
produced it. Both commands are experimental on the source candidate.
Published `0.1.11` users can start directly with Step 1.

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

### Direct managed hooks (source candidate)

The `hooks` and `tool` commands below require a matching candidate binary.
Published `0.1.11` lacks these commands. To manage a hook directly, preview
its plan from the target repository.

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

Choose **one** plan for a given stage. For an explicitly selected build,
use its absolute path and a digest pinned from a trusted build. Compare the
full `executable_digest` from `tool identity` with that pin, including the
`sha256:v1:` prefix exactly once.

These examples deliberately test a `SourcePreview` build. The default
`installed-pinned` mode requires a published-release identity and rejects
previews. Keep that mode wherever a published identity is required.

```bash
binary=/absolute/path/to/cargo-allow
digest='sha256:v1:<trusted-hex-digest>'
"$binary" tool identity --format json
"$binary" hooks verify \
  --binary "$binary" --digest "$digest" \
  --mode explicit-tool-under-test \
  --format human
```

`hooks verify` is an offline preflight report. It does not install a binary or
rewrite an existing plan. The closed runtime seam can be exercised explicitly:

```bash
"$binary" hooks run \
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
"$binary" hooks plan --stage pre-commit --format json \
  --binary "$binary" --digest "$digest" \
  --mode explicit-tool-under-test \
  --output target/cargo-allow/pre-commit-verified-hook-plan.json
"$binary" hooks apply \
  --plan target/cargo-allow/pre-commit-verified-hook-plan.json \
  --accept
"$binary" hooks status --stage pre-commit \
  --plan target/cargo-allow/pre-commit-verified-hook-plan.json
```

Keep the plan, executable, status output, apply receipt and removal receipt
at distinct paths. With a verified plan, `status`, `apply` and `remove`
protect the selected executable even when you invoke a separate CLI copy.

The resulting managed block invokes `hooks run` with the selected absolute
binary, digest, and closed `check --mode no-new` command. The wrapper verifies
the binary before launch and after exit. This still observes tracked worktree
bytes rather than the exact staged index; CI remains the authoritative merge
backstop.

Alternatively, to use the ambient-PATH plan for this stage, review and
apply the following plan with the candidate binary on PATH.

```bash
cargo-allow hooks plan --stage pre-commit --format json \
  --output target/cargo-allow/pre-commit-hook-plan.json
cargo-allow hooks status --stage pre-commit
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
For a verified hook, retain the exact JSON plan alongside its apply receipt.
Use the removal command that matches the plan you applied. For the ambient
hook, use the receipt alone.

```bash
cargo-allow hooks remove \
  --receipt target/cargo-allow/hooks/pre-commit.apply.receipt.json \
  --accept
```

For the verified hook, pass the original plan as well.

```bash
"$binary" hooks remove \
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

Start in the target repository root. Audit the full inventory that CI will
check. Filtering by `--kind panic` can leave other findings uncovered,
including a tracked `Cargo.toml`.

```bash
cargo-allow doctor
cargo-allow audit
```

For a clean tree, use `cargo-allow init --root .` and skip the proposal.
For retained findings, preview `cargo-allow propose` and review the
temporary debt. Check [proposal limits](adopt-no-new-debt.md#steps)
before writing the reviewed baseline.

```bash
cargo-allow propose --write policy/allow.toml
```

After either path, review and stage the ledger, then check the same scope
as CI. The [first-hour guide](../getting-started.md#5-run-the-no-new-check)
covers the ledger's own receipt on each channel.

```bash
git add -- policy/allow.toml
cargo-allow check --mode no-new --config policy/allow.toml
```

Address any remaining findings before committing the policy.

## Step 2: Broad-scope baseline (optional)

Use this alternative only for a reviewed group of findings that have **no
overlapping receipts**. For example, start from an `init` ledger and
preview a count limit for `unwrap` calls under `src/`. Substitute the
responsible owner and actual reason.

```bash
cargo-allow add --kind panic --family unwrap --callee unwrap \
  --glob "src/**/*.rs" --owner core --reason "<reviewed reason>" \
  --classification reviewed_exception --config policy/allow.toml
```

Inspect the proposed `occurrence_limit`. A more specific receipt can win
a match and leave capacity in a broad rule for a new call. Avoid stacking
this rule on top of the same findings from `propose`. If the scope and
count are correct, rerun the preview command with `--update`, inspect the
ledger diff and run the full check from step 1.

## Step 3: CI integration

Add this to `.github/workflows/cargo-allow.yml`:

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

Stage the workflow and rerun the step 1 gate. The new YAML file can itself
need a receipt. CI blocks new unreceipted findings in the scanned inventory.

## Step 4: Diff posture (optional, for policy-review enforcement)

With the intended base available locally and the reviewed commit checked
out, require a revision note for weakening policy edits.

```bash
cargo-allow diff --base origin/main --head HEAD --require-change-note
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

Use the receipt for the specific run to verify its result and inventory
scope. A passing gate reports no new unreceipted findings in that scope.

## Known limitations

- Submodule contents are not scanned; run cargo-allow inside each submodule.
- Unix Git inventory preserves non-UTF-8 paths. `add` requires UTF-8 entry paths.
- The spec-system governance profile is advisory until portability is proven.
- `--recurse-submodules` for inventory is not supported.
