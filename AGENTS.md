# cargo-allow Agent Instructions

## Operating Model

Start from live state. Check branch, status, open PRs, relevant CI, release
state, repo guidance, and dirty worktree state before choosing a lane.

Keep each lane coherent, reviewable, and tied to a clear proof obligation.
Independent objectives may proceed concurrently; one lead owns each candidate's
integration and one writer mutates its branch at a time. Include the code, tests
and documentation needed to complete the objective rather than splitting them
artificially. Larger focused PRs are acceptable with adequate review and proof.
For campaign execution and issue routing, follow
[`.agents/skills/cargo-allow-0.2-campaign/SKILL.md`](.agents/skills/cargo-allow-0.2-campaign/SKILL.md).

When the user says to proceed in an active swarm, PR, or release lane, treat
that as authorization to carry the lane through its normal reversible lifecycle
unless they narrow the scope. A consequential external or irreversible effect
still needs its actual authority; do not infer release permission from coding
or merge permission.

## Selected-candidate CI and continuous ownership

Keep one delivery lead through focused checks, directed review, repair,
queue admission, qualification and landing. Compare alternatives locally.
Select one candidate per objective before opening a PR. Opening a Draft
still starts CI. Avoid duplicate runs and classify failures before retrying.
Use supported events or bounded checks. On interruption retain the exact
candidate, run and attempt, findings, evidence, owner and next action.

Inspect submitted reviews, inline threads including outdated unresolved threads,
and ordinary Conversation findings. Missing/partial reads and provider quota skips
are not a clean review. Repair or refute material findings with current evidence,
reply before resolving a thread, and read back both transitions. An earlier clean
review does not suppress a later valid finding. Preserve unaffected proof while
refreshing the dimensions changed by a repair or actual integration interaction.

When the task delegates ordinary integration and the final conditions below hold,
finish the protected merge without another routine approval. Explicit read-only,
Draft-only, release, settings and credential boundaries remain unchanged.

## cargo-allow Product Boundary

`cargo-allow` is a direct source-tree exception ledger. It scans repository
files without executing project code and checks syntax-visible findings against
`policy/allow.toml`.

Do not introduce requirements for Cargo metadata, `cargo check`, rustc, Clippy,
build scripts, proc macro expansion, dependency resolution, ripr,
unsafe-review, coverage tools, network access, or GitHub API calls for
`cargo-allow`'s own scan.

Other tools can provide evidence. `cargo-allow` owns the durable source
exception ledger.

Never suppress findings just to pass CI. Never silently broaden policy. Never
auto-extend expiry. Never launder `baseline_debt` into approval. Never claim
macro-expanded, type-aware, MIR-level, build-aware, control-flow, data-flow,
unsafe-proof, test-adequacy, or coverage-proof behavior until implemented.

## Git, PR, and Review Workflow

For exploratory, review-only, or analysis-only work, stop at findings unless
the user turns it into an implementation lane.

When asked to review or re-review a pull request, validate review feedback, or
decide review currentness, follow
[`.agents/skills/review-current-head/SKILL.md`](.agents/skills/review-current-head/SKILL.md).
Bind the review to the exact live base/head pair and effective merge base,
inspect the complete changed-file set plus relevant owners and consumers, check
existing review threads before posting, and prefer one batched actionable
review. Do not mutate the branch while claiming independent review.

