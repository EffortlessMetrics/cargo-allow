# Release Operations

**Keep the final tag on hold.** A version tag starts GitHub Actions. The
[authorization job](#authorization-gated-tag-pushes-3790) stops clean
publication before the registry token is available. The release still needs
an independent authority check and a durable record that prevents a second
run from consuming the same authorization.

**The shared dependencies also block the candidate.** The registry has
three selected `0.1.0` archives. A workspace build uses local sources for
the same names and versions. Those sources have changed since publication.
The published `effortless-repo-edit` lacks the candidate's digest-checked
writer. For backup safety, the candidate also needs
`apply_single_target_preserving_backups` and `write_file_with_fresh_backup`.
Check the actual supplier archive for both functions. See
[Checking the packaged locks](#checking-the-packaged-locks) before using
local install evidence in a freeze decision.

The selected publication path uses a crates.io API token exposed only
as `CARGO_REGISTRY_TOKEN`. Trusted Publishing remains optional post-release
hardening.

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
is a dated assessment for the commit recorded in the ledger (#2263).
Use it to locate evidence and outstanding work. Rebuild qualification on the
selected successor commit before the [final freeze](https://github.com/EffortlessMetrics/cargo-allow/issues/2501).
A green PR or a rehearsal cannot authorize publication.

## Walking a candidate

Start with the installed executable in an isolated Git checkout. Save its
version, `tool identity --format json`, the package checksums and the exact
commit used to build it. Compare `reference --format json` and `--help` to
the [command maturity table](../status/SUPPORT_TIERS.md#command-maturity).
Repeat the following checks on a clean fixture and on a repository with
known debt. The table covers 23 public commands and the internal extraction
check in the 2026-12-12 source walk. The [published registry](../dogfood/fixtures/getting-started/published-command-registry.toml)
defines the smaller rollback surface.

| Commands | What to check |
| --- | --- |
| `tool`, `capabilities`, `vocabulary`, `reference`, `completions` | Check binary identity, advertised formats and nested help. Generate shell scripts without modifying the user's shell. |
| `adopt`, `doctor`, `init` | Start with a missing policy, bootstrap once, then repeat. A conflicting spec-system file must stop bootstrap before any earlier file changes. |
| `audit`, `check`, `diff` | Compare audit and no-new, staged and tracked input, an explicit base and a dirty checkout. Compare the selected policy and mode across receipts. Test colliding destinations and check that inputs survive errors. |
| `list`, `explain`, `why`, `worklist`, `cadence` | Follow a known ID and an unreceipted location. Check recovery from an unknown ID, a bounded worklist and an explicit review date. |
| `propose`, `add`, `refresh`, `prune`, `migrate` | Review a preview or separate candidate before applying changes. Compare policy bytes and evidence afterward. Try a duplicate ID, a retained backup and an unmapped legacy field. |
| `hooks`, `changie`, `extraction-parity` | Plan, apply, inspect and remove a hook in a disposable repository. Check staged change notes and run parity from the source checkout with its fixtures. |

Record observed exits, failures, repairs, retests and platform gaps against
the tested revision in the PR. Keep package, isolated install and rollback
receipts separate. Repeat the [upgrade and rollback journey](../how-to/upgrade-and-rollback-0.1.11-to-0.2.0.md)
using the published baseline and exact candidate packages. Check the
restored policy and its gate result as well as the binary version.

### Concurrent policy edits and recovery

Stop older writers before upgrading or rolling back. Concurrent candidate
commands must share a temporary directory so they see the same locks.
Keep the [lock directory](../../crates/effortless-repo-edit/README.md#concurrent-edits-and-recovery)
intact while commands are running.

Verify the installed dependency set with two simultaneous `add --update`
commands on different findings. Both entries must survive. Then force two
candidate writes to existing files named `out.toml` and `out.cfg` in one
disposable directory. Both derive `out.toml.bak`. Exactly one write should
succeed. The backup must contain the original bytes of the replaced file
and the other destination must retain its original contents. Repeat with
`Out.toml` and `out.cfg` in a fresh directory. On a case-sensitive volume
both writes should succeed with separate backups. A case-insensitive volume
must still have a single winner.

If replacement fails after saving a backup, preserve both files separately.
Compare the primary with the intended change and the backup with the original
before restoring or retrying. Ordinary `init --force` can rotate an earlier
backup. A successful backup alone does not establish a successful edit.

## Checking the packaged locks

Run the read-only preflight on the exact candidate with no registry
credential in the environment. Use a fresh checkout and receipt path.

```bash
python3 scripts/release-topology-publisher.py \
  --mode cargo-allow --registry-preflight \
  --receipt target/cargo-allow/shared-registry-preflight.receipt.json
```

The registry observation compares three public checksums with the
[topology](../../policy/product-package-topology-v2.toml). The next check
opens the product archives and compares the shared dependencies in their
`Cargo.lock` files to those pins. Require a successful process exit and
top-level `complete`. Three `already_published_exact` rows alone only
establish registry state.

The December 12–13 source walk reproduced a checksum mismatch for the
snapshot dependency of `allow-diff` and all three shared dependencies of
`cargo-allow`. A separate compile probe against the public archives also
failed. The public editor lacks APIs the CLI uses for verifying the original
bytes and reserving a fresh backup. A local 13-archive install can pass
because it supplies freshly packaged copies. Keep the two results separate.

Before refreezing, reconcile the supplier versions, public checksums,
dependency requirements and packaged locks. Repeat the locked install with
the exact public prerequisites and rerun upgrade and rollback. Include the
[concurrent policy checks](#concurrent-policy-edits-and-recovery) because an
earlier supplier archive may compile yet lack the lock and backup repairs.
Changing an archived lock by hand invalidates the package evidence.
[Supplier inspection](https://github.com/EffortlessMetrics/cargo-allow/pull/4862)
can establish the bytes of a proposed successor. Publication and product
qualification each need their own evidence.

For Linux and Windows smoke coverage, retain the row and harness receipts
from each platform. The publication job verifies the aggregate shape and
run binding. Its `verified_platforms` field copies the summarized platforms
and cannot establish that the job read the underlying rows
([#4827](https://github.com/EffortlessMetrics/cargo-allow/issues/4827)).

### Why the two RC.1 checksums differed

On 2026-12-12 we repeated the historical packaging steps offline on Linux.
Both Cargo 1.98.0 and 1.100.0 reproduced the six retained `allow-diff`
checksums and the five retained `cargo-allow` checksums in the
[incident record](evidence/rc1-publication-incident.v1.json). The final
checkout also reproduced all ten product checksums in the attested
[GitHub manifest](https://github.com/EffortlessMetrics/cargo-allow/releases/tag/v0.2.0-rc.1).
None of those final ten checksums matched the published RC.1 crate bytes.

Two earlier commits reproduced the disputed public archives exactly.
The table shows SHA-256 prefixes. Each comparison uses the same clean
checkout for both packaging methods.

| Product | Commit | 13-package workspace | Individual package and crates.io | Changed lock entries |
| --- | --- | --- | --- | --- |
| `allow-diff` | `f8bbd3a83b6286cf00693cfdb951c4c21ae24ace` | `86fe2512fda53f78` | `ae3f4ed17b887764` | The snapshot dependency |
| `cargo-allow` | `73d0c7813e078c6d439c4f31cdeea760df56d788` | `42b652369e26dbc4` | `212dfcc89d7ce217` | All three shared packages and nine product libraries |

In both comparisons the only changed archive member was `Cargo.lock`.
The workspace lock entries matched locally rebuilt prerequisites. The
individual builds picked up the published prerequisites. For the CLI this
also changed the library checksums, because the library uploads came from
an earlier checkout.

To repeat the comparison, use a fresh worktree for each commit, a populated
offline registry cache and no credentials. Set `product` to the package in
the table and `evidence` to an empty directory outside the checkout. Save
the first archive before Cargo reuses its path.

```bash
set -eu
unset CARGO_TARGET_DIR
export CARGO_NET_OFFLINE=true
python3 scripts/release-topology-publisher.py --mode cargo-allow \
  --package-only --receipt target/rc-package-only.json
archive="target/package/${product}-0.2.0-rc.1.crate"
cp "$archive" "$evidence/workspace.crate"
cargo package --locked --offline --no-verify -p "$product"
cp "$archive" "$evidence/individual.crate"
sha256sum "$evidence/workspace.crate" "$evidence/individual.crate"
```

The replay explains the bytes. It cannot recover a missing upload response
or turn a rebuilt archive into a retained producing artifact. Keep both
[`PublishedAcrossCandidateHistory` classifications](incidents/2026-08-24-rc1-tag-movement.md)
and the original attempt history. A fresh final freeze needs one immutable
source and exact agreement across the packaged dependency graph.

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
its result. It requires exactly nine named phases. The eight reversible phases,
including `escaped_defect_corpus`, must report `Complete`. The
`authorization_boundary` phase must report an explicit `Incomplete` hold
with `token_present: false`. The aggregate must agree with that hold, and each
of the seven zero-mutation proof flags must be a boolean `true`. Duplicate JSON
keys, missing or unknown phases, unsuccessful outcomes, and absent or
contradictory proof stay non-Complete through the evidence graph, readiness,
and replay. This is the complete-except-authorization posture consumed by
[`ReleaseAuthorizationEvidenceV1`](../../crates/allow-report/src/artifacts/release_authorization_v1.rs);
it never grants publication authority.

The current producer deliberately emits `Incomplete` and leaves all seven
zero-mutation flags `false`. Its receipts therefore remain ineligible for a
Complete freeze. The admission repair
([#4425](https://github.com/EffortlessMetrics/cargo-allow/issues/4425)) does not
provide the missing producer capability
([#3792](https://github.com/EffortlessMetrics/cargo-allow/issues/3792)) or the
new exact-subject qualification and freeze
([#2501](https://github.com/EffortlessMetrics/cargo-allow/issues/2501)). Retained
historical freezes are unchanged; selected rehearsal and freeze qualification
must be rerun after the repair is integrated.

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

Work through these stages in order. Check the retained publication evidence
before entering either workflow. If a version already exists, reconcile its
checksum with the original publication receipt before proceeding. Follow
[incident recovery](incident-recovery.md) for partial or conflicting results.

1. **Rehearse without publishing.** A normal `workflow_dispatch` of
   [`.github/workflows/release.yml`](../../.github/workflows/release.yml) and
   package-only topology publisher runs do not read the registry token or upload
   crates. Use the [dry-run checklist](#manual-dry-run) to distinguish a
   completed rehearsal from an early refusal.
2. **Freeze one exact namespace candidate.** Create
   `release/authorize-v0.2.0.json` only after explicit publication
   authorization. Its commit, parent tree, lockfile digest, topology digest,
   and selected rows must match the authorized candidate exactly.
3. **Publish the new namespaces.** The authorization-file push triggers
   [`.github/workflows/release-authorized.yml`](../../.github/workflows/release-authorized.yml),
   which publishes exactly twelve `0.1.0` namespace rows: four shared, five
   cargo-intent, and three cargo-proof packages. This workflow stops after its
   registry receipt; it does not push a tag or dispatch the cargo-allow release.
4. **Reconcile publication truth.** Verify exact registry checksums, update the
   V2 topology publication state and release/support docs through a separate
   reviewed change, and preserve the namespace receipt.
5. **Authorize the cargo-allow release separately.** Only an explicitly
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
   `effortless-rust-source-index` belongs only to the namespace rail;
   cargo-intent and cargo-proof packages are not part of the cargo-allow
   candidate.

When a release may be incomplete, unsafe, or unsupported after publication,
follow the [release incident and recovery runbook](incident-recovery.md). It
preserves the original identity and evidence and separates containment from a
new verified recovery version.

## Pre-publication package candidate smoke

Run the documentation check from the workspace root with Python 3.11+ and
the Rust toolchain available.

```bash
bash scripts/check-crate-docs.sh
```

It runs `cargo doc --no-deps --locked` with warnings denied for each selected
crate and records the results in `target/cargo-allow/crate-docs.receipt.json`.
This checks default-feature workspace documentation. Packaged assets and
docs.rs rendering require separate evidence.

The documentation check, Stage A, and the exact package-set harness read
[`candidate-crate-set.toml`](../dogfood/fixtures/release/candidate-crate-set.toml)
and check its ten product crates and three shared prerequisites against the
[V2 topology](../../policy/product-package-topology-v2.toml). They preserve
fixture order for receipts. Publication follows the topology’s release order.
If selection fails, correct the fixture or topology before rerunning the check.

Before freezing a version/changelog candidate, prove the exact source tree
packages cleanly and the installed binary still answers the first-hour surface
(#2256 Stage A):

```bash
bash scripts/package-candidate-smoke.sh
```

That script:

1. runs `cargo package --workspace --locked`
2. asserts every packaged crate `Cargo.toml` has no `path =` dependencies
3. installs `cargo-allow` into an isolated root after packaging succeeded
4. runs `--version`, `doctor`, and `check`/`list`/`why` `--help` checks
5. writes `target/package-candidate-smoke/package-candidate-smoke.receipt.txt`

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
path, restores a captured repository preimage, and reruns the old binary. The
receipt proves binary identity, candidate package-set binding, and preservation
of an unrelated file. It is deliberately read-only with respect to the
fixture's policy state; migration-write compatibility remains a separate claim.

Schema/example characterization remains
`cargo test -p cargo-allow --test source_candidate_smoke --locked`.

The topology-derived cargo-allow candidate currently contains thirteen rows:
the ten cargo-allow packages plus `effortless-repo-protocol`,
`effortless-repo-snapshot`, and `effortless-repo-edit`. Exact isolation
(#2277 / #2372 / #2378 / #2380 / #2408) is proven by:

```bash
bash scripts/exact-candidate-package-set.sh
```

The four shared `0.1.0` packages have a separate non-publishing rehearsal:

```bash
python scripts/release-topology-publisher.py \
  --mode shared \
  --package-only \
  --receipt target/cargo-allow/shared-package-candidate.receipt.json
```

This writes `SharedPackageCandidateV1`
(`cargo-allow.shared-package-candidate.v1`) with exact commit, tree,
`Cargo.lock`, topology, package-byte digests, and the four selected rows. It
does not query crates.io or upload a crate; publication remains a separate
authorized operation.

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
(Stage B). Use Rust 1.88.0 or newer to reinstall the published `0.1.11`
baseline. The historical manifest declares 1.85, but the locked build
[failed on older compilers](../../SUPPORT.md#rust-version).
The unpublished `0.2.0` candidate uses Rust 1.95.

## Linux binary archive contract

The first prebuilt distribution lane is Linux-only and target-specific. Build
the exact archive envelope with:

```bash
bash scripts/package-release-binary.sh --version 0.2.0
bash scripts/verify-release-binary.sh --version 0.2.0 \
  target/cargo-allow/release-assets/cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz
```

The packager checks the version of the same staged executable it hashes and
archives. The verifier requires one record per checksum sidecar and a private
copy of the archive matching its digest. It accepts one directory and five
regular files. It copies only the executable, verifies its digest before
running even `--version`, then exercises six commands in a clean Git repository.
The install receipt binds both digests. A changed input, a link in the archive
or an output that aliases an input fails verification. A checksum cannot
authenticate its own source. Use only trusted inputs for this local run.
These scripts prove packaging and clean-install behavior only. On an exact
version tag, the release workflow builds the tagged Linux binary, passes the
tag/commit/tree identity into both receipts, attests the exact archive, verifies
that attestation with `gh attestation verify`, and only then regenerates the
manifest and attaches the archive, sidecars, receipts, and manifest together.
The `ATTESTATION_VERIFIED=true` receipt flag is reserved for that verified
workflow handoff. The local archive smoke test cannot set it on its own.
For both archive and manifest, verify the producer's bundle and the GitHub
readback against the tag, commit, release workflow and GitHub-hosted runner.
The signed certificate and provenance statement must identify the same
current run and attempt. An earlier attempt can sign identical bytes, as
three builds did for the RC.1 archive. If either check fails, stop before
creating the GitHub release and retain the run and attempt IDs.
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

### Manifest verification before attestation

Immediately before manifest attestation, the release workflow checks the
manifest SHA-256 from generation and the topology digest from the publication
receipt step. It rehashes the selected topology, binary package and binary
install receipts. Missing or changed bytes block attestation and release.
Both generation and verification must report `complete`.

`cargo-allow release-manifest --manifest <file>` alone checks the typed
document offline. That structural result cannot qualify attestation. In
validation mode, `--require-result complete` also requires the retained
evidence inputs. Supply
`--expected-manifest-sha256`, `--expected-topology-receipt-sha256`,
`--topology-receipt`, `--binary-package-receipt`, `--binary-install-receipt`
and `--require-result complete` as in the [release workflow](../../.github/workflows/release.yml).
The caller selects the files independently. Paths in the manifest are
compared to those selections and never used to open files.

### GNU baseline for the tagged archive

The tagged Linux build now selects the same Ubuntu 22.04 image as
`package-smoke`. It checks the producer's glibc version and the executable's
required symbols before packaging. The packaged executable digest must
match the inspected binary before the archive can enter smoke testing or
attestation. Keep both jobs on the same baseline when replacing the image.

The historical RC.1 Linux archive requires glibc 2.39. A successful test on
a newer Linux host cannot establish the 2.35 minimum. The release job still
needs its own verified archive and receipts at the immutable tag.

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
| Final authorization bundle and custody verified | After a Complete #2501 freeze and separate #3760 authorization, verify the independent producer, exact bundle bytes and one-use state before any tag operation. See the [current hold](#authorization-gated-tag-pushes-3790). |
| Workflow dry-run green on `main` | [Run a rehearsal](#manual-dry-run) and verify the successful jobs, smoke evidence, shared registry checksums and packaged locks. Confirm the run skipped token lookup and uploads. |
| Release prep merged | Version bump, `docs/release/X.Y.Z.md`, and `docs/release/github/vX.Y.Z.md` on `main` before tagging |
| No-new guard green on release head | `cargo-allow check --mode no-new` receipt on the commit to tag |

Do not create `release/authorize-v0.2.0.json` or push a version tag without
separate explicit authorization for that irreversible operation. Before tag
authorization, require the reconciled namespace receipt and a recent green
non-publishing `workflow_dispatch` rehearsal.

## Authorization-gated tag pushes (#3790)

**Release hold.** No checked-in workflow currently produces the
`release-authorization` input bundle. The authorizing run must retain
`authorization.json`, `expected-context.json` and `freeze.receipt.json` at the
artifact root. The `release-authorization-gate` artifact contains outputs of
the validation step and cannot supply these inputs. The namespace rail uses
separate authorization.

Keep the tag operation blocked until the [authorization contract](release-authorization-v1.md)
and [final tag transaction](final-tag-transaction-v1.md) are integrated for
the selected release. A successful run for the same commit does not establish
that the producer had authority or that its one-use state is still current.
The tag syntax below describes the consumer interface only.

The tag must carry one run ID and one digest. The workflow checks both
against GitHub and the retained decision before a registry credential can
be selected.

```bash
git tag -a v0.2.0 -m "cargo-allow 0.2.0

authorization-run-id: <authorizing workflow run id>
authorization-digest: sha256:<64 hex characters, lower or upper case>"
git push origin v0.2.0
```

The `authorize` job has read-only access to repository contents and Actions.
It verifies the annotated tag peels to the preflight commit and tree. Before
downloading the bundle, it checks the run ID, repository IDs, commit and
successful completion. It accepts `workflow_dispatch` or `issue_comment`
runs. A pull request artifact with the same name is ineligible.

The job invokes `cargo-allow release-authorization --document … --expected-context …`
with the observed commit, tree, version, tag, retained freeze receipt,
`--expected-authorization-digest` and `--observed-at-unix-seconds`. The
compiler checks the original bytes and repeats the expiry and registry
freshness checks against the runner clock. It writes a compiled receipt and
a local `selected_for_run` context copy only after both checks pass.
The job then **fails before token access**, even for a consistent bundle.
The producer would otherwise vouch for its own expected context. A local
copy cannot exclude a competing run. [#3760](https://github.com/EffortlessMetrics/cargo-allow/issues/3760)
must connect an independent authority readback and a durable one-use
transition before the clean publication path can advance. Rehearsal
dispatches and incident-owned recovery follow separate paths.

Keep the compiled receipt, transition, manifest, checksum, result receipt
and Actions output on separate paths. The release commands check the
destinations against each other and their retained inputs before writing.
A rejected transition produces no new compiled receipt. As with other
multi-file exports, preserve any partial outputs after an I/O error for
diagnosis and use a fresh directory for a retry.

## Canonical Path

1. Complete and reconcile the namespace rail described above, then merge
   cargo-allow release-prep PRs to `main` (version bump, release record, install pins,
   GitHub release notes draft under `docs/release/github/vX.Y.Z.md`, and promote
   [`docs/dogfood/fixtures/getting-started/published-command-registry.toml`](../dogfood/fixtures/getting-started/published-command-registry.toml)
   so the Published first-run command contract matches the crates.io binary).
2. Only after the [authorization hold](#authorization-gated-tag-pushes-3790)
   has cleared, push an annotated tag matching the workspace version, carrying the
   authorization binding described in the section above. A tag without it is
   refused before token access:

   ```bash
   git tag -a v0.2.0 -m "cargo-allow 0.2.0

   authorization-run-id: <authorizing workflow run id>
   authorization-digest: sha256:<64 hex characters, lower or upper case>"
   git push origin v0.2.0
   ```

   Missing, duplicate or malformed bindings stop the operation before the
   authorization download. A compiled digest mismatch stops it before the
   publication job.

3. The [Release workflow](../../.github/workflows/release.yml) runs:
   - **preflight** — `fmt`, `clippy`, `cargo test --workspace`, the
     topology-derived candidate preflight, and the default no-new guard.
   - **authorize** (#3790) — checks the authorization document before
     registry token access. The clean tag path currently stops here under
     [#3760](#authorization-gated-tag-pushes-3790).
   - **source-candidate-smoke** — tests the installation and first-hour
     journey on Linux and Windows. Retain both rows and the aggregate.
   - **publish** — runs [release version preflight](../../scripts/release-version-preflight.sh)
     (tag/workspace alignment, internal dependency versions, CHANGELOG section,
     and release records). The job requires preflight, authorization and
     the smoke aggregate. It verifies the aggregate and the shared registry
     preflight before any upload. Authorized publication runs Cargo's dry-run
     before each missing package upload in dependency order.
   - **install-smoke** *(tag pushes only)* — after `cargo-allow` is published,
     runs [release install smoke](../../scripts/release-install-smoke.sh):
     `cargo install cargo-allow --version "$VERSION" --locked`, then
     `cargo-allow --version`, `doctor`, `check --help`, and
     `doctor --profile spec-system --help`. Skipped on workflow_dispatch dry-run.
   - **github-release** — creates a GitHub Release from
     `docs/release/github/vX.Y.Z.md` when that file exists, after install-smoke
     passes.

4. After the workflow succeeds, finish the release record in
   `docs/release/X.Y.Z.md` with workflow run id, registry visibility checks, and
   each platform's install receipt (`release-install-smoke-receipt-<os>`).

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

The [publisher](../../scripts/release-topology-publisher.py) checks each
package before upload. It waits for the **exact published version** on
crates.io (up to 30 attempts, 10 seconds apart) before publishing dependents.
It checks the crate name, version, yank status and checksum. An HTTP 200
response alone cannot establish that a version is usable.

For a separate public check, run
`bash scripts/verify-crate-registry-version.sh CRATE VERSION` with curl and
jq available. Add `--latest-stable` when checking the ordinary stable
channel. That option also checks the named crate's `max_stable_version`.
A newer prerelease can coexist with an older stable version. The script
checks the registry checksum's format. Compare its value with the retained
archive digest using the publisher before relying on byte equality.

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
identify the configured authentication route and the workflow. See
[Manual Dry-Run](#manual-dry-run) for how to interpret these fields.

Trusted Publishing/OIDC is optional post-release hardening and is not a
precondition for the 0.2.0 publication path.

Do not commit API tokens to the repository.

## Manual Dry-Run

Use the [Release workflow](../../.github/workflows/release.yml) on `main`
to rehearse the current candidate. A normal `workflow_dispatch` skips token
lookup and never uploads to crates.io. It can still stop at a registry or
packaged-lock check.

1. Open **Actions → Release → Run workflow**. Select `main`, leave
   `publish_recovery` false and leave all recovery fields empty.
2. Record the run URL, attempt, candidate commit and tree. Check **preflight**
   for the version, formatting, Clippy, workspace tests, topology and no-new
   results. Confirm **authorize** took the rehearsal branch.
3. Check the source-candidate smoke rows for Linux and Windows, their harness
   receipts and the aggregate. If an earlier job failed, record the failing
   step and which jobs were skipped.
4. If **publish** reaches token selection, look for `token lookup skipped`.
   The job output `auth_source` and the receipt field `auth` name the
   configured route (`crates_io_api_token`). Neither proves token access.
5. Inspect `shared-registry-preflight.receipt.json` and the process exit.
   Require top-level `complete` and matching public checksums **and** packaged
   locks. Expect a refusal while the [lock mismatch](#checking-the-packaged-locks)
   remains. Preserve it as a failed rehearsal. If this gate passes, check the
   topology publisher ran without `--publish`.
6. Retain only the artifacts the run produced, including
   `release-preflight-receipts` and `release-publish-receipt` when present.
   Match `release-publish.receipt.json` to the run and candidate, and check
   `dry_run: true` and `recovery: false`. A failed job can write this receipt.
   Require successful jobs before recording a green rehearsal.

**Do not push a test tag.** After preflight, the clean tag path stops in
**authorize** before token access. Even a consistent compiled bundle cannot
supply the independent authority and durable one-use selection required by
[the #3760 hold](#authorization-gated-tag-pushes-3790).

**Keep recovery disabled.** The `publish_recovery` dispatch selects a
publication path with the original version, commit, tree, authorization
reference and receipt run ID. Exact checkout alone cannot establish which
crates are safe to upload. See the [incident and recovery runbook](incident-recovery.md)
for the remaining #2509 controls.

## Manual Publish Fallback

Manual fallback does not bypass either release authorization. The current
[#3760 hold](#authorization-gated-tag-pushes-3790) also blocks a manual
`0.2.0` release. If automation fails, preserve the run and receipts and
identify whether any upload might have started.

Once the hold clears, require a reconciled namespace receipt, separate
authorization for the exact cargo-allow candidate and explicit approval
of the fallback procedure. It must enforce the same checks, preserve the
same evidence and publish only the rows authorized for that rail. Historical
patch-release commands cannot establish these conditions.

## Recovery and yank

Stop further writes and follow the [incident response order](incident-recovery.md#response-order).
Preserve the original tag, workflow run, receipts and package checksums.
Reconcile each crate against crates.io before deciding on containment.
A failed upload step can leave the public result unknown.

[Yanking](incident-recovery.md#containment-decisions) requires a separate
decision for the affected versions. It changes default dependency resolution
and leaves published bytes and existing lockfiles in place. Never reuse a
yanked version or move an existing tag. For changed bytes or claims, prepare
a [new recovery version](incident-recovery.md#recovery-release) and record
the outcome and consumer guidance.

## Install smoke (tag pushes)

Tag-triggered releases run install smoke automatically after publish completes.
The job installs the exact published version from crates.io and exercises core
CLI surfaces:

```bash
cargo install cargo-allow --version "$VERSION" --locked
cargo-allow --version
cargo-allow doctor
cargo-allow check --help
cargo-allow doctor --profile spec-system --help
```

Local characterization against the latest published release:

```bash
bash scripts/test-release-install-smoke.sh
```

workflow_dispatch dry-runs skip install-smoke because no new version is uploaded.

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
