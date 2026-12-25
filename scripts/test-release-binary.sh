#!/usr/bin/env bash
# Fixture contract tests for the Linux release binary scripts (#2464).
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"
work="$(mktemp -d "${TMPDIR:-/tmp}/cargo-allow-release-test.XXXXXX")"
contract_path="${RECEIPT_PATH:-${ROOT}/target/release-binary-contract/release-binary-test.receipt.json}"
mkdir -p "$(dirname "${contract_path}")"
receipt_path="${work}/initial-install.receipt.json"
package_fixture_paths=()
cleanup() {
  rm -rf "${work:-}"
  for path in "${package_fixture_paths[@]}"; do
    rm -f "${path}"
  done
}
trap cleanup EXIT

unset EXECUTION_WITNESS CHANGE_INPUT
fixture_bin="${work}/fixture-cargo-allow"
cat >"${fixture_bin}" <<'EOF'
#!/usr/bin/env bash
if [[ -n "${EXECUTION_WITNESS:-}" ]]; then
  [[ -z "${GIT_DIR:-}${GIT_WORK_TREE:-}" ]] || exit 91
  printf '%s\n' "$1" >>"${EXECUTION_WITNESS}"
fi
if [[ -n "${CHANGE_INPUT:-}" && "$1" == doctor ]]; then printf 'changed\n' >>"${CHANGE_INPUT}"; fi
case "${1:-}" in
  --version) printf 'cargo-allow 9.9.9\n' ;;
  doctor|audit|--help) ;;
  init) mkdir -p policy; printf '# fixture\n' > policy/allow.toml ;;
  check) ;;
  *) printf 'unsupported fixture command\n' >&2; exit 2 ;;
esac
EOF
chmod 0755 "${fixture_bin}"

output="${work}/assets"
CARGO_ALLOW_BIN="${fixture_bin}" VERSION=9.9.9 RELEASE_TAG=v9.9.9 \
  RELEASE_COMMIT=fixture-commit RELEASE_TREE=fixture-tree \
  bash scripts/package-release-binary.sh --output-dir "${output}" >/dev/null
archive="${output}/cargo-allow-v9.9.9-x86_64-unknown-linux-gnu.tar.gz"
for mask in 022 077; do
  reproducible_output="${work}/umask-${mask}"
  (
    umask "${mask}"
    CARGO_ALLOW_BIN="${fixture_bin}" VERSION=9.9.9 RELEASE_TAG=v9.9.9 \
      RELEASE_COMMIT=fixture-commit RELEASE_TREE=fixture-tree \
      bash scripts/package-release-binary.sh --output-dir "${reproducible_output}" >/dev/null
  )
done
umask_archive_022="${work}/umask-022/$(basename "${archive}")"
umask_archive_077="${work}/umask-077/$(basename "${archive}")"
[[ "$(sha256sum "${umask_archive_022}" | awk '{print $1}')" == \
   "$(sha256sum "${umask_archive_077}" | awk '{print $1}')" ]] \
  || { printf 'archive changed with umask\n' >&2; exit 1; }
bash scripts/verify-release-binary.sh --version 9.9.9 "${archive}" >/dev/null
RELEASE_TAG=v9.9.9 RELEASE_COMMIT=fixture-commit RELEASE_TREE=fixture-tree \
  bash scripts/verify-release-binary.sh --version 9.9.9 --receipt "${receipt_path}" "${archive}" >/dev/null

manifest_output="${work}/release-manifest-v2.json"
expect_failure() {
  if "$@" >/dev/null 2>&1; then
    printf 'expected failure did not occur: %s\n' "$*" >&2
    exit 1
  fi
}

# A wrong executable digest used to be detected only *after* --version.
# Check a positive witness first to rule out a broken test fixture.
witness="${work}/executed"
GIT_DIR="${work}/foreign.git" GIT_WORK_TREE="${work}/foreign" EXECUTION_WITNESS="${witness}" \
  bash scripts/verify-release-binary.sh --version 9.9.9 "${archive}" >/dev/null
[[ ! -e "${work}/foreign.git" && ! -e "${work}/foreign" ]]
[[ "$(cat "${witness}")" == $'--version\ndoctor\naudit\ninit\ncheck\n--help' ]]
rm "${witness}"
reject_before_execution() {
  expect_failure env EXECUTION_WITNESS="${witness}" bash scripts/verify-release-binary.sh --version 9.9.9 "$@"
  [[ ! -e "${witness}" ]] || { printf 'unverified binary was run\n' >&2; exit 1; }
}

