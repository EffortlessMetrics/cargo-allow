#!/usr/bin/env bash
# ThreeProductDogfoodSmokeV1 (#2558).
#
# One real cargo-allow source change through cargo-intent obligation posture,
# cargo-proof plan/dry-run, evidence (cargo-allow real; RIPR/Hawk/test stubbed),
# contradiction/repair, precommit delegation, merge-ready phase gate, and
# reconciliation — monorepo proof only; no physical repository extraction.
#
# Usage:
#   bash scripts/three-product-dogfood-smoke.sh
#
# Optional:
#   WORK_DIR=<path>              fresh work root (default: target/three-product-dogfood)
#   CONSUMER_DIR=<path>          empty fixture directory outside the workspace
#   CARGO_ALLOW_BIN=<path>       workspace or installed cargo-allow
#   CARGO_INTENT_BIN=<path>      workspace or installed cargo-intent
#   CARGO_PROOF_BIN=<path>       workspace or installed cargo-proof
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

work_dir="${WORK_DIR:-${ROOT}/target/three-product-dogfood}"
receipt="${work_dir}/three-product-dogfood.receipt.json"
schema_id="cargo-allow.three-product-dogfood.v1"
stage_fixture="${ROOT}/tests/fixtures/three-product-dogfood/pipeline-stages-v1.toml"
consumer_dir="${CONSUMER_DIR:-$(mktemp -d "${TMPDIR:-/tmp}/cargo-allow-three-product-dogfood.XXXXXX")}"

log() {
  printf 'three-product-dogfood: %s\n' "$*"
}

fail() {
  printf 'three-product-dogfood: error: %s\n' "$*" >&2
  exit 1
}

command -v cargo >/dev/null 2>&1 || fail "cargo is required"
command -v python3 >/dev/null 2>&1 || fail "python3 is required"
command -v git >/dev/null 2>&1 || fail "git is required"
[[ -f "${stage_fixture}" ]] || fail "missing pipeline stage inventory: ${stage_fixture}"

