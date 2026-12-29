#!/usr/bin/env bash
# DefaultSensorBurdenAuditV1 harness (#3883).
#
# Measures the current default sensor and policy burden on one real subject
# (this repository, read-only) and two temporary synthetic fixtures (clean
# small library, brownfield ordinary repository). Synthetic fixtures are
# generated at runtime into the work directory and are labeled synthetic in
# the receipt; no external repository is mutated and no live policy is
# changed. Only a completed measurement replaces the receipt under WORK_DIR
# (default target/sensor-burden). Fixture roots are temporary.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

# A caller can be inside a Git hook or have selected another ledger.
# The synthetic commits and scan results must belong to these fixtures.
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_COMMON_DIR GIT_OBJECT_DIRECTORY \
  GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_CONFIG GIT_CONFIG_PARAMETERS GIT_CONFIG_COUNT \
  GIT_IMPLICIT_WORK_TREE GIT_GRAFT_FILE GIT_NO_REPLACE_OBJECTS GIT_REPLACE_REF_BASE \
  GIT_PREFIX GIT_SHALLOW_FILE CARGO_ALLOW_ROOT CARGO_ALLOW_CONFIG CARGO_ALLOW_MODE CARGO_ALLOW_QUIET
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1

work="${WORK_DIR:-${ROOT}/target/sensor-burden}"
receipt="${work}/default-sensor-burden.receipt.json"
schema_id="cargo-allow.default-sensor-burden-audit.v1"

log() {
  printf 'default-sensor-burden-audit: %s\n' "$*"
}

fail() {
  printf 'default-sensor-burden-audit: error: %s\n' "$*" >&2
  exit 1
}

py="${PYTHON3:-python3}"
if ! command -v "${py}" >/dev/null 2>&1; then
  if command -v python >/dev/null 2>&1 && python -c 'import sys; sys.exit(0 if sys.version_info[0] >= 3 else 1)' >/dev/null 2>&1; then
    py=python
  else
    fail "python3 is required"
  fi
fi
mkdir -p -- "${work}"

bin="${CARGO_ALLOW_BIN:-${ROOT}/target/debug/cargo-allow}"
if [[ ! -x "${bin}" ]] && [[ -x "${bin}.exe" ]]; then
  bin="${bin}.exe"
fi
[[ -f "${bin}" && -x "${bin}" ]] || fail "cargo-allow binary not found at ${bin}; build with: cargo build -p cargo-allow"
bin="$(cd "$(dirname "${bin}")" && pwd)/$(basename "${bin}")"
bin_python="$("${py}" -c 'import sys; print(sys.argv[1].replace("\\", "/"))' "$(cygpath -m "${bin}" 2>/dev/null || echo "${bin}")")"

repo_commit="$(git rev-parse HEAD)"
repo_tree="$(git rev-parse "HEAD^{tree}")"

# WORK_DIR may already contain user files. Allocate private fixture roots
# and use the same ownership check for cleanup on both success and failure.
lifecycle="${ROOT}/scripts/candidate-harness-owned-dir.py"
owned="$("${py}" "${lifecycle}" allocate --root "${work}" --purpose sensor-burden)"
# The caller's path may contain tabs and newlines. Decode each JSON
# string intact. The allocator always appends its own random leaf name.
allocation_field() {
  printf '%s' "${owned}" | "${py}" -c \
    'import json, sys; sys.stdout.buffer.write(json.load(sys.stdin)[sys.argv[1]].encode())' "$1"
}
run_dir="$(allocation_field path)"
token="$(allocation_field token)"
[[ -n "${run_dir}" && -n "${token}" ]] || fail "invalid fixture directory allocation"
cleanup() {
  "${py}" "${lifecycle}" remove --root "${work}" --path "${run_dir}" \
    --purpose sensor-burden --token "${token}"
}
trap cleanup EXIT