mkdir "${work}/invalid"
invalid="${work}/invalid/${archive##*/}"
cp "${archive}" "${archive}.sha256" "${archive}.executable.sha256" "${work}/invalid/"
printf '%064d  cargo-allow\n' 0 >"${invalid}.executable.sha256"
reject_before_execution "${invalid}"
cat "${archive}.executable.sha256" "${archive}.executable.sha256" >"${invalid}.executable.sha256"
reject_before_execution "${invalid}"
sed 's/cargo-allow$/cargo-other/' "${archive}.executable.sha256" >"${invalid}.executable.sha256"
reject_before_execution "${invalid}"
cp "${archive}.executable.sha256" "${invalid}.executable.sha256"
printf 'trailing\n' >>"${invalid}.sha256"
reject_before_execution "${invalid}"
cp "${archive}.sha256" "${invalid}.sha256"
for input in "${invalid}" "${invalid}.sha256" "${invalid}.executable.sha256"; do
  reject_before_execution --receipt "${input}" "${invalid}"
  reject_before_execution --receipt "${work}/invalid/missing/../${input##*/}" "${invalid}"
  [[ ! -e "${work}/invalid/missing" ]]
  cmp "${input}" "${output}/${input##*/}"
done
ln -s "${archive}.sha256" "${work}/linked-receipt"
reject_before_execution --receipt "${work}/linked-receipt" "${invalid}"
ln "${invalid}.sha256" "${work}/hardlinked-receipt"
reject_before_execution --receipt "${work}/hardlinked-receipt" "${invalid}"
rm "${work}/hardlinked-receipt"
mv "${invalid}.sha256" "${invalid}.original"
ln -s "${invalid}.original" "${invalid}.sha256"
reject_before_execution "${invalid}"
rm "${invalid}.sha256"
mv "${invalid}.original" "${invalid}.sha256"

for defect in symlink hardlink fifo nonexecutable; do
  python3 -I - "${archive}" "${invalid}" "${defect}" <<'PY'
import sys
import tarfile

source, destination, defect = sys.argv[1:]
with tarfile.open(source, "r:gz") as src, tarfile.open(destination, "w:gz") as dst:
    for member in src:
        data = src.extractfile(member) if member.isfile() else None
        if member.name.endswith("/README.md") and defect != "nonexecutable":
            member.type = {"symlink": tarfile.SYMTYPE, "hardlink": tarfile.LNKTYPE,
                           "fifo": tarfile.FIFOTYPE}[defect]
            if defect == "symlink":
                member.linkname = "LICENSE-MIT"
            elif defect == "hardlink":
                member.linkname = member.name.replace("README.md", "LICENSE-MIT")
            member.size, data = 0, None
        if member.name.endswith("/cargo-allow") and defect == "nonexecutable":
            member.mode = 0o644
        dst.addfile(member, data)
PY
  printf '%s  %s\n' "$(sha256sum <"${invalid}" | awk '{print $1}')" "${invalid##*/}" >"${invalid}.sha256"
  reject_before_execution "${invalid}"
done

# Even an otherwise valid archive must not produce a passing receipt if its
# inputs change during the clean-install commands.
cp "${archive}" "${archive}.sha256" "${work}/invalid/"
expect_failure env CHANGE_INPUT="${invalid}" bash scripts/verify-release-binary.sh \
  --version 9.9.9 --receipt "${work}/changed.json" "${invalid}"
[[ ! -e "${work}/changed.json" ]]
mkdir "${work}/linked-output"
ln -s "${fixture_bin}" "${work}/linked-output/${archive##*/}"
expect_failure env CARGO_ALLOW_BIN="${fixture_bin}" bash scripts/package-release-binary.sh \
  --version 9.9.9 --output-dir "${work}/linked-output"
cp "${fixture_bin}" "${work}/linked-output/release-binary.receipt.json"
rm "${work}/linked-output/${archive##*/}"
expect_failure env CARGO_ALLOW_BIN="${work}/linked-output/release-binary.receipt.json" \
  bash scripts/package-release-binary.sh --version 9.9.9 --output-dir "${work}/linked-output"
