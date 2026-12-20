#!/usr/bin/env bash
# Build the reviewed Linux release archive envelope for cargo-allow (#2464).
# This script packages bytes; it does not attest or publish them.
# Release evidence callers should provide RELEASE_TAG, RELEASE_COMMIT, and
# RELEASE_TREE so the receipt can be reconciled with the tagged source.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

target="x86_64-unknown-linux-gnu"
version="${VERSION:-}"
release_tag="${RELEASE_TAG:-}"
release_commit="${RELEASE_COMMIT:-}"
release_tree="${RELEASE_TREE:-}"
output_dir="${OUTPUT_DIR:-${ROOT}/target/cargo-allow/release-assets}"
candidate=false

log() { printf 'package-release-binary: %s\n' "$*"; }
fail() { printf 'package-release-binary: error: %s\n' "$*" >&2; exit 1; }

while [[ $# -gt 0 ]]; do
  case "$1" in
    --candidate) candidate=true; shift ;;
    --version) [[ $# -ge 2 ]] || fail "--version requires a value"; version="$2"; shift 2 ;;
    --target) [[ $# -ge 2 ]] || fail "--target requires a value"; target="$2"; shift 2 ;;
    --output-dir) [[ $# -ge 2 ]] || fail "--output-dir requires a value"; output_dir="$2"; shift 2 ;;
    *) fail "unknown argument: $1" ;;
  esac
done

if [[ "${candidate}" == true ]]; then
  [[ -z "${release_tag}" ]] || fail "candidate archives must not name a release tag"
  [[ -n "${CARGO_ALLOW_BIN:-}" ]] || fail "candidate archives require an already-installed CARGO_ALLOW_BIN"
fi

[[ "${target}" == "x86_64-unknown-linux-gnu" ]] \
  || fail "unsupported target ${target}; this lane is Linux-only"
for command_name in cargo tar gzip sha256sum python3 cmp; do
  command -v "${command_name}" >/dev/null 2>&1 || fail "${command_name} is required"
done

read_workspace_version() {
  awk '
    /^[[:space:]]*\[workspace\.package\]/ { in_ws = 1; next }
    /^[[:space:]]*\[/ { if (in_ws) exit }
    in_ws && /^[[:space:]]*version[[:space:]]*=/ {
      gsub(/^[[:space:]]*version[[:space:]]*=[[:space:]]*"/, "", $0)
      gsub(/".*/, "", $0)
      print $0
      exit
    }
  ' Cargo.toml
}

if [[ -z "${version}" ]]; then version="$(read_workspace_version)"; fi
[[ -n "${version}" ]] || fail "could not determine workspace version"
[[ "${version}" != *[[:space:]/\\]* ]] || fail "version contains whitespace or a path separator"

archive_root="cargo-allow-v${version}-${target}"
archive_name="${archive_root}.tar.gz"
mkdir -p "${output_dir}"

bin="${CARGO_ALLOW_BIN:-${ROOT}/target/${target}/release/cargo-allow}"
if [[ -z "${CARGO_ALLOW_BIN:-}" ]]; then
  log "building cargo-allow ${version} for ${target}"
  cargo build -p cargo-allow --bin cargo-allow --release --locked --target "${target}"
fi
[[ -f "${bin}" && -x "${bin}" ]] || fail "expected executable at ${bin}"
for file in "${archive_name}" "${archive_name}.sha256" "${archive_name}.executable.sha256" release-binary.receipt.json; do
  path="${output_dir}/${file}"
  [[ ! -L "${path}" && ! "${path}" -ef "${bin}" ]] || fail "unsafe package output: ${path}"
  if [[ -e "${path}" ]]; then
    [[ -f "${path}" && "$(stat -c %h -- "${path}")" == 1 ]] || fail "unsafe package output: ${path}"
  fi
done

pending=""
stage="$(mktemp -d "${TMPDIR:-/tmp}/cargo-allow-release.XXXXXX")"
cleanup() { rm -rf "${stage:-}" "${pending:-}"; }
trap cleanup EXIT
pending="$(mktemp -d "${output_dir}/.package.XXXXXX")"
archive_tree="${stage}/${archive_root}"
mkdir -p "${archive_tree}"
cp "${bin}" "${archive_tree}/cargo-allow"
chmod 0755 "${archive_tree}/cargo-allow"
executable_sha256="$(sha256sum <"${archive_tree}/cargo-allow" | awk '{print $1}')"
"${archive_tree}/cargo-allow" --version >"${stage}/version" || fail "executable could not run --version"
printf 'cargo-allow %s\n' "${version}" | cmp -s - "${stage}/version" \
  || fail "expected cargo-allow ${version}"
[[ "$(sha256sum <"${archive_tree}/cargo-allow" | awk '{print $1}')" == "${executable_sha256}" ]] \
  || fail "staged executable changed during --version"
cp LICENSE-APACHE LICENSE-MIT "${archive_tree}/"
if [[ "${candidate}" == true ]]; then
cat >"${archive_tree}/README.md" <<EOF
# cargo-allow ${version}: unpublished source candidate

Target: ${target}

These exact bytes are a nonpublishing CI candidate, not a tagged release.
Retain the matching linux-gnu-candidate.json and its predecessor receipts from
the same successful CI run. They bind the source commit/tree, installed binary,
GLIBC requirements and archive checksums. Published-channel support, release
attestation, universal Linux compatibility and external adoption are not claimed.
EOF
cat >"${archive_tree}/VERIFICATION.md" <<EOF
# Candidate verification

Obtain this archive and its sidecars from the same reviewed, successful CI run.
Before extraction, verify the matching archive checksum:

    sha256sum --check ${archive_name}.sha256

Before executing, verify the extracted executable checksum against
${archive_name}.executable.sha256 and the matching linux-gnu-candidate.json.
Confirm the recorded target and GLIBC requirements fit the destination host.
Run the exact extracted path; do not substitute an ambient cargo-allow binary.

No release attestation exists for this unpublished source candidate.
EOF
else
cat >"${archive_tree}/README.md" <<EOF
# cargo-allow ${version}

Target: ${target}

This archive contains the cargo-allow executable for the exact target above.
Verify the archive checksum and the release attestation before extraction.
The source-build fallback is documented at:
https://github.com/EffortlessMetrics/cargo-allow/blob/main/docs/release/README.md
EOF
cat >"${archive_tree}/VERIFICATION.md" <<EOF
# Verification

Verify the sidecar before extraction:

    sha256sum --check ${archive_name}.sha256

Verify the exact GitHub attestation from a trusted checkout:

    gh attestation verify ${archive_name} --repo EffortlessMetrics/cargo-allow

Check the executable checksum before invoking it from the extracted directory:

    sha256sum --check ../${archive_name}.executable.sha256
    ./cargo-allow --version

This archive does not claim universal Linux, musl, or CPU compatibility.
EOF
fi
chmod 0755 "${archive_tree}"
chmod 0644 "${archive_tree}/LICENSE-APACHE" "${archive_tree}/LICENSE-MIT" \
  "${archive_tree}/README.md" "${archive_tree}/VERIFICATION.md"

archive_path="${pending}/${archive_name}"
archive_sha_path="${archive_path}.sha256"
executable_sha_path="${archive_path}.executable.sha256"
receipt_path="${pending}/release-binary.receipt.json"
log "creating deterministic archive ${archive_name}"
tar --sort=name --owner=0 --group=0 --numeric-owner \
  --mtime='UTC 1970-01-01' -cf - -C "${stage}" "${archive_root}" \
  | gzip -n -c >"${archive_path}"

archive_sha256="$(sha256sum <"${archive_path}" | awk '{print $1}')"
printf '%s  %s\n' "${archive_sha256}" "${archive_name}" >"${archive_sha_path}"
printf '%s  %s\n' "${executable_sha256}" "cargo-allow" >"${executable_sha_path}"

python3 -I - "${receipt_path}" "${version}" "${target}" "${archive_name}" \
  "${archive_sha256}" "${executable_sha256}" "${release_tag}" "${release_commit}" \
  "${release_tree}" <<'PY'
import json
import pathlib
import sys

(
    receipt, version, target, archive_name, archive_sha256, executable_sha256,
    release_tag, release_commit, release_tree,
) = sys.argv[1:]
payload = {
    "schema_id": "cargo-allow.release-binary-package.v1",
    "schema_version": 1,
    "result": "packaged",
    "version": version,
    "target_triple": target,
    "archive_name": archive_name,
    "archive_format": "tar.gz",
    "archive_sha256": f"sha256:{archive_sha256}",
    "executable_name": "cargo-allow",
    "executable_sha256": f"sha256:{executable_sha256}",
    "tag": release_tag,
    "commit": release_commit,
    "tree": release_tree,
    "claim_boundary": "Bytes were built and packaged for one exact Linux target; attestation, clean-install proof, and publication are not claimed.",
}
pathlib.Path(receipt).write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
PY

for path in "${archive_path}" "${archive_sha_path}" "${executable_sha_path}" "${receipt_path}"; do
  mv -fT -- "${path}" "${output_dir}/${path##*/}"
done
log "archive: ${output_dir}/${archive_name}"
log "archive sha256: ${archive_sha256}"
log "executable sha256: ${executable_sha256}"
log "receipt: ${output_dir}/release-binary.receipt.json"
