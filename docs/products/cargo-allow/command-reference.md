# cargo-allow core command reference

This is a core quick-reference, not an exhaustive command inventory. The
[published command registry](../../dogfood/fixtures/getting-started/published-command-registry.toml)
is the canonical, complete list for the published `0.1.11` channel; consult it
before treating a command as part of the supported install surface.

On the source candidate, use `cargo-allow --help` for groups and
`cargo-allow reference` for maturity and write behavior. Start with
`cargo-allow doctor` and `cargo-allow audit`. Both leave policy untouched.
`init` and `migrate` write by default. In the Advanced group, `hooks apply`
and `hooks remove` change the managed Git hook. See the
[command maturity table](../../status/SUPPORT_TIERS.md#command-maturity)
before carrying examples across channels.

The supported product command surface is the source-tree ledger and its
review/evidence helpers:

| Command | Purpose |
| --- | --- |
| `doctor` | Check repository and policy setup. |
| `audit` | Inventory syntax-visible findings and policy health. |
| `check` | Validate policy, including the `no-new` gate. |
| `diff --base <ref>` | Report posture movement against an exact base. |
| `list`, `explain`, `why` | Inspect retained entries and unreceipted findings. |
| `init`, `propose`, `add`, `refresh`, `prune` | Plan or apply bounded ledger changes. |
| `worklist` | Emit actionable repair items. |
| `migrate` | Convert compatible legacy policy files and xtask/ripr bespoke ledgers. |

Report commands such as `audit`, `check`, `diff`, `list`, `explain`, `why`, and
`worklist` use `--format json` for machine-readable output. Mutation commands
use their command-specific summary flags, for example
`propose --summary-format json --summary-output <path>` and
`add --summary-format json --summary-output <path>`; they write receipts and
should be run from a clean, reviewable lane.

For the source candidate, use `cargo-allow reference --format markdown`
or `cargo-allow reference --format json` for the full nested command tree.
The [maturity table](../../status/SUPPORT_TIERS.md#command-maturity) links a
guide for each public command.

For `why`, use `--format json` and read `next.proof_plans` to keep the
program and its arguments separate. Human suggestions target a POSIX shell
or Windows `cmd.exe`. On Windows a path containing `%`, `!` or a double
quote can change during command processing. In those cases the report lists
the arguments instead of offering a command to paste.

Each `why` follow-up carries the selected root, policy and inventory mode.
The JSON report and an accompanying `--plan` use the same arguments.
Replace the owner, reason and evidence placeholders before reviewing an
`add --update` suggestion. That command changes the selected ledger.
For a delayed decision, use `why --plan` followed by `add --from-plan`
so the tool verifies the saved bindings before writing. Use the same
ledger path for both commands. On Unix, for example, `review\custom.toml`
can be one filename while `review/custom.toml` refers to a file in a
directory. Identical contents do not make those paths interchangeable.
Replay the application receipt's `full_check_argv` to check the whole
selected tree, including unrelated findings.

The source candidate also preserves explicit policy overrides in the
follow-ups shown by `audit`, `check`, `doctor`, `list`, `explain` and
`worklist`. See [how to follow a worklist suggestion](../../how-to/feed-agent-worklists.md#follow-a-suggestion)
for the limits of text-only commands and the difference between a calendar
review and location drift.

A legacy `audit --compat` resolves an explicit `--config` from the
invocation directory. When the summary offers an enforcing check, it
retains the absolute legacy path, `--compat` and the selected `--kind`.
The source candidate omits doctor and worklist suggestions for these
reports because those commands load canonical ledgers.

## Keeping a recovery copy

Before applying changes, save the current ledger in version control. An
ordinary `init --force` rotates the previous policy into its `.toml.bak`
sibling. A second forced initialization can replace that recovery copy.
On the source candidate, `add --write`, `propose --write`, `migrate` and
spec-system initialization refuse a forced replacement if a backup already
occupies the recovery path. Move that backup somewhere safe first.
Before changing a policy or proposal, check that each requested summary
can be written as a regular file. A directory at the destination or a file
blocking a parent directory will stop the command before the first change.
Later I/O failures can still leave an earlier write in place.

## Saving reports on the source candidate

Keep generated files in a separate output directory. From the repository
root, this example saves a Markdown report, a receipt and a second set of
renderings from the same evaluation.

```bash
cargo-allow check --mode no-new --format markdown \
  --output target/cargo-allow/check.md \
  --receipt target/cargo-allow/check.receipt.json \
  --artifact-dir target/cargo-allow/views --emit json,md,receipt
```

- `--output`, `--receipt` and `--command-summary-output` resolve from the
  working directory. `adopt --output` resolves from the selected tree root.
  For `check`, keep report and receipt paths inside the selected root. Use
  absolute paths under that root when running from a different directory.
- Each destination needs a distinct file. Avoid policy files, tracked inputs,
  links, Git metadata and paths that would have to be both a file and a
  directory. The artifact directory must stay separate from the policy.
  On Windows and macOS, use names that differ by more than capitalization
  or Unicode composition, even for files that do not exist yet.
  On a collision the command refuses the request before writing either file.
  A successful report can replace an untracked file outside the inventory
  if you name it as the destination. Use a fresh path under an ignored
  directory such as `target/cargo-allow/`. With `--include-untracked`,
  non-ignored files from earlier runs can become protected inputs.
- Repository-aware commands protect tracked inputs in the selected tree
  and the calling checkout, including a separate Git checkout nested under
  the selected root. They also reserve `.gitattributes` and workflow
  files read directly by the scanners, even before Git tracks them.
  This protection extends to the product move ledger, its map, product
  identities and dependency rules, extraction registries and active shim
  manifests and sources. A malformed input can still produce an error
  receipt at a separate destination.
  Outside Git, use a fresh file or save repeated reports under `target/`.
  Standalone generators such as `reference` and `completions` can regenerate
  tracked files. Check their destinations before running them.
- For policy writes, name the regular file directly. Even with `--force`,
  a candidate cannot replace a file through a symlink. Parent directories
  may be links within the selected tree. If `alias` points to `nested/sub`,
  use `nested/fresh.toml` explicitly. The ambiguous path
  `alias/../fresh.toml` could select a different file.
- An ordinary worktree `check` infers the report format from a recognized
  extension only when `--format` is absent. An explicit `--format human`
  wins even for a JSON filename. Choose the format explicitly for staged
  and profile checks. Direct and emitted receipts share the same run ID,
  policy digest and enforcement mode. An audit result remains advisory.
- For `check --staged --phase precommit` with the default human format,
  requesting only a receipt keeps stdout quiet. A requested `--command-summary-output`
  still records the verdict and the Git index identity. Match its
  `subject.portable_identity` to `inventory.source_identity` in the receipt.
- Check the exit status and the current receipt before consuming results.
  A late renderer failure can leave earlier members on disk. The error path
  can replace an evaluated receipt and clear a recognizable stale `check`
  report. It preserves `audit` reports, including SARIF, and files it cannot
  identify as check output. A file's presence alone cannot qualify the run.

Claim boundary: command output describes source-tree observations and ledger
state. It is not a compiler, semantic analyzer, test runner, or release proof.