cmp "${fixture_bin}" "${work}/linked-output/release-binary.receipt.json"
printf 'ok archive and executable checks precede execution and protect inputs\n'

# Candidate archives keep the envelope, require installed bytes and carry
# instructions that do not request a nonexistent release attestation.
mkdir -p "${work}/no-cargo"
cat >"${work}/no-cargo/cargo" <<EOF
#!/usr/bin/env bash
touch "${work}/unexpected-cargo-call"
exit 97
EOF
chmod 0755 "${work}/no-cargo/cargo"
for attempt in 1 2; do
  PATH="${work}/no-cargo:${PATH}" CARGO_ALLOW_BIN="${fixture_bin}" VERSION=9.9.9 RELEASE_TAG='' \
    bash scripts/package-release-binary.sh --candidate --output-dir "${work}/candidate-${attempt}" >/dev/null
done
candidate_archive="${work}/candidate-1/$(basename "${archive}")"
cmp "${candidate_archive}" "${work}/candidate-2/$(basename "${archive}")"
[[ ! -e "${work}/unexpected-cargo-call" ]] || { printf 'candidate invoked Cargo\n' >&2; exit 1; }
bash scripts/verify-release-binary.sh --version 9.9.9 "${candidate_archive}" >/dev/null
python3 - "${candidate_archive}" "${archive}" <<'PY'
import sys
import tarfile

for path, candidate in zip(sys.argv[1:], (True, False)):
    with tarfile.open(path, "r:gz") as bundle:
        assert len(bundle.getmembers()) == 6
        docs = "\n".join(
            bundle.extractfile(member).read().decode("utf-8")
            for member in bundle.getmembers() if member.name.endswith(("/README.md", "/VERIFICATION.md"))
        )
    assert ("unpublished source candidate" in docs) is candidate
    assert ("gh attestation verify" in docs) is not candidate
PY
expect_failure env CARGO_ALLOW_BIN="${fixture_bin}" RELEASE_TAG=v9.9.9 \
  bash scripts/package-release-binary.sh --candidate --version 9.9.9 --output-dir "${work}/tagged-candidate"
expect_failure env PATH="${work}/no-cargo:${PATH}" CARGO_ALLOW_BIN= RELEASE_TAG= \
  bash scripts/package-release-binary.sh --candidate --version 9.9.9 --output-dir "${work}/missing-installed"
[[ ! -e "${work}/unexpected-cargo-call" ]] || { printf 'missing candidate invoked Cargo\n' >&2; exit 1; }

# A failed crate reader must stop both callers before Cargo runs. A
# process substitution routed through mapfile used to hide the failure.
selection="${work}/selection"
fixture="docs/dogfood/fixtures/release/candidate-crate-set.toml"
mkdir -p "${selection}/scripts" "${selection}/policy" "${selection}/$(dirname "${fixture}")"
cp Cargo.toml "${selection}/"
cp policy/product-package-topology-v2.toml "${selection}/policy/"
cp scripts/{check-crate-docs.sh,package-candidate-smoke.sh} \
  scripts/{exact_candidate_package_identity.py,release-topology-publisher.py} "${selection}/scripts/"
printf 'crates = [\n' >"${selection}/${fixture}"
for script in check-crate-docs.sh package-candidate-smoke.sh; do
  if PATH="${work}/no-cargo:${PATH}" GIT_DIR="$(git rev-parse --absolute-git-dir)" \
    PACKAGE_DIR="${selection}/target/stage-a" CRATE_DOCS_RECEIPT="${selection}/target/docs.json" \
    bash "${selection}/scripts/${script}" >"${work}/selection.log" 2>&1; then
    printf '%s accepted malformed crate selection\n' "${script}" >&2
    exit 1
  fi
  grep -Fq 'candidate-crate-set.toml:' "${work}/selection.log"
  [[ ! -e "${work}/unexpected-cargo-call" && ! -e "${selection}/target" ]]
done