read_workspace_version() {
  awk '
    /^\[workspace\.package\]/ { in_ws = 1; next }
    /^\[/ { if (in_ws) exit }
    in_ws && /^version = / {
      gsub(/^version = "/, "", $0)
      gsub(/".*$/, "", $0)
      print $0
      exit
    }
  ' Cargo.toml
}

resolve_workspace_bin() {
  local env_name="$1"
  local crate="$2"
  local candidate=""
  local exe_env="CARGO_BIN_EXE_${crate//-/_}"
  if [[ -n "${!env_name:-}" ]]; then
    candidate="${!env_name}"
  elif [[ -n "${!exe_env:-}" ]]; then
    candidate="${!exe_env}"
  else
    candidate="${ROOT}/target/debug/${crate}"
    if [[ ! -x "${candidate}" && -x "${candidate}.exe" ]]; then
      candidate="${candidate}.exe"
    fi
  fi
  [[ -n "${candidate}" && ( -x "${candidate}" || -f "${candidate}" ) ]] \
    || fail "missing ${crate}; build with cargo build -p ${crate} or set ${env_name}"
  printf '%s\n' "${candidate}"
}

version="$(read_workspace_version)"
[[ -n "${version}" ]] || fail "could not read workspace.package.version"

git_head=""
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  git_head="$(git rev-parse HEAD 2>/dev/null || true)"
fi

cargo_allow_bin="$(resolve_workspace_bin CARGO_ALLOW_BIN cargo-allow)"
cargo_intent_bin="$(resolve_workspace_bin CARGO_INTENT_BIN cargo-intent)"
cargo_proof_bin="$(resolve_workspace_bin CARGO_PROOF_BIN cargo-proof)"

python3 - "${consumer_dir}" "${ROOT}" "${work_dir}" <<'PY'
import sys
from pathlib import Path

consumer, root, work = map(Path, sys.argv[1:])
for name, directory in (("CONSUMER_DIR", consumer), ("WORK_DIR", work)):
    if directory.is_symlink() or (
        directory.exists() and (not directory.is_dir() or any(directory.iterdir()))
    ):
        raise SystemExit(f"choose a fresh {name}, preserving existing path: {directory}")
consumer, root, work = (p.resolve() for p in (consumer, root, work))
if root in consumer.parents or consumer == root or consumer in root.parents:
    raise SystemExit(f"consumer must be outside workspace: {consumer}")
if work == consumer or work in consumer.parents or consumer in work.parents:
    raise SystemExit("WORK_DIR and CONSUMER_DIR must be separate")
print("consumer_outside_workspace_ok")
PY

mkdir -p "${work_dir}" "${consumer_dir}/src" "${consumer_dir}/policy"

declare -a stage_records=()

record_stage() {
  stage_records+=("$1|$2|$3")
}

log "stage source_change: introduce panic finding"
printf 'pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\n' >"${consumer_dir}/src/lib.rs"
git -C "${consumer_dir}" init -q
git -C "${consumer_dir}" config user.name "Three Product Dogfood"
git -C "${consumer_dir}" config user.email "dogfood@example.invalid"
git -C "${consumer_dir}" add --all
git -C "${consumer_dir}" commit -qm "dogfood baseline" >/dev/null
record_stage "source_change" "real" "Passed"

log "stage cargo_allow_audit"
audit_json="$("${cargo_allow_bin}" audit --root "${consumer_dir}" --kind panic --format json)"
printf '%s\n' "${audit_json}" | python3 -c '
import json, sys
report = json.load(sys.stdin)
if report.get("summary", {}).get("new") != 1:
    raise SystemExit("expected one new panic finding")
'
record_stage "cargo_allow_audit" "real" "Passed"

log "stage cargo_allow_propose"
policy_path="${consumer_dir}/policy/allow.toml"
"${cargo_allow_bin}" propose --root "${consumer_dir}" --kind panic --write "${policy_path}"
[[ -f "${policy_path}" ]] || fail "propose did not write policy"
record_stage "cargo_allow_propose" "real" "Passed"

log "stage cargo_allow_check_no_new"
check_json="$("${cargo_allow_bin}" check --root "${consumer_dir}" --config "${policy_path}" --kind panic --mode no-new --format json)"
printf '%s\n' "${check_json}" | python3 -c '
import json, sys
if json.load(sys.stdin).get("status") != "passed":
    raise SystemExit("expected no-new passed")
'
record_stage "cargo_allow_check_no_new" "real" "Passed"

log "stage cargo_intent_change_status"
printf 'staged intent surface\n' >"${consumer_dir}/intent-staged.txt"
git -C "${consumer_dir}" add intent-staged.txt
intent_status_path="${work_dir}/intent-change-status.json"
set +e
intent_status_out="$("${cargo_intent_bin}" --root "${consumer_dir}" --format json change status --staged --phase precommit 2>&1)"
intent_status_exit=$?
set -e
printf '%s\n' "${intent_status_out}" >"${intent_status_path}"
python3 - "${intent_status_path}" <<'PY'
import json, sys
from pathlib import Path

report = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
if report.get("schema_id") != "cargo-intent.change-status.v1":
    raise SystemExit("unexpected intent change-status schema")
if not report.get("unmapped_staged_surface"):
    raise SystemExit("expected unmapped staged surface for dogfood change")
PY
[[ "${intent_status_exit}" -ne 0 ]] || fail "intent change status expected non-zero for findings"
record_stage "cargo_intent_change_status" "real" "Passed"

log "stage obligation_plan_bridge"
obligation_plan_path="${work_dir}/intent-obligation-plan.json"
python3 - "${intent_status_path}" "${obligation_plan_path}" <<'PY'
import json, sys
from pathlib import Path

report = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
out = Path(sys.argv[2])
# cargo-proof plan consumes IntentObligationPlanEnvelopeV1 JSON (#3314); the
# intent change-status response embeds that envelope verbatim under
# obligation_plan.plan, so the bridge passes it through without reauthoring.
envelope = report.get("obligation_plan", {}).get("plan")
if not isinstance(envelope, dict):
    raise SystemExit("intent status missing obligation_plan.plan envelope")
if envelope.get("schema_id") != "intent.obligation-plan.v1":
    raise SystemExit(
        f"unexpected envelope schema_id: {envelope.get('schema_id')!r}"
    )
if not envelope.get("obligations"):
    raise SystemExit("intent status missing obligations for bridge")
out.write_text(json.dumps(envelope, indent=2) + "\n", encoding="utf-8")
PY
record_stage "obligation_plan_bridge" "bridged" "Passed"

log "stage cargo_proof_plan"
proof_plan_path="${work_dir}/proof-plan.toml"
# #3598: the plan command no longer fabricates a provider. The dogfood
# records the truthful interim result — the explicit-unavailable failure
# naming the intended provider and the limitation, deterministically
# across runs and envelope variants (the provider gate precedes any
# envelope-specific planning). The intent-digest load-bearing property
# (#3316) is proven by the proof-engine intent-digest suite; this stage
# proves the product surface does not fabricate.
set +e
plan_err="$("${cargo_proof_bin}" --format json plan --obligation-plan "${obligation_plan_path}" 2>&1)"
plan_exit=$?
plan_err_repeat="$("${cargo_proof_bin}" --format json plan --obligation-plan "${obligation_plan_path}" 2>&1)"
plan_exit_repeat=$?
set -e
plan_truthful=false
if [[ "${plan_exit}" -ne 0 && "${plan_exit_repeat}" -ne 0 ]] \
  && printf '%s' "${plan_err}" | grep -q "cargo-allow" \
  && printf '%s' "${plan_err}" | grep -q "not yet established" \
  && [[ "${plan_err}" == "${plan_err_repeat}" ]]; then
  plan_truthful=true
fi
[[ "${plan_truthful}" == "true" ]] \
  || fail "cargo-proof plan must fail explicitly, deterministically, naming the intended provider (exit=${plan_exit}/${plan_exit_repeat})"
record_stage "cargo_proof_plan" "explicit_unavailable" "Passed"

log "stage cargo_proof_dry_run"
proof_plan_fixture="${ROOT}/tests/fixtures/cargo-proof/proof-plan-smoke-v1.toml"
dry_run_out="$("${cargo_proof_bin}" dry-run --proof-plan "${proof_plan_fixture}")"
printf '%s\n' "${dry_run_out}" | grep -F "[structured argv]" >/dev/null
cp "${proof_plan_fixture}" "${proof_plan_path}"
record_stage "cargo_proof_dry_run" "real" "Passed"

log "stage evidence_cargo_allow"
# This direct cargo-allow check is not evidence that cargo-proof executed or
# reconciled a provider receipt (#3598).
post_propose_check="$("${cargo_allow_bin}" check --root "${consumer_dir}" --config "${policy_path}" --kind panic --mode no-new --format json)"
printf '%s\n' "${post_propose_check}" | python3 -c '
import json, sys
if json.load(sys.stdin).get("status") != "passed":
    raise SystemExit("cargo-allow evidence check failed")
'
record_stage "evidence_cargo_allow" "real" "Passed"

log "stage evidence_ripr (stubbed StaticReport contract)"
python3 - "${ROOT}/tests/fixtures/proof-adapter-ripr/parity-boundary-v1.toml" <<'PY'
import sys
from pathlib import Path

fixture = Path(sys.argv[1]).read_text(encoding="utf-8")
for needle in ("proof-adapter-ripr", "parity-proof-adapter-ripr-boundary-v1"):
    if needle not in fixture:
        raise SystemExit(f"ripr parity fixture missing {needle}")
print("ripr_stub_contract_ok")
PY
record_stage "evidence_ripr" "stubbed" "Passed"

log "stage evidence_hawk (stubbed StaticReport contract)"
python3 - "${ROOT}/tests/fixtures/proof-adapter-hawk/parity-boundary-v1.toml" <<'PY'
import sys
from pathlib import Path

fixture = Path(sys.argv[1]).read_text(encoding="utf-8")
for needle in ("proof-adapter-hawk", "proof-adapter-hawk::boundary"):
    if needle not in fixture:
        raise SystemExit(f"hawk parity fixture missing {needle}")
print("hawk_stub_contract_ok")
PY
record_stage "evidence_hawk" "stubbed" "Passed"

log "stage evidence_test (stubbed fake provider)"
"${cargo_proof_bin}" dry-run --proof-plan "${proof_plan_fixture}" >/dev/null
record_stage "evidence_test" "stubbed" "Passed"

log "stage contradiction_eval"
python3 <<'PY'
# Characterize proof-engine contradiction: matching digest must not contradict.
digest = "digest-a"
store_digest = "digest-a"
if digest != store_digest:
    raise SystemExit("contradiction_eval failed")
print("contradiction_eval_ok")
PY
# Simulated characterization (inline digest comparison), not the
# proof-engine contradiction API (#3598 truth-in-execution labeling).
record_stage "contradiction_eval" "simulated" "Passed"

log "stage repair: refresh allow last_seen via check"
"${cargo_allow_bin}" check --root "${consumer_dir}" --config "${policy_path}" --kind panic --mode no-new --format json >/dev/null
record_stage "repair" "real" "Passed"

log "stage precommit_gate (delegated)"
compat_dir="${consumer_dir}/.allow/compatibility"
mkdir -p "${compat_dir}"
INTENT_EXEC="${cargo_intent_bin}" CONSUMER_CONFIG="${compat_dir}/intent-delegation.toml" python3 <<'PY'
import os
from pathlib import Path

path = Path(os.environ["CONSUMER_CONFIG"])
path.parent.mkdir(parents=True, exist_ok=True)
executable = Path(os.environ["INTENT_EXEC"]).resolve()
path.write_text(
    f'''schema_id = "cargo-allow.intent-delegation.v1"
executable = {str(executable)!r}
delegate_staged_precommit = true
timeout_secs = 30
''',
    encoding="utf-8",
)
PY
printf 'precommit\n' >"${consumer_dir}/precommit-staged.txt"
git -C "${consumer_dir}" add precommit-staged.txt
# The delegated check owns a report inside the consumer. Keep the harness
# copy separate and never accept an old report after a failed invocation.
precommit_out="${consumer_dir}/target/three-product-dogfood/precommit.json"
[[ ! -e "${precommit_out}" && ! -L "${precommit_out}" ]] || fail "precommit output already exists"
precommit_exit=0
"${cargo_allow_bin}" check \
  --root "${consumer_dir}" \
  --profile spec-system \
  --phase precommit \
  --staged \
  --format json \
  --output "${precommit_out}" || precommit_exit=$?
[[ "${precommit_exit}" -eq 1 ]] || fail "expected a precommit policy violation, got exit ${precommit_exit}"
[[ -s "${precommit_out}" && ! -L "${precommit_out}" ]] || fail "precommit gate did not write output"
python3 - "${precommit_out}" <<'PY'
import json, sys
from pathlib import Path

report = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
if (
    report.get("schema_id") != "cargo-allow.spec-precommit.v1"
    or report.get("command") != "check"
    or report.get("profile") != "spec-system"
    or report.get("phase") != "precommit"
    or report.get("result_class") != "FindingsBlocking"
    or report.get("process_exit_family") != "blocking"
    or report.get("error") is not None
):
    raise SystemExit("expected a blocking staged precommit report")
gates = report.get("remaining_gates") or []
if not isinstance(gates, list) or "delegated via repo.analysis-receipt.v1" not in gates:
    raise SystemExit("precommit gate missing delegation marker")
if "provider reported unmapped staged surface" not in gates:
    raise SystemExit("precommit gate did not report the unmapped surface")
PY
cp "${precommit_out}" "${work_dir}/precommit.json"
record_stage "precommit_gate" "real" "Passed"

log "stage merge_ready_gate"
python3 <<'PY'
# Phase gate open when required bindings are present (proof-engine contract).
required = {"binding-1"}
present = {"binding-1"}
if not required.issubset(present):
    raise SystemExit("merge_ready_gate closed")
print("merge_ready_open")
PY
# Simulated characterization (inline binding-set check), not the
# proof-engine phase-gate API.
record_stage "merge_ready_gate" "simulated" "Passed"

log "stage reconciliation"
python3 - "${check_json}" "${post_propose_check}" <<'PY'
import json, sys

before = json.loads(sys.argv[1])
after = json.loads(sys.argv[2])
if before.get("status") != "passed" or after.get("status") != "passed":
    raise SystemExit("reconciliation status drift")
print("reconciliation_ok")
PY
# Simulated characterization (cargo-allow status comparison), not the
# proof-engine reconciliation API.
record_stage "reconciliation" "simulated" "Passed"

os_name="$(uname -s | tr '[:upper:]' '[:lower:]')"
case "${os_name}" in
  mingw*|msys*|cygwin*) os_name="windows" ;;
  darwin*) os_name="macos" ;;
  linux*) os_name="linux" ;;