# ---------------------------------------------------------------------------
# Fixture 1: synthetic small library with one test assertion.
# ---------------------------------------------------------------------------
clean_root="${run_dir}/fixture-clean"
mkdir -p "${clean_root}/src"
cat > "${clean_root}/Cargo.toml" <<'TOML'
[package]
name = "burden-clean-fixture"
version = "0.1.0"
edition = "2021"
TOML
cat > "${clean_root}/src/lib.rs" <<'RS'
//! Synthetic clean fixture for the #3883 default sensor burden audit.

pub fn add(left: u64, right: u64) -> u64 {
    left.saturating_add(right)
}

#[cfg(test)]
mod tests {
    use super::add;

    #[test]
    fn adds() {
        assert!(add(1, 1) > 0);
    }
}
RS
(
  cd "${clean_root}"
  git init -q
  "${bin}" init >/dev/null
  git add -A
  git -c user.email=audit@invalid -c user.name=burden-audit commit -qm "synthetic clean fixture"
)

# ---------------------------------------------------------------------------
# Fixture 2: synthetic brownfield ordinary repository (Rust findings plus the
# ordinary docs/config/CI/script/metadata presence families).
# ---------------------------------------------------------------------------
brown_root="${run_dir}/fixture-brownfield"
mkdir -p "${brown_root}/src" "${brown_root}/tests" "${brown_root}/.github/workflows" "${brown_root}/scripts" "${brown_root}/docs" "${brown_root}/config"
cat > "${brown_root}/Cargo.toml" <<'TOML'
[package]
name = "burden-brownfield-fixture"
version = "0.1.0"
edition = "2021"

[dependencies]
serde = "1"
TOML
cat > "${brown_root}/src/lib.rs" <<'RS'
//! Synthetic brownfield fixture for the #3883 default sensor burden audit.

pub struct Registry {
    entries: Vec<String>,
}

impl Registry {
    pub fn new() -> Self {
        Self {
            entries: vec![String::from("alpha"), String::from("beta")],
        }
    }

    pub fn first(&self) -> &str {
        self.entries.first().expect("registry is never empty")
    }

    pub fn get(&self, index: usize) -> &str {
        &self.entries[index]
    }
}

pub fn load(path: &str) -> String {
    std::fs::read_to_string(path).unwrap()
}
RS
cat > "${brown_root}/tests/smoke.rs" <<'RS'
#[test]
fn smoke() {
    assert_eq!(1 + 1, 2);
}
RS
cat > "${brown_root}/README.md" <<'MD'
# burden-brownfield-fixture

Synthetic brownfield subject for the default sensor burden audit.
MD
cat > "${brown_root}/.github/workflows/ci.yml" <<'YML'
name: ci
on: [push]
jobs:
  test:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo test
YML
cat > "${brown_root}/scripts/build.sh" <<'SH'
#!/usr/bin/env bash
set -euo pipefail
cargo build "$@"
SH
cat > "${brown_root}/config/default.toml" <<'TOML'
# Ordinary configuration file.
level = "info"
TOML
(
  cd "${brown_root}"
  git init -q
  "${bin}" init >/dev/null
  git add -A
  git -c user.email=audit@invalid -c user.name=burden-audit commit -qm "synthetic brownfield fixture"
)

# ---------------------------------------------------------------------------
# Measurement driver: python3 orchestrates the CLI invocations per scenario,
# captures JSON artifacts, times the honest no-new routes, and asserts the
# audit invariants.
# ---------------------------------------------------------------------------
export BURDEN_BIN="${bin_python}"
export BURDEN_CLEAN="${clean_root}"
export BURDEN_BROWN="${brown_root}"
export BURDEN_REPO="${ROOT}"
export BURDEN_RECEIPT="${receipt}"
export BURDEN_SCHEMA_ID="${schema_id}"
export BURDEN_COMMIT="${repo_commit}"
export BURDEN_TREE="${repo_tree}"
export BURDEN_WORK="${run_dir}"

