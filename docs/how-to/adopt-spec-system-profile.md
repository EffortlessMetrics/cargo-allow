# Adopt The Spec-System Profile

Use the spec-system profile when a repository is ready to govern its
source-of-truth graph in addition to its default source-exception ledger.

Default cargo-allow behavior remains the source exception ledger. The
spec-system profile is one opt-in governance profile: it checks source-tree
relationships between proposals, specs, ADRs, implementation plans, active
goals, support tiers, policy ledgers, proof commands, release records, and
closeouts.

## First Hour

Preview the files cargo-allow would create:

```bash
cargo-allow init --profile spec-system --dry-run
```

Bootstrap the profile when the dry run matches the repo layout:

```bash
cargo-allow init --profile spec-system
```

Check setup readiness:

```bash
cargo-allow doctor --profile spec-system
```

The generated profile starts in advisory mode with the `current-v2` generation.
It has no repository-global goal root or active manifest. A current profile is
deliberately independent of any one issue, branch, session, or worker. Existing
legacy goal files may be read only under an explicit `legacy-v1` profile and do
not select current work or authorize mutation, implementation, support, or
proof status.

Expected first-hour states:

| State | Meaning | Next step |
| --- | --- | --- |
| `ready = true` | The profile files and configured roots are present enough for structural graph checks. | Run `check --profile spec-system --mode audit`. |
| no global active goal | Current profiles omit `roots.goals` and `active_goal_required`; bootstrap does not create `.allow/goals/active.toml`. | Use the controlling GitHub issue and a PR-local implementation slice for live work. |
| empty worklist | No structural repair work was found in the current source-tree graph. | Register real artifacts or add CI artifact upload. |
| non-empty worklist | The profile found bounded graph repair work. | Fix objective structural items first. |

Run the graph check in audit posture:

```bash
cargo-allow check \
  --profile spec-system \
  --mode audit \
  --format markdown \
  --output target/cargo-allow/spec-system.md
```

Generate repair work for humans or agents:

```bash
cargo-allow worklist \
  --profile spec-system \
  --format json \
  --output target/cargo-allow/spec-system-worklist.json
```

The JSON worklist is the agent-facing artifact. A useful item should name the
finding kind, artifact ID when known, path, message, suggested actions, and the
proof command to rerun the structural profile check.

A new `.allow/artifacts/doc-artifacts.toml` has no registered artifacts.
After registering an artifact, replace `DEMO-SPEC-0001` with its ID to
inspect the graph links. In repositories that delegate this profile to
cargo-intent, use the configured provider. Embedded `explain` is disabled
there.

```bash
cargo-allow explain DEMO-SPEC-0001 \
  --profile spec-system \
  --format json \
  --output target/cargo-allow/spec-system-explain.json
```

## What To Fix First

Start with objective structural repairs:

- duplicate artifact IDs.
- missing registered artifact files.
- invalid artifact kinds or statuses.
- unknown linked artifact IDs.
- registered artifact files that do not contain their declared ID.
- profile config or doc-artifact ledger parse failures.

Leave lifecycle and judgment-heavy checks advisory until the repo has local
burn-in:

- stale goals in explicitly selected legacy profiles.
- missing closeouts.
- support-tier proof completeness.
- README or release claim coverage.

## Adoption Posture

Start with `mode = "advisory"` or `mode = "shadow"` in
`.allow/profiles/spec-system.toml`. Omit `--mode audit` from the profile
check to use the configured mode. Advisory mode reports findings without
failure posture. Shadow mode records failure posture in the profile
artifact while leaving the default source-exception gate unchanged.

Promote only proven, low-noise structural checks later. The profile should not
block on closeout freshness, support-tier completeness, or README claim coverage
until those checks have enough local evidence to stay useful.

Use an explicit `generation = "legacy-v1"` profile only when a repository needs
to inspect historical active-goal metadata during migration. Keep that profile
outside the current default path; a legacy goal marked `done` cannot promote a
requirement, support claim, mutation permission, or current session.

## Claim Boundary

The spec-system profile validates source-tree relationships. It may parse TOML
and Markdown, verify IDs, paths, statuses, links, support-tier proof fields,
active-goal references, and closeout links.

It does not execute proof commands, run tests, call GitHub APIs, run Cargo,
rustc, Clippy, build scripts, proc macros, ripr, unsafe-review, coverage, or
network checks. It does not prove semantic correctness, release readiness,
unsafe soundness, test adequacy, or coverage.

Reference: [source-of-truth stack](../source-of-truth/README.md).

## Adoption Friction

File a cargo-allow issue when first-hour adoption exposes a portability problem
instead of adding a target-repo workaround. Use the
[adoption-friction issue template](../../.github/ISSUE_TEMPLATE/cargo-allow-adoption-friction.yml)
for confusing init output, non-portable defaults, false-positive graph
findings, unclear doctor readiness, vague worklist messages, schema gaps, CI
friction, or missing artifact kinds and edge types.