# The valid fixture must exercise every package even when one build fails.
cp "${fixture}" "${selection}/${fixture}"
cat >"${selection}/cargo" <<'EOF'
#!/usr/bin/env bash
[[ "$*" == "doc --no-deps --locked -p $5" ]] || exit 90
[[ "$RUSTDOCFLAGS" == "-D warnings" && -z "${CARGO_ENCODED_RUSTDOCFLAGS:-}" ]] || exit 90
if [[ "$5" == allow-core ]]; then echo 'fixture rustdoc error' >&2; exit 101; fi
EOF
chmod 0755 "${selection}/cargo"
if PATH="${selection}:${PATH}" GIT_DIR="$(git rev-parse --absolute-git-dir)" \
  CRATE_DOCS_RECEIPT="${selection}/docs.json" CARGO_ENCODED_RUSTDOCFLAGS="-Awarnings" \
  bash "${selection}/scripts/check-crate-docs.sh" >"${work}/docs.log" 2>&1; then
  printf 'check-crate-docs accepted a failed cargo doc\n' >&2
  exit 1
fi
grep -Fq 'fixture rustdoc error' "${work}/docs.log"
python3 - "${selection}/docs.json" "${fixture}" <<'PYTEST'
import json, sys, tomllib
from pathlib import Path

receipt = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
names = tomllib.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))["crates"]
assert receipt["result"] == "doc_warnings" and receipt["doc_warnings_count"] == 1
assert receipt["rows"] == [
    {"name": name, "result": "doc_warnings" if name == "allow-core" else "warning_clean"}
    for name in names
]
PYTEST

python3 scripts/test-release-topology-publisher.py
python3 scripts/test-release-topology-publisher.py --manifest-handoff
python3 scripts/test-final-package-docs.py
bash scripts/check-crate-docs.sh

topology_receipt="${work}/topology-publish.receipt.json"
python3 - "${topology_receipt}" "${ROOT}/docs/dogfood/fixtures/release/candidate-crate-set.toml" "${ROOT}/scripts/release-topology-publisher.py" <<'PY'
import json
import importlib.util
import sys
import tomllib

spec = importlib.util.spec_from_file_location("release_topology_publisher", sys.argv[3])
if spec is None or spec.loader is None:
    raise SystemExit("could not load release topology publisher")
publisher = importlib.util.module_from_spec(spec)
spec.loader.exec_module(publisher)

rows = []
with open(sys.argv[2], "rb") as source:
    candidate = tomllib.load(source)["crates"]
cargo_rows = [name for name in candidate if not name.startswith("effortless-")]
for order, name in enumerate(cargo_rows, 1):
    rows.append({
        "logical_id": name,
        "name": name,
        "version": "9.9.9",
        "release_order": order,
        "local_checksum": publisher.receipt_checksum("a" * 64, field="fixture local checksum"),
        "registry_checksum": None,
    })
json.dump({
    "schema_id": "cargo-allow.topology-publish-receipt.v1",
    "schema_version": 1,
    "mode": "cargo-allow",
    "publish": False,
    "authorization": "fixture-rehearsal",
    "topology_id": "fixture-topology",
    "topology_sha256": "b" * 64,
    "cargo_lock_sha256": "c" * 64,
    "commit": "fixture-commit",
    "tree": "fixture-tree",
    "rows": rows,
    "complete": True,
    "incident_state": "none",
    "first_irreversible_row": None,
}, open(sys.argv[1], "w", encoding="utf-8"), indent=2)
PY
VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow TAG=v9.9.9 \
  COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  PLATFORMS=linux WORKFLOW_RUN_ID=123 RUST_TOOLCHAIN=stable RUNNER=ubuntu-latest \
  BINARY_PACKAGE_RECEIPT="${output}/release-binary.receipt.json" \
  BINARY_INSTALL_RECEIPT="${receipt_path}" TOPOLOGY_RECEIPT="${topology_receipt}" OUTPUT="${manifest_output}" \
  bash scripts/generate-release-manifest.sh >/dev/null
python3 - "${manifest_output}" "${ROOT}/docs/dogfood/fixtures/release/candidate-crate-set.toml" <<'PY'
import json
import sys
import tomllib

manifest = json.loads(open(sys.argv[1], encoding="utf-8").read())
with open(sys.argv[2], "rb") as source:
    candidate = tomllib.load(source)["crates"]
assert manifest["payload"]["schema_id"] == "cargo-allow.release-manifest.v2"
assert manifest["payload"]["authentication"] == "crates_io_api_token"
rows = manifest["payload"]["package_rows"]
cargo_candidate = [name for name in candidate if not name.startswith("effortless-")]
assert [row["logical_id"] for row in rows] == cargo_candidate
assert [row["package_version"] for row in rows] == ["9.9.9" for name in cargo_candidate]
assert manifest["instrument_diagnostics"]
PY

