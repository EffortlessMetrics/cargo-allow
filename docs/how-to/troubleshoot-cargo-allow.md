# Troubleshoot cargo-allow

Start in the checkout that failed. Use the same `--root` and `--config` if you
set them. Do **not** broaden the policy or add `baseline_debt` to clear a failure.

## Check the setup before writing

Run `cargo-allow doctor` and read the selected policy and inventory. A successful
diagnostic can still report a problem. Use `cargo-allow doctor --require-clean`
to get a nonzero exit for a missing or invalid policy or broken evidence.

If you expected an existing ledger, check the path and the Git checkout first.
For a new repository, [choose one bootstrap path](../getting-started.md#4-choose-one-bootstrap-path).

| Goal | Preview | What writes the file |
| --- | --- | --- |
| Start with a new policy | `cargo-allow init --dry-run` | Plain `cargo-allow init` creates the ledger. |
| Review existing debt | `cargo-allow propose` | `propose --write` takes a destination path. Review the entries first. |

## Match the symptom

The `why` command shipped in Published [`0.1.11`](../dogfood/fixtures/getting-started/published-command-registry.toml).
The migration diagnostics below describe the source candidate.
Replace the angle brackets and their contents before running a command.
The [examples below](#inspect-one-finding-or-entry) show the expected values.

| Symptom | Meaning | Next step after [checking setup](#check-the-setup-before-writing) |
| --- | --- | --- |
| `no policy config found` / doctor suggests init | The selected directory has no discoverable ledger. | Verify the root and policy path first. If the project needs a ledger, choose a preview above. |
| `expected a regular file` | The selected path points to a directory, a named pipe or another special file. | Save the policy as a UTF-8 TOML file and select it with `--config` or `migrate --from`. A link to a regular file also works for explicit policy reads. |
| `failed to read legacy policy` | A compatibility check or migration could not read the original policy. | Supply the original file with `--config` for checks or `--from` for single-file migration. For [native lint checks](migrate-from-bare-allow.md#step-2-see-what-you-have), omit `--compat`. |
| `add` refuses a bare `#[allow]` | The policy disallows receipts for this attribute. | [Review the source suppression](migrate-from-bare-allow.md#step-6-decide-how-to-handle-bare-allow-attributes) and rerun the check. No entry was added. |
| Migration output already exists | A previous candidate occupies the requested path. | Keep existing files and [choose fresh paths](migrate-from-xtask.md#generate-canonical-policy) for the candidate and any summary. |
| Empty inventory | The scanner found no files in scope. | Check the root and file count with `cargo-allow doctor --format json`. In Git, compare with `git ls-files`. |
| Fallback or partial inventory | The scan may omit files. | Read the warning and restore the intended scan scope before trusting a clean result. |
| Invalid revision or missing base | `diff --base` cannot resolve the requested commit. | Verify the base exists locally. In GitHub Actions, use [`fetch-depth: 0`](run-in-ci.md). |
| `new` unreceipted finding / Result: failed | New in-scope exception without a receipt | Inspect `cargo-allow audit --format json`. Repair the source or review the exception before using `add` or `propose`. |
| Ambiguous match / multiple candidate IDs | Multiple entries tie for the same finding | Use `cargo-allow list --status ambiguous`. Run `cargo-allow explain -- <id>` for each ID in the report, including entries with a higher-priority lifecycle status. A tie counts as zero assigned matches. |
| Stale allow entry | Receipt no longer matches a finding | `cargo-allow list --stale`, then `cargo-allow prune --stale --dry-run` after checking for untracked files |
| Location drift | Finding moved relative to `last_seen` | Inspect `cargo-allow list --location-drift` and preview `cargo-allow refresh --allow-id <id> --dry-run`. |
| Expired or due for review | The entry has reached a lifecycle date. | Run `cargo-allow list --expired` and `cargo-allow list --review-due` separately. Review the entry with its owner. |
| Missing, broken or weak evidence | An entry lacks a reference or needs a stronger or working one. | Choose the matching [evidence worklist](fix-broken-evidence.md). |
| Malformed policy or unsupported schema | The selected file could not be loaded or validated. | Read the path and diagnostic from `cargo-allow doctor`. Fix that file and rerun `cargo-allow doctor --require-clean`. |
| Exit `2` | Usage error. | Check the subcommand help. The parser can reject a flag before there is a [structured error code](../error-codes.md). |
| Exit `1` | A gate failed or the command encountered a runtime error. | Read stderr and the result from this run. An old report under `target/cargo-allow/` can describe a different run. |
| Package or runtime asset missing after install | The binary cannot start or help is incomplete. | Verify the path and version of the executable you invoke. Compare them with the [selected install channel](upgrade-and-rollback-0.1.11-to-0.2.0.md#1-choose-the-right-channel). |

## Inspect one finding or entry

For [`why`](explain-why-a-finding.md), substitute the kind, repository-relative
path and line from the report. For [`explain`](explain-an-allow.md), replace
`allow-0042` with an ID from `cargo-allow list`. Put options such as
`--config policy/team.toml` before `--`. The separator lets you pass an ID
that starts with a hyphen.

```bash
cargo-allow why --kind panic --path src/lib.rs --line 42
cargo-allow explain -- allow-0042
```

If the source moved, compare the two lists before editing the ledger.

```bash
cargo-allow list --location-drift
cargo-allow list --stale
```

- For a moved finding with the same identity, preview its new location with
  `cargo-allow refresh --allow-id=allow-0042 --dry-run`.
- Run `cargo-allow list --stale --include-untracked`. If an entry drops off
  the list, check which files Git tracks before considering removal.
- [Preview stale entries](prune-stale-allows.md) with
  `cargo-allow prune --stale --dry-run`. Use
  `cargo-allow prune --stale --dry-run --include-untracked` if untracked
  files belong in the scan. Published `0.1.11` requires `--stale`.

Related operator guides: [Manage an exception](manage-an-exception.md),
[Review PR posture](review-pr-posture.md),
[Rollback cargo-allow adoption](rollback-cargo-allow-adoption.md).

## Share a redacted support bundle

On the source candidate, a maintainer can request a bounded setup and
inventory bundle. Published `0.1.11` lacks `--support-bundle`. Run the
following from the target repository.

```bash
# Choose a fresh destination inside the repository.
cargo-allow doctor --support-bundle target/cargo-allow/support-bundle.json
```

The `cargo-allow.support-bundle.v2` file contains setup metadata, configuration
identity, inventory counts and federation status. The command redacts the root
and excludes source contents, policy reasons and evidence, environment variables,
credentials, remotes and unrelated artifacts. It writes the file locally and
does not upload it. Review the file before sharing it. The repository-relative
configuration path can reveal project names.
