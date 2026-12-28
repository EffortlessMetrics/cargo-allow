#!/usr/bin/env bash
# Pinned syntax/expression lane over the workflow construction
# denominator (#3907 PR B).
#
# Downloads the exact actionlint release the pregate pins (version and
# release-asset digest move together), runs it over every current
# workflow and checked example with the pregate's flags, and emits the
# tool-run JSON the `workflow-syntax evaluate` CLI grades into the
# typed lane report.
#
# Environment:
#   ACTIONLINT_BIN  path to the official actionlint executable for this
#                   platform. Its digest must match the pin.
#   SKIP_EVALUATE   when set, stop after emitting tool-run.json in the
#                   working directory (for lanes that grade in a
#                   second step).

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

# The Linux release archive is the shared selection identity in the inventory.
# For other hosts, verify the native archive from the same release. Also
# verify the extracted executable, including an offline ACTIONLINT_BIN.
ACTIONLINT_VERSION="1.7.12"
pin="$(grep -oE 'ACTIONLINT_SHA256: "[0-9a-f]{64}"' .github/workflows/ci.yml | grep -oE '[0-9a-f]{64}')"
[[ "${pin}" =~ ^[0-9a-f]{64}$ ]] || { echo "check-workflow-syntax: invalid ACTIONLINT_SHA256" >&2; exit 1; }
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64)
    suffix=linux_amd64.tar.gz
    archive_sha="${pin}"
    binary_sha=c872d6db8c6bf83a8eaa704fc93999f027d55dffbc63b8a6abdccb47df5f4cd4
    ;;
  Darwin-arm64)
    suffix=darwin_arm64.tar.gz
    archive_sha=aba9ced2dee8d27fecca3dc7feb1a7f9a52caefa1eb46f3271ea66b6e0e6953f
    binary_sha=8db11704dc296f096216db4db65d86cd7f0ebfdf4c38453a1da276b137b88388
    ;;
  Darwin-x86_64)
    suffix=darwin_amd64.tar.gz
    archive_sha=5b44c3bc2255115c9b69e30efc0fecdf498fdb63c5d58e17084fd5f16324c644
    binary_sha=d1f7cee75ae2873609bd9567b4600bebc5315a5e733e73202987a44fafdd53b2
    ;;
  MINGW*-x86_64|MSYS*-x86_64|Windows_NT-x86_64)
    suffix=windows_amd64.zip
    archive_sha=6e7241b51e6817ea6a047693d8e6fed13b31819c9a0dd6c5a726e1592d22f6e9
    binary_sha=54ca21be3de4c7cfa26914aa8b61bd76bf573ef3caac5f80d110558cdf241718
    ;;
  *) echo "check-workflow-syntax: unsupported platform" >&2; exit 1 ;;
esac

work="$(mktemp -d)"
trap 'rm -rf "${work}"' EXIT

check_digest() {
  python3 - "$1" "$2" <<'PY'
import hashlib
from pathlib import Path
import sys

path = Path(sys.argv[1])
if hashlib.sha256(path.read_bytes()).hexdigest() != sys.argv[2]:
    sys.exit(f"check-workflow-syntax: SHA-256 mismatch for {path.name}. Use the pinned actionlint release.")
PY
}

ACTIONLINT="${work}/actionlint"
if [[ "${suffix}" == *.zip ]]; then ACTIONLINT+=".exe"; fi
if [[ -n "${ACTIONLINT_BIN:-}" ]]; then
  cp -- "${ACTIONLINT_BIN}" "${ACTIONLINT}"
else
  asset="actionlint_${ACTIONLINT_VERSION}_${suffix}"
  curl --proto '=https' --tlsv1.2 --silent --show-error --fail --location \
    "https://github.com/rhysd/actionlint/releases/download/v${ACTIONLINT_VERSION}/${asset}" \
    -o "${work}/${asset}"
  check_digest "${work}/${asset}" "${archive_sha}"
  if [[ "${suffix}" == *.zip ]]; then
    unzip -q "${work}/${asset}" -d "${work}" actionlint.exe
  else
    tar -xzf "${work}/${asset}" -C "${work}" actionlint
  fi
fi
check_digest "${ACTIONLINT}" "${binary_sha}"
chmod u+x "${ACTIONLINT}"
version="$("${ACTIONLINT}" --version)"
[[ "${version%%$'\n'*}" = "${ACTIONLINT_VERSION}" ]] ||
  { echo "check-workflow-syntax: expected actionlint ${ACTIONLINT_VERSION}" >&2; exit 1; }

# The covered denominator: current workflows and checked examples.
# Local composite actions are inventoried but not inspected by this
# pinned configuration (recorded as uncovered with its reason).
find .github/workflows examples/github-actions -type f \( -name '*.yml' -o -name '*.yaml' \) 2>/dev/null | sort > "${work}/covered.txt"
[[ -s "${work}/covered.txt" ]] || { echo "check-workflow-syntax: empty covered denominator" >&2; exit 1; }

{
  find .github/actions -type f \( -name 'action.yml' -o -name 'action.yaml' \) 2>/dev/null
  if [[ -f action.yml ]]; then printf '%s
' action.yml; fi
  if [[ -f action.yaml ]]; then printf '%s
' action.yaml; fi
} | sort > "${work}/uncovered.txt"

covered=()
while IFS= read -r path; do covered+=("$path"); done < "${work}/covered.txt"

arguments=(-shellcheck= -format '{{json .}}')
set +e
"${ACTIONLINT}" "${arguments[@]}" "${covered[@]}" > "${work}/findings.json" 2> "${work}/stderr.log"
status=$?
set -e
case ${status} in
  0) printf '[]' > "${work}/findings.json" ;;
  1)
    [[ -s "${work}/findings.json" ]] ||
      { echo "check-workflow-syntax: actionlint reported findings without output" >&2; exit 1; }
    ;;
  *)
    echo "check-workflow-syntax: actionlint failed unexpectedly (exit ${status})" >&2
    cat "${work}/stderr.log" >&2
    exit 1
    ;;
esac

python3 - "${ACTIONLINT_VERSION}" "${pin}" "${work}/covered.txt" "${work}/uncovered.txt" \
  "${work}/findings.json" "${arguments[@]}" > "${work}/tool-run.json" <<'PYEOF'
import json
import sys

version, pin, covered_path, uncovered_path, findings_path = sys.argv[1:6]
covered = [line.strip() for line in open(covered_path, encoding="utf-8") if line.strip()]
uncovered = [
    {
        "path": line.strip(),
        "reason": "pinned configuration does not inspect action manifests",
    }
    for line in open(uncovered_path, encoding="utf-8")
    if line.strip()
]
raw_findings = json.load(open(findings_path, encoding="utf-8"))
tool_run = {
    "tool": "actionlint",
    "version": version,
    "pin_identity": "sha256:" + pin,
    "arguments": sys.argv[6:],
    "covered": covered,
    "uncovered": uncovered,
    "raw_findings": raw_findings,
}
json.dump(tool_run, sys.stdout, indent=1)
PYEOF

echo "check-workflow-syntax: covered ${#covered[@]} surfaces"

if [[ -n "${SKIP_EVALUATE:-}" ]]; then
  cp "${work}/tool-run.json" tool-run.json
  echo "check-workflow-syntax: SKIP_EVALUATE set; tool-run.json left in the working directory"
  exit 0
fi

# Local pre-push also calls this evaluator. Keep a stale lockfile intact.
cargo run -q -p cargo-allow --locked -- workflow-syntax evaluate \
  --tool-run "${work}/tool-run.json" --root . --format json