published_receipt="${work}/published-topology.receipt.json"
cp "${topology_receipt}" "${published_receipt}"
python3 - "${published_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
receipt["publish"] = True
receipt["authorization"] = "sha256:" + "e" * 64
receipt["complete"] = True
receipt["incident_state"] = "none"
receipt["first_irreversible_row"] = receipt["rows"][0]["release_order"]
for row in receipt["rows"]:
    row["state"] = "published_verified"
    if not row["local_checksum"].startswith("sha256:"):
        row["local_checksum"] = "sha256:" + row["local_checksum"]
    row["registry_checksum"] = row["local_checksum"]
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow TAG=v9.9.9 \
  COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  TOPOLOGY_RECEIPT="${published_receipt}" OUTPUT="${work}/published-manifest.json" \
  bash scripts/generate-release-manifest.sh >/dev/null
python3 - "${work}/published-manifest.json" <<'PY'
import json
import sys

manifest = json.loads(open(sys.argv[1], encoding="utf-8").read())
assert manifest["payload"]["publication_posture"] == "published"
PY

# The typed release-identity authority owns version grammar (#3752): a
# SemVer form the old embedded regex accepted (build metadata) must now
# fail manifest generation.
build_metadata_receipt="${work}/build-metadata-topology.receipt.json"
cp "${topology_receipt}" "${build_metadata_receipt}"
python3 - "${build_metadata_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
receipt["rows"][0]["version"] = "9.9.9+build.7"
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow TAG=v9.9.9 \
  COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  TOPOLOGY_RECEIPT="${build_metadata_receipt}" OUTPUT="${work}/build-metadata-manifest.json" \
  bash scripts/generate-release-manifest.sh
printf 'ok typed authority rejects semver build metadata in manifest rows\n'

# A verified_existing row whose registry bytes differ from the candidate's
# local package must not masquerade as exact in the manifest (#3758/#3761).
verified_existing_receipt="${work}/verified-existing-topology.receipt.json"
cp "${published_receipt}" "${verified_existing_receipt}"
python3 - "${verified_existing_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
row = receipt["rows"][0]
row["state"] = "verified_existing"
row["registry_checksum"] = "sha256:" + ("d" * 64)
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow   TAG=v9.9.9 COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95   TOPOLOGY_RECEIPT="${verified_existing_receipt}" OUTPUT="${work}/verified-existing-manifest.json"   bash scripts/generate-release-manifest.sh
printf 'ok verified_existing registry disagreement is rejected\n'

# Every manifest row must carry the selected release identity version.
version_mismatch_receipt="${work}/version-mismatch-topology.receipt.json"
cp "${published_receipt}" "${version_mismatch_receipt}"
python3 - "${version_mismatch_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
receipt["rows"][0]["version"] = "9.9.8"
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow   TAG=v9.9.9 COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95   TOPOLOGY_RECEIPT="${version_mismatch_receipt}" OUTPUT="${work}/version-mismatch-manifest.json"   bash scripts/generate-release-manifest.sh
printf 'ok manifest rows must carry the selected release identity version\n'

checksum_conflict_receipt="${work}/checksum-conflict-topology.receipt.json"
cp "${published_receipt}" "${checksum_conflict_receipt}"
python3 - "${checksum_conflict_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
receipt["rows"][0]["registry_checksum"] = "sha256:" + ("0" * 64)
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow \
  TAG=v9.9.9 COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  TOPOLOGY_RECEIPT="${checksum_conflict_receipt}" OUTPUT="${work}/checksum-conflict-manifest.json" \
  bash scripts/generate-release-manifest.sh

partial_receipt="${work}/partial-topology.receipt.json"
cp "${published_receipt}" "${partial_receipt}"
python3 - "${partial_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
receipt["complete"] = False
receipt["incident_state"] = "partial"
receipt["first_irreversible_row"] = receipt["rows"][0]["release_order"]
receipt["rows"][0]["state"] = "uploaded_waiting_for_registry"
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow \
  TAG=v9.9.9 COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  TOPOLOGY_RECEIPT="${partial_receipt}" OUTPUT="${work}/partial-manifest.json" \
  bash scripts/generate-release-manifest.sh

