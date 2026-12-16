#!/usr/bin/env bash
# Prove the MSRV claim is stated once and repeated consistently everywhere it
# is enforced or published.
#
# `rust-version` under `[workspace.package]` is the source of truth. This
# compares the declared value with the CI toolchain/cache and release
# attestation. It does not invoke rustc or prove a build on the MSRV.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

cargo_toml="${CARGO_TOML:-Cargo.toml}"
ci_workflow="${CI_WORKFLOW:-.github/workflows/ci.yml}"
release_workflow="${RELEASE_WORKFLOW:-.github/workflows/release.yml}"
# Optional: only repositories that ship a toolchain file need the workflow to
# outrank it. Checked for existence rather than required, so dropping the file
# relaxes the guard instead of breaking it.
toolchain_file="${TOOLCHAIN_FILE:-rust-toolchain.toml}"

fail() {
  printf 'error: %s\n' "$1" >&2
  exit 1
}

for file in "${cargo_toml}" "${ci_workflow}" "${release_workflow}"; do
  [[ -f "${file}" ]] || fail "${file} not found"
done

msrv="$(awk '
  /^\[workspace\.package\]/ { in_section = 1; next }
  /^\[/ { if (in_section) exit }
  in_section && /^[[:space:]]*rust-version[[:space:]]*=[[:space:]]*"/ {
    gsub(/^[[:space:]]*rust-version[[:space:]]*=[[:space:]]*"/, "")
    gsub(/".*/, "")
    print
    exit
  }
' "${cargo_toml}")"

[[ -n "${msrv}" ]] || fail "no rust-version found under [workspace.package] in ${cargo_toml}"
msrv_ere="${msrv//./\\.}"
printf 'MSRV source of truth: %s rust-version = %s\n' "${cargo_toml}" "${msrv}"

# Every versioned toolchain pin in the workflow graph must match the
# MSRV: the #3836 pre-gate and other lanes each carry their own pin, and
# a single drifted pin would resolve that lane to the wrong compiler
# while a presence-only check still reported green.
# Active uses only: a commented-out pin is not configuration, so the
# comment lines are stripped before both the positive and the every-pin
# checks.
# Only `uses:` key declarations count: a run-script line or inline
# comment that merely mentions the action (even with a `uses:` word in
# it) is not an installed toolchain.
active_pins="$(grep -E "^[[:space:]]*(-[[:space:]]*)?uses:[[:space:]]*[\"']?dtolnay/rust-toolchain@[0-9]" "${ci_workflow}"   | grep -oE "dtolnay/rust-toolchain@[0-9][^\"' ]*" || true)"
if ! printf "%s\n" "${active_pins}" | grep -qF "dtolnay/rust-toolchain@${msrv}.0"; then
  fail "$(printf "%s carries no active toolchain pin on the declared MSRV %s." \
    "${ci_workflow}" "${msrv}")"
fi
off_msrv="$(printf "%s\n" "${active_pins}" \
  | grep -vF "dtolnay/rust-toolchain@${msrv}.0" || true)"
if [[ -n "${off_msrv}" ]]; then
  fail "$(printf "%s pins off-MSRV toolchain(s): %s." \
    "${ci_workflow}" "${off_msrv}")"
fi
printf 'ok %s pins dtolnay/rust-toolchain@%s.0 (all pins)\n' "${ci_workflow}" "${msrv}"

# The release-set lint lane may run a newer toolchain than the MSRV, but only
# through one declared LINT_TOOLCHAIN used in the job env, the toolchain
# action input and the cache input. A literal in one place and an expression
# in another is exactly the drift this guard must catch.
lint_toolchain="$(grep -E '^[[:space:]]*LINT_TOOLCHAIN:[[:space:]]*"[0-9]+\.[0-9]+\.[0-9]+"' "${ci_workflow}" \
  | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1 || true)"
[[ -n "${lint_toolchain}" ]] || fail "${ci_workflow} declares no LINT_TOOLCHAIN."
lint_expression='${{ env.LINT_TOOLCHAIN }}'
for lane in test source-tests; do
  test_job="$(awk -v selected="${lane}:" '
    $0 ~ /^  [A-Za-z0-9_-]+:[[:space:]]*(#.*)?$/ && $1 == selected { in_job = 1; next }
    in_job && /^  [A-Za-z0-9_-]+:[[:space:]]*(#.*)?$/ { exit }
    in_job { print }
  ' "${ci_workflow}")"
  [[ -n "${test_job}" ]] || fail "no \`${lane}:\` job found in ${ci_workflow}."
  test_env="$(printf '%s\n' "${test_job}" | awk '
    /^    env:[[:space:]]*$/ { in_env = 1; next }
    in_env && /^    [A-Za-z0-9_-]+:/ { exit }
    in_env { print }
  ')"
  if ! printf '%s\n' "${test_env}" | grep -qF "LINT_TOOLCHAIN: \"${lint_toolchain}\""; then
    fail "${ci_workflow} ${lane} job does not declare LINT_TOOLCHAIN: \"${lint_toolchain}\" in its job-level env."
  fi
  if ! printf '%s\n' "${test_env}" | grep -qF "RUSTUP_TOOLCHAIN: \"${lint_toolchain}\""; then
    fail "${ci_workflow} ${lane} job does not set RUSTUP_TOOLCHAIN: \"${lint_toolchain}\" in its job-level env; a step-local override does not pin the whole job."
  fi
  if [[ "$(printf '%s\n' "${test_job}" | grep -cF "toolchain: ${lint_expression}" || true)" -lt 2 ]]; then
    fail "${ci_workflow} ${lane} job must pass ${lint_expression} to both the toolchain action and the cache."
  fi
done
package_job="$(awk '
  /^  package-smoke:[[:space:]]*(#.*)?$/ { in_job = 1; next }
  in_job && /^  [A-Za-z0-9_-]+:[[:space:]]*(#.*)?$/ { exit }
  in_job { print }
' "${ci_workflow}")"
if [[ -n "${package_job}" ]]; then
  package_env="$(printf '%s\n' "${package_job}" | awk '
    /^    env:[[:space:]]*$/ { in_env = 1; next }
    in_env && /^    [A-Za-z0-9_-]+:/ { exit }
    in_env { print }
  ')"
  if ! printf '%s\n' "${package_env}" | grep -qF "RUSTUP_TOOLCHAIN: \"${lint_toolchain}\""; then
    fail "${ci_workflow} package-smoke does not set RUSTUP_TOOLCHAIN: \"${lint_toolchain}\" in its job-level env."
  fi
fi
while IFS= read -r value; do
  value="$(printf '%s' "${value}" | sed -E 's/[[:space:]]+$//; s/^"//; s/"$//')"
  case "${value}" in
    "${lint_expression}"|"${msrv}.0"|"${msrv}"|"${lint_toolchain}") ;;
    *) fail "${ci_workflow} has an unreceipted toolchain input: ${value}." ;;
  esac
done < <(grep -E '^[[:space:]]*toolchain:[[:space:]]*' "${ci_workflow}" \
  | sed -E 's/^[[:space:]]*toolchain:[[:space:]]*//')
printf 'ok %s uses LINT_TOOLCHAIN %s in test and source-tests\n' "${ci_workflow}" "${lint_toolchain}"

if ! grep -qF "key: msrv-${msrv}" "${ci_workflow}" \
  && ! grep -qE '^[[:space:]]+lane:[[:space:]]+msrv[[:space:]]*$' "${ci_workflow}"; then
  actual="$(grep -oE 'key: msrv-[^ ]*|lane: msrv[^[:space:]]*' "${ci_workflow}" | head -n 1 || true)"
  fail "$(printf '%s uses cache %s but the MSRV is %s.\n%s' \
    "${ci_workflow}" "${actual:-no msrv cache key}" "${msrv}" \
    "       Use the cache lane: msrv (or key: msrv-${msrv} for inline configuration).")"
fi
printf 'ok %s uses cache namespace msrv-%s\n' "${ci_workflow}" "${msrv}"

# The action tag above is stated configuration, not the resolved toolchain.
# rustup ranks `rust-toolchain.toml` above `rustup default`, and `rustup
# default` is how `dtolnay/rust-toolchain` applies its tag, so while this
# repository ships a `rust-toolchain.toml` the tag alone resolves to whatever
# the runner's channel happens to be. RUSTUP_TOOLCHAIN outranks the toolchain
# file and is what actually pins the lane; without it the MSRV proof is inert
# while every check above still reports green.
# The pin only counts if it is on the `msrv` job itself. Searching the whole
# file would accept a RUSTUP_TOOLCHAIN belonging to some other job while the
# msrv lane sits unpinned and silently resolves the wrong compiler — the exact
# failure this guard exists to prevent. So extract the job block first: from
# the `  msrv:` key to the next top-level job key (a line indented exactly two
# spaces ending in `:`), and match only within it.
if [[ -f "${toolchain_file}" ]]; then
  # Job headers may carry a trailing comment. Tolerating it matters most on the
  # terminator: a missed end key would run the block on into later jobs and
  # accept their RUSTUP_TOOLCHAIN, reopening exactly the hole this scoping
  # closes. A missed start key only fails closed, which is safe but noisy.
  msrv_job="$(awk '
    /^  msrv:[[:space:]]*(#.*)?$/ { in_job = 1; next }
    in_job && /^  [A-Za-z0-9_-]+:[[:space:]]*(#.*)?$/ { exit }
    in_job { print }
  ' "${ci_workflow}")"

  [[ -n "${msrv_job}" ]] || fail "$(printf 'no `msrv:` job found in %s.\n%s' \
    "${ci_workflow}" \
    "       This guard checks that job specifically; rename it here if it moved.")"

  if ! printf '%s\n' "${msrv_job}" \
    | grep -qE "RUSTUP_TOOLCHAIN:[[:space:]]*\"?${msrv_ere}\.[0-9]+\"?[[:space:]]*$"; then
    actual="$(printf '%s\n' "${msrv_job}" \
      | grep -oE 'RUSTUP_TOOLCHAIN: "?[^"[:space:]]+"?' | head -n 1 || true)"
    fail "$(printf '%s ships %s, which outranks the workflow toolchain tag.\n%s msrv job sets %s but the MSRV is %s.\n%s' \
      "${ROOT}" "${toolchain_file}" \
      "       ${ci_workflow}" "${actual:-no RUSTUP_TOOLCHAIN value}" "${msrv}" \
      "       Set RUSTUP_TOOLCHAIN: \"${msrv}.0\" on the msrv job.")"
  fi
  printf 'ok %s msrv job pins RUSTUP_TOOLCHAIN to the %s series over %s\n' \
    "${ci_workflow}" "${msrv}" "${toolchain_file}"

  # Other required contexts also run cargo, and a versioned action tag there
  # is equally inert while rust-toolchain.toml outranks rustup default. Scan
  # each workflow that carries a versioned tag and require the same override.
  for required_workflow in review-readiness.yml frozen-subject-lock.yml; do
    required_path=".github/workflows/${required_workflow}"
    [[ -f "${required_path}" ]] || continue
    if grep -qE 'dtolnay/rust-toolchain@[0-9]' "${required_path}"; then
      if ! grep -qE "RUSTUP_TOOLCHAIN:[[:space:]]*\"?${msrv_ere}\.[0-9]+\"?[[:space:]]*$" "${required_path}"; then
        fail "$(printf '%s carries a versioned toolchain tag but no RUSTUP_TOOLCHAIN on the declared MSRV %s.\n%s' \
          "${required_path}" "${msrv}" \
          "       Set RUSTUP_TOOLCHAIN: \"${msrv}.0\" on that job.")"
      fi
      printf 'ok %s pins RUSTUP_TOOLCHAIN to the %s series\n' \
        "${required_path}" "${msrv}"
    fi
  done
fi

if ! grep -qE "MSRV:[[:space:]]*\"?${msrv_ere}\"?[[:space:]]*$" "${release_workflow}"; then
  actual="$(grep -oE 'MSRV: "?[^"[:space:]]+"?' "${release_workflow}" | head -n 1 || true)"
  fail "$(printf '%s sets %s but the MSRV is %s.\n%s' \
    "${release_workflow}" "${actual:-no MSRV value}" "${msrv}" \
    "       Set MSRV: \"${msrv}\".")"
fi
printf 'ok %s attests MSRV %s\n' "${release_workflow}" "${msrv}"
printf 'MSRV consistency check passed (%s)\n' "${msrv}"
