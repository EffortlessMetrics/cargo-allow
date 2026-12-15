# cargo-allow core command reference

This is a core quick-reference, not an exhaustive command inventory. The
[published command registry](../../dogfood/fixtures/getting-started/published-command-registry.toml)
is the canonical, complete list for the published `0.1.11` channel; consult it
before treating a command as part of the supported install surface.

With the **source candidate**, start with `cargo-allow adopt`. This experimental
command recommends one step without changing policy. Scans may cache results. Use
`cargo-allow --help` to browse by task, `cargo-allow <COMMAND> --help` for
flags, or `cargo-allow reference` for the full [generated reference](../../how-to/install-shell-completions.md#source-checkouts-and-upgrades).
See [command maturity](../../status/SUPPORT_TIERS.md#command-maturity) for
the published and candidate channels.

The supported product command surface is the source-tree ledger and its
review/evidence helpers:

| Command | Purpose |
| --- | --- |
| `doctor` | Check repository and policy setup. |
| `audit` | Inventory syntax-visible findings and policy health. |
| `check` | Validate policy, including the `no-new` gate. |
| `diff --base <ref>` | Report posture movement against an exact base. |
| `list`, `explain`, `why` | Inspect retained entries and unreceipted findings. |
| `worklist` | Emit actionable repair items. |
| `propose`, `add` | Preview a baseline or a single entry. `--write <path>` saves a file. `add --update` changes the live policy. |
| `refresh`, `prune` | Preview location updates or stale entry removals. `--write` applies them. |
| `init` | Create a starter ledger with no generated debt. Preview with `init --dry-run`. |
| `migrate` | Convert legacy policy and write the result. Choose a draft path with `--out <new-file>` on both channels or `--output <new-file>` on the source candidate. |

Report commands such as `audit`, `check`, `diff`, `list`, `explain`, `why`, and
`worklist` use `--format json` for machine-readable output. Mutation commands
use their command-specific summary flags, for example
`propose --summary-format json --summary-output <path>` and
`add --summary-format json --summary-output <path>`; they write receipts and
should be run from a clean, reviewable lane.

The published command set is pinned by that registry; source-candidate commands
are not automatically published commands.

Claim boundary: command output describes source-tree observations and ledger
state. It is not a compiler, semantic analyzer, test runner, or release proof.
