# Direct-floor evidence regeneration

If a pull request reports stale dependency evidence, start with the
[runner instructions](#local-environment-limitation-and-runner-based-regeneration).

The contract is tracked in [#3903](https://github.com/EffortlessMetrics/cargo-allow/issues/3903),
with the regeneration repair in [#4166](https://github.com/EffortlessMetrics/cargo-allow/issues/4166).
The producer is `scripts/proof-direct-floors.sh`; the static observer is
`crates/cargo-allow/src/minimum_version_selection.rs`.

The producer checks out committed HEAD in a temporary worktree, derives the
selected product's workspace dependency closure, pins its external normal/build
dependencies to their declared floors, and executes the requested proof classes.
Uncommitted edits are not proof inputs. Manifest and original-lock digests bind
the source inputs; the floor-lock digest binds the executed dependency candidate.

Before executing classes, the collector places its JSON scratch under the
ignored root `target/floor-proof` directory, projects the root workspace to the
selected product closure, and commits the projected `Cargo.toml` plus the
derived `Cargo.lock` when its bytes changed. The workspace projection itself is
a required visible derived change, so an unchanged lock does not reuse the
source commit. Derivation rejects other tracked, staged, untracked, ignored
source, and hidden-index changes. It verifies the single original parent, the
exact admitted derived-path delta (`Cargo.toml` required and `Cargo.lock`
optional), and a clean checkout. This gives strict rehearsal admission the
actual committed floor subject without weakening its clean-source checks.
The local derived commit uses a command-scoped `cargo-allow floor proof`
identity, disables commit hooks and signing, and is never pushed. No repository
or global Git identity setting is changed. The collector removes its
temporary worktree on exit; its companion preserves original source, derived
commit/tree, and executed lock digest. These identities describe a local proof
candidate, not an upstream commit or release qualification. See
[#4217](https://github.com/EffortlessMetrics/cargo-allow/issues/4217).

Selection follows inherited and member dependency features, local feature
edges, and strong/weak feature forwarding to a fixed point. Every package in the
closure is selected with `-p`, so each package's defaults also participate.
Activated optional dependencies are included; inactive optional dependencies
are excluded. The `dep:` namespace suppresses implicit activation, following
[Cargo's feature rules](https://doc.rust-lang.org/cargo/reference/features.html#optional-dependencies).
The producer and static observer use manifest data only for this
selection. This does not add Cargo metadata, compiler execution, or dependency
resolution to a cargo-allow source-tree scan.

The same rules apply to normal and build dependencies in target tables.
The collector uses its observed proof host. It accepts literal triples,
`cfg(unix)` and `cfg(windows)` for Linux, macOS and Windows hosts. A new
predicate or an unknown host family stops selection until both the producer
and static observer understand it. The receipt names declarations excluded
by the target. Cargo may still resolve those packages into the workspace lock.
Lockfile presence alone cannot certify a floor.

The repository's drift checks require the regeneration runner's exact
`host:x86_64-unknown-linux-gnu` target on every reader platform. For example,
Windows contributors verify the retained Linux proof with `rustix` selected.
A local Windows run selects `winapi-util` and provides separate evidence.
Changing the retained host requires updating `RETAINED_HOST`, its selection
tests and the four proofs together.

The collector validates the observed `rustc -vV` and `cargo -vV` stable releases
against the requested MSRV. It explicitly passes the observed Rust host triple
as `--target` to every proof class. In the existing v1 receipt shape, `toolchain`
contains the observed compiler release, `target` contains `host:<observed-triple>`,
and `limitations` records the observed Cargo release and host. A static host
selection accepts this encoding; a concrete target request requires an exact
match. Historical receipts with an unobserved host placeholder remain decodable
but cannot certify a current host selection. Numeric version components must
match: `1.950.0` cannot satisfy MSRV `1.95`.

After selecting the MSRV toolchain, the collector binds `RUSTC` and `RUSTDOC`
to the tool files selected from `PATH` and observes those exact paths. Rustdoc
must match the compiler release and host. These collector-owned values override
inherited environment and Cargo configuration. Empty `RUSTC_WRAPPER` and
`RUSTC_WORKSPACE_WRAPPER` values disable configured compiler wrappers for all
proof classes. The collector does not honor custom compiler or wrapper choices;
this is tool selection, not executable-to-source attestation or isolation from
a process that can replace the selected tool files.

The `check` and `test` classes cover the selected closure. The `package` class
remains a single-package `--no-verify` archive sample, with the exact package
named in its command. It does not establish full closure packaging, installed
behavior, publication, or release qualification. Advisory products remain
check-only by default and never gate the cargo-allow release set.

For the cargo-allow `test` class, five repository-topology tests run first on
that original committed workspace and its original `Cargo.lock`, before any
projection or floor resolution. `scripts/floor_workspace_contract.py` runs only
the cargo-allow binary test target with a separate explicit target directory,
using the collector's already-observed MSRV and host. It requires exactly the
five named passes and one non-ignored five-test summary; failed, empty, ignored,
wrong, duplicate, and extra matching tests cannot authorize an exclusion.
Source identity and clean status must remain unchanged across this preflight.

Only after that success are those full-workspace tests omitted from the smaller
projected floor test phase. Their assertions and normal CI execution are
unchanged. The preflight is recorded separately in the selection companion with
its original commit/tree, input digests, command, test names, and output digests.
The floor receipt names the limitation, but its `commands` remain commands run
against the floor candidate: original-lock topology success is **not** floor
compatibility proof. A `check`-only selection adds no topology-test preflight.
See [#4283](https://github.com/EffortlessMetrics/cargo-allow/issues/4283).

## Check the replacement receipts

During regeneration the test class excludes five retained-output graders that
would otherwise grade the old receipts while their replacements are being
produced. Their exact names are recorded in `commands`. Synthetic drift and
proof-law tests and ordinary product tests remain enabled. After collecting
successful replacement receipts, run all retained-output checks without skips:

```bash
bash scripts/test-proof-direct-floors.sh
cargo test -p cargo-allow --locked --bin cargo-allow minimum_direct_version
cargo test -p cargo-allow --locked --bin cargo-allow check_exits_zero_when_every_release_set_receipt_is_current
cargo run -p cargo-allow -- min-version-drift check --format json
cargo run -p cargo-allow -- check --mode no-new
```

A failed collector is not clean evidence. Keep dependency PRs blocked until
real successful execution produces replacements and the unsuppressed checks
accept the resulting source/receipt set. Do not manually repair receipt digests,
floors, targets, roots, or dispositions to satisfy freshness checks.

## Local environment limitation and runner-based regeneration

Use the [floor receipt workflow](../../.github/workflows/floor-receipt-regeneration.yml)
when a Rust source file under `crates/`, a manifest or `Cargo.lock` has
changed. Even a test-only Rust edit can invalidate all four receipts.
On Windows, the Linux runner also avoids local Git Bash limitations with
Python child processes and symlinks ([#4493](https://github.com/EffortlessMetrics/cargo-allow/issues/4493)).

1. Commit the source and push it to a branch in this repository. Copy its
   full commit SHA with `git rev-parse HEAD`.
2. In GitHub Actions, open **floor-receipt-regeneration** and choose **Run
   workflow**. Use `main` for the workflow definition. Paste the commit SHA
   into the **ref** input to select the source. Leave **products** at its
   default to regenerate all four. For a focused run, enter each desired
   product once, for example `shared,cargo-proof`.
3. Open **Floor proofs for** the selected SHA. On success, download
   `regenerated-floor-receipts-<SHA>` into a new directory. Expect exactly
   one JSON receipt and one `.selection.md` companion per requested product.
   A subset run covers only the selected products. For a branch or tag,
   the run title shows the requested ref and the archive name uses the
   commit SHA from checkout. If the ref is blank or differs after trimming,
   the proof will refuse to start. Paste a full SHA without extra spaces.
4. Check that each companion names the commit and product you selected.
   Match its receipt SHA-256 to the downloaded JSON bytes. Copy only the
   verified pairs into `docs/ci/receipts/` on the selected branch. Run the
   [checks for replacement receipts](#check-the-replacement-receipts), inspect
   the diff and commit the receipts for review. If a proof input has
   changed, collect again on the new source.

The equivalent GitHub CLI dispatch works in PowerShell and Bash from the
repository root. Find the run ID in the row for the commit you selected.

```sh
gh workflow run floor-receipt-regeneration.yml --ref main -f ref="$(git rev-parse HEAD)"
gh run list --workflow floor-receipt-regeneration.yml --limit 5
```

Replace `RUN_ID` with that ID. Wait for `gh run watch RUN_ID --exit-status`
to succeed before using `gh run download RUN_ID --dir target/floors-RUN_ID`.
Use an empty destination each time, including after a rerun.

A failed attempt can upload `floor-receipt-diagnostics-<SHA>` for debugging.
Never copy those files into the retained set. If no current file was produced,
there is no archive. Check the first failing product's log and correct the
cause before retrying. The workflow never pushes changes.

## Updating a dependency

Batch related Cargo upgrades on a maintainer branch each week. Review the
manifest and lockfile changes together. Commit the intended inputs before
collecting proof. Follow the [runner instructions](#local-environment-limitation-and-runner-based-regeneration)
above for all four products. This checks minimum versions. The `package-smoke`
job also checks the selected packages and lockfile.

If the package baseline check fails, derive a candidate from the clean source
commit and inspect the differences before replacing anything. In Bash, run these
commands from the repository root.

```bash
script=scripts/exact-candidate-package-candidate.py
baseline=docs/dogfood/receipts/package-candidate-v2.example.json
candidate=target/cargo-allow/upgrade-review-v2.json
python3 "$script" --mode derive --output "$candidate"
git diff --no-index -- "$baseline" "$candidate"
```

`git diff` exits with status 1 when the files differ. A new commit or tree
alone does not require a baseline update. Check the lock digest and every
changed package. If the differences match the intended upgrade, copy the
derived file over the baseline and run
`python3 "$script" --mode baseline`. Commit the reviewed baseline and the
four verified receipt pairs. Run `bash scripts/pre-push-meta-gate.sh`.

If `review-readiness` still reports a missing [review disposition](../ci.md#why-review-readiness-can-change-after-a-push),
review the final changes and add the record in its own commit. This also
applies to bot proposals. If an earlier check blocked `package-smoke`,
verify the baseline locally and confirm the job runs on the updated PR.

## Retained execution

### Producer protocol controls

The producer and protocol controls require Python 3.11 or newer available as
`python3`; manifest parsing uses the standard-library `tomllib` module.

`bash scripts/test-proof-direct-floors-protocol.sh` exercises selection,
execution identity, and the actual producer using temporary fixtures and strict
Git/Cargo/rustc substitutes. It checks unchanged and changed floor pinning,
invalid product/class rejection, observed MSRV rejection, the five retained-output
exclusions plus the five successfully preflighted topology exclusions, failed-pin
and failed-class dispositions, and selection-companion binding. It also verifies
preflight-before-projection ordering, unchanged source inputs, and rejection of
failed or incomplete original-workspace observations before any floor class. These
controls do not compile packages or establish real floor compatibility.
The same command runs real-Git derived-source controls for projected-manifest-
plus-lock changes, projection-only derivations, attached checkouts, and rejected
source/index changes. The producer simulation separately rejects derivation
failure before any class runs. It records the commit passed to each Cargo
invocation, then simulates a changed checkout or identity between classes.

To run only the collector tests on Linux, use
`python3 scripts/test_floor_protocol.py --bash "$(command -v bash)"`.

The full protocol suite also checks which checkout the rehearsal accepts
and where it can write receipts. Run either group from the repository root
to investigate a failure.

```bash
# Check the collector's derived checkout against the rehearsal.
python3 scripts/test_floor_source_identity.py --rehearsal-script scripts/release-rehearsal.py

# Check source identity and receipt output handling.
python3 scripts/test-release-rehearsal.py TestRehearsalSubjectBinding TestReceiptOutput
```

The first command recreates the scratch files, projected root manifest and
floor lock. It verifies that the rehearsal rejects the dirty checkout and
accepts the clean derived commit.

Selecting an older rehearsal script without strict admission fails explicitly.
The subject-binding controls reject foreign commits and staged, hidden, ignored,
or untracked source, including changes observed after mocked phases. Admission
requires Git's canonical working-tree root to match the rehearsal source root.
Explicit `GIT_DIR`, `GIT_WORK_TREE`, `GIT_COMMON_DIR`, `GIT_INDEX_FILE`, and
`GIT_NAMESPACE` environment overrides are unsupported and rejected before Git
commit resolution; `GIT_CONFIG` and the `GIT_CONFIG_*` configuration-selection
family and `GIT_ATTR_SOURCE` are likewise rejected, including empty values.
Their values are not printed or modified. Ordinary linked worktrees remain supported, including
non-ASCII paths decoded with the filesystem
encoding rather than the process locale. Every admission Git query disables
replacement objects so commit resolution and source inspection use the original
objects. Both admission passes reject disabled or unreadable `core.trustctime`
configuration, preserving Git's default ctime comparison without modifying the
configuration or claiming full content hashing. Status also pins
`core.checkStat=default`, `core.ignoreStat=false`, and `core.trustctime=true`
for its command-local metadata inspection. Before each status inspection,
Git's effective `filter`, `ident`, and `working-tree-encoding` attributes are
queried for every tracked path. Defined transformation attributes are unsupported,
including explicit unsets: Git's display words can also be literal driver names.
An additional `--all` query distinguishes defined attributes from absent ones.
The first NUL-framed query must return every expected path/attribute record;
the defined-attribute query rejects malformed, foreign-path, and duplicate rows.
Inert local/external attribute fixtures prove rejection before status without
configuring or executing a filter driver. These controls do
not execute real rehearsal phases or establish a complete release rehearsal.
See [#4177](https://github.com/EffortlessMetrics/cargo-allow/pull/4177).

Legacy receipt admission belongs to the Rust consumer, not this producer.
`minimum_direct_version_contract_package_roots_must_match_the_request` rejects
different recorded roots and accepts legacy empty roots under the request;
`minimum_direct_version_drift_legacy_roots_binding_stays_optional` checks the
same compatibility boundary for drift. Run these existing Rust tests separately
from the compile-free protocol harness. New producer receipts always record the
selected roots, which the protocol harness checks directly.

New producer runs also emit a sibling `.selection.md` file containing optional
dependency inclusion/exclusion reasons and local feature activation witnesses.
It records the starting source commit, input digests, and SHA-256 of the exact
companion JSON bytes. The public v1 JSON schema is unchanged. The witnesses
start from each member's selected default/requested features; they do not claim
a complete cross-crate feature graph or promote any proof disposition.

### Current retained execution

The four retained receipts record observed Rust/Cargo/rustdoc 1.95.0 and
explicit target `x86_64-unknown-linux-gnu`. Each product has its own derived
execution commit; the companion identifies both that commit and the starting
source. Do not attribute refreshed receipt bytes to the historical Windows
execution or infer one common execution commit for all four products.
The collector binds the observed compiler and rustdoc paths to execution and
disables inherited compiler wrappers before running each proof class.

| Product | Proven / observed direct floors | Executed classes | Selection evidence |
| --- | ---: | --- | --- |
| cargo-allow | 16 / 16 | check, test, single allow-core archive sample | [companion](receipts/direct-floor-proof-cargo-allow-v1.selection.md) |
| shared | 6 / 6 | check only, advisory | [companion](receipts/direct-floor-proof-shared-v1.selection.md) |
| cargo-intent | 7 / 7 | check only, advisory | [companion](receipts/direct-floor-proof-cargo-intent-v1.selection.md) |
| cargo-proof | 7 / 7 | check only, advisory | [companion](receipts/direct-floor-proof-cargo-proof-v1.selection.md) |

The cargo-allow check, test, and single-package archive classes completed
successfully. The companion records how `allow-files/changie` enables
`yaml-rust2` 0.13.0 and how the Unix cache selects `rustix` 1.1.7 through
`allow-rust/default -> allow-rust/syntax -> allow-rust/dep:rustix`.
On Unix, `allow-core` also uses `rustix` directly for nonblocking reads of
source files and policies. Both paths select the same package version.
The Linux receipts list the Windows-only `winapi-util` declarations under
limitations. Verifying that floor requires a separate Windows run.
Advisory outcomes remain visible in their own rows and
do not become cargo-allow release gates.

Five original-workspace topology tests passed before projection. Their
current-lock evidence is separate from the floor commands. The projected
test run records those five exclusions and the five existing retained-output
bootstrap exclusions; ordinary CI continues to run the original assertions.
The generated receipts are then graded without bootstrap exclusions.

The eight JSON/Markdown receipt artifacts are exact generated LF outputs.
No identity fields, dependency floors, or dispositions were hand-edited.
Prior retained runs remain historical in Git; they are not the source of
the refreshed copies.

These are bounded historical executions, not proof for arbitrary later source
trees or release qualification. Protocol controls and activation
evidence are tracked in [#4228](https://github.com/EffortlessMetrics/cargo-allow/issues/4228)
and [#4230](https://github.com/EffortlessMetrics/cargo-allow/issues/4230).

## Execution provenance in the receipt (#4214/#4225)

The receipt schema carries one additive, optional `execution_provenance`
section. A producer run records, verbatim: the collector command and its
invocation working directory; the executed source commit and tree (the derived
floor subject); a `selected_source_digest`; the projection's scope and
exclusions; the observed compiler identity and build profile; and reserved
executable-identity fields (`executable_path`, `executable_digest`, currently
`null`) named for
[#4225](https://github.com/EffortlessMetrics/cargo-allow/issues/4225)'s
executable-provenance fill.

The `selected_source_digest` is the non-circular source-currentness key: bare
sha256 over every Rust source under `crates/`, CR-stripped and framed as
`path\0content\0` in sorted path order — the exact stream
`crates/cargo-allow/src/minimum_version_selection.rs::selected_source_digest`
derives for the drift observation. Excluded, each explicitly: `target/` build
outputs; `docs/`, `policy/`, `.changes/`, and `.allow/` governance, retained
receipts, and change notes — committing the receipt itself never
self-invalidates the proof; the manifests and `Cargo.lock`, already bound by
`manifest_set_digest` and `lock_digest`; and `fixtures/` plus
`tests/fixtures/`, scan fixtures outside the certified closure build.
Uncommitted working-tree Rust sources move the digest exactly like committed
ones, matching the producer's clean-source admission.

### Reading the source check

Run `cargo run -p cargo-allow --locked -- min-version-drift check --format human`.
Read each product’s verdict and reason. Only a non-current
`cargo-allow` row blocks the check. The other three products are advisory.
An unreadable file or invalid JSON stops the command before it can grade
the evidence, even for an advisory product.

To inspect one file, run this from the repository root. You can replace
the path with a downloaded receipt before copying it into the checkout.

```sh
cargo run -p cargo-allow --locked -- min-version-drift evaluate \
  --product cargo-allow \
  --receipt docs/ci/receipts/direct-floor-proof-cargo-allow-v1.json \
  --format human
```

`evaluate` reads only the file you name. Without `--receipt` or if the
file is missing, the verdict is `unproven`. A relative receipt path starts
in the current directory, even when `--root` selects a different source
checkout. Use `check` to read all four receipts under that root.

Once the MSRV, manifests, lockfile and recorded package roots match,
the drift guard compares the source evidence.

| Source evidence | Verdict and next step |
| --- | --- |
| Missing receipt provenance | `unproven`. Older receipts still decode for historical use. [Regenerate](#local-environment-limitation-and-runner-based-regeneration) to check the live tree. |
| Missing live digest | `unproven`. The CLI computes this value. Library callers should derive it from the same checkout as the manifest and lock inputs. |
| Invalid source identity, malformed digest or unpaired executable details | `incomplete`. Inspect the named field and collect fresh evidence. |
| Different valid source digests | `stale`. Restore the exact sources or regenerate on the new commit. A Rust-only change can cause this. |
| Matching valid source digests | The guard continues checking toolchain, target, coverage and row results. All checks must pass for `current`. |

The commit and tree must both be full Git object IDs in the same format
(40 or 64 lowercase hexadecimal digits). A branch name, abbreviated ID
or all-zero placeholder cannot identify the build. Each receipt must
also describe its source scope and exclusions with at least one nonblank
entry in each list. Blank entries make the evidence incomplete.

The guard checks these fields offline. It does not need the temporary
Git objects in your checkout and cannot verify their contents from the
IDs alone. Use the collector and its original run to verify what ran.

### Which commit does the build use?

The selected source and the temporary build have different commit IDs.
The original-workspace preflight receives the selected source commit in
`CARGO_ALLOW_BUILD_COMMIT`. After projection, the collector exports the
derived commit to `cargo check`, `cargo test` and `cargo package`. That ID must
match **Executed floor commit** in the companion and
`execution_provenance.source_commit` in the JSON receipt. The compiler and
profile are also available to the build through `CARGO_ALLOW_RUSTC_IDENTITY`
and `CARGO_ALLOW_BUILD_PROFILE`.

A package-only run keeps the `release` profile label for compatibility.
Its `--no-verify` archive sample cannot establish that a binary was built.

The collector compares the commit and tree with the identity file before
the first floor command and after each command. A mismatch stops the run
before writing a new receipt. Rerun on a fresh checkout and use a fresh output
path. A previous file at the requested path can outlive a failed local run.

Older collector revisions could pass the original commit to the floor build
even when the receipt named the derived commit
([#4214](https://github.com/EffortlessMetrics/cargo-allow/issues/4214)).
The four retained receipts include provenance, but their presence alone
cannot establish the build environment of a past run. Regenerate after
changes to Rust sources, manifests or lock inputs.
