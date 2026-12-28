# Release Operations

Future cargo-allow releases publish from GitHub Actions when a version tag is
pushed. The selected publication path uses a crates.io API token exposed only
as `CARGO_REGISTRY_TOKEN`; Trusted Publishing is optional post-release
hardening, not a release prerequisite.

This document is the operator source of truth for automated release
prerequisites. `0.2.0-rc.1` is the latest published cargo-allow release (see
its [prerelease record](0.2.0-rc.1.md); it carries the rc.1 incident lineage
and is not reusable as final package bytes or authorization). The workspace
`0.2.0` version and its [release record](0.2.0.md) remain an unpublished
candidate until both release rails below are separately authorized and proven.
The [0.1.11 qualification snapshot](0.1.11-readiness.md) remains historical
evidence for the published patch release, which stays the stable rollback
baseline.

The [ReleaseQualificationV1 blocker ledger](evidence/next-release-qualification.md)
materializes the current-main go/no-go input for the prospective 0.2.0 final
release (#2263). It classifies evidence and routes work; it is not release
authorization.

The [V2 acceptance map](evidence/release-v2-acceptance-map.v1.md) traces the
26 historical requirements from #2495, #2496, #2497, #2472 and #2499 to
their current owners (#3735). It separates the selected prepublication
snapshot from the historical published topology. The map grants no release
authority.

The [reviewed contract](../../crates/cargo-allow/tests/support/release_v2_acceptance_contract.rs)
fixes each row’s proof scope, owners, declarations and release claims.
Only the source locator and historical premise are editorial context.
When a mapped authority changes, review its producer and reader together.
Reconcile any changed obligations with the contract and the
[JSON map](evidence/release-v2-acceptance-map.v1.json). Update the
LF-normalized file digests and the independent `REVIEWED_CATALOG` digest
only after reviewing the affected behavior.

Run `cargo test --locked -p cargo-allow --test release_v2_acceptance_map`.
The test also runs the observer and manifest CLI with intercepted registry
responses and synthetic candidate files. That local replay cannot prove
publication authority or actual draft reconciliation. On projection drift,
inspect the rendered Markdown at the path printed by the test, replace the
projection and rerun the check.

## Rehearsal receipt output

`python scripts/release-rehearsal.py --commit HEAD` emits its characterization
receipt to stdout. `--output target/cargo-allow/rehearsal.json` selects an
artifact file instead. Within this repository, only the root `target/` tree
is supported and the destination must be ignored; tracked files and their
ancestors or descendants are rejected.
An explicitly selected external file remains supported. Relative paths are
relative to the caller's working directory.

Output preflight runs before rehearsal phases. Symlinks and directory junctions
anywhere in the destination chain, multiply linked files, and nonregular
destinations are rejected. File output uses a temporary sibling and atomic
replacement, preserving an existing receipt when writing or replacement fails.
Output errors report instrumentation failure (exit 2), with no success message;
a successfully written Incomplete characterization still exits 1. Stdout and
the receipt schema retain their existing meanings.

The destination is rechecked before replacement. This protects source files in
a cooperative checkout; it is not a filesystem sandbox against concurrent
hostile directory replacement. The receipt remains characterization evidence,
not complete zero-mutation proof or release authorization.

`release-freeze compose` validates the `1.0` rehearsal schema before admitting
its result. It requires exactly nine named phases, `Complete` results for
the eight reversible phases including the escaped-defect corpus, and an
explicit `Incomplete` authorization hold
with `token_present: false`. The aggregate must agree with that hold, and each
of the seven zero-mutation proof flags must be a boolean `true`. Duplicate JSON
keys, missing or unknown phases, unsuccessful outcomes, and absent or
contradictory proof stay non-Complete through the evidence graph, readiness,
and replay. This is the complete-except-authorization posture consumed by
[`ReleaseAuthorizationEvidenceV1`](../../crates/allow-report/src/artifacts/release_authorization_v1.rs);
it never grants publication authority.

The default producer invocation (`python scripts/release-rehearsal.py --commit
HEAD`, without `--linux-worker`) does not confine itself, deliberately emits
`Incomplete`, and leaves all seven zero-mutation flags `false`. Its receipts
therefore remain ineligible for a Complete freeze. Even under the Linux worker
profile below, the aggregate stays non-Complete (the `authorization_boundary`
phase is characterization-only), so no rehearsal receipt authorizes a release.
The admission repair
([#4425](https://github.com/EffortlessMetrics/cargo-allow/issues/4425)) does not
provide the missing producer capability
([#3792](https://github.com/EffortlessMetrics/cargo-allow/issues/3792)) or the
new exact-subject qualification and freeze
([#2501](https://github.com/EffortlessMetrics/cargo-allow/issues/2501)). Retained
historical freezes are unchanged; selected rehearsal and freeze qualification
must be rerun after the repair is integrated.

### Linux tag-mutation confinement rehearsal

On a capable Linux host (unprivileged user namespaces, `unshare`, `setpriv`,
`mount`, `bash`, and `git`), `--linux-worker` launches the rehearsal inside the
external supervisor profile `linux-userns-ro-git-netns-v1`. The supervisor uses
user/mount/network/PID namespaces (`unshare -Urmnpf --mount-proc --kill-child`)
with a bounded timeout, read-only bind mounts for the checkout, Git metadata,
and a disposable bare canary remote, a checked read-write `target/` mount, a
stripped environment (token, Git, `LD_*`, `PYTHON*`, and shell-hook variables
such as `BASH_ENV`, `ENV`, and `BASH_FUNC_*` removed), and `setpriv`
capability drop with no-new-privs. The rehearsal itself never confines itself;
it measures the inherited boundary: read-only mounts, EPERM remount denial,
zero capabilities with no-new-privs, ENETUNREACH network-namespace isolation,
EROFS direct metadata write denial, denied direct `tag`/`update-ref`/`push`
probes, and unchanged local and canary-remote tags. Only when those measured
properties hold does `tag_mutation_prevented` become `true`; the other six
zero-mutation proof flags, alternate credential sources, and whole-workflow
authorization/publication remain `false` or unproven. The receipt claim does
not assert process/descendant lifetime control; the launcher's PID namespace
and `--kill-child` timeout behavior is separate launcher machinery.

The worker replaces `HOME` and `XDG_CONFIG_HOME` with empty scratch
directories. Provision the Rust toolchain explicitly, for example by exporting
absolute `RUSTUP_HOME` (and `CARGO_HOME` when needed) directories before
invoking the launcher, or by placing a usable `cargo` on the worker `PATH`; a
rustup shim that expects `$HOME/.rustup` will not resolve inside the worker.

```bash
RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}" \
CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" \
python3 scripts/release-rehearsal.py --linux-worker --commit HEAD \
  --output target/cargo-allow/rehearsal.json
```

The tag-mutation proof covers the Git files ref backend only (`refs/tags` and
`packed-refs`). A reftable repository fails closed with the typed reason
`reftable_ref_backend_unsupported`; it does not receive a tag proof.

The confinement and falsifier tests are skipped on hosts that lack the Linux
worker capability, including hosted CI where unprivileged confinement is not
available, so hosted CI alone does not exercise this proof. The rehearsal still
checks only selected token-environment absence and records authorization
artifact identity without reading a token, successfully mutating or pushing a
tag, uploading, or consuming authorization. Nothing in this section grants
release authorization.

### Registry admission to the final freeze

`registry-observation=path` selects the existing
[`FinalRegistryPreflightInputV1`](final-registry-preflight-v1.md), including
the observations emitted by the
[credential-free observer](final-registry-observation-v1.md). A rendered
preflight result, legacy three-row shared preflight, or rehearsal row count
cannot establish current final registry feasibility. The composer re-evaluates
the exact ordered 10+3 denominator, version/checksum/yank state, and separate
version, owner, and publication-authority provenance. It additionally binds
the candidate commit, tree, lockfile, topology, and all selected package
checksums to the freeze subject. Duplicate keys and duplicate selected inputs
are rejected.

Registry admission is a required evidence-graph and readiness row even when
the input is absent. Typed malformed, conflicting, stale, incomplete,
provider-unavailable, and instrument-failure results remain non-Complete in
readiness and replay. The replay reading records the input path and digest,
provider-state digest, observation time, evaluation time, and age window;
the observation timestamp is no longer replaced by an artifact digest.

A retained input cannot establish its own current context, evaluation clock,
or acceptable age. Production composition still lacks an independently
assembled pre-freeze context and selected freshness window under
[#3792](https://github.com/EffortlessMetrics/cargo-allow/issues/3792) and
[#2501](https://github.com/EffortlessMetrics/cargo-allow/issues/2501). Until
those inputs are wired, a semantically clean retained preflight remains
`NotProven`; its recorded context and times serve only as diagnostics.
The existing public observer also leaves ownership and publication authority
unproven. Neither residual authority risk nor test-fixture provenance is
promoted to a current production reading. The bounded
[#4426](https://github.com/EffortlessMetrics/cargo-allow/issues/4426) admission
repair supplies no new observer, authority policy, or qualifying producer
evidence, and does not make the release ready to freeze or publish.

## 0.2.0 release rails

The namespace publication and the cargo-allow tag release are distinct,
irreversible operations. A document, issue, pull request, rehearsal, or merged
authorization-file template does not authorize either operation.

The twelve-row namespace publication is already reconciled below. Do not
repeat it. Before the stable release, prepare and separately authorize the
[repo-edit 0.1.1 prerequisite](repo-edit-0.1.1.md). The next steps apply to
cargo-allow itself.

1. **Rehearse without publishing.** A normal `workflow_dispatch` of
   [`.github/workflows/release.yml`](../../.github/workflows/release.yml) and
   package-only topology publisher runs do not read the registry token or upload
   crates. They prove the selected source candidate and workflow path, not
   registry publication.
2. **Authorize the cargo-allow release separately.** Only an explicitly
   authorized annotated `v0.2.0` tag may trigger
   [`.github/workflows/release.yml`](../../.github/workflows/release.yml). Its
   topology-selected candidate has thirteen rows: ten cargo-allow packages plus
   `effortless-repo-protocol`, `effortless-repo-snapshot`, and
   `effortless-repo-edit`. Before pushing the tag, the operator must preserve a
   workflow-owned receipt proving those three selected shared rows are
   `AlreadyPublishedExact` with checksum equality. The tag workflow now derives
   and enforces this
   shared-first read-only registry preflight before any cargo-allow upload. Its
   commit/tree/topology-bound receipt is attached to the run; a missing row,
   version mismatch, checksum mismatch, malformed response, registry error, or
   incomplete result fails closed. Once it is satisfied, the expected missing
   uploads are the ten cargo-allow rows.
   `effortless-rust-source-index` belongs only to the historical namespace set;
   cargo-intent and cargo-proof packages are not part of the cargo-allow
   candidate.

### Prepare the seven files for review

Use a dedicated directory for the snapshot. All paths in the selected
manifest are relative to that directory, including when you use the
default `target/cargo-allow`. Keep the following original inputs there.

- `preflight.json` is the full `FinalRegistryPreflightInputV1` from the
  registry observer. It binds the selected source, ten absent uploads and
  three verified prerequisites. A status summary cannot replace this file.
- `packages/` contains the ten original `<name>-0.2.0.crate` archives.
  Keep that directory beside the preflight. For example, if you use
  `observations/preflight.json`, keep `observations/packages/` and the
  package-set receipt in `observations/`. Use that preflight path for both
  preparation and freeze. Leave the seven assets at the root.
- The root contains `cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz`,
  the adjacent `.sha256` and `.executable.sha256` files, and
  `release-binary.receipt.json` and `release-binary-install.receipt.json`.

From the checkout, set `bundle` to that directory. Supply the full source
commit and tree from the candidate and the GitHub run ID and attempt that
prepared the files. Start with unused output names. A repeat with identical
inputs verifies the same manifest and checksum in place. If one is missing
or differs, preserve the directory for inspection and start again in a
fresh directory. Do not replace a file in a reviewed set.

The same protection applies to the older `--topology-receipt` mode. It
includes the generation time in its output, so rerunning it can produce
different bytes. Use `--manifest` to check an existing pair. Give a new
generation its own output directory.

Use ordinary files for every input. Each JSON object must have unique
keys. If a receipt repeats a field, recover the original from its producer
before retrying. The reader accepts up to 12 MiB for
the selected Linux archive and 8 MiB per other input. Give `--result-out`
a fresh path outside the seven files. Reruns can update an empty file or
a previous manifest result receipt. If you pass `--github-output`, use
an empty file or one with complete, single-line `name=value` entries.
The command below records the authentication **class** and uses no
registry token.

```sh
cargo run --locked -p cargo-allow -- release-manifest \
  --version 0.2.0 --repository EffortlessMetrics/cargo-allow --tag v0.2.0 \
  --commit "$commit" --tree "$tree" --auth-source crates_io_api_token \
  --workflow-run-id "$run_id" --workflow-attempt "$attempt" \
  --registry-observation "$bundle/preflight.json" \
  --output "$bundle/release-manifest-v2.json" \
  --result-out "$bundle/../manifest-preparation.result.json" \
  --require-result incomplete_pre_publication
```

The typed command binds 16 inputs. It derives the time from the observation
and writes `release-manifest-v2.json` and `release-manifest-v2.sha256`.
These two and the five Linux files are the reviewed assets. Keep the
preflight and ten package archives for replay. Save the separate
`--result-out` file for diagnosis. Its location is up to the operator.
Replay derives the required `incomplete_pre_publication` verdict from
the originals and never uses a saved command status to establish it.
Never attach a fixture as provider evidence. A `TestFixture` observation
can exercise the command locally but cannot qualify a release.

For `release-freeze compose`, pass both
`--evidence "registry-observation=$bundle/preflight.json"` and
`--evidence "release-manifest=$bundle/release-manifest-v2.json"` with the
other required evidence. The graph uses `asset-result` for the manifest.
Preserve all seven original names at the custody root and keep the original
relative paths for the registry input and packages. Replay reconstructs
the envelope and checksum and compares them byte for byte. An unchanged
result string cannot compensate for a missing or changed member.

Local composition records 19 members for a valid snapshot. These are the
seven assets, ten package archives, preflight and freeze receipt. Expect
an incomplete local freeze even when the bytes match. Only the
[authenticated qualifier](final-freeze-qualification-v1.md#selection-file-and-member-mapping)
checks external retention, readback and provider identity.

### Verify a retained release manifest

The [0.2.0 decision](https://github.com/EffortlessMetrics/cargo-allow/issues/3761#issuecomment-8039789161)
keeps the seven reviewed files unchanged. Treat the selected manifest as a
snapshot taken **before** upload. Keep the manifest, its checksum, the Linux
archive, the archive and executable checksums, and the package and install
receipts together. Preserve actual upload, registry, attestation and GitHub
observations separately. Do not regenerate a selected file to reflect a later
result.

Use the retained inputs for verification. Move the snapshot directory
as a unit, keeping the relative paths intact. Older topology manifests
at `target/cargo-allow/release-manifest-v2.json` use checkout-relative
paths. Preserve the checkout layout for those manifests. Absolute references,
parent traversals, links and missing or changed receipt files are invalid.
The validation output needs its own path. To check that the files belong
to the intended candidate, pass the expected `--version`, `--repository`,
`--tag`, `--commit`, `--tree`, `--workflow-run-id` or `--workflow-attempt`.
Each supplied value must match. Without those options validation checks
internal consistency only. Keep generation options such as `--output`
and `--topology-receipt` off the verification command.

```sh
cargo run --locked -p cargo-allow -- release-manifest \
  --manifest "$bundle/release-manifest-v2.json" \
  --require-result incomplete_pre_publication \
  --result-out "$bundle/../release-manifest-replay.json"
```

The command checks receipt bytes and replays their claims. Read `result`
and `gaps` in the saved output. For `missing_artifact`, recover the original
bundle. For `checksum_conflict` or `identity_conflict`, stop and reconcile
the source and receipts. Replacing a digest cannot repair an inconsistent
package, tag or installation. An unpublished result cannot satisfy
`--require-result complete`.

A valid snapshot alone proves neither final admission nor public completion.
Historical published manifests use the separate `complete` check. Before
the first final cut, require the freeze and publication consumers to verify
the same reviewed bytes and the actual provider observations. Keep the cut
blocked while any required checks remain unavailable.

### Historical namespace publication

[#3729](https://github.com/EffortlessMetrics/cargo-allow/pull/3729) ran
[GitHub Actions run 32676021656](https://github.com/EffortlessMetrics/cargo-allow/actions/runs/32676021656)
from `3942873eb18b9f88dfdfcc013ca013452fdb23b1`, packaging exact parent
`970fd5edf6fb345f2bf0ea9eb8111fde93b85258`, tree
`131d1d240fdd87237e0272eba0af98a4f2951cc6`. The then-executed
[workflow](https://github.com/EffortlessMetrics/cargo-allow/blob/3942873eb18b9f88dfdfcc013ca013452fdb23b1/.github/workflows/release-authorized.yml)
has Git blob `0abf8581eb7f959346ab3a2d065be554651dee71`.
The retained `release/authorize-v0.2.0.json` marker is unchanged
(Git blob `bf9aef1592f0353bd6072bf92617a4afdb934d00`; SHA-256
`c4247439e3c15e4fc796b2f8e82529afa600114da14871cffe27e6fc783131fc`).
It records the historical event only. It does not authorize a rerun,
another namespace upload, a tag, or the independent stable release.

The [exact #3733 observation](https://github.com/EffortlessMetrics/cargo-allow/issues/3733)
found exactly twelve `0.1.0` namespace rows PublishedExact and unyanked:
four shared, five cargo-intent, and three cargo-proof packages. Their
immutable registry and downloaded archive SHA-256 values match the
original run's local package checksums; the V2 topology pins those values.
This supersedes the provisional #3733 checksum/time table, which matched
neither the live registry nor the retained final-attempt receipt rows.
An independent read-only crates.io API v1 observation on 2026-12-14 confirmed
the same twelve checksums with all rows unyanked; that observation is recorded
in the tracked incident file alongside the retained receipts. These observations
establish byte equality to the retained operation, not a new reproducible
build, installed experience, or any `0.2.0` publication.

Attempts 1–7 failed after partial publication; the original job logs report
crates.io HTTP 429 from rate limiting. Attempt 8 completed by publishing
`cargo-proof` and verified the other eleven existing rows. The first
irreversible row remains `80` from attempt 1; the final attempt's local
`incident_state: none` does not erase that lineage. The
[tracked observation](evidence/namespace-publication-incident.v1.json)
retains all eight byte-exact receipt members and their digests independent
of GitHub artifact expiration. It contains no credential or authority.
Original artifact identities:

| Attempt | Receipt artifact ID | First irreversible row in attempt | ZIP SHA-256 |
| --- | ---: | ---: | --- |
| 1 | 9502787699 | 80 | `c501f9262885ef89c3c0a52d680e803da11ad0ec6c39a0f23cea11b4d30d22e8` |
| 2 | 9502975257 | 320 | `4b0a80496db961c925845f719f5681a6451d34e7312d4b1a23e8ac499151bbe6` |
| 3 | 9503139200 | 330 | `f187dea7f4795aa8d29a1c21d0ebf1866e81b0257354199d9fc58a8b8091181f` |
| 4 | 9503308151 | 340 | `b6e1e230cda84b0dc92d069d18e145d400066ec55dc6b8e4cd8f370f768a5769` |
| 5 | 9503455585 | 360 | `96f3da490f6fe7828ccc14c3564f989a2c8eec890cce9f7eabc81fe1b79f717c` |
| 6 | 9503601911 | 410 | `d3f5aef713c26f1d24b386801aff301f14648e5f0ac51f2e404278e3c0df18f2` |
| 7 | 9503747722 | 430 | `a8b7db3db20243259c5a46d21391023d457fa0fd18c5bae3a19a10a25307bd0b` |
| 8 | 9503901811 | 435 | `6de37c9fffec68d6f4fe1af3732d55ea5b15e157eee436fab8faca770ecb810b` |

When a release may be incomplete, unsafe, or unsupported after publication,
follow the [release incident and recovery runbook](incident-recovery.md). It
preserves the original identity and evidence and separates containment from a
new verified recovery version.

### Inspect the three prospective supplier archives

This inspection reproduces the three-package experiment at
`58c29aa8e87ebc70e01ca929c55832f9d5acf3ed`. The current cargo-allow
candidate keeps protocol and snapshot at their published 0.1.0 checksums.
Use the [writer-only 0.1.1 checklist](repo-edit-0.1.1.md) to prepare its
remaining prerequisite. The experiment cannot replace that verification.

The [read-only supplier inspection](../../.github/workflows/supplier-inspection.yml)
runs on relevant pushes to main. The workflow pins the SHA-256 of the
[reviewed selection](../../scripts/dev/supplier_qualification.example.json).
Its name ends in `.example.json`, but it is the actual selection. The workflow
checks out the controller and supplier source separately, verifies the
supplier's single parent and exact changed paths, and packages protocol,
snapshot and edit with Cargo 1.95.0.

To reproduce the archive inspection from the controller checkout, set
`SUPPLIER_REPO` to a clean checkout of the selected supplier commit and
`PIN_SHA256` to the digest from the reviewed workflow. Compare the checkout
with the pinned commit, tree and base before building anything.

```bash
target=$(mktemp -d)
(cd "$SUPPLIER_REPO" && cargo +1.95.0 package --locked --no-verify \
  --target-dir "$target" -p effortless-repo-protocol \
  -p effortless-repo-snapshot -p effortless-repo-edit)
python3 -I scripts/dev/test_supplier_source_bytes.py --repo "$SUPPLIER_REPO" \
  --archives "$target/package" --expectations scripts/dev/supplier_qualification.example.json \
  --expected-sha256 "$PIN_SHA256"
python3 -I scripts/dev/supplier_qualification.py --repo "$SUPPLIER_REPO" \
  --archives "$target/package" --expectations scripts/dev/supplier_qualification.example.json \
  --expected-sha256 "$PIN_SHA256"
```

Inspect every archive digest, original manifest, license, Git source file
and the protocol checksum in the snapshot lockfile. The test also attempts
to pass off altered and missing source bytes with recalculated checksums.
For the hosted run, retain both `inspection.json` and `inspection-run.json`
from the same successful `supplier-inspection-<run>-<attempt>` artifact.
The companion hashes compact, sorted ASCII JSON without the trailing newline.
The pair records the inspected inputs. Publication still requires explicit
authority and independent registry readback.

## Pre-publication package candidate smoke

Before freezing a version/changelog candidate, prove the exact source tree
packages cleanly and the installed binary still answers the first-hour surface
(#2256 Stage A):

```bash
bash scripts/package-candidate-smoke.sh
```

The script performs five checks and records the result.

1. Package the selected workspace crates with `--locked`, excluding
   prerequisites that already have verified registry archives.
2. Stage those pinned archives and check the packaged dependency locks.
3. Check the packaged manifests for remaining path dependencies.
4. Install `cargo-allow` from the workspace into an isolated root.
5. Run `--version`, `doctor`, and `check`/`list`/`why` `--help` there.

Read `target/package-candidate-smoke/package-candidate-smoke.receipt.txt`
for the result. To install from the archives themselves, run the exact
package-set check below.

Installed first-hour journey (temp consumer repo + JSON receipt
`cargo-allow.source-candidate-smoke-receipt.v1`) remains available as a
standalone characterization harness:

```bash
bash scripts/source-candidate-smoke.sh
```

That harness path-installs into a temp root (or reuses `CARGO_ALLOW_BIN`),
runs the brownfield first-hour journey plus refresh (location_drift),
`diff --base`, prune preview→write, and git policy rollback after prune in an
isolated git consumer, records omitted-step / preview-apply / malformed-receipt
/ post-install source-hidden ordinary-scan / package-rebuild omit
(`MissingAsset`) / wrong-version / ordinary-scan offline / unexpected-network /
failed-policy-rollback / optional-profile-without-assets (`NotProven`)
negatives, and writes
`target/source-candidate-smoke/source-candidate-smoke.receipt.json`.
It does **not** deny the source tree during path install. The exact-candidate
journey below is the release-claim path for #3357.

The exact-candidate install journey binds the isolated thirteen-crate package
receipt to this first-hour journey and refuses a workspace-path fallback:

```bash
bash scripts/exact-candidate-install-journey.sh
```

It emits `target/exact-candidate-install-journey/exact-candidate-install-journey.receipt.json`
(`cargo-allow.exact-candidate-install-journey.v1`). The receipt carries the
SHA-256 digests of the package-set receipt, retained source journey receipt,
installed binary, canonical candidate fixture, and selected topology. It binds
exact candidate heads and ordered package/version identities, requires all 15
journey steps in canonical order and negative controls, and publishes `Passed`
only after owned cleanup and cross-validation succeed. The source receipt remains beside the
final receipt and both are uploaded by CI. Pre-existing output/consumer paths
and cleanup refusals are preserved; a failed run must use a fresh output path.
The second finding/add, targeted recheck, wide list, and clean repository checks
are mandatory. The clean repository gets its own marker-owned directory even
with an explicit `CONSUMER_DIR`; no sibling name grants ownership. An inner
cleanup refusal retains the outer snapshot and test root, and any remaining
child prevents recursive parent cleanup.
CI selects `WORK_DIR` using its run ID and attempt, and uploads receipts only
from that directory, so restored target outputs remain untouched.
Source hiding proves only the observed fallback paths (`crates/cargo-allow/src`
and `docs/templates`) were hidden during the ordinary scan, not universal read
tracing. It proves a pre-publication exact-candidate journey only;
it does not publish, tag, or install from a registry.

The exact installed upgrade/rollback slice extends that proof across the
published `0.1.11` binary and the candidate binary:

```bash
bash scripts/exact-upgrade-rollback-journey.sh
```

It installs `0.1.11` into a separate root, invokes both binaries by absolute
path with exact version checks, executes representative clean and stateful
brownfield/lifecycle fixtures (including previewed `refresh`, `prune`,
`migrate`, stale `why --plan` rejection, and missing-base `diff` refusal),
restores only cargo-allow-owned state from preimages while preserving unrelated
files (including inside `target/cargo-allow/`), and reruns `0.1.11` to confirm
semantic parity. The receipt binds binary identities, candidate package-set
identity, per-surface compatibility dispositions, mutation write-sets, and
owned-state rollback controls. Post-publication crates.io `0.2.0` verification
remains a separate step after publication.

Schema/example characterization remains
`cargo test -p cargo-allow --test source_candidate_smoke --locked`.

The topology-derived cargo-allow candidate currently contains thirteen rows:
the ten cargo-allow packages plus `effortless-repo-protocol`,
`effortless-repo-snapshot`, and `effortless-repo-edit`. Exact isolation
(#2277 / #2372 / #2378 / #2380 / #2408) is proven by:

```bash
bash scripts/exact-candidate-package-set.sh
```

The separate four-package shared rehearsal builds the current workspace
versions, including repo-edit 0.1.1. Use it to inspect source packaging.
It cannot establish the registry checksums for the cargo-allow candidate.

```bash
python scripts/release-topology-publisher.py \
  --mode shared \
  --package-only \
  --receipt target/cargo-allow/shared-package-candidate.receipt.json
```

This writes `SharedPackageCandidateV1`
(`cargo-allow.shared-package-candidate.v1`) with exact commit, tree,
`Cargo.lock`, topology, package-byte digests, and the four selected rows.
Each local checksum uses `sha256:` followed by 64 lowercase hexadecimal
digits. The schema retains older all-0.1.0 receipts for historical review.
This command performs no upload or registry preflight. Cargo may still
fetch dependencies when its cache is cold.

That rehearsal packages the four rows selected by the V2 `shared` topology
mode, extracts each `.crate`, and records the exact package-byte digests. The
separate cargo-allow exact-candidate harness uses
[`candidate-crate-set.toml`](../dogfood/fixtures/release/candidate-crate-set.toml),
warms externals via patched `cargo fetch`, assembles a classic Cargo
local-registry (`.crate` + index) for the lockfile graph with candidate crates
injected, installs `cargo-allow` offline with crates-io replaced by that
local-registry while renaming workspace `crates/` away
(`source_checkout_denied` / `CheckoutIsolated`), verifies internal manifests
unpack under the install registry src (not `crates/`), runs omit-crate /
workspace-path / checksum / injected-path / version-conflict / local-registry
omit / candidate-mismatch (`CandidateStale`) / missing-metadata
(`ManifestMalformed`) / source-checkout-denied negatives, and writes
`target/exact-candidate-package-set/exact-candidate-package-set.receipt.json`
(`cargo-allow.exact-candidate-package-set.v1`).

Post-publication registry install remains
[scripts/release-install-smoke.sh](../../scripts/release-install-smoke.sh)
(Stage B). Published `0.1.11` declares Rust 1.85. Use Rust 1.88.0 or newer
for a fresh locked build of that rollback binary.

## Maintenance checks

The [support matrix](../support-matrix.toml) records the
[maintenance decision](https://github.com/EffortlessMetrics/cargo-allow/issues/3777#issuecomment-8037252531)
separately from CI and install results. The package docs and upgrade/rollback receipts
record `support_policy_digest`. The freeze checks both receipts against the
approved decision and verifies the final selection. A changed ruling requires
fresh evidence. Regenerate the receipts if either digest is stale.

Before promotion, check x86-64 Linux GNU and Windows MSVC against the exact
candidate. Retain their public installation results after publication. macOS
is CI only. Archive and cargo-binstall installation remain outside support.

Maintain the latest patch of the current stable minor. Fix forward and
consider security fixes or severe regressions for that minor when feasible.
Qualify every new version separately. After promotion, 0.1.11 is a rollback
reference only. Coordinate reports under [SECURITY.md](../../SECURITY.md)
on a best-effort basis without time commitments.

The 0.2 release set requires Rust 1.95. Raising the minimum requires a minor
release and explicit notice. Include the old and new minimum and the upgrade
path in release notes. See [SUPPORT.md](../../SUPPORT.md).

## Linux binary archive contract

The first prebuilt distribution lane is Linux-only and target-specific. Build
the exact archive envelope with:

```bash
bash scripts/package-release-binary.sh --version 0.2.0
bash scripts/verify-release-binary.sh \
  target/cargo-allow/release-assets/cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz
```

The packager emits the executable and archive checksum sidecars plus bounded
package/install receipts. The verifier extracts outside the source checkout,
rejects unexpected or unsafe archive entries, checks the executable version,
and runs the first-hour command surface from a clean temporary repository.
These scripts prove packaging and clean-install behavior only. The existing
tag workflow is a migration dependency for #3726 and #3933. It builds the
tagged Linux binary, passes the
tag/commit/tree identity into both receipts, attests the exact archive, verifies
that attestation with `gh attestation verify`, and only then regenerates the
manifest and attaches the archive, sidecars, receipts, and manifest together.
This regeneration path cannot ship the [reviewed snapshot](#verify-a-retained-release-manifest).
The `ATTESTATION_VERIFIED=true` receipt flag is reserved for that verified
workflow handoff; the verifier does not claim an attestation on its own.
Windows/macOS archives,
universal Linux compatibility, and source-build fallback replacement remain
separate lanes (#2464, #2474, #2476).

This smoke runs in hosted CI on Linux as the `package-smoke` job in
[ci.yml](../../.github/workflows/ci.yml) (on every PR and push to `main`),
producing `package-candidate-smoke-receipt`,
`exact-candidate-package-set-receipt`, and
`exact-candidate-install-journey-receipt` workflow artifacts. Those hosted
receipts are the durable evidence for the #2256 Stage A / #2278 Stage A+ /
#2372 / #3357 candidate claims; Windows and macOS candidate smoke remain a
documented follow-up.

## Nonpublishing GNU candidate compatibility

The existing `package-smoke` job runs its package/install/journey chain on
Ubuntu 22.04 with glibc 2.35, Python 3.12 and the unchanged stable Rust toolchain.
It exports the **already installed #2925 binary** consumed by #2926; it does
not add another Cargo build. `linux-gnu-glibc235-candidate` retains the archive,
checksums, predecessor receipts, archive smoke receipt and a
`linux-gnu-candidate.json` manifest binding the actual producer commit/tree and
executable bytes. A PR build may name its synthetic merge commit.

The export step checks x86_64 ELF identity and GLIBC **version needs** no newer
than 2.35 before its binary/archive execution. It refuses missing/malformed inspection,
different binary/receipt identities and incomplete predecessor evidence. The
archive is checked again before the existing clean-repository verifier runs.
Candidate archive instructions explicitly state that no release attestation
exists. Exporting requires a fresh output directory, so reruns cannot overwrite
a retained candidate. After the normal predecessor jobs, the export command is:

```bash
python3 scripts/linux-gnu-candidate.py package --output target/gnu-candidate-new
```

On another host, bind the artifact to the reviewed successful CI run, verify
archive and extracted-executable checksums, and inspect ABI requirements before
invoking its absolute path. Static inspection does not execute the candidate:

```bash
python3 scripts/linux-gnu-candidate.py inspect /absolute/path/cargo-allow --max-glibc 2.35
```

Use the separate [installed core receipt](release-experience-v1.md)
for the documented 0.2 walkthrough. It records both remaining limits on
external adoption and installed example coverage.

This proves the unpublished candidate on the named baseline, not a published
archive channel, every Linux distribution/CPU, an external adoption pilot or
the complete #3151 release experience. Release workflow behavior and the final
support selection remain separate. The [Ubuntu 22.04 runner retires on
2027-04-17](https://github.com/actions/runner-images/issues/14254); #3151 owns
replacing that build environment while retaining the ABI limit and runtime
proof. Returning silently to `ubuntu-latest` would lose this bound.

## Linux archive: download and install a tagged release

The tagged release workflow publishes the prebuilt archive only for the
claimed `x86_64-unknown-linux-gnu` target and only after the exact archive,
manifest, clean-install, and attestation gates pass. Use an exact `v<version>`
tag; `latest` is not an evidence-bearing substitute.

From a Linux host with `gh`, `sha256sum`, and `tar` installed:

```bash
VERSION=0.2.0
REPOSITORY=EffortlessMetrics/cargo-allow
ARCHIVE="cargo-allow-v${VERSION}-x86_64-unknown-linux-gnu.tar.gz"
DOWNLOAD_DIR="cargo-allow-v${VERSION}-download"

mkdir -p "${DOWNLOAD_DIR}"
gh release download "v${VERSION}" \
  --repo "${REPOSITORY}" \
  --pattern "${ARCHIVE}*" \
  --dir "${DOWNLOAD_DIR}"
cd "${DOWNLOAD_DIR}"

sha256sum --check "${ARCHIVE}.sha256"
gh attestation verify "${ARCHIVE}" --repo "${REPOSITORY}"
tar -xzf "${ARCHIVE}"
cd "cargo-allow-v${VERSION}-x86_64-unknown-linux-gnu"
./cargo-allow --version
```

The version command must report `cargo-allow <version>` for the downloaded
tag. The executable digest sidecar can be checked after extraction with:

```bash
test "$(sha256sum cargo-allow | cut -d' ' -f1)" = \
  "$(awk '$2 == "cargo-allow" { print $1; exit }' \
    "../${ARCHIVE}.executable.sha256")"
```

Install the verified executable in a user-owned directory, then put that
directory first on `PATH` so an older ambient installation is not selected:

```bash
mkdir -p "$HOME/.local/bin"
install -m 0755 cargo-allow "$HOME/.local/bin/cargo-allow"
export PATH="$HOME/.local/bin:$PATH"
cargo-allow --version
```

For an upgrade, download and verify the new archive in a separate directory
before replacing the existing executable. For rollback, restore the previous
verified executable. To uninstall this archive installation, remove only
`$HOME/.local/bin/cargo-allow`; package-manager or `cargo install` copies are
separate installations and must be removed through their own paths.

This is a Linux archive installation path, not a universal Linux, Windows, or
macOS support claim. The crates.io `cargo install cargo-allow --locked` path
remains the source-build fallback.

## Prerequisites

Complete these checks before the `0.2.0` tag-triggered cargo-allow release:

| Prerequisite | Verification |
| --- | --- |
| GitHub Actions crates.io token | Repository secret `CARGO_REGISTRY_TOKEN` is available to the guarded release workflow; its value is never printed or retained |
| Namespace rail reconciled | The twelve-row namespace workflow receipt, exact crates.io checksums, and V2 topology publication state agree before tag authorization |
| Workflow dry-run green on `main` | **Actions → Release → Run workflow**; preflight passes and publish runs `cargo publish --dry-run` only ([Manual dry-run](#manual-dry-run)) |
| Release prep merged | Version bump, `docs/release/X.Y.Z.md`, and `docs/release/github/vX.Y.Z.md` on `main` before tagging |
| No-new guard green on release head | `cargo-allow check --mode no-new` receipt on the commit to tag |

Do not create or refresh the retired namespace marker. Push a version tag
only with separate explicit authorization for that exact irreversible
operation. Before tag authorization, require the reconciled namespace
receipt and an exact non-publishing `workflow_dispatch` rehearsal.

## Authorization-gated tag pushes (#3790)

A pushed tag is evidence of an attempted operation, never authority. The
release workflow refuses every tag-triggered run before token access unless
the tag carries the authorization binding and the out-of-tree authorization
document compiles `Complete` against independently observed facts:

```bash
git tag -a v0.2.0 -m "cargo-allow 0.2.0

authorization-run-id: <authorizing workflow run id>
authorization-digest: sha256:<64 hex characters, lower or upper case, optional>"
git push origin v0.2.0
```

The `authorize` job verifies the tag peels to the preflight commit/tree,
downloads the `release-authorization` artifact (immutable decision plus
trusted expected context plus freeze receipt) from the named run, compiles it with
`cargo-allow release-authorization validate`, transitions the use observation to
`selected-for-run`, and propagates the digest to the publish receipt and the
release manifest. Rehearsal dispatches and incident-owned recovery follow
their own paths and never present clean authorization.

## Canonical Path

1. Complete and reconcile the namespace rail described above, then merge
   cargo-allow release-prep PRs to `main` (version bump, release record, install pins,
   GitHub release notes draft under `docs/release/github/vX.Y.Z.md`, and promote
   [`docs/dogfood/fixtures/getting-started/published-command-registry.toml`](../dogfood/fixtures/getting-started/published-command-registry.toml)
   so the Published first-run command contract matches the crates.io binary).
2. Push an annotated tag matching the workspace version, carrying the
   authorization binding described in the section above. A tag without it is
   refused before token access:

   ```bash
   git tag -a v0.2.0 -m "cargo-allow 0.2.0

   authorization-run-id: <authorizing workflow run id>
   authorization-digest: sha256:<64 hex characters, lower or upper case>"
   git push origin v0.2.0
   ```

   The digest line is optional. When present it must be the
   `sha256:`-prefixed 64-hex form above: the release workflow parses only that
   shape, so an unprefixed digest is read as absent and the comparison against
   the compiled authorization document is skipped.

3. The [Release workflow](../../.github/workflows/release.yml) runs:
   - **preflight** — `fmt`, `clippy`, `cargo test --workspace`, the
     topology-derived candidate preflight, and the default no-new guard.
   - **authorize** (#3790) — validates the out-of-tree authorization
     document before any token access; rehearsal and recovery branch
     without clean authority.
   - **publish** — runs [release version preflight](../../scripts/release-version-preflight.sh)
     (tag/workspace alignment, internal dependency versions, CHANGELOG section,
     and release-record files; release-record checks skip on workflow_dispatch),
     then publishes the topology-derived cargo-allow rows to crates.io in dependency order
     (dry-run before each upload).
   - **install-smoke** *(tag pushes only)* — after `cargo-allow` is published,
     [release install smoke](../../scripts/release-install-smoke.sh)
     installs the selected version in a fresh directory. It invokes the
     installed file by its absolute path for all four checks. The manual
     rehearsal skips the install.
   - **github-release** — creates a GitHub Release from
     `docs/release/github/vX.Y.Z.md` when that file exists, after install-smoke
     passes.

4. After the workflow succeeds, finish the release record in
   `docs/release/X.Y.Z.md` with workflow run id, registry visibility checks, and
   the per-platform artifacts (`release-install-smoke-receipt-<os>`).
   Check the job result too. The workflow saves metadata even on failure.

## Publish Order

The release publisher derives the exact rows and dependency order from
`policy/product-package-topology-v2.toml`. The expected cargo-allow candidate
contains the ten cargo-allow-family packages plus the selected shared packages;
the count is a receipt result, not a maintained list. Each row carries its own
package version, crate digest, and registry checksum.

Recovery is bound to the original publication evidence. A guarded
`workflow_dispatch` recovery must provide the exact tag commit/tree, a bounded
authorization reference, and the numeric run id that produced the incomplete
`release-publish-receipt` artifact. The workflow downloads that artifact with
`actions: read`; the publisher accepts only an incomplete incident receipt for
the same candidate and skips only rows already recorded as exact. It never
rebuilds recovery from current `main`. Rehearsal runs do not read the registry
token and do not invoke the upload path.

Each crate is dry-run verified immediately before upload. The workflow waits for
crates.io index visibility of the **exact published version** (up to 30 attempts,
10 seconds apart) before publishing dependents. Visibility checks use
[`scripts/verify-crate-registry-version.sh`](../../scripts/verify-crate-registry-version.sh)
rather than a crate-name-only `cargo search` grep.

### Verifying publish order locally

Before tagging, confirm the topology-derived candidate and dry-run publisher:

```bash
python3 scripts/release-topology-publisher.py \
  --mode cargo-allow \
  --receipt target/cargo-allow/topology-publish.receipt.json
```

The [release workflow](../../.github/workflows/release.yml) consumes the same
topology-derived rows. A failure mid-publish leaves earlier crates on crates.io; use
[Recovery and yank](#recovery-and-yank) before retrying.

## crates.io API token publication

The guarded GitHub Actions workflows authenticate to crates.io with the
repository secret `CARGO_REGISTRY_TOKEN`, exposed only as the
`CARGO_REGISTRY_TOKEN` environment variable. The token value is never printed,
hashed, encoded, placed in a step output, or retained in a receipt. Receipts
record only `auth_source = "crates_io_api_token"` and the workflow identity.

Trusted Publishing/OIDC is optional post-release hardening and is not a
precondition for the 0.2.0 publication path.

Do not commit API tokens to the repository.

## Manual Dry-Run

Use workflow_dispatch to validate release automation without uploading. This is
a rehearsal of the current cargo-allow candidate, not registry evidence or
authorization.

1. Open **Actions → Release → Run workflow** on `main`.
2. Leave the branch selector on `main` and start the run.
3. Confirm the **preflight** job passes (`fmt`, `clippy`, `test`, `package`,
   no-new guard).
4. Confirm the **publish** job records `auth: crates_io_api_token` in
   `release-publish.receipt.json` while the logs show token lookup was skipped.
5. Confirm the publish job logs topology-derived candidate validation and
   performs no upload during the rehearsal.
6. Confirm no real `cargo publish` upload occurs.
7. Download the `release-publish-receipt` artifact and record the workflow run
   id in the release record or plan closeout.

Tag pushes always perform real publishes once preflight succeeds. A normal
`workflow_dispatch` run never uploads to crates.io. The guarded
`publish_recovery` dispatch is a separate exception that requires the exact
tagged version, commit, tree, and authorization inputs; do not use it as a
general manual publish route. The recovery path remains unavailable for real
incidents until the remaining #2509 visibility, checksum-plan, missing-crate,
and typed-receipt controls are complete. See the [incident and recovery
runbook](incident-recovery.md).

## Manual Publish Fallback

Manual fallback does not bypass either release authorization. The historical
namespace operation is complete and must not be repeated. For `0.2.0`, use
fallback only after verifying the reconciled receipt and obtaining separate
explicit authorization for the exact cargo-allow candidate. When automation cannot run
after those gates are satisfied, follow the per-release record (for example
[0.1.9.md](0.1.9.md) for the historical patch-release shape):

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo package --workspace --locked
```

Then publish only the rows authorized for that rail in dependency order:

```bash
cargo publish --dry-run -p <crate> --locked
cargo publish -p <crate> --locked
```

Create the GitHub Release from `docs/release/github/vX.Y.Z.md` after publication.

## Recovery and yank

Published crate versions are irreversible. If a published package is wrong:

1. **Stop** — do not push another tag for the same version string.
2. **Assess scope** — identify which crates from [Publish order](#publish-order)
   reached crates.io before the failure.
3. **Yank** affected versions (newest dependent first when multiple crates
   published):

   ```bash
   cargo yank <crate> --vers X.Y.Z
   ```

4. **Fix on `main`** — merge corrective changes under a new patch version; never
   reuse the yanked version number.
5. **Republish** — either re-run the release workflow on a new tag or follow
   [Manual publish fallback](#manual-publish-fallback) in dependency order.
6. **Record** — update `docs/release/X.Y.Z.md` with yank actions, workflow run
   ids, and the replacement version.

Yanking removes the version from default dependency resolution but does not
delete download history. Prefer yank plus a new patch over force-publishing the
same version.

If a workflow fails mid-publish, inspect the publish job log for the last
successful crate, yank any incorrect uploads, fix `main`, and dry-run again
before tagging.

## Install smoke (tag pushes)

After publication the tag workflow passes the exact version to
[`release-install-smoke.sh`](../../scripts/release-install-smoke.sh).
The script uses Cargo's locked install into a new directory under
`INSTALL_ROOT` or the system temporary directory. It checks the new
executable's version, runs `doctor`, then checks `check --help` and
`doctor --profile spec-system --help` through that same executable. It
removes the private directory on exit. A matching executable on `PATH`
or in a previous installation cannot satisfy the check.

To exercise the script without a registry install, run the offline
controls used by the package CI job.

```bash
bash scripts/test-release-install-smoke.sh --offline
```

The controls substitute a local installer and check which executable ran.
They cover a missing binary, wrong version, installer error and cleanup.
Running the script without `--offline` performs a real installation of the
pinned stable version and requires separate approval. Manual release
rehearsals skip the post-publication check.

## Claim Boundary

The release workflow proves formatting, lint, tests, packaging, no-new policy
posture, successful crates.io uploads, and post-publish install smoke for the
tagged commit. Install smoke verifies the published binary installs and exposes
expected CLI help surfaces; it does not run repository checks, proof commands,
or spec-system graph validation against a consumer repo.

## Exact-candidate qualification authority

The cargo-allow release-candidate qualification authority is the exact
candidate chain (#2924 candidate artifact, #2925 isolated local-registry
install, #2926 qualification journey; schema
`cargo-allow.exact-candidate.v2`). The ambient workspace
`cargo package --workspace` smoke (Stage A of package-smoke) is a
crate-byte producer feeding that chain, not a qualification authority: a
Stage-A pass alone does not qualify the release candidate.

Run these checks from a disposable checkout after the package-candidate
stage. The installer temporarily moves the checkout's `crates/` directory to
a unique sibling while Cargo runs offline. The temporary cleanup never
owns the source. If another process recreates `crates/` during the check,
the installer stops and prints the saved path. Inspect both directories
and reconcile their contents before retrying.

Choose fresh paths under `target/` for installation and qualification.
The example keeps `ISOLATED_INSTALL_DIR` set so the next step and the GNU
exporter read the same receipt and executable.

```bash
export ISOLATED_INSTALL_DIR
ISOLATED_INSTALL_DIR="$(mktemp -d "$PWD/target/isolated.XXXXXXXX")" &&
  OUTPUT_DIR="$ISOLATED_INSTALL_DIR" bash scripts/exact-candidate-isolated-install.sh &&
  out="$(mktemp -d "$PWD/target/qualification.XXXXXXXX")" &&
  OUTPUT_DIR="$out" bash scripts/exact-candidate-qualification.sh &&
  printf '%s\n' "$out/exact-candidate.receipt.v2.json"
```

The default paths are `target/exact-candidate-isolated-install` and
`target/exact-candidate-qualification`. Use the same qualification
directory with `linux-gnu-candidate.py package --qualification-dir "$out"`
when exporting a custom run. Before executing the candidate, the reader
checks the package derivation, source commit and tree, install and binary
digests, versions, platform, resolved graph and denial of source fallback.
It compares package rows by name, including the root. Each of the 15 steps
must pass in order with the expected artifact type. The receipt retains
the Git commit the installed `diff` actually compared. Missing evidence,
a changed input or an incomplete scan stops the run.

Use a new or empty `OUTPUT_DIR` under `target/` for each qualification.
For rollback and interoperability, choose a fresh `WORK_DIR`. An explicit
`OLD_BIN` belongs inside that rollback directory in a separate path such as
`old-install/bin/cargo-allow`. Keep any explicit interoperability
`CONSUMER_DIR` empty, outside the checkout and separate from the work
directory. The harnesses preserve existing files. If a run fails, inspect
its directory and retry in a fresh one. CI uses the run ID and attempt
for both the producer and its receipt upload.

The isolated-install index-checksum control selects a candidate dependency
reachable from the actual resolved root with a registry source. It verifies
the original candidate, archive and exact index-row checksum agree, then
changes only that row in a separate registry copy. A successful unmutated
control and a checksum-specific refusal naming the selected package/version
are both required, with separate fresh Cargo homes. An unused path-root row,
an unrelated failure or a zero exit cannot satisfy the control.

The package job retains `index-checksum-control-<run>-<attempt>/control.json`
and both command outputs alongside the isolated-install receipt, including
on failure. The diagnostic schema is
[`index-checksum-control-v1.schema.json`](../schemas/index-checksum-control-v1.schema.json).
The record binds the commit, consumed metadata/rows, original registry inputs,
selected old/new checksums, exact argv, exit codes and output digests. These
controls use only local registry copies; they do not publish package bytes.
Run `python3 scripts/test-exact-candidate-index-checksum.py` for compiler-free
in-memory characterization; real Cargo refusal is qualified by the hosted job.
