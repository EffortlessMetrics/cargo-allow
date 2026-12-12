#!/usr/bin/env bash
# Operator-latency smoke for the supported cargo-allow command loop.
#
# The receipt is a performance observation tied to a real binary and verified
# command artifacts. It is intentionally a conservative catastrophic-regression
# gate, not a universal hardware-performance claim.
#
# Usage:
#   PROFILE=release scripts/perf-budget-smoke.sh
#
# Optional:
#   OUTPUT_DIR=<path>          receipt output directory
#   CARGO_ALLOW_BIN=<path>     use an already-built binary and skip the build
#                             relative paths use the repository root
#   HARD_CEILING_MS=<integer>  per-command catastrophic ceiling (default: 60000)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

profile="${PROFILE:-debug}"
output_dir="${OUTPUT_DIR:-${ROOT}/target/perf-budget}"
output_dir="${output_dir%/}"
artifact_dir="${output_dir}/artifacts"
receipt="${output_dir}/operator-latency.receipt.json"
metrics="${output_dir}/.operator-latency.samples.tsv"
hard_ceiling_ms="${HARD_CEILING_MS:-60000}"
failure_reason=""
full_check_day=""
full_check_day_changed=0
PERF_UTC_RETRIES=0
export PERF_UTC_RETRIES

mkdir -p "${ROOT}/target" "${artifact_dir}"
: >"${metrics}"

log() {
  printf 'operator-latency: %s\n' "$*"
}

fail() {
  failure_reason="$1"
  printf 'operator-latency: %s\n' "${failure_reason}" >&2
  exit 1
}

# Same Python fallback pattern as scripts/audit-default-sensor-burden.sh:
# prefer python3, accept any Python >= 3 interpreter named python.
py="${PYTHON3:-python3}"
if ! command -v "${py}" >/dev/null 2>&1; then
  if command -v python >/dev/null 2>&1 && python -c 'import sys; sys.exit(0 if sys.version_info[0] >= 3 else 1)' >/dev/null 2>&1; then
    py=python
  else
    printf 'operator-latency: a Python 3 interpreter is required to write the JSON receipt\n' >&2
    exit 1
  fi
fi

# Allocate the disposable fixture only after interpreter selection succeeds.
run_dir="$(mktemp -d "${ROOT}/target/cargo-allow-operator-latency.XXXXXX")"

# Windows-native Python cannot open POSIX-form paths handed over by this
# shell; convert to the mixed form when the bridge exists (CI Linux is a
# no-op). Same approach as scripts/audit-default-sensor-burden.sh.
py_path() {
  if command -v cygpath >/dev/null 2>&1; then
    cygpath -m "$1"
  else
    printf '%s' "$1"
  fi
}

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d ' ' -f 1
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | cut -d ' ' -f 1
  else
    printf 'operator-latency: no SHA-256 utility is available\n' >&2
    return 1
  fi
}

now_ms() {
  local value
  if value="$(date +%s%N 2>/dev/null)" && [[ "${value}" =~ ^[0-9]+$ ]]; then
    printf '%s' "$(( value / 1000000 ))"
  else
    "${py}" -c 'import time; print(time.time_ns() // 1_000_000)'
  fi
}

utc_day() {
  "${py}" -c 'from datetime import datetime, timezone; print(datetime.now(timezone.utc).date().isoformat())'
}

