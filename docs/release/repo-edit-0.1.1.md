# Prepare effortless-repo-edit 0.1.1

The published 0.1.0 writer lacks the checked replacement and fresh backup
APIs that cargo-allow 0.2 uses. A workspace build can hide this problem
because Cargo uses the local path dependency. A registry installation must
resolve the same APIs from the packaged dependency.

Only the writer needs a new release. Keep the original twelve-package
namespace record and the public pilot unchanged.

| Dependency | Exact requirement | Source for local installation tests |
| --- | --- | --- |
| `effortless-repo-protocol` | `=0.1.0` | Published archive with retained checksum |
| `effortless-repo-snapshot` | `=0.1.0` | Published archive with retained checksum |
| `effortless-repo-edit` | `=0.1.1` | Clean checkout until separately published and verified |

## Check the writer

Use a clean Git checkout of the reviewed commit with Rust 1.95. Run these
commands at the workspace root. They do not upload anything.

```sh
git status --short
git rev-parse HEAD 'HEAD^{tree}'
cargo +1.95.0 test --locked -p effortless-repo-edit
cargo +1.95.0 package --locked -p effortless-repo-edit --target-dir target
cargo +1.95.0 test --locked --manifest-path target/package/effortless-repo-edit-0.1.1/Cargo.toml
sha256sum target/package/effortless-repo-edit-0.1.1.crate
```

Retain the commit, tree, toolchain, archive checksum and test results.
The example in the crate docs exercises a stale preimage and a successful
replacement. The package tests also cover recovery data and lock handling.
On Windows, use `Get-FileHash -Algorithm SHA256` for the archive.

## Check the downstream installation

Run the isolated install harness in a disposable checkout with network
access for fetching dependencies. It uses a temporary install root and
performs the install offline from a local registry.

```sh
bash scripts/exact-candidate-package-set.sh
python3 scripts/release-topology-publisher.py --mode cargo-allow --registry-preflight \
  --receipt target/cargo-allow/shared-preflight.json
```

The harness builds the ten product crates and the pending writer together.
It checks the two published archives against the SHA-256 pins in
[`policy/product-package-topology-v2.toml`](../../policy/product-package-topology-v2.toml)
and checks each packaged lock against the exact archives. Rebuilding the
published dependencies from this checkout would change their checksums.
With `CARGO_NET_OFFLINE=true`, the archive reader needs the pinned files
in Cargo's registry cache.

Before publication the second command must stop on the missing writer.
Its receipt carries `registry_preflight_only: true` and `publish: false`.
Look in `shared_registry_preflight` for the three results. The product
`rows` array stays empty because this check makes no product upload.
If the registry can see the version but its checksum has yet to be
reconciled, the state is `evidence_unavailable`. Neither result allows
the cargo-allow upload. Keep the receipt and investigate any other failure.

## Publication boundary

Publication requires separate authorization for the reviewed writer version,
commit and archive. No cargo-allow tag or namespace rerun is needed to
prepare it. Check for an existing version before any upload. If a prior
attempt had an uncertain outcome, inspect crates.io before deciding whether
another attempt is appropriate. A different checksum requires investigation.

After publication, independently confirm the exact name, version, unyanked
status, archive SHA-256 and equality with the reviewed bytes. Retain that
evidence. In a follow-up PR, mark only the writer row `Published`, record
the verified `expected_registry_checksum` and update the pending-state test
fixtures. Never use a trial digest as a registry pin. Regenerate the candidate
and repeat the checks above. The final installation must use three public
dependencies, with only the ten cargo-allow crates built from the reviewed
checkout. Require all three preflight rows to be `already_published_exact`
and every packaged dependency lock to match before proceeding to the
[cargo-allow release](README.md).
