#!/usr/bin/env bash
# Post-publish install smoke for cargo-allow from crates.io.
#
# Usage:
#   scripts/release-install-smoke.sh VERSION
#
# Optional:
#   INSTALL_ROOT=<path>  parent directory for the temporary private install root
#
# The version arrives as an exact value from the caller (the release
# workflow passes the typed release-identity projection output); this
# script adds no release grammar. The installed binary is resolved to one
# absolute path and invoked through it — no PATH substitution and no
# source-checkout fallback — and must self-report exactly the installed
# identity (#3787).
set -euo pipefail

version="${1:?version required}"

log() {
  printf 'release-install-smoke: %s\n' "$*"
}

fail() {
  printf 'release-install-smoke: error: %s\n' "$*" >&2
  exit 1
}

# Even a caller-supplied directory is only a parent. Each run owns and
# removes its own empty child, regardless of what Cargo previously installed.
if [[ -n "${INSTALL_ROOT:-}" ]]; then mkdir -p -- "${INSTALL_ROOT}"; fi
# Append the template before leaving the subshell. A command substitution
# around pwd alone drops trailing newlines from a valid directory name.
install_root="$(
  CDPATH= cd -P -- "${INSTALL_ROOT:-${TMPDIR:-/tmp}}" &&
    mktemp -d "${PWD}/release-install-smoke.XXXXXXXX"
)"
trap 'rm -rf -- "${install_root}"' EXIT

cargo_root="${install_root}"
bin="${install_root}/bin/cargo-allow"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    cargo_root="$(cygpath -m "${install_root}")"
    bin+=".exe"
    ;;
esac

log "installing cargo-allow ${version} from crates.io"
cargo install cargo-allow --version "${version}" --locked --root "${cargo_root}"
[[ ! -L "${install_root}" && ! -L "${install_root}/bin" && ! -L "${bin}" && -f "${bin}" && -x "${bin}" ]] \
  || fail "expected installed executable at ${bin}"

log "cargo-allow --version (${bin})"
reported_version="$("${bin}" --version)"
[[ "${reported_version}" == "cargo-allow ${version}" ]] \
  || fail "installed binary reported ${reported_version}, expected cargo-allow ${version}"

log "cargo-allow doctor"
"${bin}" doctor

log "cargo-allow check --help"
"${bin}" check --help >/dev/null

log "cargo-allow doctor --profile spec-system --help"
"${bin}" doctor --profile spec-system --help >/dev/null

log "install smoke passed for cargo-allow ${version} at ${bin}"