"$py" - <<'PY'
import hashlib, json, os, subprocess, time
from collections import Counter
from pathlib import Path

bin_ = os.environ["BURDEN_BIN"]
clean = os.environ["BURDEN_CLEAN"]
brown = os.environ["BURDEN_BROWN"]
repo = os.environ["BURDEN_REPO"]
work = Path(os.environ["BURDEN_WORK"])
receipt_path = Path(os.environ["BURDEN_RECEIPT"])
schema_id = os.environ["BURDEN_SCHEMA_ID"]
binary_hash = hashlib.sha256(Path(bin_).read_bytes()).hexdigest()

def run(cmd, cwd, timeout=300):
    t0 = time.monotonic()
    p = subprocess.run(cmd, cwd=cwd, capture_output=True, text=True, timeout=timeout)
    return p, round(time.monotonic() - t0, 3)

subjects = []

def require(cond, msg):
    if not cond:
        raise SystemExit(f"default-sensor-burden-audit: {msg}")

def previous_receipt():
    require(not receipt_path.is_symlink(), "receipt destination must not be a symbolic link")
    if not receipt_path.exists():
        return None
    require(receipt_path.is_file(), "expected a regular receipt file")
    raw = receipt_path.read_bytes()
    try:
        prior = json.loads(raw)
    except ValueError:
        prior = None
    require(isinstance(prior, dict) and prior.get("schema_id") == schema_id
            and prior.get("tool") == "cargo-allow"
            and prior.get("kind") == "default_sensor_burden_audit",
            "refusing to replace an unrelated file at the receipt destination")
    return raw

previous = previous_receipt()

def measure(root, command, *args, expected=0, timeout=300):
    p, duration = run([bin_, command, *args, "--format", "json"], root, timeout)
    require(p.returncode == expected, f"{command} exited {p.returncode}: {p.stderr[-400:]}")
    data = json.loads(p.stdout)
    require(data.get("schema_id") == "cargo-allow.report.v1"
            and data.get("tool") == "cargo-allow" and data.get("command") == command
            and data.get("failed") is bool(expected)
            and data.get("status") == ("failed" if expected else "passed"),
            f"{command} report disagrees with the process result")
    require(data["inventory"].get("source") == "git_tracked"
            and data["inventory"].get("completeness") == "scoped"
            and len(data["findings"]) == data["summary"]["findings"],
            f"{command} did not produce a complete tracked-file inventory")
    return data, duration

def new_findings(report):
    rows = []
    for outcome in report["outcomes"]:
        if outcome["status"] != "new":
            continue
        index = outcome["finding_index"]
        require(type(index) is int and 0 <= index < len(report["findings"]),
                "new outcome does not identify a finding")
        finding = report["findings"][index]
        rows.append((finding["path"], finding["family"]))
    require(len(rows) == report["summary"]["new"], "new count disagrees with outcomes")
    return sorted(rows)

candidate_args = ["--config", "target/candidate.toml", "--mode", "no-new"]

def proposal(root):
    p, elapsed = run([bin_, "propose", "--write", "target/candidate.toml",
                      "--summary-format", "json", "--summary-output", "target/propose-summary.json"], root)
    require(p.returncode == 0, f"propose exited {p.returncode}: {p.stderr[-400:]}")
    target = Path(root) / "target"
    data = json.loads((target / "propose-summary.json").read_text(encoding="utf-8"))
    require(data.get("schema_id") == "cargo-allow.propose.v1"
            and data["summary"]["truncated_new_findings"] == 0
            and data["summary"]["unreceiptable_new_findings"] == 0,
            "proposal did not include the whole fixture")
    text = (target / "candidate.toml").read_text(encoding="utf-8")
    families = Counter(line.split("=", 1)[1].strip().strip('"')
                       for line in text.splitlines() if line.strip().startswith("family ="))
    require(sum(families.values()) == text.count("[[allow]]"),
            "proposal family counts disagree with the written rows")
    globs = sum(1 for line in text.splitlines()
                if line.strip().startswith(("path =", "glob =")) and "*" in line)
    return data, elapsed, families, globs

