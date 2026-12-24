#!/usr/bin/env bash
# Characterization checks for scripts/audit-default-sensor-burden.sh (#4360).
#
# Proves the CI-used harness fails closed without running the full audit:
# a missing cargo-allow binary must stop the harness before any fixture or
# receipt work, and a failing cargo-allow invocation must abort the harness
# instead of being swallowed into a partial receipt.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

expect_failure_with() {
  local label="$1" needle="$2"
  shift 2
  local output status
  output="$("$@" 2>&1)" && status=0 || status=$?
  if [[ "${status}" -eq 0 ]]; then
    printf 'fail %s (expected non-zero exit)\n' "${label}" >&2
    exit 1
  fi
  if ! grep -qF -- "${needle}" <<<"${output}"; then
    printf 'fail %s (exit %s, output missing %s)\n' "${label}" "${status}" "${needle}" >&2
    printf '%s\n' "${output}" >&2
    exit 1
  fi
  printf 'ok %s\n' "${label}"
}

# Case 1: missing binary. The harness must exit non-zero and name the
# missing binary plus the build remediation, so a scheduled run cannot
# produce a receipt without measuring anything.
expect_failure_with "missing cargo-allow binary fails closed" \
  "cargo-allow binary not found" \
  env CARGO_ALLOW_BIN="${work}/no-such-cargo-allow" \
    WORK_DIR="${work}/missing-bin" \
    bash scripts/audit-default-sensor-burden.sh

# Case 2: the harness honors WORK_DIR even on the fail-closed path; the
# work directory is created before the binary check.
if [[ -d "${work}/missing-bin" ]]; then
  printf 'ok WORK_DIR is honored on the fail-closed path\n'
else
  printf 'fail WORK_DIR is not honored on the fail-closed path\n' >&2
  exit 1
fi

# Case 3: a failing cargo-allow invocation aborts the harness. A stub
# binary that exits non-zero with a marker on stderr must surface both:
# no partial receipt and no swallowed failure.
stub="${work}/stub-cargo-allow"
cat > "${stub}" <<'EOF'
#!/usr/bin/env bash
printf 'stub-cargo-allow-failure-marker\n' >&2
exit 3
EOF
chmod +x "${stub}"
mkdir -p "${work}/stub-bin/fixture-clean" "${work}/stub-bin/fixture-brownfield"
printf 'keep\n' >"${work}/stub-bin/fixture-clean/notes"
printf 'keep\n' >"${work}/stub-bin/fixture-brownfield/notes"
expect_failure_with "failing cargo-allow invocation aborts the harness" \
  "stub-cargo-allow-failure-marker" \
  env CARGO_ALLOW_BIN="${stub}" \
    WORK_DIR="${work}/stub-bin" \
    bash scripts/audit-default-sensor-burden.sh

for name in fixture-clean fixture-brownfield; do
  if ! grep -qx keep "${work}/stub-bin/${name}/notes"; then
    printf 'fail caller data in %s changed\n' "${name}" >&2
    exit 1
  fi
done
[[ ! -e "${work}/stub-bin/default-sensor-burden.receipt.json" ]]
[[ -z "$(find "${work}/stub-bin" -name 'sensor-burden.*' -print -quit)" ]]
printf 'ok failure preserves caller files and clears only the owned fixtures\n'

# The allocation path can contain field and line delimiters on Unix.
# A truncated allocation would write a fixture into the adjacent directory.
if [[ "${OS:-}" != Windows_NT ]]; then
  adjacent="${work}/owner's project"
  unusual="${adjacent}"$'\tteam\nbuild'
  mkdir -p "${adjacent}/fixture-clean"
  printf 'keep\n' >"${adjacent}/fixture-clean/Cargo.toml"
  expect_failure_with "preserve control characters in the working directory" \
    "stub-cargo-allow-failure-marker" \
    env CARGO_ALLOW_BIN="${stub}" WORK_DIR="${unusual}" \
      bash scripts/audit-default-sensor-burden.sh
  if ! grep -qx keep "${adjacent}/fixture-clean/Cargo.toml"; then
    printf 'fail the path was truncated before fixture creation\n' >&2
    exit 1
  fi
  [[ -z "$(find "${unusual}" -mindepth 1 -print -quit)" ]]
fi

# A command error must not count as a measured policy failure, even if
# stdout is plausible and stderr mentions the deliberate finding's path.
cat > "${stub}" <<'EOF'
#!/usr/bin/env bash
case "$1" in
  init) exit 0 ;;
  --version) echo 'cargo-allow 0.2.0' ;;
  *) echo '{"status":"failed","failed":true,"summary":{"new":1}}'
     echo 'cannot read src/lib.rs' >&2
     exit 2 ;;
esac
EOF
expect_failure_with "a check usage error never counts as a blocking finding" \
  "check exited 2" env CARGO_ALLOW_BIN="${stub}" WORK_DIR="${work}/check-error" \
  bash scripts/audit-default-sensor-burden.sh
[[ ! -e "${work}/check-error/default-sensor-burden.receipt.json" ]]

receipt="${work}/check-error/default-sensor-burden.receipt.json"
printf '{}\n' >"${receipt}"
expect_failure_with "refuse an unrelated file at the receipt path" \
  "refusing to replace an unrelated file" env CARGO_ALLOW_BIN="${stub}" WORK_DIR="${work}/check-error" \
  bash scripts/audit-default-sensor-burden.sh
grep -qxF '{}' "${receipt}"

printf '{"schema_id":"cargo-allow.default-sensor-burden-audit.v1","tool":"another-tool"}\n' >"$receipt"
expect_failure_with "a known schema alone does not identify our previous receipt" \
  "refusing to replace an unrelated file" env CARGO_ALLOW_BIN="$stub" WORK_DIR="$work/check-error" \
  bash scripts/audit-default-sensor-burden.sh
grep -qF 'another-tool' "$receipt"

prior='{"schema_id":"cargo-allow.default-sensor-burden-audit.v1","tool":"cargo-allow","kind":"default_sensor_burden_audit","invariant_failures":[]}'
printf '%s\n' "$prior" >"$receipt"
expect_failure_with "a failed rerun preserves the previous receipt" \
  "check exited 2" env CARGO_ALLOW_BIN="$stub" WORK_DIR="$work/check-error" \
  bash scripts/audit-default-sensor-burden.sh
grep -qxF "$prior" "$receipt"

printf 'all audit-default-sensor-burden characterization checks passed\n'
