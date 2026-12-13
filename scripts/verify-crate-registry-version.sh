#!/usr/bin/env bash
# Check an exact, unyanked version. Add --latest-stable to also require
# crates.io to select this version as the highest stable release.
# Usage: bash scripts/verify-crate-registry-version.sh CRATE VERSION [--latest-stable]
set -euo pipefail

fail() {
  printf 'verify-crate-registry-version: error: %s\n' "$*" >&2
  exit 1
}

crate="${1:?crate name required}"
version="${2:?version required}"
[[ "$crate" =~ ^[A-Za-z0-9_-]+$ && "$version" =~ ^[0-9][A-Za-z0-9.+-]*$ ]] ||
  fail "expected a crate name and an exact version"
[[ $# == 2 || ( $# == 3 && "$3" == --latest-stable ) ]] ||
  fail "usage: CRATE VERSION [--latest-stable]"

request() {
  local response status
  # Ignore personal curl settings. Reject redirects, transport errors and
  # large responses before handing any data to the JSON reader.
  response=$(curl --disable --silent --show-error --proto '=https' \
    --user-agent 'cargo-allow-release-controller/0.2' \
    --connect-timeout 10 --max-time 30 --max-filesize 2097152 \
    --write-out '\n%{http_code}' "https://crates.io/api/v1/crates/$1") ||
    fail "registry request for $1 failed"
  status="${response##*$'\n'}"
  [[ "$status" == 200 ]] || fail "registry request for $1 returned HTTP $status"
  printf '%s\n' "${response%$'\n'*}"
}

# A yanked version can return HTTP 200. Check one complete response for
# the requested package rather than inferring identity from its URL.
exact=$(request "${crate}/${version}")
jq -se --arg name "$crate" --arg version "$version" '
  length == 1 and (.[0].version |
    .crate == $name and .num == $version and .yanked == false and
    (.checksum | type == "string" and test("^[0-9a-f]{64}$") and length == 64))
' <<< "$exact" >/dev/null || fail "no exact unyanked $crate $version with a valid checksum"

if [[ "${3:-}" == --latest-stable ]]; then
  # A contradictory response must not promote a release candidate. A hyphen
  # in build metadata alone has no effect on the stable channel.
  [[ "${version%%+*}" != *-* ]] ||
    fail "$crate $version is not confirmed as the latest stable version"
  package=$(request "$crate")
  jq -se --arg name "$crate" --arg version "$version" '
    length == 1 and (.[0].crate | .id == $name and .max_stable_version == $version)
  ' <<< "$package" >/dev/null || fail "$crate $version is not confirmed as the latest stable version"
  printf 'verify-crate-registry-version: %s %s is the latest stable version\n' "$crate" "$version"
else
  printf 'verify-crate-registry-version: %s %s is visible and unyanked\n' "$crate" "$version"
fi
