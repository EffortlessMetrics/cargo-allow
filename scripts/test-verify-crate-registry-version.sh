#!/usr/bin/env bash
# Characterization checks for scripts/verify-crate-registry-version.sh.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

run_expect_success() {
  local label="$1"
  shift
  if "$@"; then
    printf 'ok %s\n' "${label}"
  else
    printf 'fail %s\n' "${label}" >&2
    exit 1
  fi
}

run_expect_failure() {
  local label="$1"
  shift
  if "$@"; then
    printf 'fail %s (expected non-zero exit)\n' "${label}" >&2
    exit 1
  else
    printf 'ok %s\n' "${label}"
  fi
}

workspace_version="$(awk '/^\[workspace\.package\]/{f=1;next} /^\[/{if(f) exit} f && /^version = /{gsub(/version = "/,""); gsub(/".*/,""); print; exit}' Cargo.toml)"

# Never assume the workspace has already shipped. Exercise the real reader
# against a disposable provider, with the workspace version as a fixture.
export workspace_version
curl() {
  local name=allow-core version="$workspace_version" yanked=false status=200 checksum
  local url="${!#}"
  printf -v checksum '%064d' 0
  [[ "$1" == --disable && "$*" == *'--user-agent '* ]] || return 3
  case "$CASE" in
    transport) return 7 ;;
    missing) status=404 ;;
    denied) status=403 ;;
    redirect) status=302 ;;
    wrong-name) name=other ;;
    wrong-version) version=0.0.0 ;;
    yanked) yanked=true ;;
    non-bool) yanked='"false"' ;;
    no-yank) yanked=null ;;
    bad-checksum) checksum=xyz ;;
    invalid) printf 'not-json\n200'; return ;;
    extra) printf '{}\n' ;;
  esac
  if [[ "$url" == "https://crates.io/api/v1/crates/allow-core/$workspace_version" ]]; then
    printf '{"version":{"crate":"%s","num":"%s","checksum":"%s","yanked":%s}}\n%s' \
      "$name" "$version" "$checksum" "$yanked" "$status"
  elif [[ "$url" == 'https://crates.io/api/v1/crates/allow-core' ]]; then
    [[ "$CASE" != newer ]] || version=0.0.1
    [[ "$CASE" != other-name ]] || name=other
    [[ "$CASE" != latest-denied ]] || status=403
    printf '{"crate":{"id":"%s","newest_version":"9.0.0-rc.1","max_stable_version":"%s"}}\n%s' \
      "$name" "$version" "$status"
  else
    return 3
  fi
}
export -f curl
verify=(bash scripts/verify-crate-registry-version.sh allow-core "$workspace_version")
CASE=exact run_expect_success "exact" "${verify[@]}"
CASE=exact run_expect_success "stable with a newer prerelease" "${verify[@]}" --latest-stable
CASE=newer run_expect_success "older exact version" "${verify[@]}"
for candidate in 0.2.0-rc.1 0.2.0-rc.1+one; do
  CASE=exact workspace_version="$candidate" run_expect_success "exact $candidate" \
    bash scripts/verify-crate-registry-version.sh allow-core "$candidate"
  CASE=exact workspace_version="$candidate" run_expect_failure "contradictory stable designation" \
    bash scripts/verify-crate-registry-version.sh allow-core "$candidate" --latest-stable
done
CASE=exact workspace_version=1.0.0+build-01 run_expect_success "hyphen in build metadata" \
  bash scripts/verify-crate-registry-version.sh allow-core 1.0.0+build-01 --latest-stable
for scenario in transport missing denied redirect wrong-name wrong-version yanked non-bool no-yank bad-checksum invalid extra; do
  CASE="$scenario" run_expect_failure "$scenario" "${verify[@]}"
done
for scenario in newer other-name latest-denied; do
  CASE="$scenario" run_expect_failure "$scenario" "${verify[@]}" --latest-stable
done
CASE=exact run_expect_failure "unknown option" "${verify[@]}" --latest