# --- Subject: synthetic clean small library ---------------------------------
# The starter ledger already covers its own path. Both the test assertion
# and the manifest still need review with the selected 0.2 defaults.
clean_check, t_check = measure(clean, "check", "--mode", "no-new", expected=1)
require(new_findings(clean_check) == [("Cargo.toml", "package_metadata"), ("src/lib.rs", "assert")],
        "the default first check changed on the small library")

clean_audit, t_audit = measure(clean, "audit")
require(new_findings(clean_audit) == new_findings(clean_check),
        "small-library audit and check disagree")

# Use the same tracked files with a separate zero-entry policy. The starter
# produced by init is not empty, and strict and no-new are different modes.
empty = Path(clean) / "target" / "empty.toml"
empty.parent.mkdir(exist_ok=True)
starter = (Path(clean) / "policy" / "allow.toml").read_text(encoding="utf-8")
empty.write_text(starter.partition("[[allow]]")[0], encoding="utf-8")
empty_check, _ = measure(clean, "check", "--config", "target/empty.toml", "--mode", "no-new", expected=1)
strict, _ = measure(clean, "check", "--config", "target/empty.toml", "--mode", "strict", expected=1)
require(new_findings(empty_check) == new_findings(strict)
        == sorted(new_findings(clean_check) + [("policy/allow.toml", "configuration")]),
        "the zero-entry policy did not expose the three expected findings")
clean_finding_rows = [
    {"kind": f["kind"], "family": f["family"], "path": f["path"]}
    for f in empty_check["findings"]
]

clean_propose, _, clean_candidate_families, _ = proposal(clean)

# The gate must be reachable honestly once the proposed candidate covers the
# observed findings: no-new against the candidate policy, still no live write.
clean_green, t_clean_green = measure(clean, "check", *candidate_args)
require(not new_findings(clean_green), "small-library proposal missed new findings")
require(clean_propose["summary"]["baseline_debt_entries_proposed"] == 2
        and sum(clean_candidate_families.values()) == 4 and clean_green["summary"]["stale"] == 1,
        "the small-library proposal changed, check the first-run guidance")

subjects.append({
    "subject": "synthetic_clean_small_library",
    "provenance": "synthetic_runtime_fixture",
    "root": clean.replace("\\", "/"),
    "tracked_files": clean_audit["inventory"]["files_scanned"],
    "findings_before_policy": empty_check["summary"]["findings"],
    "findings_on_empty_policy": clean_finding_rows,
    "no_new_with_empty_policy_green": not empty_check["failed"],
    "strict_empty_policy_new": strict["summary"]["new"],
    "starter_policy_new": clean_check["summary"]["new"],
    "baseline_debt_entries_proposed": clean_propose["summary"]["baseline_debt_entries_proposed"],
    "check_no_new_seconds": t_check,
    "propose_generated_rows": sum(clean_candidate_families.values()),
    "propose_rows_by_family": dict(sorted(clean_candidate_families.items(), key=lambda kv: -kv[1])),
    "no_new_against_candidate_green": not clean_green["failed"],
    "candidate_stale": clean_green["summary"]["stale"],
    "operator_disposition": "noisy_first_run_presence_registration_on_pristine_subject",
})

# --- Subject: synthetic brownfield ordinary repository ----------------------
brown_audit, t_audit = measure(brown, "audit")
brown_findings = brown_audit["summary"]["findings"]

family_rows = Counter(f["family"] for f in brown_audit["findings"])
brown_propose, t_propose, candidate_families, candidate_glob_rows = proposal(brown)