bad_identity_receipt="${work}/bad-identity.receipt.json"
cp "${topology_receipt}" "${bad_identity_receipt}"
python3 - "${bad_identity_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
receipt["commit"] = "other-commit"
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow \
  TAG=v9.9.9 COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  BINARY_PACKAGE_RECEIPT="${output}/release-binary.receipt.json" \
  BINARY_INSTALL_RECEIPT="${receipt_path}" TOPOLOGY_RECEIPT="${bad_identity_receipt}" \
  OUTPUT="${work}/identity-conflict-manifest.json" \
  bash scripts/generate-release-manifest.sh

bad_publish_receipt="${work}/bad-publish.receipt.json"
cp "${topology_receipt}" "${bad_publish_receipt}"
python3 - "${bad_publish_receipt}" <<'PY'
import json
import pathlib
import sys

path = pathlib.Path(sys.argv[1])
receipt = json.loads(path.read_text(encoding="utf-8"))
receipt["publish"] = "false"
path.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
PY
expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow \
  TAG=v9.9.9 COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  TOPOLOGY_RECEIPT="${bad_publish_receipt}" OUTPUT="${work}/bad-publish-manifest.json" \
  bash scripts/generate-release-manifest.sh

# Keep the original install observation intact when modeling later proof.
receipt_path="${work}/attested-install.receipt.json"
ATTESTATION_VERIFIED=true RELEASE_TAG=v9.9.9 RELEASE_COMMIT=fixture-commit \
  RELEASE_TREE=fixture-tree \
  bash scripts/verify-release-binary.sh --version 9.9.9 --receipt "${receipt_path}" "${archive}" >/dev/null
VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow TAG=v9.9.9 \
  COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  PLATFORMS=linux WORKFLOW_RUN_ID=123 RUST_TOOLCHAIN=stable RUNNER=ubuntu-latest \
  BINARY_PACKAGE_RECEIPT="${output}/release-binary.receipt.json" \
  BINARY_INSTALL_RECEIPT="${receipt_path}" TOPOLOGY_RECEIPT="${topology_receipt}" OUTPUT="${work}/complete-manifest.json" REQUIRED_RESULT=incomplete_pre_publication \
  bash scripts/generate-release-manifest.sh >/dev/null
python3 - "${work}/complete-manifest.json" "${ROOT}/docs/dogfood/fixtures/release/candidate-crate-set.toml" <<'PY'
import json
import sys
import tomllib

manifest = json.loads(open(sys.argv[1], encoding="utf-8").read())
with open(sys.argv[2], "rb") as source:
    candidate = [
        name
        for name in tomllib.load(source)["crates"]
        if not name.startswith("effortless-")
    ]
assert manifest["payload"]["publication_posture"] == "unpublished"
assert len(manifest["payload"]["package_rows"]) == len(candidate)
PY

# The typed envelope records the authorization provenance reference (#3790):
# the compiled gate digest itself stays in the publication receipts, where
# the workflow verifies its agreement with the authorize gate; the governed
# release-manifest-v2 schema allows no digest key on the envelope.
AUTHORIZATION_DIGEST="sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee" \
VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow TAG=v9.9.9 \
  COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  PLATFORMS=linux WORKFLOW_RUN_ID=123 RUST_TOOLCHAIN=stable RUNNER=ubuntu-latest \
  BINARY_PACKAGE_RECEIPT="${output}/release-binary.receipt.json" \
  BINARY_INSTALL_RECEIPT="${receipt_path}" TOPOLOGY_RECEIPT="${published_receipt}" OUTPUT="${work}/authorized-manifest.json" REQUIRED_RESULT=complete \
  bash scripts/generate-release-manifest.sh >/dev/null
python3 - "${work}/authorized-manifest.json" <<'PY'
import json
import sys

manifest = json.loads(open(sys.argv[1], encoding="utf-8").read())
assert manifest["authorization_reference"] == "workflow/123/crates-io", manifest.get("authorization_reference")
assert "authorization_digest" not in manifest, "the governed schema allows no envelope digest key"
PY
python3 - "${work}/complete-manifest.json" <<'PY'
import json
import sys

manifest = json.loads(open(sys.argv[1], encoding="utf-8").read())
assert "authorization_reference" not in manifest, "a snapshot cannot imply an authorized upload"
assert "authorization_digest" not in manifest, "historical manifests must not gain digest keys"
PY
printf 'ok typed manifest records the authorization provenance reference\n'