observe_full_check_day() {
  [[ -n "${full_check_day:-}" ]] || return 0
  local day
  day="$(utc_day)" || fail "cannot read UTC day for full-check controls"
  [[ "${day}" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || fail "invalid UTC day for full-check controls"
  printf '%s\t%s\t%s\n' "$1" "$2" "${day}" >>"${run_dir}/full-check-day.tsv"
  if [[ "${day}" != "${full_check_day}" ]]; then
    full_check_day_changed=1
  fi
}

encode_argv() {
  "${py}" - "$@" <<'PY'
import json
import sys

print(json.dumps(sys.argv[1:], separators=(",", ":")))
PY
}

normalize_json() {
  local source="$1" destination="$2"
  "${py}" - "$(py_path "${source}")" "$(py_path "${destination}")" <<'PY'
import json
import sys
from pathlib import Path

source, destination = sys.argv[1:]
value = json.loads(Path(source).read_text(encoding="utf-8"))
if isinstance(value, dict):
    value.pop("run_id", None)
    value.pop("started_at", None)
Path(destination).write_text(json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n", encoding="utf-8")
PY
}

compare_semantic_json() {
  local left="$1" right="$2" label="$3"
  cmp -s "${left}" "${right}" || fail "${label} semantic JSON differs"
}

why_fixture_command() {
  env -i "${why_env[@]}" "$@"
}

validate_why_probe() {
  "${py}" - "$(py_path "$1")" "$2" <<'PY'
import json
import sys
from pathlib import Path

report = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
finding, outcome = report["finding"], report["outcome"]
if not (report["evaluation"]["scope"] == "full_fallback"
        and finding["path"] == sys.argv[2] and type(finding["line"]) is int and finding["line"] == 1
        and finding["kind"] == "non_rust_file" and finding["family"] == "release_script"
        and finding["status"] == outcome["status"] == "matched"
        and outcome["allow_id"] == "perf-why-probe"):
    sys.exit(1)
PY
}

validate_full_check_json() {
  local report="$1" command_receipt="$2" reference_receipt="$3" audit_report="$4" diagnostic
  if ! diagnostic="$("${py}" - "$(py_path "${report}")" \
    "$(py_path "${command_receipt}")" "$(py_path "${reference_receipt}")" \
    "$(py_path "${audit_report}")" "$(py_path "${ROOT}/docs/schemas/report.schema.json")" <<'PY'
import collections
import json
import sys
from pathlib import Path


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, f"duplicate JSON key: {key}")
        result[key] = value
    return result


def reject_constant(value):
    raise ValueError(f"non-JSON numeric constant: {value}")


def read_object(path):
    value = json.loads(Path(path).read_text(encoding="utf-8"),
                       object_pairs_hook=unique_object, parse_constant=reject_constant)
    require(isinstance(value, dict), "command artifact must be a JSON object")
    return value


def nonnegative_integer(value):
    return type(value) is int and value >= 0


def detail_field(value, rule, definitions, label):
    # Only the existing finding/outcome field rules are needed here. Refuse
    # unsupported constraints instead of silently treating this targeted check
    # as a full JSON Schema implementation.
    require(set(rule) <= {"type", "enum", "minimum", "minLength", "items", "description", "$ref"},
            f"unsupported detail field constraint: {label}")
    if "$ref" in rule:
        require(set(rule) <= {"$ref", "description"} and rule["$ref"].startswith("#/$defs/"),
                f"unsupported detail field reference: {label}")
        detail_field(value, definitions[rule["$ref"][len("#/$defs/"):]], definitions, label)
        return
    if "type" in rule:
        types = rule["type"] if isinstance(rule["type"], list) else [rule["type"]]
        matches = {"string": isinstance(value, str), "integer": type(value) is int,
                   "null": value is None, "array": isinstance(value, list)}
        require(all(kind in matches for kind in types), f"unsupported detail field type: {label}")
        require(any(matches[kind] for kind in types), f"invalid detail field type: {label}")
    if "enum" in rule:
        require(value in rule["enum"], f"invalid detail field value: {label}")
    if value is None:
        return
    if "minimum" in rule:
        require(type(value) is int and value >= rule["minimum"], f"invalid detail field minimum: {label}")
    if "minLength" in rule:
        require(isinstance(value, str) and len(value) >= rule["minLength"],
                f"invalid detail field length: {label}")
    if "items" in rule:
        require(isinstance(value, list), f"invalid detail array: {label}")
        for index, item in enumerate(value):
            detail_field(item, rule["items"], definitions, f"{label}[{index}]")


def detail_records(records, kind, definitions, label):
    rule = definitions[kind]
    require(set(rule) <= {"type", "additionalProperties", "required", "properties", "description"}
            and rule["type"] == "object" and rule["additionalProperties"] is False,
            f"unsupported {kind} detail contract")
    require(isinstance(records, list), f"{label} must be an array")
    for index, record in enumerate(records):
        require(isinstance(record, dict), f"{label}[{index}] must be an object")
        require(set(rule["required"]) <= set(record), f"missing required detail field: {label}[{index}]")
        require(set(record) <= set(rule["properties"]), f"unknown detail field: {label}[{index}]")
        for key, value in record.items():
            detail_field(value, rule["properties"][key], definitions, f"{label}[{index}].{key}")


try:
    report, receipt, reference, audit, report_schema = [read_object(path) for path in sys.argv[1:]]
    for value, schema, command in ((report, "report", "check"), (receipt, "receipt", "check"),
                                   (reference, "receipt", "check"), (audit, "report", "audit")):
        require(type(value["schema_version"]) is int and value["schema_version"] == 1,
                "command artifact schema_version must be 1")
        require(value["schema_id"] == f"cargo-allow.{schema}.v1",
                f"expected cargo-allow.{schema}.v1")
        require(value["tool"] == "cargo-allow" and value["command"] == command,
                f"expected a cargo-allow {command} artifact")
        require(value["status"] == "passed" and value["failed"] is False,
                "expected a passed check result")
    require(receipt["mode"] == reference["mode"] == "no-new", "expected no-new check mode")

    # The preceding Markdown check is the independent format control. Only
    # per-invocation identity is removed; all other receipt fields must agree.
    normalized = []
    for value in (receipt, reference):
        normalized.append({key: item for key, item in value.items()
                           if key not in ("run_id", "started_at")})
    require(json.dumps(normalized[0], sort_keys=True) == json.dumps(normalized[1], sort_keys=True),
            "receipt differs from warm_check semantic result")
    for key in ("claim_boundary", "scanner_limitations", "inventory"):
        require(report[key] == receipt[key], f"report/receipt {key} differs")
    for key in ("source_inventory", "evidence_repair_queues"):
        require((key in report) == (key in receipt) and report.get(key) == receipt.get(key),
                f"report/receipt {key} differs")

    findings, outcomes = report["findings"], report["outcomes"]
    require(isinstance(findings, list) and all(isinstance(item, dict) for item in findings),
            "report findings must be an array of objects")
    require(isinstance(outcomes, list) and all(isinstance(item, dict) for item in outcomes),
            "report outcomes must be an array of objects")
    summary, counts = report["summary"], receipt["counts"]
    require(isinstance(summary, dict) and isinstance(counts, dict), "missing check counts")
    require(all(nonnegative_integer(value) for value in summary.values()),
            "report summary counts must be nonnegative integers")
    require(all(nonnegative_integer(value) for value in counts.values()),
            "receipt counts must be nonnegative integers")
    require(summary["findings"] == len(findings) and summary["outcomes"] == len(outcomes),
            "report arrays differ from summary lengths")
    require({key: value for key, value in summary.items() if key not in ("findings", "outcomes")}
            == counts, "report summary differs from receipt counts")
    if "source_inventory" in report:
        require(nonnegative_integer(report["source_inventory"]["findings"])
                and report["source_inventory"]["findings"] == len(findings),
                "source inventory differs from findings length")
    statuses = ("matched", "new", "expired", "review_due", "location_drift", "stale",
                "ambiguous", "invalid_selector", "evidence_missing",
                "missing_required_field", "baseline_debt")
    observed = collections.Counter()
    for outcome in outcomes:
        require(outcome["status"] in statuses, "report contains an unknown outcome status")
        observed[outcome["status"]] += 1
        index = outcome["finding_index"]
        require(index is None or (nonnegative_integer(index) and index < len(findings)),
                "outcome finding_index is outside the retained findings")
    require(all(observed[status] == counts[status] for status in statuses),
            "report outcomes differ from receipt counts")

    # Audit/NoNew share evaluation and full JSON rendering. Audit alone may
    # add its remediation roadmap. Preserve all remaining content, including
    # detail fields, array order, finding links, messages and scanner context.
    require(report_schema["$id"].endswith("/report.v1.schema.json"), "unexpected report detail schema")
    definitions = report_schema["$defs"]
    for value, label in ((report, "check"), (audit, "first_audit")):
        require(set(report_schema["required"]) <= set(value), f"missing required report field: {label}")
        require(set(value) <= set(report_schema["properties"]), f"unknown report field: {label}")
        detail_records(value["findings"], "finding", definitions, f"{label}.findings")
        detail_records(value["outcomes"], "outcome", definitions, f"{label}.outcomes")
    check_content = {key: value for key, value in report.items() if key != "command"}
    audit_content = {key: value for key, value in audit.items()
                     if key not in ("command", "audit_remediation_roadmap")}
    require(json.dumps(check_content, sort_keys=True) == json.dumps(audit_content, sort_keys=True),
            "full report differs from first_audit semantic content")
except (OSError, UnicodeError, ValueError, TypeError, KeyError) as error:
    print(str(error))
    sys.exit(1)
PY
)"; then
    fail "full_check_json report/receipt validation failed: ${diagnostic}"
  fi
}

relative_path() {
  local path="$1"
  if [[ "${path}" == "${ROOT}/"* ]]; then
    printf '%s' "${path#"${ROOT}/"}"
  else
    printf '%s' "$(basename "${path}")"
  fi
}

native_path() {
  if [[ "${binary,,}" == *.exe ]] && command -v cygpath >/dev/null 2>&1; then
    cygpath -w "$1"
  elif [[ "${binary,,}" == *.exe ]] && command -v wslpath >/dev/null 2>&1; then
    wslpath -w "$1" | tr -d '\r'
  else
    printf '%s' "$1"
  fi
}

# Catastrophic payload ceilings (bytes) for emitted artifacts and captured stdout, keyed
# by sample name as "<artifact-ceiling> <semantic-ceiling>"; '-' disables the
# assertion for that file. These mirror the payload table in
# docs/performance-budgets.md and are catastrophic-regression assertions,
# not the <= 65,536 B advisory agent-read target.
payload_ceilings() {
  case "$1" in
    first_audit | warm_audit) printf '%s\n' '8388608 8388608' ;;
    worklist | agent_loop_worklist) printf '%s\n' '524288 524288' ;;
    worklist_summary) printf '%s\n' '4096 4096' ;;
    check_summary) printf '%s\n' '4096 16384' ;;
    warm_check) printf '%s\n' '- 16384' ;;
    full_check_json) printf '%s\n' '8388608 16384' ;;
    agent_loop_check) printf '%s\n' '16384 16384' ;;
    hooks_wrapped_check | hooks_bare_check) printf '%s\n' '524288 -' ;;
    why_fast_path) printf '%s\n' '8192 8192' ;;
    agent_loop_why_plan) printf '%s\n' '8192 12288' ;;
    agent_loop_add) printf '%s\n' '4096 4096' ;;
    cadence_explicit_date) printf '%s\n' '2097152 2097152' ;;
    incremental_one_file_check) printf '%s\n' '16384 16384' ;;
    delta_compile_moved_pair | delta_compile_unchanged_pair) printf '%s\n' '65536 65536' ;;
    *) printf '%s\n' '- -' ;;
  esac
}