# Honest no-new against the proposed candidate policy, no live mutation.
brown_green, t_green = measure(brown, "check", *candidate_args)
require(not new_findings(brown_green), "brownfield proposal missed new findings")
require(brown_findings == 9 and len(new_findings(brown_audit)) == 8
        and brown_propose["summary"]["baseline_debt_entries_proposed"] == 8
        and sum(candidate_families.values()) == 10 and candidate_glob_rows == 0
        and brown_green["summary"]["stale"] == 1,
        "the eight-file proposal changed, check the first-run guidance")

# Deliberate post-baseline finding must turn the gate red and name the path.
lib = Path(brown) / "src" / "lib.rs"
original = lib.read_text(encoding="utf-8")
lib.write_text(original + "\npub fn late() -> String {\n    let v: Vec<u8> = Vec::new();\n    v.first().unwrap().to_string()\n}\n", encoding="utf-8")
red, t_red = measure(brown, "check", *candidate_args, expected=1)
require(new_findings(red) == [("src/lib.rs", "unwrap")],
        "post-baseline check must name exactly the added unwrap")
lib.write_text(original, encoding="utf-8")
restored, t_restored = measure(brown, "check", *candidate_args)
require(restored["summary"] == brown_green["summary"], "removing the unwrap changed the baseline")

# Tracked documentation remains in the default gate in 0.2.x (#3884).
note = Path(brown) / "docs" / "note.md"
note.write_text("# New note\n", encoding="utf-8")
subprocess.run(["git", "add", "--", "docs/note.md"], cwd=brown, check=True)
doc_red, _ = measure(brown, "check", *candidate_args, expected=1)
require(new_findings(doc_red) == [("docs/note.md", "documentation")],
        "a new tracked Markdown file must be visible to the default check")
subprocess.run(["git", "restore", "--staged", "--", "docs/note.md"], cwd=brown, check=True)
note.unlink()
doc_restored, _ = measure(brown, "check", *candidate_args)
require(doc_restored["summary"] == brown_green["summary"], "removing the note changed the baseline")

subjects.append({
    "subject": "synthetic_brownfield_ordinary_repository",
    "provenance": "synthetic_runtime_fixture",
    "root": brown.replace("\\", "/"),
    "tracked_files": brown_audit["inventory"]["files_scanned"],
    "findings_before_policy": brown_findings,
    "findings_by_family": dict(sorted(family_rows.items(), key=lambda kv: -kv[1])),
    "propose_generated_rows": sum(candidate_families.values()),
    "propose_generated_glob_rows": candidate_glob_rows,
    "propose_rows_by_family": dict(sorted(candidate_families.items(), key=lambda kv: -kv[1])),
    "propose_summary": brown_propose,
    "no_new_against_candidate_status": brown_green.get("status"),
    "commands_to_honest_no_new": ["propose --write", "check --config <candidate> --mode no-new"],
    "command_seconds_to_honest_no_new": round(t_propose + t_green, 3),
    "starter_policy_new": brown_audit["summary"]["new"],
    "candidate_stale": brown_green["summary"]["stale"],
    "deliberate_finding_turned_red": red["failed"],
    "red_result_named_path": new_findings(red)[0][0],
    "tracked_document_turned_red": doc_red["failed"],
    "gate_green_after_removal": not restored["failed"] and not doc_restored["failed"],
    "operator_disposition": "see report: presence-family share of generated rows",
})

# --- Subject: this repository (self-hosted stress fixture, read-only) -------
self_audit, t_self = measure(repo, "audit", timeout=600)
self_summary = self_audit["summary"]
self_family = Counter(f["family"] for f in self_audit["findings"])
self_presence = sum(f["kind"] in ("non_rust_file", "generated_code") for f in self_audit["findings"])