manifest_checksum="${work}/complete-manifest.sha256"
sha256sum "${work}/complete-manifest.json" | awk '{print $1 "  complete-manifest.json"}' >"${manifest_checksum}"
(
  cd "${work}"
  sha256sum -c "$(basename "${manifest_checksum}")" >/dev/null
)

expect_failure env VERSION=9.9.9 REPOSITORY=EffortlessMetrics/cargo-allow \
  TAG=v9.9.9 COMMIT=fixture-commit TREE=fixture-tree AUTH_SOURCE=crates_io_api_token MSRV=1.95 \
  BINARY_PACKAGE_RECEIPT="${output}/release-binary.receipt.json" \
  OUTPUT="${work}/missing-install-manifest.json" \
  bash scripts/generate-release-manifest.sh

cp "${archive}.sha256" "${work}/missing.sha256"
rm "${archive}.sha256"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${archive}"
mv "${work}/missing.sha256" "${archive}.sha256"
cp "${archive}.executable.sha256" "${work}/missing-executable.sha256"
rm "${archive}.executable.sha256"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${archive}"
mv "${work}/missing-executable.sha256" "${archive}.executable.sha256"

# #3787: the exact projected release identity is a required input; the
# version is never derived from the archive filename.
expect_failure bash scripts/verify-release-binary.sh "${archive}"

expect_failure bash scripts/verify-release-binary.sh --version 8.8.8 "${archive}"

# A non-canonical archive name fails even when the derived name would
# strip to the expected version.
misnamed_archive="${work}/cargo-allow-vv9.9.9-x86_64-unknown-linux-gnu.tar.gz"
cp "${archive}" "${misnamed_archive}"
cp "${archive}.sha256" "${misnamed_archive}.sha256"
printf '%s  %s\n' "$(sha256sum "${misnamed_archive}" | awk '{print $1}')" "$(basename "${misnamed_archive}")" >"${misnamed_archive}.sha256.new"
mv "${misnamed_archive}.sha256.new" "${misnamed_archive}.sha256"
cp "${archive}.executable.sha256" "${misnamed_archive}.executable.sha256"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${misnamed_archive}"

# The tampered fixture keeps the canonical archive name in its own
# directory so the failure is the archive digest mismatch, not the name.
mkdir -p "${work}/tampered"
tampered_archive="${work}/tampered/cargo-allow-v9.9.9-x86_64-unknown-linux-gnu.tar.gz"
cp "${archive}" "${tampered_archive}"
printf '%s  %s\n' "$(sha256sum "${archive}" | awk '{print $1}')" "$(basename "${tampered_archive}")" >"${tampered_archive}.sha256"
cp "${archive}.executable.sha256" "${tampered_archive}.executable.sha256"
printf 'tampered\n' >>"${tampered_archive}"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${tampered_archive}"

# The wrong-sidecar fixture keeps the canonical archive name and writes a
# sidecar naming a different canonical archive, so the failure is the
# sidecar-name reconciliation, not the archive name.
mkdir -p "${work}/wrong-sidecar"
wrong_sidecar_archive="${work}/wrong-sidecar/cargo-allow-v9.9.9-x86_64-unknown-linux-gnu.tar.gz"
cp "${archive}" "${wrong_sidecar_archive}"
printf '%s  %s\n' "$(sha256sum "${wrong_sidecar_archive}" | awk '{print $1}')" "cargo-allow-v8.8.8-x86_64-unknown-linux-gnu.tar.gz" >"${wrong_sidecar_archive}.sha256"
cp "${archive}.executable.sha256" "${wrong_sidecar_archive}.executable.sha256"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${wrong_sidecar_archive}"

mkdir -p "${work}/extra"
extra_archive="${work}/extra/cargo-allow-v9.9.9-x86_64-unknown-linux-gnu.tar.gz"
python3 - "${archive}" "${extra_archive}" <<'PY'
import io
import sys
import tarfile

source, destination = sys.argv[1:]
with tarfile.open(source, "r:gz") as source_tar, tarfile.open(destination, "w:gz") as destination_tar:
    for member in source_tar.getmembers():
        data = source_tar.extractfile(member).read() if member.isfile() else None
        destination_tar.addfile(member, io.BytesIO(data) if data is not None else None)
    extra = tarfile.TarInfo("cargo-allow-v9.9.9-x86_64-unknown-linux-gnu/unexpected.txt")
    extra.size = 0
    destination_tar.addfile(extra)