check_payload_ceiling() {
  local name="$1" file="$2" ceiling="$3" bytes
  bytes="$(wc -c <"${file}" | tr -d '[:space:]')"
  (( bytes <= ceiling )) || \
    fail "${name} payload $(basename "${file}") at ${bytes}B exceeded the ${ceiling}B catastrophic payload ceiling"
}

assert_payload_ceilings() {
  local name="$1" artifact="$2" semantic="$3"
  local ceilings
  ceilings="$(payload_ceilings "${name}")"
  if [[ "${ceilings%% *}" != '-' ]]; then
    check_payload_ceiling "${name}" "${artifact}" "${ceilings%% *}"
  fi
  if [[ "${ceilings##* }" != '-' ]]; then
    check_payload_ceiling "${name}" "${semantic}" "${ceilings##* }"
  fi
}

artifact_payload_bytes() {
  wc -c <"$1" | tr -d '[:space:]'
}

# Read one field of the most recent metrics row for a sample name.
sample_field() {
  awk -F '\t' -v name="$1" -v field="$2" '$2 == name { value = $field } END { print value }' "${metrics}"
}

write_receipt() {
  local result="$1" failure="$2"
  "${py}" - "$(py_path "${receipt}")" "$(py_path "${metrics}")" "${profile}" "${hard_ceiling_ms}" \
    "${result}" "${failure}" <<'PY'
import json
import os
import platform
import subprocess
import sys
from pathlib import Path

receipt_path, metrics_path, profile, ceiling, result, failure = sys.argv[1:]

def version(command):
    try:
        return subprocess.check_output(command, text=True, stderr=subprocess.DEVNULL).strip()
    except (OSError, subprocess.CalledProcessError):
        return "unknown"

def records():
    path = Path(metrics_path)
    if not path.is_file():
        return []
    rows = []
    for line in path.read_text(encoding="utf-8").splitlines():
        fields = line.split("\t")
        if len(fields) != 11:
            continue
        phase, name, elapsed, artifact, digest, semantic, semantic_digest, status, argv_json, payload_bytes, semantic_payload_bytes = fields
        try:
            argv = json.loads(argv_json)
        except json.JSONDecodeError:
            continue
        if not isinstance(argv, list) or not all(isinstance(arg, str) for arg in argv):
            continue
        cache_mode = "not_applicable"
        if "--persistent-cache" in argv:
            try:
                cache_mode = argv[argv.index("--persistent-cache") + 1]
            except IndexError:
                cache_mode = "invalid"
        rows.append({
            "name": name,
            "phase": phase,
            "cache_mode": cache_mode,
            "argv": argv,
            "elapsed_ms": int(elapsed) if elapsed else None,
            "status": status,
            "payload_bytes": int(payload_bytes) if payload_bytes else None,
            "semantic_payload_bytes": (
                int(semantic_payload_bytes) if semantic_payload_bytes else None
            ),
            "artifact": {"path": artifact, "sha256": digest} if artifact else None,
            "semantic_artifact": {
                "path": semantic,
                "sha256": semantic_digest,
            } if semantic else None,
        })
    return rows

sample_rows = records()
payload = {
    "schema_version": 4,
    "schema_id": "cargo-allow.operator-latency.v4",
    "tool": "cargo-allow",
    "command": "operator-latency",
    "result": result,
    "binary": {
        "path": os.environ.get("PERF_BINARY_REL", "unknown"),
        "sha256": os.environ.get("PERF_BINARY_SHA256"),
        "profile": profile,
    },
    "host": {
        "os": platform.system(),
        "release": platform.release(),
        "machine": platform.machine(),
        "rustc": version(["rustc", "--version"]),
    },
    "repository": {
        "commit": version(["git", "rev-parse", "HEAD"]),
        "tracked_files": int(os.environ.get("PERF_TRACKED_FILES", "0")),
        "policy_entries": int(os.environ.get("PERF_POLICY_ENTRIES", "0")),
    },
    "sample_policy": {
        "cold_process_samples": sum(row["phase"] == "cold" for row in sample_rows),
        "warm_process_samples": sum(row["phase"] == "warm" for row in sample_rows),
        "targeted_samples": sum(row["phase"] == "targeted" for row in sample_rows),
        "agent_loop_samples": sum(row["phase"] == "agent_loop" for row in sample_rows),
        "cadence_samples": sum(row["phase"] == "cadence" for row in sample_rows),
        "delta_samples": sum(row["phase"] == "delta" for row in sample_rows),
        "incremental_samples": sum(row["phase"] == "incremental" for row in sample_rows),
        "cache_mode_samples": {
            mode: sum(row["cache_mode"] == mode for row in sample_rows)
            for mode in ("on", "off", "not_applicable")
        },
    },
    "budget": {
        "name": "operator_loop_hard_ceiling",
        "kind": "catastrophic_regression",
        "ceiling_ms": int(ceiling),
        "disposition": "passed" if result == "pass" else "failed",
    },
    "samples": sample_rows,
    "claim_boundary": [
        "selected_repository_fixture",
        "end_to_end_wall_clock",
        "semantic_artifact_verified",
        "persistent_cache_phase_compared",
        "binary_and_profile_identified",
        "payload_bytes_recorded_per_sample",
        "semantic_artifact_bytes_recorded_per_sample",
        "agent_loop_composite_steps_attributable",
        "cadence_delta_and_one_file_incremental_families_measured",
    ],
    "limitations": [
        "first_process_sample is not an operating-system-cold cache measurement",
        "advisory product targets are not blocking in this harness",
        "receipt does not establish latency on every repository or machine",
        "off phase verifies no persistent-store creation, not absence of filesystem reads",
        "payload ceilings are catastrophic artifact-size assertions, not agent-read advisory targets",
        "hooks_overhead_ms is a paired same-host difference and carries host noise",
    ],
}
agent_loop_path = os.environ.get("PERF_AGENT_LOOP_SUMMARY", "")
utc_retries = int(os.environ.get("PERF_UTC_RETRIES", "0"))
if utc_retries:
    payload["limitations"].append(
        f"full-check UTC retry count: {utc_retries}; discarded attempts are retained under "
        "utc-rollover-attempt-N; retry timings, including first_audit, may have warmer filesystem caches"
    )
if agent_loop_path and Path(agent_loop_path).is_file():
    payload["agent_loop"] = json.loads(Path(agent_loop_path).read_text(encoding="utf-8"))
if failure:
    payload["failure"] = {"kind": "instrument_failure", "message": failure}
Path(receipt_path).write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
PY
}

finish() {
  local exit_code="$?"
  if [[ "${exit_code}" -ne 0 ]]; then
    write_receipt "failed" "${failure_reason:-instrument failure}"
  fi
  rm -rf "${run_dir}"
}
trap finish EXIT

[[ "${profile}" == "debug" || "${profile}" == "release" ]] || \
  fail "PROFILE must be debug or release"
[[ "${hard_ceiling_ms}" =~ ^[0-9]+$ ]] || \
  fail "HARD_CEILING_MS must be a non-negative integer"
[[ -n "${py}" ]] && command -v "${py}" >/dev/null 2>&1 || \
  fail "a Python 3 interpreter is required to write the JSON receipt"
command -v sha256sum >/dev/null 2>&1 || command -v shasum >/dev/null 2>&1 || \
  fail "no SHA-256 utility is available"

binary="${CARGO_ALLOW_BIN:-}"
if [[ -z "${binary}" ]]; then
  log "building cargo-allow ${profile} binary"
  build_args=(-p cargo-allow --bin cargo-allow --locked)
  if [[ "${profile}" == "release" ]]; then
    build_args+=(--release)
  fi
  cargo build "${build_args[@]}" || fail "cargo build failed"
  binary="${ROOT}/target/${profile}/cargo-allow"
