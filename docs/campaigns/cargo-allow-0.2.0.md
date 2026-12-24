# Cargo-allow 0.2.0: Current Execution Plan

Controlling issue: [#3768](https://github.com/EffortlessMetrics/cargo-allow/issues/3768).
Long-lived roadmap: [#2045](https://github.com/EffortlessMetrics/cargo-allow/issues/2045).

## Factual checkpoint — 10 October 2026

Observed basis: [`main@fdceec96c9b2bab35c123a0a0b3708654292d0a7`](https://github.com/EffortlessMetrics/cargo-allow/tree/fdceec96c9b2bab35c123a0a0b3708654292d0a7),
tree `09e3af9b1e47b8b5b2554c43e676f84c7463d968`, observed at 23:25 UTC. The
repairs listed below have merged. The exact [post-main pre-gate](https://github.com/EffortlessMetrics/cargo-allow/actions/runs/38092445749/job/114331476434)
passed workflow syntax, formatting, the enforcing no-new guard with zero new
unreceipted findings across 2,683 files and 16,681 findings, and typed pre-gate
evaluation. This is bounded source
evidence; final qualification, the production publication operation and public
release closeout remain unproven. Independent download and readback of
[artifact 11684697654](https://github.com/EffortlessMetrics/cargo-allow/actions/runs/38092445749/artifacts/11684697654)
verified its sole 975-byte `pregate-result.json`, exact head/base binding and
successful checks. The 642-byte archive SHA-256 is
`b74c423d3274413902228cd19cfc8af03cf2329ec8a5eade2ae535288fccb092`;
the member SHA-256 is
`bd11e1e3ec9bebb3f8ece93bd7a5c601023893d61529a8ba927fcc27f7a81088`.

This dated map records sequencing and blocker classification. [#3768](https://github.com/EffortlessMetrics/cargo-allow/issues/3768)
owns the moving PR queue, exact branch/check state and integration order. Child
issues own implementation acceptance. Reload those live authorities when source,
ownership, evidence or a maintainer decision changes; do not reuse this
checkpoint as a current-pair review. Recommendations below remain unratified
except #3877 and the O3 objective, both ratified 2026-11-12: the implemented
configuration precedence is preserved unchanged for 0.2.x, with advanced opt-in
and changed precedence deferred to 0.3 under #3878. #3761 is a live owner
decision - its six proof suites landed 2026-11-03 in #4730 (`ba6f8ab0`, an
ancestor of main) and the `release-manifest` release role consumes them, but
the issue's last comment is a 04:43Z finding that widens scope, so it does not
close. Its remaining real-release generation proof is #2501's package-set
obligation; the frozen-manifest role stays a live owner decision.

## Current bounded objective (O3, ratified 2026-11-12)

Release-path closeout. Checkpoints: 2026-11-19 = #4744 landed, #3792 first slice merged, #3151 producer sequence started; 2026-11-26 = second slice, not a release date. Target end of Q1 2027, reviewed at the 19 November checkpoint. In order:

1. #4744 — land the merge-queue step-1 cutover with the frozen-subject invalidation record and the sentinel concurrency fix. It merged through the queue as entry 1; the AGENTS.md reconciliation to the pre-enqueue judgment did not land with it.
2. #3792 — the seven `zero_mutation_proof` flags in `scripts/release-rehearsal.py` become measured outcomes with falsifiers instead of hardcoded `False`. First slice: one Linux worker profile plus the tag-mutation denial family end to end, producing the first true flag; the invocation-boundary guard is part of that slice, not a separate first step.
3. #3151 - produce installed-surface evidence and a named residual. The `release_freeze_experience.rs::retain_dependencies` node stays `NotProven`: it records `#2466` (clean-pilot producer/reader) and `#3151` (selected-case documentation producer and byte oracle) unconditionally, and `#3149` for `CommandCaseJoin::Absent`. A Complete freeze needs a v2 docs-execution contract plus the `#2466` and `#3149` producers; that is a campaign, not a slice, and the contract amendment is a user decision.
4. #2501 — refreeze on the post-#4744 merged tree.
5. Stop at #2502/#3760 for the user's authorization.

Queue proof of record, with three release-rehearsal jobs still bound by ref name. The merge queue is enabled with a `merge_queue` rule (SQUASH, ALLGREEN, max 3) under ruleset 16868781, and #4744 landed through it as entry 1.

Standing non-goal: no new release-control subsystem, gate or `NotProven` hold before 0.2.0 ships; every new safety surface must retire at least one existing hold. The review-readiness publisher suite-binding repair is deferred to after 0.2.0, behind #2501.

## Selected product and release boundary

- Product target: `cargo-allow 0.2.0`, stable channel, `v0.2.0`.
- Stable rollback baseline: `0.1.11`.
- Public pilot: `0.2.0-rc.1`, with append-only moved-tag/publication incident
  lineage. Preserve its tag, packages and retained history; none is final
  package-byte, freeze or authorization evidence.
- Final closure: ten cargo-allow-family packages at exact `0.2.0`, with
  release-coupled requirements `=0.2.0`, plus three selected shared
  prerequisites. Protocol and snapshot retain their public `0.1.0` checksums.
  [Repo-edit `0.1.1`](../release/repo-edit-0.1.1.md) requires a separate
  publication and verified checksum before final qualification.
- Final Rust/MSRV: `1.95`. The `0.1.11` rollback build floor is separate.
- Cargo-intent and cargo-proof remain independently experimental siblings.
  Their absence must not break the cargo-allow core journey.
- The selected crates.io substrate is #3389's GitHub Actions
  `CARGO_REGISTRY_TOKEN` path. Provenance attestation and crates.io
  authentication are separate authorities.
- `0.2.0-rc.2` is not selected. Another public prerelease requires an explicit
  maintainer decision based on changed package bytes and pilot risk.
- This plan grants no tag, token, registry, GitHub Release, live-setting or
  external-pilot mutation authority. Those operations require their exact
  separate authorization and checked prerequisites.

## What has landed

The September source queue is no longer the active work list. These source and
fixture repairs are merged at the checkpoint above:

| Merged repair | Bounded outcome |
| --- | --- |
| [#4424](https://github.com/EffortlessMetrics/cargo-allow/pull/4424), under #4423/#3790 | Ordinary dispatch can reach its nonpublishing dry-run branch without an authorization input. The remaining pre-token and production-authorization boundaries retain their own owners. |
| [#4437](https://github.com/EffortlessMetrics/cargo-allow/pull/4437), under #3839 | The selected pinned cargo-deny binary runs without the recurring Docker Hub acquisition failure; the audit gate and arguments remain enforced. |
| [#4440](https://github.com/EffortlessMetrics/cargo-allow/pull/4440), under #4439 | The real Windows junction fixture avoids the intermittent PowerShell setup timeout and retains its behavior assertions. |
| [#4430](https://github.com/EffortlessMetrics/cargo-allow/pull/4430), under #4349 | Diff/worklist schemas agree with actual nonempty producer output, including coverage movement and location fields. |
| [#4445](https://github.com/EffortlessMetrics/cargo-allow/pull/4445), one #4345 slice | A malformed selected policy is reported as malformed rather than missing. Outside-inventory evidence and stale-plan diagnostic work remain under #4345. |
| [#4432](https://github.com/EffortlessMetrics/cargo-allow/pull/4432), under #4427/#2497/#3761 | Package reconstruction preserves the downloaded publication receipt. Both consumers accept a null first-irreversible marker only for validated all-existing rows and reject package-only or incident substitutions. The bounded #4427 issue is closed. |
| [#4431](https://github.com/EffortlessMetrics/cargo-allow/pull/4431), under #4350 | Explain combines canonical lifecycle headlines with full-ledger ambiguity. Actual CLI lifecycle-plus-tie and mixed-outcome controls preserve raw blocking posture; the bounded #4350 issue is closed. |
| [#4434](https://github.com/EffortlessMetrics/cargo-allow/pull/4434), under #4425/#2501/#3842 | Final-freeze composition admits the canonical rehearsal phases and required reversible outcomes, with explicit repository binding. The bounded #4425 consumer issue is closed; the real #3792 producer and qualification remain incomplete. |
| [#4451](https://github.com/EffortlessMetrics/cargo-allow/pull/4451), under #4377 | The rehearsal fixture acquires an exclusive private root before fallible setup and verifies contextual cleanup. This repairs the required-test failure previously blocking #4446. |
| [#4450](https://github.com/EffortlessMetrics/cargo-allow/pull/4450), under #4449 | The cargo-proof subprocess fixture reserves private roots exclusively and retains its timeout/reaping controls. This is bounded fixture reliability for the independently experimental sibling. |
| [#4447](https://github.com/EffortlessMetrics/cargo-allow/pull/4447), under #3925/#3927 | The bounded operation-store adapter retains exact record bytes, guarded ref updates, witnesses and archive readback. Actual provider qualification, custody and complete operation composition remain separate. |
| [#4454](https://github.com/EffortlessMetrics/cargo-allow/pull/4454), under #4453 | The native-root argv test uses an immutable executable, compares exact native bytes and preserves typed spawn/timeout controls. Its Linux writable-script control proves the original ETXTBSY distinction. |
| [#4444](https://github.com/EffortlessMetrics/cargo-allow/pull/4444), under #3790/#3792 | Shared-registry preflight runs before selected-token environment expressions are evaluated, using the actual runner ordering. The bounded source repair preserves token-free nonpublishing paths; full authorization, custody and rehearsal isolation remain unproven. |
| [#4442](https://github.com/EffortlessMetrics/cargo-allow/pull/4442), under #4441/#3792 | The rehearsal rejects selected-token key presence before admission/output work and checks again after its phases and final checkout. Owned child environments exclude those keys before retrieving values. This bounded foundation does not establish whole-process credential or mutation prevention. |
| [#4443](https://github.com/EffortlessMetrics/cargo-allow/pull/4443), under #4362 | Actual outer hooks CLI tests prove selected child-root inheritance, clean/finding results and missing-policy refusal without the override. Hostile Git-selector controls preserve the foreign index/canary bytes and prevent outside policy writes. Production hook behavior is unchanged. |
| [#4457](https://github.com/EffortlessMetrics/cargo-allow/pull/4457), one #3761 slice (#3761 is a live owner decision; its six proof suites landed 2026-11-03 in #4730) | Matching checksums require a confirming publication state before typed package rows become manifest-ready. Missing/ProviderUnavailable and malformed-evidence distinctions survive both package classes, row/batch consumers and the real CLI. The shell manifest generator already refused those incomplete states; the `release-manifest` release role now consumes the typed evidence, and the real-release generation proof remains #2501's package-set obligation. |

The two latest merges retain separate process exceptions:

- [#4443 merged at 22:08:17 UTC](https://github.com/EffortlessMetrics/cargo-allow/issues/3768#issuecomment-6102708283)
  into `5c42baee`, while its retained-review readiness had failed on historical
  JSON and the current own-record bootstrap remained absent. Its clean source
  review and source CI do not supply that missing prerequisite.
- [#4457 merged at 22:42:44 UTC](https://github.com/EffortlessMetrics/cargo-allow/issues/3768#issuecomment-6103042903)
  into `fdceec96`, after readiness had failed on `cc34a88d` / `5c42baee` with
  the historical `9d87049a` / `afa6a7d7` record still retained. The later
  publisher failure and successful main guard do not retroactively complete
  its exact-pair retained review.

Preserve the landed source and both exception histories. The shared GitHub
account alone does not identify the execution that took either merge, and this
map does not approve either exception or claim those missing bootstraps passed.
The [coordinated continuation](https://github.com/EffortlessMetrics/cargo-allow/issues/3768#issuecomment-6103182298)
remains #4433, then #4435, then #4458, with exact resulting-main guards and
fresh affected-pair review at each relevant base change.

Earlier delivered foundations remain available:

| Foundation | Current disposition |
| --- | --- |
| Registry observation #3850 | Credential-free adapter merged through #4287. Refresh actual observations for the selected candidate; do not build another observer. |
| Authorization #3789 / #3790 | Production model/compiler and post-tag gate exist through #4291/#4292; #4299 binds the annotated tag object. Complete production composition remains below. |
| Dependencies and security-update routing | #4204/#4170 and #4273/#4274 are resolved source lanes. #4284 closed unmerged after evidence transfer. |
| Configuration #3875 / #3876 | Shared resolution and supported-consumer cutover are complete. #3877 was ratified 2026-11-12: the implemented precedence is preserved unchanged for 0.2.x, with advanced opt-in deferred to 0.3 under #3878. |
| Default burden #3883 | The measured corpus is delivered. #3884/#3885 own the profile decision and implementation. |
| Installed candidate #3151 | #4390 delivered a nonpublishing glibc 2.35-compatible candidate and bounded installed-host journey. It did not complete external adoption or final ReleaseExperience. |
| Supporting tools #4403 | All six reported items are delivered through #4410–#4414 and #4416; the issue is closed. |

Earlier scanner-completeness work under #2486/#2492/#2493/#2494 remains accepted
within its demonstrated scope. The newly found committed-revision reader gap
needs a bounded repair of contradicted acceptance, not a restart of that train.
An open umbrella may still need final proof or truthful closeout even when its
source foundation has landed.

## Stage 1 — repair release evidence admission

These defects can turn insufficient evidence into an apparent successful
handoff. Finish them before trusting a successor final freeze.

| Owner | Required production result |
| --- | --- |
| [#4426](https://github.com/EffortlessMetrics/cargo-allow/issues/4426), under #2501/#3842/#3774; PR #4438 | Replace shared-row-count currentness with the existing typed registry evaluator. Bind all 10+3 identities/checksums, independently assembled expected context, a real evaluation clock and a selected freshness window. Missing authority remains NotProven; stale, malformed and provider-failed observations remain non-clean. #3792/#2501 retain the production-input wiring. |
| [#3761](https://github.com/EffortlessMetrics/cargo-allow/issues/3761) | Live owner decision: the six proof suites landed 2026-11-03 in #4730 (an ancestor of main), but the issue's last comment is a 04:43Z finding that widens scope, so it does not close. The bounded #4457 classifier repair is merged and the `release-manifest` release role consumes the typed evidence. What remains is the real-release generation proof for the selected package set, which is #2501's obligation, and the frozen-manifest role stays a live owner decision. |
| [#3792](https://github.com/EffortlessMetrics/cargo-allow/issues/3792), then #2501 | Prove the real rehearsal's canonical reversible phases and complete-except-unconsumed-authorization posture. #4444's preflight and #4442's selected-key foundation are merged. The first slice is one Linux worker profile plus the tag-mutation denial family end to end, with the invocation-boundary guard inside that slice, and it produces the first true flag; a usable qualifying-worker enforcement path for the remaining families follows. Neither foundation establishes every prevention control or a Complete producer. |

The delivered #4425 rehearsal admission and #4427 receipt-preservation repairs
above are foundations for these remaining owners, not duplicate pending tasks.

The [actual rehearsal producer](../../scripts/release-rehearsal.py) initializes
all seven zero-mutation prevention flags to false and retains incomplete
authorization/aggregate posture. Keep those claims unproven until their real
controls are demonstrated. A stricter consumer cannot manufacture missing proof.

The [bounded #3792 engineering sequence](https://github.com/EffortlessMetrics/cargo-allow/issues/3792#issuecomment-6101981804)
puts the invocation-boundary guard - each existing operation's selected
executable, complete argv, root and output, including the nested publisher -
inside the first slice rather than ahead of it. The first slice is one Linux
worker profile plus the tag-mutation denial family end to end, and it produces
the first true flag because the profile, not the guard, is what confines the
direct route. Later slices enforce the filesystem, credential, descendant and
network boundaries with allowed positives and actual forbidden-effect controls.
Prefetch inputs outside the worker, obtain independently bound registry
context, run all eight existing phases and seven denial families, and retain the
original producer evidence through #4452's qualification/custody/replay path.
Host/launcher, producer workflow/job, retention and observation-window selection
remain explicit inputs; a fixture or plan alone cannot qualify them.

#4249 remains the separate per-field rehearsal subject-binding test gap. Tests
for the new admission defects must invoke the real consumer and distinguish the
specific rejection from an unrelated failure. A green DTO/schema test is not
production-consumer proof. These children repair existing authorities rather
than defining another release model.

## Stage 2 — finish the production release operation

The existing authorization, custody, lease and operation types and the merged
#4447 operation-store adapter are useful foundations. Existing PR #4448 owns the
bounded final-tag driver composition. Advance that lane through its dependency
integration and current review; neither the adapter nor the post-tag check
proves this complete sequence:

1. **#3789/#3790:** assemble expected inputs from trusted freeze, package,
   support, registry, workflow and control authorities. Validate the exact
   external authorization before creating a tag or making a token reachable.
   #4424 repairs ordinary dispatch; merged #4444 supplies shared-registry preflight before
   the selected-token step and token-free nonpublishing publisher paths. Neither
   establishes the complete authorization/custody operation.
2. **#3940/#3927/#3925:** bind one operation identity to independently read-back
   authorization custody, durable lease and append-only single-use state.
   A caller-provided expected-context file or run-local success flag is
   insufficient authority.
3. **#3930:** drive the typed pre-tag intent/response/readback transaction before
   the current post-tag workflow. Create and observe one annotated tag only
   after admission; verify its object identity and peeled commit/tree. An
   ambiguous response permits reconciliation, not another push.
4. **#3389/#3922/#2509:** publish only frozen bytes in canonical dependency
   order from canonical operation/lease/journal state. Require independently
   downloaded checkpoints and exact registry checksum equality before unlocking
   dependent rows. Retain partial, conflicting and ambiguous outcomes with their
   original-candidate recovery lineage.
5. **#2497/#3726/#3933 (#3761 is a live owner decision):** preserve publication/install evidence, produce
   the typed public manifest, verify provenance, and independently read back the
   actual draft asset set before public finalization. Draft creation plus
   upload success is not actual-asset closeout.

Ordinary PR, push and default dispatch remain nonpublishing. Skipped, cancelled,
stale, malformed or failed predecessors cannot admit a token-bearing step.
Clean publication authority cannot become recovery, containment or yank
authority. Exercise production composition through bounded fixtures before
claiming this stage complete; no live release mutation is part of implementation.

Existing PR #4452 under #3792/#2501 owns replacing
[`readiness_decision_inputs()`](../../crates/cargo-allow/src/cli/release_freeze_command.rs)'s
hardcoded current qualification, merge-current, replay-feasible and empty
remaining-work posture with actual selected qualification and custody evidence.
For registry admission, copying the observer's context, using commit time as the
current clock or borrowing a fixture freshness window supplies no independent
authority. These adapters can be developed and negatively tested reversibly;
the still-unratified default/support choices do not block that engineering.

The `release-manifest` release role and the later public completion result are
implemented and wired through the actual manifest/workflow consumers. Preserve
attested frozen asset bytes through publication; do not rewrite them to break an
authorization/manifest dependency. The bounded classifier repair in #4457 and
that role do not by themselves produce the real-release generation proof, which
remains #2501's package-set obligation.

## Stage 3 — settle the supported core and first-hour contract

These current defects have existing owners. Independent work may run in
parallel when its source/evidence authority does not overlap another writer.

| Owner | Current remaining scope |
| --- | --- |
| #4351 / PR #4433 | Align every expiry projection with the existing law: an entry expires strictly before today; review-after and federation drain boundaries remain inclusive. Preserve lifecycle precedence and yesterday/today/tomorrow proof through supported consumers. The repair is Ready at `c7c4ad32` / `fdceec96`, after actual [source review 5481106610](https://github.com/EffortlessMetrics/cargo-allow/pull/4433#pullrequestreview-5481106610) and [metadata review 5481134809](https://github.com/EffortlessMetrics/cargo-allow/pull/4433#pullrequestreview-5481134809). Remaining native CI, protected merge and exact resulting-main enforcement still gate closeout. |
| #4345 | Finish outside-inventory evidence classification and the stale-plan diagnostic contract after the merged malformed-policy slice. Keep typed hard-error routing and executable guidance without deriving semantics from prose. |
| #4334 / PR #4446 | Broader init/propose collision and existing/tracked evidence guidance remain. Draft source `e8be4d89` / `fdceec96` now has candidate-specific retry exclusion and manual fallback for unproved inventory or drive-relative placement, with actual [source review 5481173180](https://github.com/EffortlessMetrics/cargo-allow/pull/4446#pullrequestreview-5481173180) clean at 23:23:37 UTC. Its 19 focused and 18 real CLI tests retain actual `c8d4a871` provenance; fresh formatter, compilation, governed diff and no-new passed on tree-equivalent `bf161b61`. Current record/bootstrap and native gates remain; no new native Windows/PowerShell qualification is inferred. |
| #4335 | Teach the measured initial-red behavior of ordinary repositories under the current default instead of presenting empty init as a generally green adoption path. |
| #3149 / PR #4460 | Finish the bounded command-summary repair. Hosted `8d103b96` remains Draft after the [late-emit Findings review](https://github.com/EffortlessMetrics/cargo-allow/pull/4460#pullrequestreview-5481123777). The local continuation also has confirmed renderer-list truncation and ignored RenderFailed outcomes under repair; no current clean source or merge verdict is claimed. |
| #3149 / #3882 | Preserve delivered migration and the full accepted denominator. The 107-group catalogue and first-A collector/native reader are frozen locally at `7e906fd2`, unhosted and Partial. Actual installed summary/detail/effect parity, later command families, human/terminal controls and installed help/reference/completion obligations remain. |

The [#3149 execution packet](https://github.com/EffortlessMetrics/cargo-allow/issues/3149#issuecomment-6102117077)
preserves delivered A–D work and all eighteen applicability dimensions. The
separate local `7e906fd2` producer/reader now retains 107 groups: 29 selected
adopt/doctor/audit/check JSON cases and 78 unexecuted groups, including the
remaining A–C, diff-D and #3882 obligations. It collects real detail and summary
from one supplied-binary invocation per case and uses native typed readback;
it neither reruns evaluation nor delegates semantic admission to Python.

The actual 29-case source-build `cac61260` collection, read by tested
source-build `7a460a41`, has 21 valid, eight incomplete and zero invalid
observations. Overall qualification remains Partial with 86 unsatisfied case
obligations. This is neither an installed-candidate result nor integration into
#3151/#2501. The final local focused suite passed two Rust wrappers and all
22 inner transport/native groups, but its default-profile build failed with
E0463 for `allow_diff` and emitted no requested guard receipt. That failure
remains separate from subsequent successful native guards using the preserved
tested executable after exact Rust/Cargo/depfile input comparison. Fresh hosted
compilation, independent full source review and current-main integration remain.

The separate #4460 local `996ab5f3` continuation correctly reports a single
blocked JSON output as an instrument failure, but real controls still show
comma-separated renderer selection truncating the requested list and a returned
RenderFailed outcome leaving a success summary/receipt. The earlier proposed
second-member failure control did not reach that member and is not proof of a
partial-write failure. Those further repairs and discriminating controls remain
with the existing writer; the local observations do not make hosted `8d103b96`
clean or complete the command-family denominator.

Existing candidate journeys establish their own executed scope; they do not
execute the additive summaries or every accepted command and documentation
surface. Retain each expected case, exact installed executable, argv/cwd,
selected configuration, detailed typed artifact, summary and effect, and derive
parity from the same evaluation. Missing cases, foreign subjects, contradictory
summaries and arbitrary replacement detail must remain unsatisfied. Independent
review after this checkpoint found false acceptance of replacement detail by the
local `7e906fd2` reader; repair and independent verification of its semantic checks
remain open. Runtime resolved configuration, selected profile/mode,
same-evaluation artifact-set and authenticated
installation/custody bindings remain explicit gaps. Feed the original members
into the existing #3151/#2501 consumers; a stricter experience reader cannot
supply missing executions or installed qualification.

**Committed-revision reader [#4428](https://github.com/EffortlessMetrics/cargo-allow/issues/4428),
under #2494/#3300/#1916, is a supported diff-completeness and bounded-input
blocker, with its bounded repair in PR #4435.** Checkpoint main still has
unbounded batch blob output and
lossy UTF-8 decoding without the current-tree file-size limit, while revision
completeness can report no skipped Rust files. The repair must retain typed
per-file rejection/completeness, valid findings and current-tree/revision parity,
without classifying unproven movement as ordinary introduced/resolved findings.
Preserve useful Git batching. This repairs the contradicted acceptance without
reopening the entire scanner design.

### Product and support decisions

| Decision owner | Recommendation to accept or correct | Downstream owner |
| --- | --- | --- |
| [#3877](https://github.com/EffortlessMetrics/cargo-allow/issues/3877) configuration | Preserve current configuration precedence throughout 0.2.x. Explicit advanced opt-in and a visible migration are proposed 0.3 work, subject to grammar/compatibility selection. Do not silently switch the self-hosted federated policy. | #3878, proposed 0.3 |
| [#3884](https://github.com/EffortlessMetrics/cargo-allow/issues/3884) default profile | Preserve the current enforcement denominator throughout 0.2.x and disclose its measured burden. A smaller ordinary-repository default is proposed for 0.3; explicit complete-file governance and test-context treatment need their own selected postures. | #3885, proposed 0.3 |
| [#3777](https://github.com/EffortlessMetrics/cargo-allow/issues/3777) support policy | Resolve maintenance, security response, backports, platform commitment and MSRV changes. SECURITY.md already publishes targets that SUPPORT.md calls undecided; record an explicit retain-or-replace ruling before reconciling the projections. | #3795 / #3796 |
| #3150 clean-pilot/claim scope | Preserve the current typed clean-adoption NotProven and brownfield NotIncludedBeforeFirstFinal selection. A new external pilot requires repository selection and consent; the exact installed release experience remains required. | #3771 / #2466 / #3151 |

The #3877 row is ratified as of 2026-11-12 (implemented precedence preserved for
0.2.x); the remaining rows are the latest unratified release-scope
recommendations. #3884, #3777 and #3150 remain open;
the earlier SimpleCore-first and smaller-default proposals are not accepted
0.2 requirements. The current resolver selects explicit `--config`, then a
valid federation registry's canonical source ledger, then ancestor discovery
using literal Cargo metadata and conventional policy paths. Preserving that
behavior and the measured default does not claim low-friction adoption. An
alternative chosen for 0.2 requires fresh installed and upgrade proof, plus an
explicit decision whether another public prerelease is warranted. Tests,
assignment and silence are not a maintainer ruling.

[SECURITY.md](../../SECURITY.md) currently publishes 48-hour acknowledgement,
five-business-day assessment, 30-day high-severity/90-day low-severity
fix-or-mitigation targets and latest-tag backports when feasible.
[SUPPORT.md](../../SUPPORT.md) and the five TODOs in
[the support matrix](../support-matrix.toml) instead call those policy choices
undecided. #3777 must explicitly retain or replace the existing public targets
based on accepted responsibility/capacity. #3795/#3796 encode and reconcile the
ruling; neither green CI nor this map can select a smaller public promise.

[The typed pilot rows](../support-matrix.toml) already record clean adoption as
`NotProven` and brownfield as `NotIncluded`. Preserve those limitations unless
the claim is explicitly changed and proved. #4390's bounded installed-host
evidence establishes no external adoption. Target audit, target selection and
target writes remain distinct scopes. Exact installed experience, safety,
upgrade/rollback and selected-platform evidence under #2501/#3151 still need
qualification; issue prose cannot waive a required Complete input. Brownfield
#2467 remains post-first-final by default.

The [#2466 pilot producer/reader packet](https://github.com/EffortlessMetrics/cargo-allow/issues/2466#issuecomment-6102119549)
identifies the other concrete experience dependency. Its already-specified
`CoreAdoptionPilotV1` has no current implementation; the three-field experience
pilot reference validates supplied result/digest declarations without proving
target identity, executed steps, CI red/repair-green, rollback or friction.
Implement that existing contract and derive the pilot result from the original
selected-candidate, target, command and control records. Preserve the #3150
selection/consent gate: env-check remains an initial-audit proposal, and audit
alone neither completes a clean pilot nor waives required Complete experience.
Synthetic controls remain model validation until the selected pilot actually
runs and its original evidence is admitted.

## Stage 4 — qualify one settled final subject

After selected source and claim decisions converge, record one stabilization
baseline. Retain and reconcile:

- the exact ten-package candidate, normalized `=0.2.0` internal requirements,
  sizes and SHA-256s, plus the three shared expected registry checksums;
- candidate preparation, isolated registry install and exact resolved graph;
- first-hour/finding-to-green journey invoked through the exact installed
  binary, with identity, completeness, actions and failure artifacts;
- package/docs/help/command-registry/support coherence and selected release
  experience, including explicit external-pilot posture;
- exact `0.1.11 → final candidate → 0.1.11` upgrade/rollback evidence;
- selected platform, libc, install-channel and asset proof; unselected claims
  remain `NotIncluded` or `NotProven`;
- current typed registry observations, live release-control readbacks and
  immutable workflow/action inventory;
- the complete zero-tag, zero-token-read, zero-upload, zero-release rehearsal
  and typed prepublication manifest/evidence result;
- current independent review, required CI and no-new source guard.

Every input must bind the same selected subject or an explicitly compatible
external prerequisite. A source/package/workflow/support change stales affected
evidence. Do not copy digests or relabel predecessor receipts to repair a
mismatch. Use #3850 for fresh registry observations, the delivered #4425
consumer and the #4426 admission repair after its current integration.

## Stage 5 — successor freeze, then exact authorization

The retained `CargoAllowFinalFreezeReceiptV1 = Complete` records
`63248416c2bd73edd63e22f064a1f242afcc0622`; its bytes and replay remain under
[the final-freeze receipts](../dogfood/receipts/final-freeze/).
Preserve them unchanged as historical evidence. They neither select current
main nor prove a successor through the newly identified admission defects.

**Recommended routing remains `SupersedeForFinal`:** finish the selected work,
requalify one later reviewed subject and retain a new successor Complete
freeze. Selecting the exact old frozen subject instead requires an explicit
maintainer decision disposing of every later selected requirement; a green
replay or desire to avoid requalification is insufficient. Record the decision
on #3768/#2501 without editing the historical receipt.

#2501 must compose the successor through the corrected production consumer.
After it becomes Complete, ordinary implementation on that subject stops.
Any selected subsequent change requires affected requalification and refreeze.

**HARD STOP:** the real #3760/#3927 authorization is supplied separately outside
the frozen tree, naming that exact freeze and operation. A Complete freeze,
green CI, tag event or broad campaign instruction is not the typed authorization.

## Stage 6 — publish, observe and reconcile once

Only after current freeze, exact authorization, custody/lease/state and live
controls are admitted, #2502:

1. refreshes registry feasibility and live-control observations;
2. creates and observes `v0.2.0` once at the authorized commit/tree;
3. loads or reproduces only the frozen package bytes and requires digest
   equality, then verifies shared prerequisite expectations;
4. reads the publication token downstream of all gates and publishes ten rows
   in dependency order, with observed equality before dependent uploads;
5. executes exact public-registry installed journeys for selected claims;
6. produces the public Complete manifest, verifies exact provenance/checksums,
   and requires actual draft-asset closeout before public release visibility;
7. publishes once and reconciles crates.io, docs.rs, stable/support/install and
   command projections, changelog, main and controlling issues.

Any failure or ambiguous response after irreversible work retains an incident.
Do not move the observed tag, rebuild from moving main, replace immutable bytes,
reuse clean authority for recovery, or erase the incident after a later success.
Source/channel promotion remains #2364/#3783 and the reviewed reconciliation
owners, driven by observed public truth.

## After final: operated 0.2.x and measured 0.3

The release ends with a usable, honestly bounded source-exception ledger.
Existing controllers own the next stages; no additional umbrella is needed.

| Stage | Existing owners | Next earned outcome |
| --- | --- | --- |
| Operated 0.2.x | #2460 / #2467 / #2483 / #3151 | Sustain clean and brownfield no-new CI, safe reviewed repair, owned rollback and retained operator-friction evidence using exact released bytes. |
| Proposed 0.3 product choices | #3877 → #3878 / #3884 → #3885 | Implement the ratified #3877 explicit advanced configuration opt-in/migration, subject to grammar/compatibility selection. Implement the smaller default only if #3884 is ratified, with compatibility, burden and installed-journey proof. Preserve current behavior through 0.2.x unless the maintainer selects and qualifies a different rule. |
| Reference measurements | #2468 / #2514 / #4374 / PR #4456 / #4339 | Measure cold, repeated-process warm, one-file edit, policy-only, why/diff, full JSON payload and memory on retained exact subjects. The V4 harness and its delivered agent-loop/payload controls remain; #4456 adds the eighteenth full-check JSON row with retained full-content validation. |
| Remaining scale costs | #1809 / #2515 / #2571 / #4237 | Complete only measured matcher/cache/revision/currentness gaps. Root-bound persistent source facts, Git batching and some parallel source paths already exist; reconcile their residual acceptance before extending them. |
| Machine and diagnostic coherence | #2188 / #2511 / #3887 / #3888 / #2567 | One evaluator supplies typed currentness/completeness/results and safe actions through an independently installed read-only provider. |
| Continuous feedback | #2576 → #2513 | One bounded watch/provider operation and thin editor bridge, with incremental/full parity and explicit overlay/worktree limits. |
| Evidence-led breadth and independence | #1776 / #2570 / #1875 / #2691 / #2568 / #2559 | Add useful sensors/channels from adopter evidence and retire duplicate compatibility authority without making sibling products mandatory. |

Cargo-intent 0.3 under #3941/#2163 is a separate product/version programme.
Cargo-allow 0.3 remains the measured scale/platform/editor stage in #2045.
The performance sequence is existing #4374/#4456 full-report measurement, then
#4339 phase attribution, the smallest justified #1809 matcher-index improvement,
and #2514/#2571 full-size incremental/invalidation proof. Operated #2460 adoption
continues alongside this work, with adopter feedback informing the measurements
and priorities. #2576/#2513 editor work builds on the proven incremental
surfaces. #4456 remains an unmerged measured proposal at this checkpoint; its
shared-host timings do not establish that serialization is the dominant cost. Retain full report content, receipt identity and corruption
controls before drawing a performance conclusion.
Retained budgets, bounded memory/artifacts, cached/uncached and incremental/full
parity under stale/corrupt/partial inputs, and multiple adopter feedback loops
govern expansion. Numerical targets follow current reference measurements.
General CI economy #3753, branch hygiene #4340 and optional integrations block
0.2 only when a concrete current gap prevents or weakens selected proof.

## Session routing and completion

For each lane, reload `GEMINI.md`, `AGENTS.md`, `CLAUDE.md`, this map, #3768,
the selected child, current main, open PRs and relevant external observations.
#3731/#3770 own agent context and the campaign router; #3747 and
`review-current-head` own review-readiness consequences. Do not alter these
contracts to make the campaign appear complete.

Classify the lane as `ReversibleImplementation`, `ReadOnlyReview`,
`ExternalObservation`, `RootDecision`, `IrreversibleOperation` or
`BlockedOrStale`. Use one writer per authority, refresh ownership before
starting, and hand the finished head to independent review. After merge,
verify current main, retain required guards/evidence, reconcile the child and
controller, and clean only the lane's owned disposable work.

- [ ] Remaining #4426/#3792 and selected core regressions have current closure; preserve the already merged bounded repairs. #3761 is a live owner decision, with its real-release generation proof under #2501.
- [ ] Production pre-tag, custody, durable state, registry and actual-asset
      composition is proven under its existing owners.
- [ ] Config/default/support/pilot decisions and shipped projections agree.
- [ ] Exact installed, package/docs/upgrade/platform and external/control
      evidence is current for one settled subject.
- [ ] #2501 records routing and a corrected, selected successor Complete freeze.
- [ ] A separate exact out-of-tree authorization passes the real entry gates.
- [ ] #2502 publishes, verifies and reconciles once, preserving incident history.
- [ ] #2460/#2045 receive the operated-product and measured 0.3 handoff.

## Claim boundary

This is the current routing map from observed source to one exact qualified,
separately authorized final cargo-allow release and bounded follow-on work. It
does not choose unratified product/support policy, waive receipt requirements,
select or mutate a pilot, authorize a tag/token/upload/live-setting change,
perform publication, or declare final readiness.

## Closeout contract

The checked active-child denominator is enforced by
`.github/workflows/campaign-issue-closeout.yml`. Before closing a checked child,
the issue body must retain one bounded `CampaignIssueCloseoutV1` payload after
the marker below:

~~~text
<!-- cargo-allow:campaign-closeout.v1 -->
~~~
```json
{
  "schema_id": "cargo-allow.campaign-issue-closeout.v1",
  "issue": 3846,
  "result": "Complete",
  "closeout_id": "CARGO-ALLOW-CLOSEOUT-3846",
  "merged_pr": 3854,
  "evidence_surfaces": ["typed-surface-id"]
}
```

`Complete` requires a merged PR targeting `main` whose merge commit remains
reachable from `main`, and a non-empty `evidence_surfaces` list naming the
checked `policy/evidence-surface-inventory.toml` rows that back the issue's
acceptance. Every named row must exist, and at least one must carry one of the
named sufficient evidence classes (`StructuredShapeValidation`,
`TypedModelValidation`, `ProductionBehaviorValidation`,
`ExternalObservationValidation`, `LiveControlReadback`). Acceptance backed only
by any other class, including one unknown to the guard, is rejected. `Duplicate`
requires an accepted replacement issue; `NotPlanned` requires a bounded reason.
Missing, malformed, stale, or instrument-failure evidence posts one bounded
diagnostic and reopens the issue. The guard is scoped to the checked
denominator, is idempotent, and cannot merge, publish, tag, close issues, or
change release/live controls.
