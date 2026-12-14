#!/usr/bin/env bash
# Verify and clean-install-test a cargo-allow Linux release archive (#2464).
# This is consumer-shaped and does not verify GitHub attestations.
# Release evidence callers should provide RELEASE_TAG, RELEASE_COMMIT, and
# RELEASE_TREE so the receipt can be reconciled with the tagged source. A
# caller may set ATTESTATION_VERIFIED=true only after an external attestation
# verifier has succeeded; this script records that handoff but does not verify
# GitHub attestations itself.
set -euo pipefail

archive=""
expected_version=""
receipt=""
release_tag="${RELEASE_TAG:-}"
release_commit="${RELEASE_COMMIT:-}"
release_tree="${RELEASE_TREE:-}"
attestation_verified="${ATTESTATION_VERIFIED:-false}"
log() { printf 'verify-release-binary: %s\n' "$*"; }
fail() { printf 'verify-release-binary: error: %s\n' "$*" >&2; exit 1; }

case "${attestation_verified}" in
  true|false) ;;
  *) fail "ATTESTATION_VERIFIED must be true or false" ;;
esac

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) [[ $# -ge 2 ]] || fail "--version requires a value"; expected_version="$2"; shift 2 ;;
    --receipt) [[ $# -ge 2 ]] || fail "--receipt requires a value"; receipt="$2"; shift 2 ;;
    --) shift; [[ $# -eq 1 && -z "${archive}" ]] || fail "one archive is required"; archive="$1"; shift ;;
    -*) fail "unknown argument: $1" ;;
    *) [[ -z "${archive}" ]] || fail "one archive is required"; archive="$1"; shift ;;
  esac
done

[[ -n "${archive}" ]] || fail "archive is required"
[[ -f "${archive}" ]] || fail "archive does not exist: ${archive}"
for command_name in python3 git; do
  command -v "${command_name}" >/dev/null 2>&1 || fail "${command_name} is required"
done

# The archive must carry the exact caller-supplied release identity
# (#3787): the version is never derived from the archive filename; the
# canonical archive name is constructed from the expected version and
# compared for exact equality.
[[ -n "${expected_version}" ]] \
  || fail "--version with the exact projected release identity is required"
archive_name="${archive##*/}"
version="${expected_version}"
expected_archive_name="cargo-allow-v${version}-x86_64-unknown-linux-gnu.tar.gz"
[[ "${archive_name}" == "${expected_archive_name}" ]] \
  || fail "archive name ${archive_name} is not the canonical archive for release ${version}: ${expected_archive_name}"

if [[ -z "${receipt}" ]]; then receipt="${archive%.tar.gz}.receipt.json"; fi
python3 -I - "${archive}" "${receipt}" "${version}" \
  "${release_tag}" "${release_commit}" "${release_tree}" "${attestation_verified}" <<'PY'
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

archive, receipt, version, release_tag, release_commit, release_tree, attested = sys.argv[1:]
attestation_verified = attested == "true"
archive, receipt = Path(archive), Path(receipt)
archive_name = archive.name
root = archive_name.removesuffix(".tar.gz")
inputs = (archive, Path(f"{archive}.sha256"), Path(f"{archive}.executable.sha256"))


def require(condition, message):
    if not condition:
        raise SystemExit(f"verify-release-binary: error: {message}")


def digest(path):
    with path.open("rb") as stream:
        h = hashlib.sha256()
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
        return h.hexdigest()


def checksum(path, name):
    record = re.fullmatch(
        rb"([0-9a-f]{64})[ \t]+" + re.escape(os.fsencode(name)) + rb"(?:\r?\n)?",
        path.read_bytes(),
    )
    require(record, f"{path} must contain one checksum for {name}")
    return record[1].decode("ascii")


def validate_paths():
    # A missing parent can hide an alias until mkdir makes e.g.
    # 'missing/../archive.tar.gz' traversable. Compare future destinations
    # as well as the inodes of paths that already exist.
    destination = receipt.resolve(strict=False)
    for path in inputs:
        require(path.is_file() and not path.is_symlink(), f"expected regular input file: {path}")
        require(destination != path.resolve(strict=True), "receipt would replace a verification input")
    require(not receipt.is_symlink(), "receipt cannot be a symlink")
    if receipt.exists():
        require(receipt.is_file() and receipt.stat().st_nlink == 1 and
                not any(receipt.samefile(path) for path in inputs), "unsafe receipt destination")
    return checksum(inputs[1], archive_name), checksum(inputs[2], "cargo-allow")


def unpack(snapshot, executable):
    # Never materialize paths or links from the tar in the filesystem.
    expected = {root, *(f"{root}/{name}" for name in (
        "cargo-allow", "LICENSE-APACHE", "LICENSE-MIT", "README.md", "VERIFICATION.md",
    ))}
    with gzip.open(snapshot, "rb") as stream, tarfile.open(fileobj=stream, mode="r:") as bundle:
        for member in bundle:
            require(member.name in expected, f"unexpected or duplicate entry: {member.name!r}")
            expected.remove(member.name)
            if member.name == root:
                require(member.isdir() and member.size == 0, "invalid archive root")
                continue
            require(member.type in (tarfile.REGTYPE, tarfile.AREGTYPE) and
                    member.sparse is None and member.size >= 0, f"invalid file: {member.name!r}")
            if member.name == f"{root}/cargo-allow":
                require(member.mode & 0o111, "cargo-allow is not executable")
                with bundle.extractfile(member) as src, executable.open("xb") as dst:
                    shutil.copyfileobj(src, dst)
        require(not expected, f"missing archive entries: {sorted(expected)}")
        # Check both tar end blocks, all padding and the gzip trailer.
        stream.seek(bundle.offset)
        require(stream.read(1024) == bytes(1024), "invalid tar terminator")
        for block in iter(lambda: stream.read(65536), b""):
            require(not any(block), "unexpected data after archive")


with tempfile.TemporaryDirectory(prefix="cargo-allow-release-verify.") as tmp:
    work = Path(tmp).resolve()
    snapshot, executable, repo = work / "archive.tar.gz", work / "cargo-allow", work / "repo"
    archive_sha256, executable_sha256 = validate_paths()
    shutil.copyfile(archive, snapshot)
    require(digest(snapshot) == archive_sha256, "archive checksum sidecar does not match")
    unpack(snapshot, executable)
    require(digest(executable) == executable_sha256, "executable checksum sidecar does not match")
    executable.chmod(0o700)
    repo.mkdir()
    # Hooks can export repository-local variables that would redirect init
    # and later Git discovery straight back into the source checkout.
    local_vars = subprocess.check_output(["git", "rev-parse", "--local-env-vars"], text=True).splitlines()
    environment = {key: value for key, value in os.environ.items() if key not in local_vars}
    subprocess.run(["git", "init", "-q"], cwd=repo, check=True, env=environment)
    (repo / "README.md").write_text("# clean cargo-allow binary verification\n", encoding="utf-8")
    commands = [
        ["--version"], ["doctor"], ["audit"], ["init", "--root", "."],
        ["check", "--mode", "no-new"], ["--help"],
    ]
    for args in commands:
        print("verify-release-binary: cargo-allow", *args, flush=True)
        result = subprocess.run([executable, *args], cwd=repo, env=environment,
                                check=True, stdout=subprocess.PIPE)
        if args == ["--version"]:
            require(result.stdout == f"cargo-allow {version}\n".encode(), "unexpected executable version")
    require(validate_paths() == (archive_sha256, executable_sha256) and
            digest(archive) == archive_sha256 and digest(executable) == executable_sha256,
            "verification inputs changed during the smoke test")

payload = {
    "schema_id": "cargo-allow.release-binary-install.v1",
    "schema_version": 1,
    "result": "pass",
    "version": version,
    "target_triple": "x86_64-unknown-linux-gnu",
    "archive_name": archive_name,
    "archive_sha256": f"sha256:{archive_sha256}",
    "executable_name": "cargo-allow",
    "executable_sha256": f"sha256:{executable_sha256}",
    "tag": release_tag,
    "commit": release_commit,
    "tree": release_tree,
    "clean_install_commands": ["cargo-allow " + " ".join(args) for args in commands],
    "attestation_verified": attestation_verified,
    "claim_boundary": (
        "The archive checksum, envelope, executable version, and clean-repository "
        "command surface passed; the caller also verified the GitHub attestation."
        if attestation_verified else
        "The archive checksum, envelope, executable version, and clean-repository "
        "command surface passed; GitHub attestation and publication are not claimed."
    ),
}
receipt.parent.mkdir(parents=True, exist_ok=True)
with tempfile.TemporaryDirectory(dir=receipt.parent) as staging:
    pending = Path(staging) / "receipt.json"
    pending.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    require(validate_paths() == (archive_sha256, executable_sha256), "verification inputs changed")
    pending.replace(receipt)
PY

log "verified ${archive_name}"
log "receipt: ${receipt}"