fi
# MSYS-family shells resolve the suffix transparently, but native path
# consumers (hooks run --binary) need the literal on-disk .exe name.
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*)
    if [[ -e "${binary}.exe" ]]; then
      binary="${binary}.exe"
    fi
    [[ -e "${binary}" ]] || fail "cargo-allow binary is not executable: ${binary}"
    ;;
  *)
    # On Unix honor a usable literal override before considering its suffix.
    # A directory's search permission does not make it an executable file.
    if [[ ! -f "${binary}" || ! -x "${binary}" ]]; then
      [[ -f "${binary}.exe" && -x "${binary}.exe" ]] || \
        fail "cargo-allow binary is not executable: ${binary}"
      binary="${binary}.exe"
    fi
    ;;
esac

# Resolve the selected file before any sample changes directory. Normalize
# Windows drive/backslash spelling when running under MSYS.
if command -v cygpath >/dev/null 2>&1; then
  binary="$(cygpath -u "${binary}")" || fail "cannot resolve cargo-allow binary path"
fi
# Prefix relative paths without normalizing symlink/.. lookup semantics.
if [[ "${binary}" != /* ]]; then
  binary="${ROOT}/${binary}"
fi

PERF_BINARY_REL="$(relative_path "${binary}")"
PERF_BINARY_SHA256="$(sha256_file "${binary}")"
PERF_TRACKED_FILES="$(git ls-files | wc -l | tr -d '[:space:]')"
PERF_POLICY_ENTRIES="$(grep -c '^\[\[allow\]\]' policy/allow.toml 2>/dev/null || printf '0')"
export PERF_BINARY_REL PERF_BINARY_SHA256 PERF_TRACKED_FILES PERF_POLICY_ENTRIES

record_skipped() {
  local phase="$1" name="$2"
  shift 2
  local argv_json
  argv_json="$(encode_argv "$@")"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "${phase}" "${name}" "" "" "" "" "" "skipped" "${argv_json}" "" "" >>"${metrics}"
}

measure() {
  local phase="$1" name="$2" artifact_rel="$3" semantic_rel="$4" marker="$5"
  shift 5
  # POSTURE_OK=1 (via measure_posture) accepts exit 1 with a rendered
  # report: a diff against the parent may legitimately fail on
  # posture (this PR's own policy changes); the latency sample is
  # still valid. Infrastructure failures (other exits, missing
  # output) still fail.
  local posture_ok="${POSTURE_OK:-0}"
  local artifact="${output_dir}/${artifact_rel}"
  local semantic="${output_dir}/${semantic_rel}"
  local stdout_path="${run_dir}/${name}.stdout"
  local stderr_path="${run_dir}/${name}.stderr"
  local start end elapsed digest semantic_digest payload_bytes argv_json
  local semantic_payload_bytes

  rm -f "${artifact}" "${semantic}"
  mkdir -p "$(dirname "${artifact}")" "$(dirname "${semantic}")"
  argv_json="$(encode_argv "$@")"
  observe_full_check_day "${name}" "before"
  local -a executable=("${binary}")
  if [[ "${name}" == "why_fast_path" ]]; then
    executable=(why_fixture_command "${binary}")
  fi
  start="$(now_ms)"
  local rc=0
  "${executable[@]}" "$@" >"${stdout_path}" 2>"${stderr_path}" || rc=$?
  if (( rc != 0 )) && { (( rc != 1 )) || [[ "${posture_ok}" != "1" ]]; }; then
    cat "${stdout_path}" >&2
    cat "${stderr_path}" >&2
    fail "${name} command failed (exit ${rc})"
  fi
  end="$(now_ms)"
  observe_full_check_day "${name}" "after"
  elapsed=$(( end - start ))
  [[ -s "${artifact}" ]] || fail "${name} did not produce ${artifact_rel}"
  [[ -s "${semantic}" ]] || fail "${name} did not produce ${semantic_rel}"
  if (( rc == 0 )); then
    grep -Fq "${marker}" "${semantic}" || \
      fail "${name} semantic result did not contain expected marker: ${marker}"
  else
    grep -Fq "${marker%%passed*}" "${semantic}" || \
      fail "${name} posture-failed output still needs a rendered result marker"
  fi
  if [[ "${name}" == "why_fast_path" ]]; then
    validate_why_probe "${semantic}" "${why_probe}" || fail "why_fast_path did not match the expected fixture allowance"
  fi
  if (( elapsed > hard_ceiling_ms )); then
    fail "${name} exceeded the ${hard_ceiling_ms}ms catastrophic ceiling (${elapsed}ms)"
  fi
  digest="$(sha256_file "${artifact}")"
  semantic_digest="$(sha256_file "${semantic}")"
  assert_payload_ceilings "${name}" "${artifact}" "${semantic}"
  payload_bytes="$(artifact_payload_bytes "${artifact}")"
  semantic_payload_bytes="$(artifact_payload_bytes "${semantic}")"
  if [[ -n "${full_check_day}" ]]; then
    # Retain measured values even when the attempt cannot be admitted. These
    # rows never enter the final receipt; archive paths resolve from the archive.
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
      "${phase}" "${name}" "${elapsed}" "${artifact_rel}" "${digest}" \
      "${semantic_rel}" "${semantic_digest}" "observed_not_admitted" "${argv_json}" \
      "${payload_bytes}" "${semantic_payload_bytes}" >>"${run_dir}/full-check-measurements.tsv"
  fi
  # A report pair evaluated across UTC days is not a comparable sample.
  # Keep ordinary command/marker/ceiling failures above as immediate failures.
  if [[ "${full_check_day_changed:-0}" == "1" ]]; then
    log "${name}: UTC day changed; withholding this attempt from admission"
    return 0
  fi
  if [[ "${name}" == "full_check_json" ]]; then
    validate_full_check_json "${artifact}" "${semantic}" \
      "${artifact_dir}/warm-check.receipt.json" "${artifact_dir}/first-audit.json"
  fi
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "${phase}" "${name}" "${elapsed}" "${artifact_rel}" "${digest}" \
    "${semantic_rel}" "${semantic_digest}" "passed" "${argv_json}" \
    "${payload_bytes}" "${semantic_payload_bytes}" >>"${metrics}"
  log "${name}: ${elapsed}ms"
}

measure_posture() {
  POSTURE_OK=1 measure "$@"
}

# Retain the full population and every actual bounded CLI page. The measured
# read is page one, or all pages through the observed agent-loop probe. Full
# traversal/qualification costs remain explicit in the coverage companion.
measure_worklist_pages() {
  local phase="$1" name="$2" scan_root="$3" probe="${4:-}"
  local retained="${artifact_dir}/${name}-pages"
  local in_dir="${retained}"
  if [[ "${phase}" == "agent_loop" ]]; then
    in_dir="${scan_root}/.measurement/${name}-pages"
  fi
  [[ ! -e "${retained}" ]] || fail "refusing to replace ${name} page evidence"
  local args=(--binary "$(py_path "${binary}")" --root "$(py_path "${scan_root}")"
    --output-dir "$(py_path "${in_dir}")" --ceiling-ms "${hard_ceiling_ms}")
  if [[ -n "${probe}" ]]; then args+=(--routing-probe "${probe}"); fi
  local rc=0
  "${py}" "$(py_path "${ROOT}/scripts/qualify-worklist-pages.py")" "${args[@]}" \
    >"${run_dir}/${name}-pages.tsv" || rc=$?
  # Retain partial diagnostics on failure too; never publish a passed sample
  # without the production consumer's complete coverage validation.
  if [[ "${in_dir}" != "${retained}" && -d "${in_dir}" ]]; then
    cp -R "${in_dir}" "${retained}"
  fi
  (( rc == 0 )) || fail "${name} page qualification failed (exit ${rc})"
  local selected elapsed
  IFS=$'\t' read -r selected elapsed <"${run_dir}/${name}-pages.tsv"
  local artifact_rel="artifacts/${name}-pages/${selected}"
  local semantic_rel="artifacts/${name}-pages/coverage.json"
  local artifact="${output_dir}/${artifact_rel}" semantic="${output_dir}/${semantic_rel}"
  assert_payload_ceilings "${name}" "${artifact}" "${semantic}"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "${phase}" "${name}" "${elapsed}" "${artifact_rel}" "$(sha256_file "${artifact}")" \
    "${semantic_rel}" "$(sha256_file "${semantic}")" "passed" \
    "$(encode_argv qualify-worklist-pages --limit 25 --routing-probe "${probe:-none}")" \
    "$(artifact_payload_bytes "${artifact}")" "$(artifact_payload_bytes "${semantic}")" >>"${metrics}"
  log "${name}: ${elapsed}ms bounded routing; full population/traversal retained"
}

# One agent-loop composite step (#4366): same measurement contract as
# measure(), executed inside the writable full-scale fixture clone so the
# routed work item, plan artifact, applied entry, and green gate all bind to
# the clone's own ledger. Command artifacts are written under the clone's
# .measurement/ directory (check/summary outputs must stay inside the scan
# root) and copied out to the receipt artifact directory afterwards.
measure_agent_step() {
  local name="$1" artifact_rel="$2" semantic_rel="$3" marker="$4"
  shift 4
  local artifact="${output_dir}/${artifact_rel}"
  local semantic="${output_dir}/${semantic_rel}"
  local in_artifact="${agent_loop_root}/.measurement/$(basename "${artifact_rel}")"
  local in_semantic="${agent_loop_root}/.measurement/$(basename "${semantic_rel}")"
  local stdout_path="${run_dir}/${name}.stdout"
  local stderr_path="${run_dir}/${name}.stderr"
  local start end elapsed digest semantic_digest payload_bytes argv_json
  local semantic_payload_bytes

  rm -f "${in_artifact}" "${in_semantic}" "${artifact}" "${semantic}"
  mkdir -p "${agent_loop_root}/.measurement" \
    "$(dirname "${artifact}")" "$(dirname "${semantic}")"
  argv_json="$(encode_argv "$@")"
  start="$(now_ms)"
  local rc=0
  (
    cd "${agent_loop_root}" &&
      env -u GIT_DIR -u GIT_WORK_TREE "${binary}" "$@"
  ) >"${stdout_path}" 2>"${stderr_path}" || rc=$?
  if (( rc != 0 )); then
    cat "${stdout_path}" >&2
    cat "${stderr_path}" >&2
    fail "${name} agent-loop step failed (exit ${rc})"
  fi
  end="$(now_ms)"
  elapsed=$(( end - start ))
  [[ -s "${in_artifact}" ]] || fail "${name} did not produce $(basename "${artifact_rel}")"
  [[ -s "${in_semantic}" ]] || fail "${name} did not produce $(basename "${semantic_rel}")"
  grep -Fq "${marker}" "${in_semantic}" || \
    fail "${name} semantic result did not contain expected marker: ${marker}"
  if (( elapsed > hard_ceiling_ms )); then
    fail "${name} exceeded the ${hard_ceiling_ms}ms catastrophic ceiling (${elapsed}ms)"
  fi
  cp "${in_artifact}" "${artifact}"
  cp "${in_semantic}" "${semantic}"
  digest="$(sha256_file "${artifact}")"
  semantic_digest="$(sha256_file "${semantic}")"
  assert_payload_ceilings "${name}" "${artifact}" "${semantic}"
  payload_bytes="$(artifact_payload_bytes "${artifact}")"
  semantic_payload_bytes="$(artifact_payload_bytes "${semantic}")"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "${MEASURE_PHASE:-agent_loop}" "${name}" "${elapsed}" "${artifact_rel}" "${digest}" \
    "${semantic_rel}" "${semantic_digest}" "passed" "${argv_json}" \
    "${payload_bytes}" "${semantic_payload_bytes}" >>"${metrics}"
  log "${name}: ${elapsed}ms"
}

# Paired hooks-run sample (#4366): the wrapped child is the exact closed
# `check --mode no-new` command, so the sample's machine artifact is the
# forwarded child stdout captured in the receipt artifact directory.
measure_hooks_sample() {
  local name="$1" artifact_rel="$2" marker="$3"
  shift 3
  local artifact="${output_dir}/${artifact_rel}"
  local stderr_path="${run_dir}/${name}.stderr"
  local start end elapsed digest payload_bytes argv_json
  local semantic_payload_bytes

  rm -f "${artifact}"
  mkdir -p "$(dirname "${artifact}")"
  argv_json="$(encode_argv "$@")"
  start="$(now_ms)"
  local rc=0
  (
    cd "${agent_loop_root}" &&
      env -u GIT_DIR -u GIT_WORK_TREE "${binary}" "$@"
  ) >"${artifact}" 2>"${stderr_path}" || rc=$?
  if (( rc != 0 )); then
    cat "${artifact}" >&2
    cat "${stderr_path}" >&2
    fail "${name} hooks sample failed (exit ${rc})"
  fi
  end="$(now_ms)"
  elapsed=$(( end - start ))
  [[ -s "${artifact}" ]] || fail "${name} did not produce ${artifact_rel}"
  grep -Fq "${marker}" "${artifact}" || \
    fail "${name} semantic result did not contain expected marker: ${marker}"
  if (( elapsed > hard_ceiling_ms )); then
    fail "${name} exceeded the ${hard_ceiling_ms}ms catastrophic ceiling (${elapsed}ms)"
  fi
  digest="$(sha256_file "${artifact}")"
  assert_payload_ceilings "${name}" "${artifact}" "${artifact}"
  payload_bytes="$(artifact_payload_bytes "${artifact}")"
  # The paired hooks sample's machine artifact is also its semantic result,
  # so both recorded byte counts describe the same retained file.
  semantic_payload_bytes="${payload_bytes}"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "agent_loop" "${name}" "${elapsed}" "${artifact_rel}" "${digest}" \
    "${artifact_rel}" "${digest}" "passed" "${argv_json}" \
    "${payload_bytes}" "${semantic_payload_bytes}" >>"${metrics}"
  log "${name}: ${elapsed}ms"
}

fixture_root="${run_dir}/cache-fixture"
mkdir -p "${fixture_root}/src" "${fixture_root}/policy"
printf '%s\n' 'fn measured(value: Option<u8>) -> u8 { value.unwrap() }' >"${fixture_root}/src/lib.rs"
cat >"${fixture_root}/policy/allow.toml" <<'EOF'
schema_version = 1

[workspace]
ignored = []
generated = []
EOF
env -u GIT_DIR -u GIT_WORK_TREE git -C "${fixture_root}" init -q || fail "cache fixture git init failed"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${fixture_root}" config user.email cargo-allow@example.invalid || fail "cache fixture git email failed"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${fixture_root}" config user.name cargo-allow || fail "cache fixture git name failed"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${fixture_root}" add --all || fail "cache fixture git add failed"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${fixture_root}" commit -qm measurement || fail "cache fixture git commit failed"

measure_cache_phase() {
  local phase="$1" name="$2" mode="$3"
  local report_rel="artifacts/${name}.report.json"
  local receipt_rel="artifacts/${name}.receipt.json"
  local semantic_report_rel="artifacts/${name}.semantic-report.json"
  local semantic_receipt_rel="artifacts/${name}.semantic-receipt.json"
  local report="${output_dir}/${report_rel}"
  local receipt="${output_dir}/${receipt_rel}"
  local semantic_report="${output_dir}/${semantic_report_rel}"
  local semantic_receipt="${output_dir}/${semantic_receipt_rel}"
  local stdout_path="${run_dir}/${name}.stdout"
  local stderr_path="${run_dir}/${name}.stderr"
  local fixture_artifact_dir="${fixture_root}/.measurement"
  local fixture_report="${fixture_artifact_dir}/${name}.report.json"
  local fixture_receipt="${fixture_artifact_dir}/${name}.receipt.json"
  local fixture_root_arg="$(native_path "${fixture_root}")"
  local fixture_report_arg="$(native_path "${fixture_report}")"
  local fixture_receipt_arg="$(native_path "${fixture_receipt}")"
  local start end elapsed rc=0 digest semantic_digest payload_bytes argv_json
  local semantic_payload_bytes
  local -a argv=(check --root "${fixture_root_arg}" --config policy/allow.toml
    --persistent-cache "${mode}" --format json --receipt "${fixture_receipt_arg}"
    --output "${fixture_report_arg}")
  mkdir -p "${fixture_artifact_dir}"
  argv_json="$(encode_argv "${argv[@]}")"
  start="$(now_ms)"
  "${binary}" "${argv[@]}" >"${stdout_path}" 2>"${stderr_path}" || rc=$?
  if (( rc != 1 )); then
    cat "${stdout_path}" >&2
    cat "${stderr_path}" >&2
    fail "${name} cache phase failed (exit ${rc})"
  fi
  end="$(now_ms)"
  elapsed=$(( end - start ))
  [[ -s "${fixture_report}" && -s "${fixture_receipt}" ]] || fail "${name} cache phase omitted report/receipt"
  cp "${fixture_report}" "${report}"
  cp "${fixture_receipt}" "${receipt}"
  normalize_json "${report}" "${semantic_report}"
  normalize_json "${receipt}" "${semantic_receipt}"
  grep -Fq 'src/lib.rs' "${semantic_report}" || fail "${name} omitted the measured source path"
  grep -Fq '"family":"unwrap"' "${semantic_report}" || fail "${name} omitted the measured unwrap finding"
  (( elapsed <= hard_ceiling_ms )) || fail "${name} exceeded the ${hard_ceiling_ms}ms catastrophic ceiling"
  digest="$(sha256_file "${report}")"
  semantic_digest="$(sha256_file "${semantic_report}")"
  payload_bytes="$(artifact_payload_bytes "${report}")"
  semantic_payload_bytes="$(artifact_payload_bytes "${semantic_report}")"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' \
    "${phase}" "${name}" "${elapsed}" "${report_rel}" "${digest}" \
    "${semantic_report_rel}" "${semantic_digest}" "passed" "${argv_json}" \
    "${payload_bytes}" "${semantic_payload_bytes}" >>"${metrics}"
}

cache_dir="${fixture_root}/target/cargo-allow/cache"
[[ ! -e "${cache_dir}" ]] || fail "cache fixture unexpectedly had a preexisting store"
measure_cache_phase "cold" "cache_cold_on" "on"
[[ -s "${cache_dir}/scan-cache.v2.bin" ]] || fail "cold-on did not create the persistent store"
measure_cache_phase "warm" "cache_warm_on" "on"
[[ -s "${cache_dir}/scan-cache.v2.bin" ]] || fail "warm-on lost the persistent store"
rm -rf "${cache_dir}"
measure_cache_phase "targeted" "cache_disabled_off" "off"
[[ ! -e "${cache_dir}" ]] || fail "off mode created a persistent store"
compare_semantic_json "${artifact_dir}/cache_cold_on.semantic-report.json" \
  "${artifact_dir}/cache_warm_on.semantic-report.json" "cold/warm report"
compare_semantic_json "${artifact_dir}/cache_cold_on.semantic-report.json" \
  "${artifact_dir}/cache_disabled_off.semantic-report.json" "on/off report"
compare_semantic_json "${artifact_dir}/cache_cold_on.semantic-receipt.json" \
  "${artifact_dir}/cache_warm_on.semantic-receipt.json" "cold/warm receipt"
compare_semantic_json "${artifact_dir}/cache_cold_on.semantic-receipt.json" \
  "${artifact_dir}/cache_disabled_off.semantic-receipt.json" "on/off receipt"

measure_full_check_family() {
  local full_check_day full_check_day_changed attempt retained name
  local prefix="${run_dir}/full-check-prefix.tsv"
  cp "${metrics}" "${prefix}" || fail "cannot retain pre-existing measurement rows"
  for attempt in 1 2; do
    full_check_day="$(utc_day)" || fail "cannot read UTC day for full-check controls"
    [[ "${full_check_day}" =~ ^[0-9]{4}-[0-9]{2}-[0-9]{2}$ ]] || fail "invalid UTC day for full-check controls"
    full_check_day_changed=0
    printf 'attempt\t%s\t%s\n' "${attempt}" "${full_check_day}" >"${run_dir}/full-check-day.tsv"
    : >"${run_dir}/full-check-measurements.tsv"

    log "measuring first process audit"
    measure "cold" "first_audit" \
      "artifacts/first-audit.json" "artifacts/first-audit.json" \
      '"status": "passed"' \
      audit --format json --output "${artifact_dir}/first-audit.json"

    log "measuring warm no-new check"
    measure "warm" "warm_check" \
      "artifacts/warm-check.md" "artifacts/warm-check.receipt.json" \
      '"failed": false' \
      check --mode no-new --format markdown \
      --receipt "${artifact_dir}/warm-check.receipt.json" \
      --output "${artifact_dir}/warm-check.md"

    log "measuring warm full check JSON report and receipt"
    measure "warm" "full_check_json" \
      "artifacts/full-check.json" "artifacts/full-check.receipt.json" \
      '"failed": false' \
      check --mode no-new --format json \
      --receipt "${artifact_dir}/full-check.receipt.json" \
      --output "${artifact_dir}/full-check.json"

    [[ "${full_check_day_changed}" == "1" ]] || return 0
    retained="${output_dir}/utc-rollover-attempt-${attempt}"
    mkdir "${retained}" || fail "cannot exclusively retain UTC rollover attempt ${attempt}"
    mkdir "${retained}/artifacts" || fail "cannot retain UTC rollover artifact directory"
    for name in first-audit.json warm-check.md warm-check.receipt.json full-check.json full-check.receipt.json; do
      cp "${artifact_dir}/${name}" "${retained}/artifacts/${name}" || fail "cannot retain UTC rollover artifact ${name}"
    done
    for name in first_audit warm_check full_check_json; do
      cp "${run_dir}/${name}.stdout" "${run_dir}/${name}.stderr" "${retained}/" || \
        fail "cannot retain UTC rollover command output ${name}"
    done
    cp "${run_dir}/full-check-day.tsv" "${retained}/day-observations.tsv" || fail "cannot retain UTC observations"
    cp "${run_dir}/full-check-measurements.tsv" "${retained}/samples.tsv" || fail "cannot retain UTC rollover measurement rows"
    cp "${prefix}" "${metrics}" || fail "cannot restore pre-existing measurement rows"
    [[ "${attempt}" == "1" ]] || fail "UTC day changed during both full-check attempts; use a fresh output directory to rerun"
    PERF_UTC_RETRIES=1
    log "UTC day changed; retained attempt ${attempt}; retrying all three controls (filesystem caches may be warmer)"
  done
}

measure_full_check_family

log "measuring targeted why"
why_root="${run_dir}/why-fixture"
why_probe="scripts/perf-why-release-probe.sh"
# Build one private Git environment for setup and the timed CLI before timing.
why_home="${run_dir}/why-home"
mkdir -p "${why_home}/cargo"
why_env=(
  "PATH=${PATH}"
  "HOME=${why_home}" "USERPROFILE=${why_home}" "CARGO_HOME=${why_home}/cargo"
  GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL=/dev/null
  GIT_TERMINAL_PROMPT=0 GIT_OPTIONAL_LOCKS=0
  LANG=C LC_ALL=C
)
# Keep the selected executable's loader paths and explicit CLI settings,
# including the distinction between unset and empty. Never import Git selectors.
for why_var in LD_LIBRARY_PATH DYLD_LIBRARY_PATH DYLD_FALLBACK_LIBRARY_PATH \
  CARGO_ALLOW_REDACT_IDENTITY CARGO_ALLOW_QUIET NO_COLOR CLICOLOR_FORCE CARGO_TERM_COLOR; do
  if [[ -v "${why_var}" ]]; then
    why_env+=("${why_var}=${!why_var}")
  fi
done
if command -v cygpath >/dev/null 2>&1; then
  why_env+=("SYSTEMROOT=${SYSTEMROOT:-C:\\Windows}" "TEMP=${why_home}" "TMP=${why_home}")
fi
why_fixture_command git clone --shared --quiet "${ROOT}" "${why_root}" ||
  fail "why fixture clone failed"
[[ ! -e "${why_root}/${why_probe}" ]] || fail "why fixture path already exists"
printf '%s\n' '#!/bin/sh' >"${why_root}/${why_probe}"
why_fixture_command git -C "${why_root}" add -- "${why_probe}"
cat >>"${why_root}/policy/allow.toml" <<EOF

[[allow]]
id = "perf-why-probe"
kind = "non_rust_file"
family = "release_script"
path = "${why_probe}"
owner = "perf"
classification = "release_automation_script"
reason = "Synthetic tracked script for the operator-latency benchmark."
evidence = ["doc:docs/performance-budgets.md"]
expires = "9999-12-31"

[allow.selector]
ast_kind = "tracked_file"
target_fingerprint = "sh"
glob = "${why_probe}"

[allow.last_seen]
line = 1
column = 1
EOF
measure "targeted" "why_fast_path" \
  "artifacts/why-fast-path.json" "artifacts/why-fast-path.json" \
  '"status": "matched"' \
  why --root "$(native_path "${why_root}")" --kind non_rust_file --path "${why_probe}" --line 1 \
  --format json --output "${artifact_dir}/why-fast-path.json"

log "measuring worklist"
measure_worklist_pages "targeted" "worklist" "${ROOT}"

if git rev-parse --verify HEAD~1 >/dev/null 2>&1; then
  log "measuring diff against HEAD~1"
  measure_posture "targeted" "diff_base" \
    "artifacts/diff-base.md" "artifacts/diff-base.md" \
    '**Result:** passed' \
    diff --base HEAD~1 --format markdown --output "${artifact_dir}/diff-base.md"
else
  log "skipping diff: HEAD~1 is unavailable"
  record_skipped "targeted" "diff_base" \
    diff --base HEAD~1 --format markdown --output "${artifact_dir}/diff-base.md"
fi

log "measuring warm audit"
measure "warm" "warm_audit" \
  "artifacts/warm-audit.json" "artifacts/warm-audit.json" \
  '"status": "passed"' \
  audit --format json --output "${artifact_dir}/warm-audit.json"

log "measuring worklist command summary projection"
measure "targeted" "worklist_summary" \
  "artifacts/worklist-summary.json" "artifacts/worklist-summary.json" \
  '"schema_id": "cargo-allow.core-command-summary.v1"' \
  worklist --command-summary-output "${artifact_dir}/worklist-summary.json"

log "measuring check command summary projection"
measure "targeted" "check_summary" \
  "artifacts/check-summary.json" "artifacts/check-summary.receipt.json" \
  '"failed": false' \
  check --mode no-new --format markdown \
  --receipt "${artifact_dir}/check-summary.receipt.json" \
  --output "${artifact_dir}/check-summary.md" \
  --command-summary-output "${artifact_dir}/check-summary.json"
grep -Fq '"schema_id": "cargo-allow.core-command-summary.v1"' \
  "${artifact_dir}/check-summary.json" || \
  fail "check_summary did not produce the command summary schema"

# --- Agentic-surface suite (#4366) -----------------------------------------
#
# The composite fixture mirrors the measure_cache_phase fixture pattern at
# full repo scale: one writable `git clone --shared` copy of this repository
# inside run_dir, with a fresh unreceipted unwrap probe committed on top.
# The clone is torn down with run_dir on exit, so every harness run measures
# the 4-command repair sequence against a fixture reset to the same probe
# state, and the real repository tree is never modified.

agent_loop_root="${run_dir}/agent-loop-fixture"
log "preparing agent-loop fixture clone"
env -u GIT_DIR -u GIT_WORK_TREE git clone --shared --quiet "${ROOT}" "${agent_loop_root}" ||
  fail "agent-loop fixture clone failed"
printf '%s\n' \
  'pub fn agent_loop_probe(value: Option<u8>) -> u8 {' \
  '    value.unwrap()' \
  '}' >"${agent_loop_root}/crates/cargo-allow/src/agent_loop_probe.rs"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" \
  add crates/cargo-allow/src/agent_loop_probe.rs ||
  fail "agent-loop probe git add failed"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" \
  -c user.email=cargo-allow@example.invalid -c user.name=cargo-allow-perf \
  commit -qm agent-loop-probe || fail "agent-loop probe git commit failed"

log "measuring agent-loop composite (worklist -> why --plan -> add --from-plan --update -> check)"
composite_start="$(now_ms)"
measure_worklist_pages "agent_loop" "agent_loop_worklist" "${agent_loop_root}" \
  "crates/cargo-allow/src/agent_loop_probe.rs"
measure_agent_step "agent_loop_why_plan" \
  "artifacts/agent-loop-why.json" "artifacts/agent-loop-plan.json" \
  'cargo-allow.add-finding-plan.v1' \
  why --kind panic --path crates/cargo-allow/src/agent_loop_probe.rs --line 2 \
  --format json --output .measurement/agent-loop-why.json \
  --plan .measurement/agent-loop-plan.json
grep -Fq 'agent_loop_probe.rs' "${artifact_dir}/agent-loop-plan.json" || \
  fail "agent_loop_why_plan did not bind the probe finding"
measure_agent_step "agent_loop_add" \
  "artifacts/agent-loop-add-summary.json" "artifacts/agent-loop-add-summary.json" \
  'add-plan-application' \
  add --from-plan .measurement/agent-loop-plan.json --update \
  --owner core --reason "agent-loop composite measurement probe" \
  --evidence issue:4366 --summary-format json \
  --summary-output .measurement/agent-loop-add-summary.json
grep -Fq 'added_allow_id' "${artifact_dir}/agent-loop-add-summary.json" || \
  fail "agent_loop_add summary omitted the applied entry id"
measure_agent_step "agent_loop_check" \
  "artifacts/agent-loop-check.receipt.json" "artifacts/agent-loop-check.receipt.json" \
  '"failed": false' \
  check --mode no-new --format markdown \
  --receipt .measurement/agent-loop-check.receipt.json \
  --output .measurement/agent-loop-check.md
composite_total=$(( $(now_ms) - composite_start ))
log "agent-loop composite total: ${composite_total}ms"

log "measuring paired hooks run wrapper overhead"
hooks_binary="$(native_path "${binary}")"
hooks_digest="$("${binary}" tool identity --format json |
  "${py}" -c 'import json, sys; print(json.load(sys.stdin)["executable_digest"])')"
[[ "${hooks_digest}" == sha256:v1:* ]] || \
  fail "tool identity did not return an executable digest for hooks run"
measure_hooks_sample "hooks_wrapped_check" "artifacts/hooks-wrapped-check.md" \
  'Result: passed' \
  hooks run --binary "${hooks_binary}" --digest "${hooks_digest}" \
  --mode explicit-tool-under-test -- check --mode no-new
measure_hooks_sample "hooks_bare_check" "artifacts/hooks-bare-check.md" \
  'Result: passed' \
  check --mode no-new

log "recording agent-loop attribution rows"
: >"${run_dir}/agent-loop.steps.tsv"
for step in agent_loop_worklist agent_loop_why_plan agent_loop_add agent_loop_check; do
  printf '%s\t%s\t%s\t%s\n' \
    "${step}" "$(sample_field "${step}" 3)" "$(sample_field "${step}" 10)" \
    "$(sample_field "${step}" 11)" \
    >>"${run_dir}/agent-loop.steps.tsv"
done
added_allow_id="$("${py}" -c 'import json, sys; print(json.load(sys.stdin).get("added_allow_id") or "")' \
  <"$(py_path "${artifact_dir}/agent-loop-add-summary.json")")"
"${py}" - \
  "$(py_path "${output_dir}/.agent-loop.summary.json")" \
  "${added_allow_id}" "${composite_total}" \
  "$(sample_field hooks_wrapped_check 3)" "$(sample_field hooks_bare_check 3)" \
  "$(py_path "${run_dir}/agent-loop.steps.tsv")" <<'PY'
import json
import sys
from pathlib import Path

out_path, added_allow_id, total, wrapped, bare, steps_path = sys.argv[1:7]
steps = []
for line in Path(steps_path).read_text(encoding="utf-8").splitlines():
    name, elapsed, payload, semantic_payload = line.split("\t")
    steps.append({
        "sample": name,
        "elapsed_ms": int(elapsed),
        "payload_bytes": int(payload) if payload else None,
        "semantic_payload_bytes": int(semantic_payload) if semantic_payload else None,
    })
wrapped_ms = int(wrapped)
bare_ms = int(bare)
summary = {
    "composite": {
        "name": "agent_loop_composite",
        "added_allow_id": added_allow_id or None,
        "steps": steps,
        "total_elapsed_ms": int(total),
    },
    "hooks_overhead": {
        "wrapped_sample": "hooks_wrapped_check",
        "bare_sample": "hooks_bare_check",
        "wrapped_elapsed_ms": wrapped_ms,
        "bare_elapsed_ms": bare_ms,
        "overhead_ms": wrapped_ms - bare_ms,
    },
}
Path(out_path).write_text(json.dumps(summary, sort_keys=True, separators=(",", ":")) + "\n", encoding="utf-8")
PY
PERF_AGENT_LOOP_SUMMARY="$(py_path "${output_dir}/.agent-loop.summary.json")"
export PERF_AGENT_LOOP_SUMMARY

# --- #4339 families: cadence, one-file incremental, committed delta --------
#
# Three command families the original matrix predated. All run inside the
# same disposable full-scale clone as the agent-loop composite and record
# the same 11-column metrics contract, tagged with their own phase so the
# receipt's semantic denominator names the family, not just the label.

log "measuring explicit-date cadence at full-ledger scale"
MEASURE_PHASE="cadence" measure_agent_step "cadence_explicit_date" \
  "artifacts/cadence-explicit-date.json" "artifacts/cadence-explicit-date.json" \
  '"schema_id": "cargo-allow.cadence.v1"' \
  cadence --as-of "$(date -u +%F)" --format json \
  --output .measurement/cadence-explicit-date.json

log "measuring the one-file incremental edit → re-check loop"
# The agent-loop composite left the clone's gate green with a warm
# persistent cache; this comment-only edit invalidates exactly one cached
# file, so the sample measures the single-file rescan loop (#2571/#2514).
printf '%s\n' '// perf-budget incremental probe: comment-only edit' \
  >>"${agent_loop_root}/crates/cargo-allow/src/agent_loop_probe.rs"
MEASURE_PHASE="incremental" measure_agent_step "incremental_one_file_check" \
  "artifacts/incremental-check.receipt.json" "artifacts/incremental-check.receipt.json" \
  '"failed": false' \
  check --mode no-new --persistent-cache on --format markdown \
  --receipt .measurement/incremental-check.receipt.json \
  --output .measurement/incremental-check.md

log "preparing the committed base/head manifest+lockfile delta pair"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" show HEAD:Cargo.toml \
  >"${agent_loop_root}/.measurement/base-manifest.toml" ||
  fail "delta base manifest extraction failed"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" show HEAD:Cargo.lock \
  >"${agent_loop_root}/.measurement/base-lock.toml" ||
  fail "delta base lock extraction failed"
delta_base_commit="$(env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" rev-parse HEAD)"
printf '%s\n' '' '[[package]]' 'name = "perf-budget-delta-probe"' 'version = "0.1.0"' \
  >>"${agent_loop_root}/Cargo.lock"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" add Cargo.lock ||
  fail "delta probe git add failed"
env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" \
  -c user.email=cargo-allow@example.invalid -c user.name=cargo-allow-perf \
  commit -qm perf-delta-probe || fail "delta probe git commit failed"
delta_head_commit="$(env -u GIT_DIR -u GIT_WORK_TREE git -C "${agent_loop_root}" rev-parse HEAD)"

log "measuring dependency-graph-delta compile over the moved committed pair"
MEASURE_PHASE="delta" measure_agent_step "delta_compile_moved_pair" \
  "artifacts/delta-moved-pair.json" "artifacts/delta-moved-pair.json" \
  'perf-budget-delta-probe' \
  dependency-graph-delta compile \
  --base-manifest .measurement/base-manifest.toml --head-manifest Cargo.toml \
  --base-lock .measurement/base-lock.toml --head-lock Cargo.lock \
  --base-commit "${delta_base_commit}" --head-commit "${delta_head_commit}" \
  --output .measurement/delta-moved-pair.json

log "measuring dependency-graph-delta compile over the unchanged committed pair"
MEASURE_PHASE="delta" measure_agent_step "delta_compile_unchanged_pair" \
  "artifacts/delta-unchanged-pair.json" "artifacts/delta-unchanged-pair.json" \
  '"schema_id": "cargo-allow.dependency-graph-delta-compiler.v1"' \
  dependency-graph-delta compile \
  --base-manifest Cargo.toml --head-manifest Cargo.toml \
  --base-lock Cargo.lock --head-lock Cargo.lock \
  --base-commit "${delta_head_commit}" --head-commit "${delta_head_commit}" \
  --output .measurement/delta-unchanged-pair.json
# The schema-id marker alone cannot distinguish an empty movement set from a
# spurious one; identical base and head inputs must compile zero rows
# (CodeRabbit review on the #4339 PR).
"${py}" - "$(py_path "${artifact_dir}/delta-unchanged-pair.json")" <<'PY'
import json
import sys
from pathlib import Path

receipt = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
rows = receipt.get("rows", [])
if rows:
    raise SystemExit(
        "delta_compile_unchanged_pair must compile zero movement rows; got "
        f"{len(rows)}: {json.dumps(rows)[:400]}"
    )
PY

write_receipt "pass" ""

log "operator latency receipt: ${receipt}"