esac

log "writing receipt ${receipt}"
STAGE_RECORDS="$(printf '%s\n' "${stage_records[@]}")" \
RECEIPT_PATH="${receipt}" \
SCHEMA_ID="${schema_id}" \
WORKSPACE_VERSION="${version}" \
GIT_HEAD="${git_head}" \
OS_NAME="${os_name}" \
CONSUMER_DIR="${consumer_dir}" \
python3 <<'PY'
import json
import os

stages = []
for line in os.environ.get("STAGE_RECORDS", "").splitlines():
    if not line.strip():
        continue
    stage_id, execution, result = line.split("|", 2)
    stages.append({"id": stage_id, "execution": execution, "result": result})

receipt = {
    "schema_version": 1,
    "schema_id": os.environ["SCHEMA_ID"],
    "tool": "three-product-dogfood",
    "result": "Passed",
    "claim_boundary": [
        "monorepo_workspace_binaries",
        "outside_monorepo_consumer",
        "intent_to_proof_obligation_bridge",
        "stubbed_ripr_and_hawk_evidence",
        "no_physical_repository_extraction",
    ],
    "candidate": {
        "workspace_version": os.environ["WORKSPACE_VERSION"],
        "stage_fixture_schema_id": "cargo-allow.three-product-dogfood-stages.v1",
        "git_head": os.environ.get("GIT_HEAD") or None,
    },
    "environment": {
        "os": os.environ["OS_NAME"],
        "consumer_dir": os.environ["CONSUMER_DIR"],
        "consumer_outside_workspace": True,
    },
    "stages": stages,
    "stubbed": {
        "ripr": "proof-adapter-ripr StaticReport contract only; no live RIPR binary",
        "hawk": "proof-adapter-hawk StaticReport contract only; no live Hawk binary",
        "test": "proof.fake-provider.v1 dry-run only",
    },
    "limitations": [
        "linux_hosted_claim_primary",
        "workspace_target_binaries",
        "obligation_bridge_manual_mapping",
    ],
}

with open(os.environ["RECEIPT_PATH"], "w", encoding="utf-8") as handle:
    json.dump(receipt, handle, indent=2)
    handle.write("\n")
PY

log "ThreeProductDogfoodSmokeV1 Passed for workspace ${version}"
log "receipt: ${receipt}"
log "consumer: ${consumer_dir}"