**Directed review** keeps the same active thread. Switch from writing to
read-only review and ask a series of focused questions, one at a time.
Use the [question sequence](.agents/skills/review-current-head/SKILL.md#directed-review)
and any relevant skills in that thread. Check answers against fresh evidence
and follow up on contradictions. Record the result, decisive evidence and
limits. This counts as same-maintainer review when the author performs it.
Never claim a separate independent reviewer on that basis.

If the reviewer pushes a repair, the prior review is stale and the new head
requires fresh affected review. If the base or merge base changes, recompute the
effective diff and rerun every affected review dimension before preserving the
verdict. A new material finding can withdraw readiness without any source
change. A new SHA does not erase unaffected evidence.

In this solo-maintainer repository, Draft is a machine-visible safety control
for unresolved blocking review findings. When a review identifies a
merge-blocking defect, the PR must be converted to draft in the same pass
(`gh pr ready --undo`); only a fresh re-review on the repaired head confirming
zero blocking findings may restore it to ready (`gh pr ready`). **Ready is
review/UI state, not a qualification request or merge authorization.** Do not
toggle it merely to start CI.

For a user-authorized swarm or PR lane, scoped commits, branch pushes, PR
creation, PR updates, repair, review, qualification observation, protected
merge, post-merge sync, and cleanup are normal once each transition's actual
prerequisites are satisfied.

Do not stage unrelated files. Treat uncommitted user changes as user-owned
unless they are clearly created by the current lane. Before git operations that
change state, inspect branch, status, and the relevant diff.

Do not hard-reset, force-push, rewrite history, or move branch refs unless
explicitly asked. Do not push directly to `main`; use the normal protected PR
merge path unless the user explicitly asks for authorized repository
maintenance.

## Ordinary Development Qualification

Use the [native merge queue](docs/ci/merge-queue-cutover.md) under #4602.
Check the live rules for `main`, required contexts, queue state and workflow
triggers before acting. The installed first stage retains PR checks and a
`push: main` replay alongside `merge_group`. Inspect all applicable runs.
The target of zero development Actions requires a separate cutover.

For every declared obligation, the selected proof plan records one of:

```text
execute
reuse_verified
not_applicable_with_evidence
blocked_or_not_proven
```

Unknown impact widens proof or blocks. A cache hit is not a test result. A
review-readiness Check is not independent qualification. Historical proof remains
true for its observed source; current applicability is assessed separately.

The normal complete active ordinary qualification targets no more than 20
minutes, including required setup, selected children, finalization, and trusted
result publication. Queue/request latency and shifted local work are measured
separately. Do not meet the target by weakening proof or hiding work.

## Final Judgment and Merge

Green CI alone is not merge readiness. The last product and integration
judgment happens **before enqueue**. Verify the following in order.

1. **Reviewed head (H).** Reacquire the live head, base ref/SHA and merge
   base. Refresh affected review and test evidence. Confirm the PR is
   non-draft, mergeable, fits the product and release boundaries, and has
   resolved substantive conversations. Verify the actual admission checks,
   including `pregate`, `test`, `review-readiness` and `frozen-subject-lock`.
   Retain the review disposition for the reviewed source and inspect any
   subsequent evidence-only delta. Missing, pending, stale, failed,
   cancelled or silently skipped proof cannot establish success.
2. **Admission.** Under ordinary integration authority, enqueue through the
   native protected squash queue with the expected head SHA. Check existing
   queue state first and read back uncertain outcomes before retrying.
   Enqueue authorizes landing if the queue candidate qualifies. Do not use
   direct merge, auto-merge or a protection bypass as a fallback.
3. **Merge group (G).** Inspect the actual base, predecessors, group commit,
   tree, runs, attempts and required results. A new composition needs new
   qualification. Never substitute H's checks for G's. A green G can land
   immediately. Withdraw on a new material blocker, verify the withdrawal
   and record the actual landing if it won the race. Draft alone cannot
   confirm withdrawal.
4. **Landing (M).** Compare the landed tree to G and follow the actual
   post-merge workflows. Run affected integration checks on any difference.

Read back the PR state and actual landed commit/tree. A successful API response
alone is not reconciliation. Qualification on one composition is not proof that
a materially different squash tree was executed.

Deleting local or remote branches and worktrees is allowed for branches and
worktrees created by the current lane, or confirmed stale after inspection. Do
not delete ambiguous user work.

## Release Workflow and Authority

Publishing, tagging, install-smoke checks, public install-doc updates, and
release-record finalization require explicit release authorization. A merge
verdict does not grant it. Once release authorization is explicit, perform the
release steps directly, in dependency order, and record evidence. Do not leave a
release half-finished unless a real blocker appears.

Pushing a `v*` tag triggers
[the release workflow](.github/workflows/release.yml) and can perform real
crates.io uploads. Never push test tags. Read the
[release runbook](docs/release/README.md) for the selected registry-token
path, nonpublishing dispatch and separately authorized recovery. Preserve
the exact frozen subject and authorization boundary.

## Validation

Run the narrowest useful validation first, then broader checks when practical.
Use the cargo-allow no-new guard as the default final source-tree check:

```bash
cargo run -p cargo-allow -- check --mode no-new --format markdown --receipt target/cargo-allow/check.receipt.json --output target/cargo-allow/check.md
```

Report checks as pass, fail, not run, unavailable, or not applicable. Include
relevant failures and validation gaps. Do not claim tests, builds, publishes,
deployments, merges, or releases succeeded without direct evidence.

After merge, reconcile the issue and retain applicable candidate proof with
its original identity.
After a green merge, sync `main`, rerun the required lightweight source guard,
and perform post-merge cleanup of temporary local artifacts, especially when
disk/memory pressure is present. Inspect ownership and retain useful proof
first; clean `target/cargo-allow`, `target/package`, scratch files, stale
branches and disposable worktrees created for the lane only when they are no
longer needed. Do not delete another lane's caches, evidence or unfinished
work, and do not discard useful warm build state without a reason.

## Implementation Defaults

Use nearby project patterns before introducing new structure. Add or update
tests when behavior changes. Update docs, examples, schemas, generated artifacts,
and lockfiles only when the change requires it.

Do not add dependencies when the repo or standard library already solves the
problem cleanly. Avoid unrelated refactors.

## Active Priorities (#3768 Campaign Train)

0. Agent context, skill, and readiness controls (#3731, #3770, #3747)
1. RC.1 external reconciliation (#3759)
2. Release safety kernel (#3744, #3755, #3752, #3761, #3760)
3. Installed usability and pilots (#3771, #2466, #2467, #3151, #2485)
4. Candidate preparation, verification, and CI economy (#3750, #3773, #3774, #3753, #3751, #4602)
5. Final 0.2.0 candidate refreeze (#2501)
6. Hard STOP for separate explicit release authorization (#3760)
7. Final release execution and closeout only under #2502 authority

## Public Release Identities and Claim Boundaries

- `cargo-allow` public prerelease: `0.2.0-rc.1` (usable pilot evidence with incident lineage; not reusable as final package bytes or authorization).
- Stable rollback baseline: `0.1.11`.
- Prospective final: `0.2.0`.
- Shared prerequisites are protocol and snapshot `0.1.0` plus the pending [repo-edit `0.1.1` patch](docs/release/repo-edit-0.1.1.md). The source index, `cargo-intent` and `cargo-proof` remain on `0.1.0`.
- `cargo-intent` and `cargo-proof` are independently experimental siblings and do not gate `cargo-allow`.
- Public `rc.1` is usable pilot evidence with incident lineage, not final exact-byte proof.
- Dormant contingency: `0.2.0-rc.2` is selected only if RC dogfood uncovers package-byte defects requiring an additional public prerelease before final support decisions.

## Session Lane Classification

Every work session operates in one of the following lane classes:

- `ReversibleImplementation`: Scoped code, doc, test, or config changes with proof, PR, exact-head handoff, and merge verification.
- `ReadOnlyReview`: Independent exact-head PR review and currentness verification following `.agents/skills/review-current-head/SKILL.md`.
- `ExternalObservation`: Read-only queries of external registries, CI runs, or issue states without local mutation.
- `RootDecision`: Escalation of policy, architectural, or release choices requiring human operator selection.
- `IrreversibleOperation`: Tag mutation, crates.io publish/yank, GitHub release publish/replace, or live secret/setting changes; require explicit authority and exact recovery posture.
- `BlockedOrStale`: Halting the affected route when dependencies, base refs, or prerequisites are stale or blocked while independent eligible work continues.

## Release Immutability Law

Once a release tag triggers an external CI run or any crate row is uploaded to
crates.io, that tag is immutable: never delete, move, retag, or overwrite it.
Any downstream repair requires a new version candidate under a fresh freeze and
separate authorization.

## Windows Shell

Prefer single-quoted PowerShell `-Command` strings when using `$`, `$_`, or
script blocks.

Do not assume Unix tools like `ls`, `grep`, `sed`, or `awk` are available.
Prefer `Get-ChildItem`, `Select-String`, `Get-Content`, and `Format-Table` for
local inspection.

If a command fails from quoting, fix the quoting before changing the underlying
task.

## Communication

Lead with the result. Keep summaries short and concrete. Use file paths,
commands, PR numbers, release versions, and failure modes when they matter.
