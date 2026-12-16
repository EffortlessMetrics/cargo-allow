---
name: cargo-allow-0.2-campaign
description: Orchestrate and execute reversible implementation issues for the cargo-allow 0.2.0 campaign (#3768). Use to select next unblocked issues, classify session lanes, implement bounded changes, run validation, open/update PRs, obtain current-head review, retain ownership through native queue qualification and protected landing, and reconcile merged state. Do not use as the primary substantive PR review skill or for unauthorized release operations.
---

# Cargo-Allow 0.2 Campaign Orchestrator

## Trigger

Activate this skill when the task is to:

- orchestrate or execute work in the cargo-allow `0.2.0` campaign (#3768);
- select the next unblocked issue or active PR in the campaign train;
- implement or carry forward one bounded reversible issue;
- prepare a scoped implementation packet, run validation, and open/update a PR;
- hand off a finished author head to `review-current-head`;
- reconcile a merged child issue on `main` and route to the next unblocked lane.

Do not activate as the primary substantive PR review skill. Hand substantive PR review to `review-current-head` after the author head is final. The delivery lead keeps the same active thread for [directed review](../review-current-head/SKILL.md#directed-review).

## Required Live Inputs

At session start, reload:

- `GEMINI.md`, `AGENTS.md`, and `CLAUDE.md`;
- `#3768` campaign controller and `docs/campaigns/cargo-allow-0.2.0.md`;
- selected child issue and predecessor issue acceptance states;
- open PRs, active branches, and their current base/head/check/review state;
- current `main` commit/tree and recent relevant merges;
- current external release/registry state when the issue depends on it;
- local branch, status, diff, and dirty worktrees when in a checkout.

Conversation memory, a prior issue summary, and a task-run narrative are not current state.

## Session Lane Classification

Before acting, classify the selected work as exactly one lane:

```text
ReversibleImplementation
ReadOnlyReview
ExternalObservation
RootDecision
IrreversibleOperation
BlockedOrStale
```

### ReversibleImplementation

May edit source, tests, docs, schemas, workflows, fixtures, and repository policy in a scoped branch; run validation; push; open/update a PR; hand off for current-head review; enqueue only after a fresh non-blocking current-pair review and terminal required admission checks, observe the merge group, then verify `main` and reconcile issues.

### ReadOnlyReview

Activate `review-current-head`. Do not mutate the branch while claiming independent review. If repairs are needed, return a bounded repair packet to one writer.

### ExternalObservation

Query GitHub Actions, releases, crates.io, docs.rs, checksums, branch/ruleset state, and retained artifacts. Write only observation/reconciliation source through a normal PR when the controlling issue authorizes that reversible record. Observation never authorizes mutation.

### RootDecision

Prepare the narrowest decision packet with recommendation, deciding criteria, consequences, and what would change the call. Stop and request human operator decision. Examples: selecting pilot repositories (#3771), choosing whether `rc.2` is required, accepting a supported limitation, and final release authorization (#3760).

### IrreversibleOperation

Stop unless the user has explicitly authorized the exact operation and controlling typed authorization/evidence exists. Prohibited autonomous actions: tag create/move/delete, crates.io publish/yank, GitHub Release publish/replace, live repository setting changes, and external target-repository mutation not already authorized.

### BlockedOrStale

Update or comment on the child issue with the exact blocker or stale premise and route to the current owner. Do not implement an obsolete issue body merely because it is labeled agent-ready.

## Issue Selection Algorithm

1. Start at controller #3768 (`docs/campaigns/cargo-allow-0.2.0.md`); do not use open issue count as a priority signal.
2. Select an issue explicitly listed in the active campaign rail whose predecessors are complete.
3. Check for an active PR or recent writer on that exact semantic owner.
4. If an active viable PR exists, coordinate or review rather than forking.
5. If a lane is stale, inspect its exact branch/head/comments/checks before deciding to continue or replace it.
6. Prefer the existing candidate. Useful alternatives may be compared with focused proof, but select one candidate to land before expensive qualification; do not create duplicates merely to fill capacity.
7. Prefer the smallest issue whose completion unblocks multiple later rails.
8. Keep experimental siblings (`cargo-intent`, `cargo-proof`) optional; do not import them as `cargo-allow` release blockers.

## Implementation Packet

Before making broad edits, retain in the issue or PR:

```text
controller and child issue
live main/base/head identity
purpose and exact owned seam
predecessor evidence consumed
scope and non-goals
highest-risk invariant / false-green route
required negative controls
expected changed files/consumers
validation plan
external/irreversible actions = none
claim boundary
```

## PR Lifecycle and Merge Rules

1. Reconcile current main and any existing candidate. Do not restack merely because unrelated main advanced.
2. Implement one complete objective on a bounded branch with one integration owner. Keep the working context through review, repair and landing.
3. Run narrow tests and falsifying review first; select the candidate intended to land before expensive qualification. Other alternatives remain on focused proof.
4. Run the default source-tree guard:
   ```bash
   cargo run -p cargo-allow -- check --mode no-new --format markdown --receipt target/cargo-allow/check.receipt.json --output target/cargo-allow/check.md
   ```
5. Inspect live rules and [workflow triggers](../../../docs/ci/merge-queue-cutover.md). Publish the selected candidate through the PR template. The installed first stage still runs PR and main-push checks. Verify any later cutover before relying on zero development Actions.
6. Switch to read-only review in the same thread. Ask the directed questions in `review-current-head` one at a time. Inspect formal reviews, inline and outdated threads, and ordinary Conversation findings. Verify or refute findings against current evidence. Reply before resolving and confirm readback. Return to writing for repairs and repeat affected review on the new pair. Retain one truthful disposition, including the reviewer relationship and evidence limits.
7. Check the live base, merge base, head, evidence-only delta, required PR checks and product fit. Bind conditional landing authority to exact H. Use the installed native queue with the expected head SHA. Read back uncertain responses before retrying. G is created after admission. Do not bypass the queue or enable routine auto-merge.
8. Retain the owning lead through native queue wait and actual-G proof using supported events/waits or bounded checks. Inspect G, base/composition, run/attempt and required results. Failed, missing, cancelled, partial, silently skipped or wrong-subject proof cannot authorize landing. Classify red evidence before repair or justified retry; changed composition needs a new G.
9. Enqueueing already grants conditional protected landing authority. Do not assume a manual pause after green G. New material findings at unchanged H require withdrawal and readback; if native landing wins the race, record M and route the repair. Source or UI readiness alone is not an effective withdrawal receipt.
10. Read back actual M, compare its tree to G, inspect any main-push runs and reconcile the child and #3768. Reuse applicable local evidence and run affected integration checks for composition changes. Retain accessible proof bytes before cleaning task-owned disposable state; a receiver must retrieve unique evidence before an executor transfer.

A real interruption or exhausted execution window gets a precise continuation with
candidate, owner, request/run/attempt, evidence, findings and next action. Resume
the existing transaction, including reading back an uncertain merge, rather than
issuing duplicate effects. A normal CI wait is not an automatic handoff.
The target is at most 20 minutes of complete CI execution, with queue time separate;
do not omit obligations, hide setup or raise timeouts to claim compliance.
Explicit Draft-only/read-only and reserved release/settings/credential boundaries
remain. The root's selected-candidate policy applies to this route.

## Release Immutability Law

- Never delete, move, or recreate `v0.2.0-rc.1`.
- Never publish another `0.2.0-rc.1` package row.
- Never treat a tag push or latest green CI run as release authorization.
- Never continue a partial release from moving `main`.
- Never create `v0.2.0`, access publication tokens, or publish releases from an ordinary implementation session.
- After #2501 final candidate refreeze becomes Complete, hard STOP for separate explicit #3760 release authorization.
- Any repair after an externally observed release tag requires a new version candidate under a fresh freeze and authorization.

## Evidence and Post-Merge Reporting

After each merged child, report on the child and #3768:

```text
merged PR and commit/tree
owned acceptance rows satisfied
commands/checks and results
retained receipt/artifact identities
remaining limitations
external/irreversible actions performed = none
next unblocked issue or RootDecision
claim boundary
```

Do not claim a publish, release, install, review, or provider result without direct evidence.

## Claim Boundary

A shared Agent Skills implementation router for the cargo-allow final-0.2 campaign. It enables agents to select, implement, hand off, merge, and reconcile reversible issue work under checked boundaries; it does not authorize external or irreversible release operations.