PY
printf '%s  %s\n' "$(sha256sum "${extra_archive}" | awk '{print $1}')" "$(basename "${extra_archive}")" >"${extra_archive}.sha256"
cp "${archive}.executable.sha256" "${extra_archive}.executable.sha256"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${extra_archive}"

mkdir -p "${work}/duplicate"
duplicate_archive="${work}/duplicate/cargo-allow-v9.9.9-x86_64-unknown-linux-gnu.tar.gz"
python3 - "${archive}" "${duplicate_archive}" <<'PY'
import io
import sys
import tarfile

source, destination = sys.argv[1:]
with tarfile.open(source, "r:gz") as source_tar, tarfile.open(destination, "w:gz") as destination_tar:
    for member in source_tar.getmembers():
        data = source_tar.extractfile(member).read() if member.isfile() else None
        destination_tar.addfile(member, io.BytesIO(data) if data is not None else None)
    duplicate = tarfile.TarInfo("cargo-allow-v9.9.9-x86_64-unknown-linux-gnu/README.md")
    duplicate.size = 0
    destination_tar.addfile(duplicate)
PY
printf '%s  %s\n' "$(sha256sum "${duplicate_archive}" | awk '{print $1}')" "$(basename "${duplicate_archive}")" >"${duplicate_archive}.sha256"
cp "${archive}.executable.sha256" "${duplicate_archive}.executable.sha256"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${duplicate_archive}"

mkdir -p "${work}/unsafe"
unsafe_archive="${work}/unsafe/cargo-allow-v9.9.9-x86_64-unknown-linux-gnu.tar.gz"
python3 - "${archive}" "${unsafe_archive}" <<'PY'
import io
import sys
import tarfile

source, destination = sys.argv[1:]
with tarfile.open(source, "r:gz") as source_tar, tarfile.open(destination, "w:gz") as destination_tar:
    for member in source_tar.getmembers():
        data = source_tar.extractfile(member).read() if member.isfile() else None
        destination_tar.addfile(member, io.BytesIO(data) if data is not None else None)
    escape = tarfile.TarInfo("cargo-allow-v9.9.9-x86_64-unknown-linux-gnu/../escape")
    escape.size = 0
    destination_tar.addfile(escape)
PY
printf '%s  %s\n' "$(sha256sum "${unsafe_archive}" | awk '{print $1}')" "$(basename "${unsafe_archive}")" >"${unsafe_archive}.sha256"
cp "${archive}.executable.sha256" "${unsafe_archive}.executable.sha256"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${unsafe_archive}"

bad_archive="${work}/cargo-allow-v9.9.9-x86_64-unknown-linux-gnu-bad.tar.gz"
cp "${archive}" "${bad_archive}"
expect_failure bash scripts/verify-release-binary.sh --version 9.9.9 "${bad_archive}"

python3 - "${receipt_path}" "${contract_path}" <<'PY'
import json
import pathlib
import sys
import tempfile

path = pathlib.Path(sys.argv[2])
receipt = json.loads(pathlib.Path(sys.argv[1]).read_text(encoding="utf-8"))
receipt["schema_id"] = "cargo-allow.release-binary-contract-test.v1"
receipt["negative_controls"] = [
    "candidate_rejects_release_tag",
    "candidate_requires_installed_binary_without_cargo_fallback",
    "missing_archive_checksum",
    "missing_executable_checksum",
    "executable_digest_before_first_command",
    "ambiguous_or_wrong_checksum_records",
    "receipt_or_package_path_alias",
    "linked_checksum",
    "linked_or_special_member",
    "nonexecutable_member",
    "verification_inputs_changed",
    "missing_version_input",
    "wrong_version",
    "misnamed_archive",
    "tampered_archive",
    "wrong_sidecar_name",
    "unexpected_archive_entry",
    "duplicate_archive_entry",
    "unsafe_archive_path",
    "invalid_archive_name",
]
receipt["claim_boundary"] = "Fixture packaging and verification controls passed; Linux release publication and GitHub attestation are not claimed."
with tempfile.NamedTemporaryFile("w", encoding="utf-8", dir=path.parent, delete=False) as draft:
    draft.write(json.dumps(receipt, indent=2) + "\n")
pathlib.Path(draft.name).replace(path)
PY

printf 'ok release binary packaging and verification negative controls\n'