# Retain the catalogue separately from what these two examples hit.
# The conditional adapters keep their existing activation requirements.
p, _ = run([bin_, "capabilities", "--format", "json"], repo)
require(p.returncode == 0, f"capabilities exited {p.returncode}: {p.stderr[-400:]}")
catalogue = json.loads(p.stdout)
require(catalogue.get("schema") == "cargo-allow.sensor-capabilities.v1", "unexpected capability schema")
defaults = {row["sensor_id"]: row["analysis_class"] for row in catalogue["capabilities"]
            if row["profile"] == "default" and row["support_tier"] == "supported"}
require(Counter(defaults.values()) == {"supported_syntax": 24, "supported_presence": 13,
                                     "compatibility_adapter": 3, "policy_derived": 3},
        "the default capability catalogue changed, review the 0.2 decision")
require(hashlib.sha256(Path(bin_).read_bytes()).hexdigest() == binary_hash,
        "the measured executable changed during the audit")
def git(*args):
    return subprocess.check_output(["git", "--no-optional-locks", *args], cwd=repo, text=True).strip()
require(git("rev-parse", "HEAD") == os.environ["BURDEN_COMMIT"], "HEAD changed during the audit")
tracked_changes = bool(git("status", "--porcelain", "--untracked-files=no"))

subjects.append({
    "subject": "cargo_allow_self_hosted",
    "provenance": "real_repository_read_only",
    "commit": os.environ["BURDEN_COMMIT"],
    "tree": os.environ["BURDEN_TREE"],
    "root": repo.replace("\\", "/"),
    "tracked_files": self_audit["inventory"]["files_scanned"],
    "findings_before_policy": self_summary["findings"],
    "matched": self_summary["matched"],
    "new": self_summary["new"],
    "stale": self_summary["stale"],
    "location_drift": self_summary["location_drift"],
    "review_due": self_summary["review_due"],
    # The report omits this optional count when it is zero.
    "weak_evidence_references": self_summary.get("weak_evidence_references", 0),
    "findings_by_family_top": dict(sorted(self_family.items(), key=lambda kv: -kv[1])[:12]),
    "presence_only_family_findings": self_presence,
    "operator_disposition": "governance_pressure_is_useful_here_by_explicit_receipts",
})

receipt = {
    "schema_id": schema_id,
    "tool": "cargo-allow",
    "kind": "default_sensor_burden_audit",
    "claim_boundary": [
        "read_only_audit_no_external_repository_mutated",
        "synthetic_fixtures_are_labeled_synthetic",
        "presence_only_findings_are_not_content_risk_findings",
        "not_a_cargo_allow_cli_product_artifact",
        "profile_variant_scenarios_not_proven_no_profile_selection_surface_yet",
    ],
    "subject_identities": {
        "binary_sha256": binary_hash,
        "tracked_changes": tracked_changes,
        "harness_source_commit": os.environ["BURDEN_COMMIT"],
        "harness_source_tree": os.environ["BURDEN_TREE"],
    },
    "subjects": subjects,
    "supported_default_families": defaults,
    "scenario_posture": {
        "current_default": "proven",
        "clean_strict_empty_policy": "proven",
        "brownfield_propose_no_new_baseline": "proven",
        "deliberate_post_baseline_finding": "proven",
        "tracked_markdown_after_baseline": "proven",
        "syntax_high_signal_presence_only": "not_proven_no_profile_selection_surface",
        "generic_docs_config_advisory": "not_proven_no_profile_selection_surface",
        "complete_tracked_file_governance_opt_in": "not_proven_no_profile_selection_surface",
    },
    "invariant_failures": [],
}

staged = work / "receipt.json"
staged.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
require(previous_receipt() == previous, "receipt destination changed during the audit")
staged.replace(receipt_path)
print(json.dumps({
    "receipt": str(receipt_path).replace("\\", "/"),
    "subjects": [s["subject"] for s in subjects],
    "invariant_failures": receipt["invariant_failures"],
}, indent=1))
PY

log "receipt: ${receipt}"
log "pass"
