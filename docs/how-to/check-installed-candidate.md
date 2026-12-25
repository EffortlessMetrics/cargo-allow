# Check an installed 0.2 candidate in a scratch repository

This ten-minute walkthrough is for the **unpublished 0.2.0 candidate** on Linux.
Start with an isolated candidate installation already on your PATH. If
`cargo-allow --version` prints another version, stop here. For the published
version, use [Getting started](../getting-started.md).

You need Git and an empty temporary directory outside any other repository.
The example stages files without committing them. It needs no Cargo project.
Run each block in order. A failed policy check in step 3 is intentional.

## 1. Find one exception

Create a tracked Rust file. In this small example a missing number should
mean zero. The first implementation panics instead.

```sh
git init -q
mkdir src
printf '%s\n' 'pub fn load(value: Option<u8>) -> u8 { value.unwrap() }' > src/lib.rs
git add -- src/lib.rs
```

```sh
cargo-allow --version
cargo-allow doctor
cargo-allow audit
cargo-allow audit --format json
```

Doctor reports that there is no policy yet. Audit finds one `panic.unwrap`
on line 1 of `src/lib.rs`. Audit exits successfully because it is advisory.
The JSON report has one new finding. Neither command writes a policy.

## 2. Review the starter policy

```sh
cargo-allow init --dry-run
cargo-allow init
```

Only the second command writes `policy/allow.toml`. Read the file. Its
entry `allow-0001` accounts for the ledger itself because the default scan
includes tracked configuration files. It does not excuse the unwrap.
Stage the policy so that the next scan sees it.

```sh
git add -- policy/allow.toml
```

## 3. See the failing gate and find the cause

Run these two checks separately. **Both exit 1**. The JSON report has one
matched file and one new finding. The check runs in enforcing mode.

```sh
cargo-allow check --mode no-new
cargo-allow check --mode no-new --format json
```

```sh
cargo-allow worklist
cargo-allow worklist --format json
cargo-allow why --kind panic --path src/lib.rs --line 1
cargo-allow why --kind panic --path src/lib.rs --line 1 --format json
```

The worklist separates two tasks. The new unwrap blocks the gate. The
ledger's missing evidence is an advisory review item. The `why` commands
identify the unmatched occurrence without changing the policy. In a real
repository, check the intended behavior with the owner before changing code.

## 4. Fix the source and check again

For this example zero is the intended fallback. Keep the policy unchanged.
The worktree scan sees the edited contents of the tracked file immediately.

```sh
printf '%s\n' 'pub fn load(value: Option<u8>) -> u8 { value.unwrap_or_default() }' > src/lib.rs
```

```sh
cargo-allow check --mode no-new
cargo-allow check --mode no-new --format json
cargo-allow list
```

Both checks now exit 0. The JSON report has zero new findings and one
match. The ledger still has just its own entry. A passing gate can have
advisory work left. You can discard the temporary directory after review.

## What this verifies

This exercise covers the commands shown here in one Git repository and
checks the human and JSON results of the same scenario. The wider installed
journey also covers proposals, refresh, diff, pruning, rollback and adding a
reviewed exception. Two limitations remain for 0.2.

- [#2466](https://github.com/EffortlessMetrics/cargo-allow/issues/2466)
  has no verified clean adoption by an external project.
- [#3151](https://github.com/EffortlessMetrics/cargo-allow/issues/3151)
  has no automated proof for every installed documentation example.

A source scan cannot establish that the Rust code compiles or that the
chosen fallback is correct for your application.
