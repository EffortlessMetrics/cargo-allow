#!/usr/bin/env bash
# Cheap characterization for the operator-latency harness contract (#2468,
# #4366). The hosted operator-latency job supplies the actual binary
# execution proof.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

py="${PYTHON3:-python3}"
if ! command -v "${py}" >/dev/null 2>&1; then
  if command -v python >/dev/null 2>&1 && python -c 'import sys; sys.exit(0 if sys.version_info[0] >= 3 else 1)' >/dev/null 2>&1; then
    py=python
  else
    echo "a Python 3 interpreter is required" >&2
    exit 1
  fi
fi

bash -n scripts/perf-budget-smoke.sh
"${py}" -B scripts/test-qualify-worklist-pages.py
"${py}" - <<'PY'
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

script = Path("scripts/perf-budget-smoke.sh").read_text(encoding="utf-8")
v1 = json.loads(Path("docs/schemas/operator-latency.schema.json").read_text(encoding="utf-8"))
v2 = json.loads(Path("docs/schemas/operator-latency.v2.schema.json").read_text(encoding="utf-8"))
v3 = json.loads(Path("docs/schemas/operator-latency.v3.schema.json").read_text(encoding="utf-8"))
schema = json.loads(Path("docs/schemas/operator-latency.v4.schema.json").read_text(encoding="utf-8"))

assert v1["$id"].endswith("operator-latency.v1.schema.json")
assert v1["properties"]["schema_id"]["const"] == "cargo-allow.operator-latency.v1"
assert "cache_mode_samples" not in v1["$defs"]["sample_policy"]["properties"]
assert v2["$id"].endswith("operator-latency.v2.schema.json")
assert v2["properties"]["schema_version"]["const"] == 2
assert v2["properties"]["schema_id"]["const"] == "cargo-allow.operator-latency.v2"
assert "cache_mode_samples" in v2["$defs"]["sample_policy"]["required"]
assert "cache_mode" in v2["$defs"]["sample"]["required"]
assert set(v2["$defs"]["sample"]["properties"]["cache_mode"]["enum"]) == {"on", "off", "not_applicable"}
assert "agent_loop" not in v2["properties"]
# v3 remains a historical compatibility schema after the v4 bump.
assert v3["$id"].endswith("operator-latency.v3.schema.json")
assert v3["properties"]["schema_version"]["const"] == 3
assert v3["properties"]["schema_id"]["const"] == "cargo-allow.operator-latency.v3"
assert "semantic_payload_bytes" not in v3["$defs"]["sample"]["properties"]
assert schema["$id"].endswith("operator-latency.v4.schema.json")
assert schema["properties"]["schema_version"]["const"] == 4
assert schema["properties"]["schema_id"]["const"] == "cargo-allow.operator-latency.v4"
assert "cache_mode_samples" in schema["$defs"]["sample_policy"]["required"]
assert "cache_mode" in schema["$defs"]["sample"]["required"]
assert "samples" in schema["required"]
# v4 is an additive bump over v3: per-sample and per-composite-step
# semantic_payload_bytes recording the semantic artifact's byte count,
# then the #4339 families as their own phases with optional receipt counts.
assert set(schema["$defs"]["sample"]["properties"]["phase"]["enum"]) == {
    "cold", "warm", "targeted", "agent_loop", "cadence", "delta", "incremental",
}
assert "agent_loop_samples" in schema["$defs"]["sample_policy"]["properties"]
assert "agent_loop_samples" not in schema["$defs"]["sample_policy"]["required"]
for family in ("cadence_samples", "delta_samples", "incremental_samples"):
    assert family in schema["$defs"]["sample_policy"]["properties"]
    assert family not in schema["$defs"]["sample_policy"]["required"]
assert schema["$defs"]["sample"]["properties"]["payload_bytes"]["type"] == ["integer", "null"]
assert schema["$defs"]["sample"]["properties"]["semantic_payload_bytes"]["type"] == ["integer", "null"]
assert schema["$defs"]["sample"]["properties"]["semantic_payload_bytes"]["minimum"] == 0
assert "payload_bytes" not in schema["$defs"]["sample"]["required"]
assert "semantic_payload_bytes" not in schema["$defs"]["sample"]["required"]
composite_steps = (
    schema["$defs"]["agent_loop"]["properties"]["composite"]["properties"]["steps"]["items"]
)
assert composite_steps["properties"]["semantic_payload_bytes"]["type"] == ["integer", "null"]
assert composite_steps["properties"]["semantic_payload_bytes"]["minimum"] == 0
assert "agent_loop" in schema["properties"]
assert "agent_loop" not in schema["required"]
agent_loop = schema["$defs"]["agent_loop"]
assert set(agent_loop["required"]) == {"composite", "hooks_overhead"}
assert set(agent_loop["properties"]["composite"]["required"]) == {
    "name", "steps", "total_elapsed_ms",
}
assert set(agent_loop["properties"]["hooks_overhead"]["required"]) == {
    "wrapped_sample", "bare_sample", "wrapped_elapsed_ms", "bare_elapsed_ms", "overhead_ms",
}
for marker in (
    "HARD_CEILING_MS",
    "semantic_artifact",
    "cache_cold_on",
    "cache_warm_on",
    "cache_disabled_off",
    "--persistent-cache",
    "normalize_json",
    'output_dir="${output_dir%/}"',
    'mkdir -p "${ROOT}/target"',
    '[[ "${binary,,}" == *.exe ]]',
    "operator-latency.receipt.json",
    'write_receipt "pass" ""',
    # #4366 agentic-surface extension.
    'schema_id": "cargo-allow.operator-latency.v4"',
    "payload_bytes",
    "semantic_payload_bytes",
    "agent_loop_worklist",
    "agent_loop_why_plan",
    "agent_loop_add",
    "agent_loop_check",
    "cargo-allow.add-finding-plan.v1",
    "add-plan-application",
    "measure_worklist_pages",
    "qualify-worklist-pages.py",
    "hooks_wrapped_check",
    "hooks_bare_check",
    "--mode explicit-tool-under-test",
    "executable_digest",
    "worklist_summary",
    "check_summary",
    "--command-summary-output",
    "cargo-allow.core-command-summary.v1",
    "git clone --shared",
    "agent_loop_probe.rs",
    "payload_ceilings",
    "524288",
    "8388608",
    "16384",
    "12288",
    "4096",
    "sample_field",
):
    assert marker in script, marker
# Execute the production bootstrap, stopping before artifact measurements.
# The marker executable and cwd are independent controls; no Cargo build or
# latency observation is supplied by this fixture.
bootstrap, boundary, _ = script.partition("\nPERF_BINARY_REL=")
assert boundary, "missing production bootstrap boundary"
with tempfile.TemporaryDirectory(prefix="perf-binary-path-") as temporary:
    root = Path(temporary)
    (root / "scripts").mkdir()
    clone = root / "fixture clone"
    clone.mkdir()
    probe = root / "scripts/perf-budget-smoke.sh"
    probe.write_text(
        bootstrap + '\ncd "$PROBE_CWD"\n"$binary"\n',
        encoding="utf-8",
    )
    marker = "selected-perf-binary"
    binaries = (
        "target/release/cargo-allow",
        "target/bin with spaces/cargo-allow",
        "target/windows/cargo-allow.exe",
    )
    for relative in binaries:
        executable = root / relative
        executable.parent.mkdir(parents=True, exist_ok=True)
        executable.write_text(
            "#!/usr/bin/env bash\nprintf '%s\\n' 'selected-perf-binary'\n",
            encoding="utf-8",
        )
        executable.chmod(0o755)

    # A hostile CDPATH must not change which relative directory is selected.
    decoy = root / "decoy"
    decoy_binary = decoy / binaries[0]
    decoy_binary.parent.mkdir(parents=True)
    decoy_binary.write_text(
        "#!/usr/bin/env bash\nprintf '%s\\n' 'wrong-perf-binary'\n",
        encoding="utf-8",
    )
    decoy_binary.chmod(0o755)

    # Kernel lookup of symlink/.. must keep selecting the original file,
    # even when a different executable exists at the logical parent.
    (root / "alternate/inner").mkdir(parents=True)
    selected = root / "alternate/selected/cargo-allow"
    selected.parent.mkdir()
    selected.write_text(
        "#!/usr/bin/env bash\nprintf '%s\\n' 'selected-symlink-parent'\n",
        encoding="utf-8",
    )
    selected.chmod(0o755)
    logical = root / "target/selected/cargo-allow"
    logical.parent.mkdir()
    logical.write_text(
        "#!/usr/bin/env bash\nprintf '%s\\n' 'wrong-logical-parent'\n",
        encoding="utf-8",
    )
    logical.chmod(0o755)
    (root / "target/link-to-dir").symlink_to(root / "alternate/inner", target_is_directory=True)
    symlink_override = "target/link-to-dir/../selected/cargo-allow"
    assert (root / symlink_override).samefile(selected)
    assert not (root / symlink_override).samefile(logical)

    def run_probe(override):
        environment = os.environ.copy()
        environment.update({
            "CARGO_ALLOW_BIN": override,
            "OUTPUT_DIR": str(root / "receipt"),
            "PROFILE": "debug",
            "PROBE_CWD": str(clone),
            "PYTHON3": sys.executable,
            "CDPATH": str(decoy),
        })
        return subprocess.run(
            ["bash", str(probe)], cwd=clone, env=environment,
            capture_output=True, text=True, timeout=20,
        )

    cases = (
        ("target/release/cargo-allow", marker),
        ("./target/release/cargo-allow", marker),
        ("target/bin with spaces/cargo-allow", marker),
        (str(root / "target/release/cargo-allow"), marker),
        ("target/windows/cargo-allow", marker),
        ("target/windows/cargo-allow.exe", marker),
        (symlink_override, "selected-symlink-parent"),
        (str(root / symlink_override), "selected-symlink-parent"),
    )
    for override, expected_marker in cases:
        for _ in range(2):
            result = run_probe(override)
            assert result.returncode == 0, (
                override, result.returncode, result.stdout, result.stderr,
            )
            assert result.stdout.strip() == expected_marker, (override, result.stdout)
            assert not list((root / "target").glob("cargo-allow-operator-latency.*"))
        print(f"ok binary cwd control: {override}")

    missing = run_probe("target/absent/cargo-allow")
    assert missing.returncode == 1, (missing.stdout, missing.stderr)
    assert "cargo-allow binary is not executable: target/absent/cargo-allow" in missing.stderr
    assert marker not in missing.stdout
    assert not list((root / "target").glob("cargo-allow-operator-latency.*"))
    print("ok missing binary refuses before cwd probe")

PY

# Binary selection is admission, before identity capture or sample dispatch.
# Native Unix probes execute independent marker files. Windows-family probes
# simulate only uname-based selection policy; they do not execute Windows code.
"${py}" - <<'PY_BINARY_SELECTION'
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

script = Path("scripts/perf-budget-smoke.sh").read_text(encoding="utf-8")
bootstrap, boundary, _ = script.partition("\nPERF_BINARY_REL=")
assert boundary, "missing production bootstrap boundary"


class BinarySelectionControls(unittest.TestCase):
    def invoke(self, entries, *, override="target/selected/cargo-allow",
               platform_name="Linux", execute=True):
        with tempfile.TemporaryDirectory(prefix="perf-binary-selection-") as temporary:
            root = Path(temporary)
            (root / "scripts").mkdir()
            clone = root / "fixture clone"
            clone.mkdir()
            probe = root / "scripts/perf-budget-smoke.sh"
            probe.write_text(
                bootstrap
                + '\nprintf "dispatch-ready:%s\\n" "$binary"\n'
                + 'if [[ "$PROBE_EXECUTE" == yes ]]; then "$binary"; fi\n',
                encoding="utf-8",
            )
            for relative, kind, marker in entries:
                candidate = root / relative
                candidate.parent.mkdir(parents=True, exist_ok=True)
                if kind == "directory":
                    candidate.mkdir()
                else:
                    candidate.write_text(
                        "#!/usr/bin/env bash\nprintf '%s\\n' '" + marker + "'\n",
                        encoding="utf-8",
                    )
                    candidate.chmod(0o755 if kind == "executable" else 0o644)

            shims = root / "platform-shims"
            shims.mkdir()
            uname = shims / "uname"
            uname.write_text(
                "#!/bin/sh\nprintf '%s\\n' '" + platform_name + "'\n",
                encoding="utf-8",
            )
            uname.chmod(0o755)
            environment = os.environ.copy()
            environment.update({
                "PATH": str(shims) + os.pathsep + environment["PATH"],
                "CARGO_ALLOW_BIN": override,
                "OUTPUT_DIR": str(root / "receipt"),
                "PROFILE": "debug",
                "PROBE_CWD": str(clone),
                "PROBE_EXECUTE": "yes" if execute else "no",
                "PYTHON3": sys.executable,
                "CDPATH": "",
            })
            result = subprocess.run(
                ["bash", str(probe)], cwd=clone, env=environment,
                capture_output=True, text=True, timeout=20,
            )
            self.assertFalse(
                list((root / "target").glob("cargo-allow-operator-latency.*")),
                "binary selection left a disposable run directory",
            )
            return result, root

    def assert_selected(self, entries, expected, marker, **options):
        result, root = self.invoke(entries, **options)
        self.assertEqual(result.returncode, 0, result.stderr)
        lines = [f"dispatch-ready:{root / expected}"]
        if options.get("execute", True):
            lines.append(marker)
        self.assertEqual(result.stdout.splitlines(), lines, result.stdout)

    def test_unix_literal_and_fallback_selection(self):
        literal = "target/selected/cargo-allow"
        suffix = literal + ".exe"
        cases = (
            ("both_executable", (
                (literal, "executable", "literal-marker"),
                (suffix, "executable", "suffix-marker"),
            ), literal, "literal-marker", literal),
            ("nonexecutable_sibling", (
                (literal, "executable", "literal-marker"),
                (suffix, "nonexecutable", "unusable-suffix"),
            ), literal, "literal-marker", literal),
            ("directory_sibling", (
                (literal, "executable", "literal-marker"),
                (suffix, "directory", ""),
            ), literal, "literal-marker", literal),
            ("nonexecutable_literal_fallback", (
                (literal, "nonexecutable", "unusable-literal"),
                (suffix, "executable", "suffix-marker"),
            ), suffix, "suffix-marker", literal),
            ("missing_literal_fallback", (
                (suffix, "executable", "suffix-marker"),
            ), suffix, "suffix-marker", literal),
            ("explicit_exe", (
                (suffix, "executable", "suffix-marker"),
            ), suffix, "suffix-marker", suffix),
        )
        for label, entries, expected, marker, override in cases:
            for repetition in range(2):
                with self.subTest(case=label, repetition=repetition):
                    self.assert_selected(entries, expected, marker, override=override)
                    print(f"ok Unix binary selection: {label}, repetition {repetition}")

    def test_unix_unusable_candidates_refuse_before_dispatch(self):
        literal = "target/selected/cargo-allow"
        suffix = literal + ".exe"
        cases = (
            ("nonexecutable_literal", ((literal, "nonexecutable", "unusable"),)),
            ("nonexecutable_suffix", ((suffix, "nonexecutable", "unusable"),)),
            ("both_nonexecutable", (
                (literal, "nonexecutable", "unusable-literal"),
                (suffix, "nonexecutable", "unusable-suffix"),
            )),
            ("directory_literal", ((literal, "directory", ""),)),
            ("directory_suffix", ((suffix, "directory", ""),)),
            ("both_directories", (
                (literal, "directory", ""), (suffix, "directory", ""),
            )),
        )
        for label, entries in cases:
            for repetition in range(2):
                with self.subTest(case=label, repetition=repetition):
                    result, _ = self.invoke(entries, execute=False)
                    self.assertEqual(result.returncode, 1, (result.stdout, result.stderr))
                    self.assertIn(
                        "cargo-allow binary is not executable: " + literal,
                        result.stderr,
                    )
                    self.assertNotIn("dispatch-ready:", result.stdout)
                    self.assertNotIn("unusable", result.stdout)
                    print(f"ok Unix binary refusal: {label}, repetition {repetition}")

    def test_windows_family_literal_exe_policy_without_dispatch(self):
        literal = "target/selected/cargo-allow"
        suffix = literal + ".exe"
        for platform_name in ("MINGW64_NT-fixture", "MSYS_NT-fixture", "CYGWIN_NT-fixture"):
            for explicit in (False, True):
                for repetition in range(2):
                    with self.subTest(platform=platform_name, explicit=explicit,
                                      repetition=repetition):
                        entries = (
                            (literal, "executable", "literal-marker"),
                            (suffix, "nonexecutable", "native-exe-fixture"),
                        )
                        self.assert_selected(
                            entries, suffix, "native-exe-fixture",
                            override=suffix if explicit else literal,
                            platform_name=platform_name, execute=False,
                        )
                        print(f"ok Windows-family selection policy: {platform_name}, "
                              f"explicit {explicit}, repetition {repetition}")


if __name__ == "__main__":
    unittest.main(verbosity=2)
PY_BINARY_SELECTION

# The receipt consumer belongs to this same operator-harness contract.
"${py}" - <<'PY_RECEIPT'
"""Exercise the actual inline CI receipt consumer with synthetic v4 receipts.

These fixtures test duration, byte-count and retained-digest admission, not
latency or real command output. No second runtime validator or third-party dependency
is introduced.
"""
import hashlib
import importlib.util
import json
import math
import subprocess
import sys
import tempfile
import textwrap
import unittest
from pathlib import Path

ROOT = Path.cwd()
fixture_spec = importlib.util.spec_from_file_location(
    "worklist_fixture", ROOT / "scripts/test-qualify-worklist-pages.py"
)
worklist_fixture = importlib.util.module_from_spec(fixture_spec)
fixture_spec.loader.exec_module(worklist_fixture)
WORKLIST_NAMES = ("worklist", "agent_loop_worklist")
SCHEMA_PATH = "docs/schemas/operator-latency.v4.schema.json"
RECEIPT_PATH = "target/perf-budget/operator-latency.receipt.json"


def consumer_source():
    workflow = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
    marker = "\n      - name: Validate operator latency receipt contract\n"
    assert workflow.count(marker) == 1, "missing or ambiguous CI receipt consumer"
    block = workflow.split(marker, 1)[1].split("\n      - ", 1)[0]
    _, start, body = block.partition("          python3 - <<'PY'\n")
    assert start, "missing CI consumer Python boundary"
    source, end, _ = body.partition("\n          PY")
    assert end, "missing CI consumer heredoc end"
    return textwrap.dedent(source) + "\n"


def retained_sizes(index):
    # Artifact and semantic files carry different known UTF-8 byte lengths
    # so each recorded count is an independent control. Sizes depend only on
    # the fixture index: mutating a receipt count cannot move its file.
    return 16 + index, 64 + index


def receipt_fixture():
    names = [
        ("cache_cold_on", "cold", "on"),
        ("cache_warm_on", "warm", "on"),
        ("cache_disabled_off", "targeted", "off"),
        ("first_audit", "cold", "not_applicable"),
        ("warm_check", "warm", "not_applicable"),
        ("full_check_json", "warm", "not_applicable"),
        ("why_fast_path", "targeted", "not_applicable"),
        ("worklist", "targeted", "not_applicable"),
        ("diff_base", "targeted", "not_applicable"),
        ("warm_audit", "warm", "not_applicable"),
        ("worklist_summary", "targeted", "not_applicable"),
        ("check_summary", "targeted", "not_applicable"),
        ("agent_loop_worklist", "agent_loop", "not_applicable"),
        ("agent_loop_why_plan", "agent_loop", "not_applicable"),
        ("agent_loop_add", "agent_loop", "not_applicable"),
        ("agent_loop_check", "agent_loop", "not_applicable"),
        ("hooks_wrapped_check", "agent_loop", "not_applicable"),
        ("hooks_bare_check", "agent_loop", "not_applicable"),
        ("cadence_explicit_date", "cadence", "not_applicable"),
        ("incremental_one_file_check", "incremental", "on"),
        ("delta_compile_moved_pair", "delta", "not_applicable"),
        ("delta_compile_unchanged_pair", "delta", "not_applicable"),
    ]
    samples = []
    for index, (name, phase, mode) in enumerate(names):
        artifact_size, semantic_size = retained_sizes(index)
        samples.append({
            "name": name, "phase": phase, "cache_mode": mode,
            "argv": ["cargo-allow", "check"], "elapsed_ms": 1,
            "status": "passed", "payload_bytes": artifact_size,
            "semantic_payload_bytes": semantic_size,
            "artifact": {
                "path": f"{name}.json", "sha256": hashlib.sha256(b"a" * artifact_size).hexdigest(),
            },
            "semantic_artifact": {
                "path": f"{name}.semantic.json", "sha256": hashlib.sha256(b"s" * semantic_size).hexdigest(),
            },
        })
        if name in WORKLIST_NAMES:
            samples[-1] = worklist_fixture.operator_fixture(name)[0]
        if name == "full_check_json":
            samples[-1]["artifact"]["path"] = "artifacts/full-check.json"
            samples[-1]["semantic_artifact"]["path"] = "artifacts/full-check.receipt.json"
            samples[-1]["argv"] = [
                "check", "--mode", "no-new", "--format", "json", "--receipt",
                "target/perf-budget/artifacts/full-check.receipt.json", "--output",
                "target/perf-budget/artifacts/full-check.json",
            ]
    return {
        "schema_version": 4, "schema_id": "cargo-allow.operator-latency.v4",
        "tool": "cargo-allow", "command": "operator-latency", "result": "pass",
        "binary": {"path": "target/release/cargo-allow", "sha256": "0" * 64, "profile": "release"},
        "host": {"os": "Linux", "release": "fixture", "machine": "x86_64", "rustc": "fixture"},
        "repository": {"commit": "a" * 40, "tracked_files": 0, "policy_entries": 0},
        "sample_policy": {
            "cold_process_samples": 2, "warm_process_samples": 4,
            "targeted_samples": 6, "agent_loop_samples": 6,
            "cadence_samples": 1, "delta_samples": 2, "incremental_samples": 1,
            "cache_mode_samples": {"on": 3, "off": 1, "not_applicable": 18},
        },
        "budget": {
            "name": "operator_loop_hard_ceiling", "kind": "catastrophic_regression",
            "ceiling_ms": 60000, "disposition": "passed",
        },
        "agent_loop": {
            "composite": {
                "name": "agent_loop", "added_allow_id": "fixture-allow",
                "steps": [
                    {
                        "sample": name, "elapsed_ms": 1,
                        "payload_bytes": 16 + index,
                        "semantic_payload_bytes": 64 + index,
                    }
                    for index, name in enumerate((
                        "agent_loop_worklist", "agent_loop_why_plan",
                        "agent_loop_add", "agent_loop_check",
                    ))
                ],
                "total_elapsed_ms": 4,
            },
            "hooks_overhead": {
                "wrapped_sample": "hooks_wrapped_check", "bare_sample": "hooks_bare_check",
                "wrapped_elapsed_ms": 1, "bare_elapsed_ms": 1, "overhead_ms": 0,
            },
        },
        "samples": samples,
        "claim_boundary": ["synthetic receipt admission fixture"],
        "limitations": ["not a latency or real command-output observation"],
    }


def duration_paths():
    return (
        [("samples", i, "elapsed_ms") for i in range(22)]
        + [("agent_loop", "composite", "steps", i, "elapsed_ms") for i in range(4)]
        + [
            ("agent_loop", "composite", "total_elapsed_ms"),
            ("agent_loop", "hooks_overhead", "wrapped_elapsed_ms"),
            ("agent_loop", "hooks_overhead", "bare_elapsed_ms"),
        ]
    )


def set_duration(receipt, path, value):
    node = receipt
    for key in path[:-1]:
        node = node[key]
    node[path[-1]] = value
    if path[0] == "samples" and node["name"] in WORKLIST_NAMES and type(value) is int and 0 <= value <= 60000:
        # Positive duration boundaries must agree with retained command timing.
        # Arbitrary invalid values retain the original files and fail generic admission.
        node.update(worklist_fixture.operator_fixture(node["name"], value)[0])
    # Keep unrelated durations admissible and arithmetic valid so they cannot mask this field.
    composite = receipt["agent_loop"]["composite"]
    if path[:3] == ("agent_loop", "composite", "steps") and isinstance(value, (int, float)):
        composite["total_elapsed_ms"] = max(
            0, math.ceil(sum(step["elapsed_ms"] for step in composite["steps"]))
        )
    elif path == ("agent_loop", "composite", "total_elapsed_ms") and isinstance(value, (int, float)):
        for step in composite["steps"]:
            step["elapsed_ms"] = 0
    elif path[:2] == ("agent_loop", "hooks_overhead") and isinstance(value, (int, float)):
        hooks = receipt["agent_loop"]["hooks_overhead"]
        hooks["overhead_ms"] = hooks["wrapped_elapsed_ms"] - hooks["bare_elapsed_ms"]


def duration_diagnostic(path):
    # Literal consumer diagnostics distinguish duration admission from arithmetic.
    if path[0] == "samples":
        return "samples.elapsed_ms must be nonnegative integers within the ceiling"
    if path[:3] == ("agent_loop", "composite", "steps"):
        return "agent_loop.composite.steps.elapsed_ms must be nonnegative integers"
    if path == ("agent_loop", "composite", "total_elapsed_ms"):
        return "agent_loop.composite.total_elapsed_ms must be a nonnegative integer"
    if path[:2] == ("agent_loop", "hooks_overhead"):
        return "agent_loop.hooks_overhead elapsed values must be nonnegative integers"
    raise AssertionError(f"uncovered duration path: {path}")


class ReceiptAdmissionControls(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.source = consumer_source()
        cls.schema_text = (ROOT / SCHEMA_PATH).read_text(encoding="utf-8")

    def invoke(self, receipt, *, write_receipt=True, mutate_retained=None):
        with tempfile.TemporaryDirectory(prefix="operator-duration-") as directory:
            root = Path(directory)
            schema_path = root / SCHEMA_PATH
            schema_path.parent.mkdir(parents=True)
            schema_path.write_text(self.schema_text, encoding="utf-8")
            helper_path = root / "scripts/qualify-worklist-pages.py"
            helper_path.parent.mkdir(parents=True)
            helper_path.write_bytes((ROOT / "scripts/qualify-worklist-pages.py").read_bytes())
            if write_receipt:
                receipt_path = root / RECEIPT_PATH
                receipt_path.parent.mkdir(parents=True)
                receipt_path.write_text(json.dumps(receipt), encoding="utf-8")
                # Retain one file per recorded digest at exactly the
                # fixture's deterministic byte counts; mutated counts must
                # not be able to pass by moving the files instead.
                for index, sample in enumerate(receipt["samples"]):
                    if sample["name"] in WORKLIST_NAMES:
                        elapsed = sample["elapsed_ms"]
                        valid_elapsed = type(elapsed) is int and 0 <= elapsed <= 60000
                        _, files = worklist_fixture.operator_fixture(sample["name"], elapsed if valid_elapsed else 1)
                        # Fixed fixture paths/bytes do not follow mutated hashes or counts.
                        for path, data in files.items():
                            retained = receipt_path.parent / path
                            retained.parent.mkdir(parents=True, exist_ok=True)
                            retained.write_bytes(data)
                        continue
                    artifact_size, semantic_size = retained_sizes(index)
                    for key, size, prefix in (
                        ("artifact", artifact_size, b"a"),
                        ("semantic_artifact", semantic_size, b"s"),
                    ):
                        retained = receipt_path.parent / sample[key]["path"]
                        retained.parent.mkdir(parents=True, exist_ok=True)
                        retained.write_bytes(prefix * size)
                if mutate_retained is not None:
                    mutate_retained(receipt_path.parent)
            return subprocess.run(
                [sys.executable, "-"], input=self.source, cwd=root,
                capture_output=True, text=True, timeout=20,
            )

    def assert_accepted(self, receipt):
        result = self.invoke(receipt)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout.strip(), "validated 22 operator-latency samples")

    def assert_rejected(self, receipt, label, *, diagnostic=None):
        result = self.invoke(receipt)
        self.assertEqual(
            result.returncode, 1,
            f"invalid receipt accepted: {label}; stdout={result.stdout!r}; stderr={result.stderr!r}",
        )
        self.assertNotIn("validated 22 operator-latency samples", result.stdout)
        self.assertTrue(result.stderr, f"missing rejection diagnostic: {label}")
        if diagnostic is not None:
            self.assertIn(diagnostic, result.stderr)

    def test_schema_duration_contract(self):
        schema = json.loads(self.schema_text)
        sample = schema["$defs"]["sample"]
        self.assertEqual(sample["properties"]["elapsed_ms"]["minimum"], 0)
        self.assertEqual(sample["allOf"][0]["then"]["properties"]["elapsed_ms"], {"type": "integer", "minimum": 0})
        composite = schema["$defs"]["agent_loop"]["properties"]["composite"]["properties"]
        self.assertEqual(composite["steps"]["items"]["properties"]["elapsed_ms"], {"type": "integer", "minimum": 0})
        self.assertEqual(composite["total_elapsed_ms"], {"type": "integer", "minimum": 0})
        hooks = schema["$defs"]["agent_loop"]["properties"]["hooks_overhead"]["properties"]
        for field in ("wrapped_elapsed_ms", "bare_elapsed_ms"):
            self.assertEqual(hooks[field], {"type": "integer", "minimum": 0})
        self.assertEqual(hooks["overhead_ms"], {"type": "integer"})

    def test_schema_byte_count_contract(self):
        schema = json.loads(self.schema_text)
        sample = schema["$defs"]["sample"]
        self.assertEqual(sample["properties"]["payload_bytes"], {"type": ["integer", "null"], "minimum": 0})
        self.assertEqual(sample["properties"]["semantic_payload_bytes"], {"type": ["integer", "null"], "minimum": 0})
        steps = schema["$defs"]["agent_loop"]["properties"]["composite"]["properties"]["steps"]["items"]["properties"]
        self.assertEqual(steps["payload_bytes"], {"type": ["integer", "null"], "minimum": 0})
        self.assertEqual(steps["semantic_payload_bytes"], {"type": ["integer", "null"], "minimum": 0})

    def test_byte_counts_match_retained_files(self):
        receipt = receipt_fixture()
        for repetition in range(2):
            with self.subTest(repetition=repetition):
                self.assert_accepted(receipt)

    def test_full_json_row_is_required_with_its_actual_command_and_artifacts(self):
        cases = (
            ("missing", lambda r: r["samples"][5].__setitem__("name", "replacement"),
             "expected exactly one full_check_json sample"),
            ("duplicate", lambda r: r["samples"][4].__setitem__("name", "full_check_json"),
             "expected exactly one full_check_json sample"),
            ("wrong_format", lambda r: r["samples"][5]["argv"].__setitem__(4, "markdown"),
             "full_check_json must measure the full JSON check command"),
            ("wrong_output", lambda r: r["samples"][5]["argv"].__setitem__(8, "other.json"), None),
            ("wrong_receipt", lambda r: r["samples"][5]["argv"].__setitem__(6, "other.json"), None),
            ("wrong_phase", lambda r: r["samples"][5].__setitem__("phase", "targeted"), None),
        )
        for label, mutate, diagnostic in cases:
            with self.subTest(label=label):
                receipt = receipt_fixture()
                mutate(receipt)
                self.assert_rejected(receipt, label, diagnostic=diagnostic)

    def test_retained_digests_and_file_refusals(self):
        # Each negative starts from the same accepted bytes and correct sizes.
        # A same-size substitution exercises hashing independently of size checks.
        self.assert_accepted(receipt_fixture())
        for index in (3, 5):
            for key in ("artifact", "semantic_artifact"):
                with self.subTest(index=index, key=key, mutation="digest"):
                    receipt = receipt_fixture()
                    receipt["samples"][index][key]["sha256"] = "0" * 64
                    self.assert_rejected(receipt, key, diagnostic=f"{key} sha256 must match")
                for mutation in ("same_size", "truncated", "missing"):
                    with self.subTest(index=index, key=key, mutation=mutation):
                        receipt = receipt_fixture()
                        path = receipt["samples"][index][key]["path"]
                        def mutate(root):
                            retained = root / path
                            if mutation == "missing":
                                retained.unlink()
                            else:
                                data = retained.read_bytes()
                                retained.write_bytes(b"x" + data[1:] if mutation == "same_size" else data[:-1])
                        result = self.invoke(receipt, mutate_retained=mutate)
                        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                        self.assertNotIn("validated 22 operator-latency samples", result.stdout)
                        diagnostic = {
                            "same_size": f"{key} sha256 must match",
                            "truncated": "must match the retained",
                            "missing": "FileNotFoundError",
                        }[mutation]
                        self.assertIn(diagnostic, result.stderr)

    def test_worklist_transitive_members_are_required(self):
        # These are outside the ordinary sample's direct artifact pointers.
        for member in ("full.json", "page-000025.json"):
            for mutation in ("same_size", "missing"):
                with self.subTest(member=member, mutation=mutation):
                    def mutate(root):
                        retained = root / "artifacts/worklist-pages" / member
                        if mutation == "missing":
                            retained.unlink()
                        else:
                            data = retained.read_bytes()
                            retained.write_bytes(b"x" + data[1:])
                    result = self.invoke(receipt_fixture(), mutate_retained=mutate)
                    self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                    self.assertNotIn("validated 22 operator-latency samples", result.stdout)
                    diagnostic = "FileNotFoundError" if mutation == "missing" else "retained member bytes/hash drift"
                    self.assertIn(diagnostic, result.stderr)

    def test_byte_count_admission_refusals(self):
        sample_index = 3
        cases = (
            ("artifact_negative",
             lambda r: r["samples"][sample_index].__setitem__("payload_bytes", -1),
             "must be nonnegative integers"),
            ("semantic_negative",
             lambda r: r["samples"][sample_index].__setitem__("semantic_payload_bytes", -1),
             "must be nonnegative integers"),
            ("artifact_type",
             lambda r: r["samples"][sample_index].__setitem__("payload_bytes", True),
             "must be nonnegative integers"),
            ("semantic_type",
             lambda r: r["samples"][sample_index].__setitem__("semantic_payload_bytes", 1.5),
             "must be nonnegative integers"),
            ("semantic_null",
             lambda r: r["samples"][sample_index].__setitem__("semantic_payload_bytes", None),
             "must be nonnegative integers"),
            ("artifact_file_mismatch",
             lambda r: r["samples"][sample_index].__setitem__(
                 "payload_bytes", r["samples"][sample_index]["payload_bytes"] + 1),
             "must match the retained artifact size"),
            ("semantic_file_mismatch",
             lambda r: r["samples"][sample_index].__setitem__(
                 "semantic_payload_bytes", r["samples"][sample_index]["semantic_payload_bytes"] + 1),
             "must match the retained semantic artifact size"),
            ("steps_semantic_negative",
             lambda r: r["agent_loop"]["composite"]["steps"][1].__setitem__(
                 "semantic_payload_bytes", -1),
             "byte counts must be nonnegative integers"),
            ("steps_semantic_missing",
             lambda r: r["agent_loop"]["composite"]["steps"][1].pop("semantic_payload_bytes"),
             "byte counts must be nonnegative integers"),
        )
        for label, mutate, diagnostic in cases:
            with self.subTest(label=label):
                receipt = receipt_fixture()
                mutate(receipt)
                self.assert_rejected(receipt, label, diagnostic=diagnostic)

    def test_valid_duration_boundaries(self):
        for path in duration_paths():
            for value in (0, 60000):
                with self.subTest(path=path, value=value):
                    receipt = receipt_fixture()
                    set_duration(receipt, path, value)
                    self.assert_accepted(receipt)

    def test_negative_durations_refuse(self):
        for path in duration_paths():
            with self.subTest(path=path):
                receipt = receipt_fixture()
                set_duration(receipt, path, -1)
                self.assert_rejected(receipt, path, diagnostic=duration_diagnostic(path))

    def test_duration_types_refuse(self):
        for path in duration_paths():
            for value in (True, 1.5, None, "1"):
                with self.subTest(path=path, value=value):
                    receipt = receipt_fixture()
                    set_duration(receipt, path, value)
                    self.assert_rejected(receipt, (path, value), diagnostic=duration_diagnostic(path))

    def test_signed_hook_overhead_is_valid(self):
        for wrapped, bare in ((0, 1), (1, 0)):
            receipt = receipt_fixture()
            hooks = receipt["agent_loop"]["hooks_overhead"]
            hooks.update(
                wrapped_elapsed_ms=wrapped, bare_elapsed_ms=bare,
                overhead_ms=wrapped - bare,
            )
            for _ in range(2):
                self.assert_accepted(receipt)

    def test_existing_refusals(self):
        invalid = []
        for field, value in (("schema_id", "wrong"), ("schema_version", 5), ("result", "failed")):
            receipt = receipt_fixture()
            receipt[field] = value
            invalid.append((field, receipt))
        receipt = receipt_fixture()
        receipt["binary"]["profile"] = "debug"
        invalid.append(("profile", receipt))
        receipt = receipt_fixture()
        receipt["samples"].pop()
        invalid.append(("sample_count", receipt))
        receipt = receipt_fixture()
        receipt["samples"][0]["elapsed_ms"] = 60001
        invalid.append(("sample_ceiling", receipt))
        receipt = receipt_fixture()
        receipt["agent_loop"]["composite"]["total_elapsed_ms"] = 0
        invalid.append(("composite_arithmetic", receipt))
        receipt = receipt_fixture()
        receipt["agent_loop"]["hooks_overhead"]["overhead_ms"] = 99
        invalid.append(("hooks_arithmetic", receipt))
        for label, receipt in invalid:
            with self.subTest(label=label):
                self.assert_rejected(receipt, label)

    def test_missing_receipt_diagnostic(self):
        result = self.invoke(receipt_fixture(), write_receipt=False)
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing receipt:", result.stderr)
        self.assertIn("see the harness step output", result.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
PY_RECEIPT

# Missing-interpreter refusal must precede disposable fixture allocation.
# Restrict the child PATH independently of the Python running these controls.
"${py}" - <<'PY_INTERPRETER_ALLOCATION'
import contextlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

script = Path("scripts/perf-budget-smoke.sh").read_text(encoding="utf-8")
bootstrap, boundary, _ = script.partition("\nPERF_BINARY_REL=")
assert boundary, "missing production bootstrap boundary"
bash = shutil.which("bash")
assert bash, "bash is required for interpreter-allocation controls"


class InterpreterAllocationControls(unittest.TestCase):
    @contextlib.contextmanager
    def fixture(self, mode):
        with tempfile.TemporaryDirectory(prefix="perf-python-allocation-") as temporary:
            root = Path(temporary)
            (root / "scripts").mkdir()
            owned = root / "target/cargo-allow-operator-latency.pre-existing"
            owned.mkdir(parents=True)
            (owned / "keep").write_text("unrelated fixture\n", encoding="utf-8")
            candidate = root / "target/selected/cargo-allow"
            candidate.parent.mkdir()
            candidate.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
            candidate.chmod(0o755)
            probe = root / "scripts/perf-budget-smoke.sh"
            probe.write_text(
                bootstrap
                + '\nprintf "bootstrap-ready:%s\\n" "$py"\n'
                + '"${py}" -c \'import sys; assert sys.version_info[0] >= 3; print("selected-python3")\'\n',
                encoding="utf-8",
            )

            tools = root / "controlled bin"
            tools.mkdir()
            for command in ("dirname", "mkdir", "rm", "uname"):
                resolved = shutil.which(command)
                self.assertIsNotNone(resolved, command)
                (tools / command).symlink_to(resolved)
            # Match production admission on GNU and shasum-only hosts.
            # The custom-path positive also exercises fallback admission.
            hash_commands = ("shasum", "sha256sum") if mode == "custom" else (
                "sha256sum", "shasum",
            )
            digest_tool = next(
                (command for command in hash_commands if shutil.which(command)), None,
            )
            self.assertIsNotNone(digest_tool, "a SHA-256 utility is required")
            (tools / digest_tool).symlink_to(shutil.which(digest_tool))
            mktemp = shutil.which("mktemp")
            self.assertIsNotNone(mktemp)
            allocator = tools / "mktemp"
            allocator.write_text(
                '#!/bin/sh\nprintf "allocated\\n" >> "$ALLOCATOR_LOG"\n'
                + "exec " + shlex.quote(mktemp) + ' "$@"\n',
                encoding="utf-8",
            )
            allocator.chmod(0o755)

            preferred = "python3"
            selected = None
            if mode in ("default", "fallback", "custom"):
                name = {"default": "python3", "fallback": "python",
                        "custom": "preferred python"}[mode]
                interpreter = tools / name
                interpreter.write_text(
                    '#!/bin/sh\nprintf "%s\\n" "$*" >> "$INTERPRETER_LOG"\n'
                    + "exec " + shlex.quote(sys.executable) + ' "$@"\n',
                    encoding="utf-8",
                )
                interpreter.chmod(0o755)
                if mode == "custom":
                    preferred = selected = str(interpreter)
                elif mode == "fallback":
                    preferred, selected = "missing-preferred-python", "python"
                else:
                    selected = "python3"
            elif mode == "host":
                preferred = selected = sys.executable
            elif mode == "reject-fallback":
                preferred = "missing-preferred-python"
                interpreter = tools / "python"
                interpreter.write_text(
                    '#!/bin/sh\nprintf "%s\\n" "$*" >> "$INTERPRETER_LOG"\nexit 1\n',
                    encoding="utf-8",
                )
                interpreter.chmod(0o755)
            elif mode != "none":
                self.fail("unknown interpreter fixture mode: " + mode)

            yield {
                "root": root, "probe": probe, "tools": tools,
                "owned": owned, "preferred": preferred, "selected": selected,
                "digest_tool": digest_tool,
                "allocator_log": root / "allocator.calls",
                "interpreter_log": root / "interpreter.calls",
            }

    def invoke(self, fixture, *, profile="debug"):
        environment = os.environ.copy()
        environment.update({
            "PATH": str(fixture["tools"]),
            "PYTHON3": fixture["preferred"],
            "CARGO_ALLOW_BIN": "target/selected/cargo-allow",
            "OUTPUT_DIR": str(fixture["root"] / "receipt"),
            "PROFILE": profile,
            "ALLOCATOR_LOG": str(fixture["allocator_log"]),
            "INTERPRETER_LOG": str(fixture["interpreter_log"]),
            "CDPATH": "",
        })
        return subprocess.run(
            [bash, str(fixture["probe"])], cwd=fixture["root"],
            env=environment, capture_output=True, text=True, timeout=20,
        )

    def calls(self, path):
        return path.read_text(encoding="utf-8").splitlines() if path.exists() else []

    def new_fixtures(self, fixture):
        return sorted(path.name for path in (fixture["root"] / "target").glob(
            "cargo-allow-operator-latency.*"
        ) if path != fixture["owned"])

    def assert_clean(self, fixture):
        self.assertEqual(self.new_fixtures(fixture), [])
        self.assertEqual(
            (fixture["owned"] / "keep").read_text(encoding="utf-8"),
            "unrelated fixture\n",
        )

    def test_missing_or_rejected_interpreter_never_allocates(self):
        for mode in ("none", "reject-fallback"):
            with self.fixture(mode) as fixture:
                for repetition in range(2):
                    with self.subTest(mode=mode, repetition=repetition):
                        result = self.invoke(fixture)
                        print(
                            f"interpreter refusal {mode} repeat{repetition}: "
                            f"exit={result.returncode} "
                            f"allocations={len(self.calls(fixture['allocator_log']))} "
                            f"new_fixtures={self.new_fixtures(fixture)}",
                        )
                        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                        self.assertIn(
                            "a Python 3 interpreter is required to write the JSON receipt",
                            result.stderr,
                        )
                        self.assertNotIn("bootstrap-ready:", result.stdout)
                        self.assert_clean(fixture)
                        self.assertEqual(self.calls(fixture["allocator_log"]), [])
                        expected_calls = repetition + 1 if mode == "reject-fallback" else 0
                        self.assertEqual(
                            len(self.calls(fixture["interpreter_log"])), expected_calls,
                        )

    def test_usable_selection_allocates_and_cleans(self):
        for mode in ("default", "custom", "fallback", "host"):
            with self.fixture(mode) as fixture:
                for repetition in range(2):
                    with self.subTest(mode=mode, repetition=repetition):
                        result = self.invoke(fixture)
                        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                        self.assertEqual(
                            result.stdout.splitlines(),
                            ["bootstrap-ready:" + fixture["selected"], "selected-python3"],
                        )
                        print(f"usable interpreter {mode} repeat{repetition}: "
                              f"hash_admission={fixture['digest_tool']}")
                        self.assert_clean(fixture)
                        self.assertEqual(
                            len(self.calls(fixture["allocator_log"])), repetition + 1,
                        )

    def test_failure_after_setup_keeps_receipt_and_cleanup(self):
        with self.fixture("host") as fixture:
            for repetition in range(2):
                with self.subTest(repetition=repetition):
                    result = self.invoke(fixture, profile="invalid")
                    self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                    self.assertIn("PROFILE must be debug or release", result.stderr)
                    self.assertNotIn("bootstrap-ready:", result.stdout)
                    receipt = json.loads((fixture["root"] / "receipt" /
                                          "operator-latency.receipt.json").read_text(
                        encoding="utf-8",
                    ))
                    self.assertEqual(receipt["result"], "failed")
                    self.assertEqual(receipt["failure"], {
                        "kind": "instrument_failure",
                        "message": "PROFILE must be debug or release",
                    })
                    self.assert_clean(fixture)
                    self.assertEqual(
                        len(self.calls(fixture["allocator_log"])), repetition + 1,
                    )


if __name__ == "__main__":
    unittest.main(verbosity=2)
PY_INTERPRETER_ALLOCATION

# Execute the real hooks measurement with independently controlled stdout.
# The child emits UTF-8 bytes; the limit is a byte budget, not a character count.
"${py}" - <<'PY_HOOK_PAYLOAD'
import contextlib
import hashlib
import json
import os
import shlex
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

script = Path("scripts/perf-budget-smoke.sh").read_text(encoding="utf-8")
bootstrap, boundary, _ = script.partition("\nPERF_BINARY_REL=")
assert boundary, "missing production bootstrap boundary"
_, boundary, tail = script.partition("\nmeasure_hooks_sample() {\n")
assert boundary, "missing production hooks measurement"
body, boundary, _ = tail.partition("\n}\n")
assert boundary, "missing hooks measurement end"
measurement = "\nmeasure_hooks_sample() {\n" + body + "\n}\n"
CEILING = 524288
SAMPLES = ("hooks_wrapped_check", "hooks_bare_check")


class HookPayloadControls(unittest.TestCase):
    @contextlib.contextmanager
    def fixture(self):
        with tempfile.TemporaryDirectory(prefix="perf-hooks-payload-") as temporary:
            root = Path(temporary)
            (root / "scripts").mkdir()
            clone = root / "fixture clone"
            clone.mkdir()
            candidate = root / "target/selected/cargo-allow"
            candidate.parent.mkdir(parents=True)
            child = root / "controlled-child.py"
            child.write_text(
                "import sys\n"
                "size, marker, status = int(sys.argv[1]), sys.argv[2], int(sys.argv[3])\n"
                "prefix = (marker + '\\n').encode('utf-8')\n"
                "assert size >= len(prefix)\n"
                "remaining = size - len(prefix)\n"
                "sys.stdout.buffer.write(prefix + b'\\xc3\\xa9' * (remaining // 2)"
                " + b'x' * (remaining % 2))\n"
                "sys.stdout.flush()\nsys.exit(status)\n",
                encoding="utf-8",
            )
            candidate.write_text(
                "#!/bin/sh\nexec " + shlex.quote(sys.executable) + " "
                + shlex.quote(str(child)) + ' "$@"\n',
                encoding="utf-8",
            )
            candidate.chmod(0o755)
            probe = root / "scripts/perf-budget-smoke.sh"
            probe.write_text(
                bootstrap + measurement
                + '\nagent_loop_root="$PROBE_CWD"\n'
                + 'if [[ "$PROBE_CLOCK_MODE" == over ]]; then\n'
                + '  now_ms() {\n'
                + '    if [[ -e "$PROBE_CLOCK" ]]; then printf 60001; '
                + 'else : >"$PROBE_CLOCK"; printf 0; fi\n'
                + '  }\nfi\n'
                + 'measure_hooks_sample "$PROBE_SAMPLE" '
                + '"artifacts/$PROBE_SAMPLE.md" "Result: passed" '
                + '"$PROBE_SIZE" "$PROBE_MARKER" "$PROBE_EXIT"\n'
                + 'write_receipt "pass" ""\n'
                + 'printf "hooks-probe-complete\\n"\n',
                encoding="utf-8",
            )
            yield root, clone, probe

    def invoke(self, fixture, sample, size, *, marker="Result: passed",
               status=0, clock="normal"):
        root, clone, probe = fixture
        environment = os.environ.copy()
        environment.update({
            "CARGO_ALLOW_BIN": "target/selected/cargo-allow",
            "OUTPUT_DIR": str(root / "receipt"),
            "PROFILE": "debug", "HARD_CEILING_MS": "60000",
            "PYTHON3": sys.executable, "CDPATH": "",
            "PROBE_CWD": str(clone), "PROBE_SAMPLE": sample,
            "PROBE_SIZE": str(size), "PROBE_MARKER": marker,
            "PROBE_EXIT": str(status), "PROBE_CLOCK_MODE": clock,
            "PROBE_CLOCK": str(root / "controlled-clock"),
            "PERF_AGENT_LOOP_SUMMARY": "",
        })
        (root / "controlled-clock").unlink(missing_ok=True)
        result = subprocess.run(
            ["bash", str(probe)], cwd=clone, env=environment,
            capture_output=True, text=True, timeout=20,
        )
        artifact = root / "receipt/artifacts" / (sample + ".md")
        metrics = (root / "receipt/.operator-latency.samples.tsv").read_text(encoding="utf-8")
        receipt = json.loads((root / "receipt/operator-latency.receipt.json")
                             .read_text(encoding="utf-8"))
        self.assertEqual(len(artifact.read_bytes()), size)
        self.assertFalse(list((root / "target").glob("cargo-allow-operator-latency.*")))
        return result, artifact, metrics, receipt

    def test_valid_byte_boundaries_record_real_payload(self):
        for sample in SAMPLES:
            with self.fixture() as fixture:
                for size in (64, CEILING - 1, CEILING):
                    with self.subTest(sample=sample, size=size):
                        result, artifact, metrics, receipt = self.invoke(fixture, sample, size)
                        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                        self.assertIn("hooks-probe-complete", result.stdout)
                        fields = metrics.strip().split("\t")
                        self.assertEqual(len(fields), 11)
                        self.assertEqual(fields[1], sample)
                        self.assertEqual(fields[7], "passed")
                        self.assertEqual(int(fields[9]), size)
                        self.assertEqual(int(fields[10]), size)
                        self.assertEqual(fields[4], hashlib.sha256(artifact.read_bytes()).hexdigest())
                        self.assertEqual(fields[3:5], fields[5:7])
                        self.assertEqual(receipt["result"], "pass")
                        self.assertEqual(receipt["samples"][0]["payload_bytes"], size)
                        self.assertEqual(receipt["samples"][0]["semantic_payload_bytes"], size)
                        print(f"hooks payload positive {sample}: {size}B accepted")

    def test_oversized_byte_payload_refuses_repeatedly(self):
        for sample in SAMPLES:
            with self.fixture() as fixture:
                for repetition in range(2):
                    with self.subTest(sample=sample, repetition=repetition):
                        result, artifact, metrics, receipt = self.invoke(
                            fixture, sample, CEILING + 1,
                        )
                        print(f"hooks payload refusal {sample} repeat{repetition}: "
                              f"exit={result.returncode} bytes={len(artifact.read_bytes())}")
                        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                        self.assertIn(
                            f"{sample} payload {sample}.md at {CEILING + 1}B exceeded "
                            f"the {CEILING}B catastrophic payload ceiling", result.stderr,
                        )
                        self.assertNotIn("hooks-probe-complete", result.stdout)
                        self.assertEqual(metrics, "")
                        self.assertEqual(receipt["result"], "failed")
                        self.assertEqual(receipt["failure"]["kind"], "instrument_failure")
                        self.assertIn("catastrophic payload ceiling", receipt["failure"]["message"])

    def test_existing_failure_gates_remain_independent(self):
        for sample in SAMPLES:
            with self.fixture() as fixture:
                controls = (
                    ({"marker": "Wrong result"}, "semantic result did not contain expected marker"),
                    ({"status": 2}, "hooks sample failed (exit 2)"),
                    ({"clock": "over"}, "exceeded the 60000ms catastrophic ceiling (60001ms)"),
                )
                for options, diagnostic in controls:
                    with self.subTest(sample=sample, options=options):
                        result, _, metrics, receipt = self.invoke(fixture, sample, 64, **options)
                        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
                        self.assertIn(diagnostic, result.stderr)
                        self.assertNotIn("hooks-probe-complete", result.stdout)
                        self.assertEqual(metrics, "")
                        self.assertEqual(receipt["result"], "failed")
                        self.assertIn(diagnostic, receipt["failure"]["message"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
PY_HOOK_PAYLOAD

# Execute the new matrix row and production measurement/validation functions.
# Controlled child artifacts exercise refusal and retention, not real latency.
"${py}" - <<'PY_FULL_CHECK_JSON'
import ast
import copy
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

script = Path("scripts/perf-budget-smoke.sh").read_text(encoding="utf-8")
bootstrap, boundary, _ = script.partition("\nPERF_BINARY_REL=")
assert boundary, "missing production bootstrap boundary"
_, boundary, tail = script.partition("\nmeasure() {\n")
assert boundary, "missing production measurement"
body, boundary, _ = tail.partition("\n}\n")
assert boundary, "missing production measurement end"
measurement = "\nmeasure() {\n" + body + "\n}\n"
_, boundary, tail = script.partition('log "measuring warm full check JSON report and receipt"\n')
assert boundary, "missing full JSON matrix row"
matrix_row, boundary, _ = tail.partition('\n\n')
assert boundary, "missing full JSON matrix row end"
REPORT_LIMIT, RECEIPT_LIMIT = 8388608, 16384
STATUSES = (
    "matched", "new", "expired", "review_due", "location_drift", "stale",
    "ambiguous", "invalid_selector", "evidence_missing", "missing_required_field", "baseline_debt",
)
REPORT_SCHEMA = Path("docs/schemas/report.schema.json").read_bytes()


def command_artifacts():
    counts = {status: 0 for status in STATUSES}
    counts.update(matched=2, stale=1, weak_evidence_references=2)
    shared = {
        "schema_version": 1, "tool": "cargo-allow", "command": "check",
        "status": "passed", "failed": False,
        "claim_boundary": ["source_tree_inventory", "source_syntax_only"],
        "scanner_limitations": ["cargo_metadata_not_invoked"],
        "inventory": {"scope": "source_tree", "scanner": "source_syntax",
                      "source": "git_tracked", "completeness": "scoped", "files_scanned": 2},
        "source_inventory": {
            "findings": 2,
            "by_kind": [{"kind": kind, "total": 1, "matched": 1, "new": 0, "review_items": 0}
                        for kind in ("non_rust_file", "panic")],
            "by_family": [{"kind": kind, "family": family, "label": f"{kind}.{family}",
                           "total": 1, "matched": 1, "new": 0, "review_items": 0}
                          for kind, family in (("non_rust_file", "documentation"), ("panic", "unwrap"))],
        },
        "evidence_repair_queues": [],
    }
    report = copy.deepcopy(shared)
    report.update({
        "schema_id": "cargo-allow.report.v1",
        "rust_scanner": {"completeness": "scoped", "files_considered": 1, "files_scanned": 1,
                         "files_skipped": 0, "files_with_parse_errors": 0,
                         "skipped_by_reason": {"read_failed_or_unsupported": 0}},
        "summary": {"findings": 2, "outcomes": 3, **counts},
        "findings": [
            {"kind": "non_rust_file", "family": "documentation", "path": "docs/café.md",
             "line": None, "container": None, "ast_kind": "file"},
            {"kind": "panic", "family": "unwrap", "path": "src/lib.rs",
             "line": 1, "container": None, "ast_kind": "method_call"},
        ],
        "outcomes": [
            {"status": status, "allow_id": f"fixture-{index}", "candidate_ids": [],
             "finding_index": index if index < 2 else None, "score": 0, "message": "fixture"}
            for index, status in enumerate(("matched", "matched", "stale"))
        ],
    })
    receipt = copy.deepcopy(shared)
    receipt.update({
        "schema_id": "cargo-allow.receipt.v1", "mode": "no-new", "counts": counts,
        "advisory": {"review_items": 3, **{key: value for key, value in counts.items() if key != "matched"}},
        "run_id": "json-run", "started_at": "2026-10-10T00:00:01Z",
        "git_sha": "a" * 40, "policy_digest": "sha256:v1:" + "b" * 64,
    })
    reference = copy.deepcopy(receipt)
    reference.update(run_id="markdown-run", started_at="2026-10-10T00:00:00Z")
    audit = copy.deepcopy(report)
    audit.update(command="audit", audit_remediation_roadmap=[])
    return report, receipt, reference, audit


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode("utf-8")


class WhyProbeControls(unittest.TestCase):
    def test_fixture_isolates_setup_and_timed_command(self):
        row = script.split('log "measuring targeted why"\n', 1)[1].split('log "measuring worklist"', 1)[0]
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for subdir in ("scripts", "policy"):
                (root / subdir).mkdir()
            (root / "policy/allow.toml").touch()
            (root / "scripts/seed.sh").touch()
            setup_env = {key: value for key, value in os.environ.items() if not key.startswith("GIT_")}
            setup_env.update(HOME=str(root), GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
            for args in (["init", "-q"], ["add", "policy", "scripts"],
                         ["-c", "user.name=perf", "-c", "user.email=perf@example.invalid",
                          "commit", "-qm", "fixture"]):
                subprocess.run(["git", *args], cwd=root, env=setup_env, check=True)
            config, index = root / ".git/config", root / ".git/index"
            external = root / "outside.index"
            external.write_bytes(index.read_bytes())
            before = {path: path.read_bytes() for path in (config, index, external)}
            # Check the same boundary at clone, add and CLI dispatch. Stop before
            # invoking real Git if any caller selectors or benign markers survive.
            tools = root / "tools"
            tools.mkdir()
            guard = """set -eu
[[ -z ${GIT_DIR+x} && -z ${GIT_WORK_TREE+x} && -z ${GIT_INDEX_FILE+x} ]]
[[ -z ${GIT_COMMON_DIR+x} && -z ${GIT_OBJECT_DIRECTORY+x} && -z ${GIT_ALTERNATE_OBJECT_DIRECTORIES+x} ]]
[[ -z ${GIT_PERF_MARKER+x} && -z ${PERF_CALLER_MARKER+x} ]]
[[ $GIT_CONFIG_NOSYSTEM == 1 && $GIT_CONFIG_GLOBAL == /dev/null ]]
[[ $GIT_TERMINAL_PROMPT == 0 && $GIT_OPTIONAL_LOCKS == 0 ]]
[[ -d $HOME && $CARGO_HOME == "$HOME/cargo" && -d $CARGO_HOME ]]
"""
            trace = root / "dispatch"
            guard += 'echo "$1 $HOME" >> ' + shlex.quote(str(trace)) + '\n'
            git = tools / "git"
            git.write_text("#!/usr/bin/env bash\n" + guard + "exec " + shlex.quote(shutil.which("git"))
                           + ' "$@"\n', encoding="utf-8")
            git.chmod(0o755)
            # A selected executable can depend on a launcher outside Git's
            # directory, a library search path and explicit product settings.
            runtime = root / "runtime tools"
            runtime.mkdir()
            launcher = runtime / "perf-why-launcher"
            launcher.write_text("""#!/bin/sh
set -eu
[ "$LD_LIBRARY_PATH" = "$PWD/runtime tools" ]
[ "$CARGO_ALLOW_REDACT_IDENTITY" = 1 ]
[ "$CARGO_ALLOW_QUIET" = 1 ]
exec bash "$@"
""", encoding="utf-8")
            launcher.chmod(0o755)
            child = root / "child.sh"
            child.write_text("#!/usr/bin/env perf-why-launcher\n" + guard + """
[[ $HOME == "${3%/*}/why-home" ]]
[[ $(git -C "$3" diff --cached --name-status) == $'A\t'"$7" ]]
[[ $(git -C "$3" diff --name-status) == $'M\tpolicy/allow.toml' ]]
grep -Fxq 'expires = "9999-12-31"' "$3/policy/allow.toml"
echo 'fixture Git isolation verified' >&2
exit 17
""", encoding="utf-8")
            child.chmod(0o755)
            harness = root / "scripts/probe.sh"
            harness.write_text(bootstrap + measurement + row, encoding="utf-8")
            result = subprocess.run(["bash", str(harness)], cwd=root, capture_output=True, text=True,
                                    env={**setup_env, "CARGO_ALLOW_BIN": str(child),
                                         "PATH": os.pathsep.join((str(tools), str(runtime), setup_env["PATH"])),
                                         "LD_LIBRARY_PATH": str(runtime),
                                         "CARGO_ALLOW_REDACT_IDENTITY": "1", "CARGO_ALLOW_QUIET": "1",
                                         "GIT_PERF_MARKER": "caller", "PERF_CALLER_MARKER": "caller",
                                         "GIT_COMMON_DIR": "marker", "GIT_OBJECT_DIRECTORY": "marker",
                                         "GIT_ALTERNATE_OBJECT_DIRECTORIES": "marker",
                                         "GIT_DIR": str(root / ".git"), "GIT_WORK_TREE": str(root),
                                         "GIT_INDEX_FILE": str(external), "OUTPUT_DIR": str(root / "out")})
            for path, original in before.items():
                self.assertEqual(path.read_bytes(), original, str(path))
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertIn("fixture Git isolation verified", result.stderr)
            self.assertIn("why_fast_path command failed (exit 17)", result.stderr)
            calls = [line.split(" ", 1) for line in trace.read_text().splitlines()]
            self.assertEqual([command for command, _ in calls], ["clone", "-C", "why", "-C", "-C"])
            self.assertEqual(len({home for _, home in calls}), 1)

    def test_binds_both_statuses_and_the_target(self):
        probe = "scripts/perf-why-release-probe.sh"
        valid = {"evaluation": {"scope": "full_fallback"},
                 "finding": {"status": "matched", "kind": "non_rust_file", "family": "release_script",
                             "path": probe, "line": 1},
                 "outcome": {"status": "matched", "allow_id": "perf-why-probe"}}
        with tempfile.TemporaryDirectory() as directory:
            artifact = Path(directory) / "why.json"
            validator = script.split("validate_why_probe() {", 1)[1].split("\n}", 1)[0]
            command = 'py_path() { echo "$1"; }\nvalidate() {' + validator + '\n}\nvalidate "$1" "$2"'
            for section, field, value in ((None, None, None), ("finding", "status", "review_due"),
                                          ("outcome", "status", "review_due"), ("outcome", "allow_id", "other"),
                                          ("finding", "path", "other.sh"), ("finding", "line", True),
                                          ("finding", "line", 1.0), ("evaluation", "scope", "scoped")):
                with self.subTest(section=section, field=field):
                    report = copy.deepcopy(valid)
                    if section:
                        report[section][field] = value
                    artifact.write_text(json.dumps(report), encoding="utf-8")
                    result = subprocess.run(["bash", "-c", command, "bash", str(artifact), probe],
                                            env={**os.environ, "py": sys.executable})
                    self.assertEqual(result.returncode, int(section is not None))


class FullCheckJsonControls(unittest.TestCase):
    def invoke(self, artifacts=None, *, raw=None, missing=(), sizes=None, status=0, clock="normal"):
        values = command_artifacts() if artifacts is None else artifacts
        self.assertEqual(len(values), 4, "the audit control must be supplied independently of mutated check detail")
        inputs = dict(zip(("report", "receipt", "reference", "audit"), map(encoded, values)))
        inputs.update(raw or {})
        for key, size in (sizes or {}).items():
            self.assertGreaterEqual(size, len(inputs[key]))
            inputs[key] += b" " * (size - len(inputs[key]))
        with tempfile.TemporaryDirectory(prefix="perf-full-json-") as directory:
            root = Path(directory)
            (root / "scripts").mkdir()
            (root / "docs/schemas").mkdir(parents=True)
            (root / "docs/schemas/report.schema.json").write_bytes(REPORT_SCHEMA)
            (root / "input").mkdir()
            (root / "outside caller").mkdir()
            output = root / "receipt/artifacts"
            output.mkdir(parents=True)
            for key in ("report", "receipt"):
                if key not in missing:
                    (root / "input" / key).write_bytes(inputs[key])
            if "reference" not in missing:
                (output / "warm-check.receipt.json").write_bytes(inputs["reference"])
            if "audit" not in missing:
                (output / "first-audit.json").write_bytes(inputs["audit"])
            # Missing output cannot reuse an artifact left by an earlier sample.
            for name in ("full-check.json", "full-check.receipt.json"):
                (output / name).write_text("stale output", encoding="utf-8")
            child = root / "controlled-child.py"
            child.write_text(
                "import json, os, shutil, sys\nfrom pathlib import Path\n"
                "args = sys.argv[1:]\n"
                "Path(os.environ['PROBE_DISPATCH']).write_text(json.dumps({'argv': args, 'cwd': str(Path.cwd())}))\n"
                "for key, flag in (('report', '--output'), ('receipt', '--receipt')):\n"
                "    source = Path(os.environ['PROBE_INPUT']) / key\n"
                "    if source.is_file(): shutil.copyfile(source, args[args.index(flag) + 1])\n"
                "sys.exit(int(os.environ['PROBE_EXIT']))\n",
                encoding="utf-8",
            )
            candidate = root / "target/selected/cargo-allow"
            candidate.parent.mkdir(parents=True)
            candidate.write_text("#!/bin/sh\nexec " + shlex.quote(sys.executable) + " "
                                 + shlex.quote(str(child)) + ' "$@"\n', encoding="utf-8")
            candidate.chmod(0o755)
            # Metadata remains unknown in this fixture; do not probe a host Rust toolchain.
            tools = root / "fixture-tools"
            tools.mkdir()
            (tools / "rustc").write_text("#!/bin/sh\nexit 127\n", encoding="utf-8")
            (tools / "rustc").chmod(0o755)
            probe = root / "scripts/perf-budget-smoke.sh"
            probe.write_text(
                bootstrap + measurement + '\nnow_ms() {\n'
                + '  if [[ "$PROBE_CLOCK_MODE" == over && -e "$PROBE_CLOCK" ]]; then printf 60001; '
                + 'else : >"$PROBE_CLOCK"; printf 0; fi\n}\n'
                + matrix_row + '\nwrite_receipt "pass" ""\nprintf "full-json-probe-complete\\n"\n',
                encoding="utf-8",
            )
            environment = os.environ.copy()
            environment.update({
                "PATH": str(tools) + os.pathsep + environment["PATH"],
                "CARGO_ALLOW_BIN": "target/selected/cargo-allow", "PROFILE": "debug",
                "OUTPUT_DIR": str(root / "receipt"), "HARD_CEILING_MS": "60000",
                "PYTHON3": sys.executable, "CDPATH": "", "PERF_AGENT_LOOP_SUMMARY": "",
                "PROBE_INPUT": str(root / "input"), "PROBE_EXIT": str(status),
                "PROBE_DISPATCH": str(root / "dispatch.json"),
                "PROBE_CLOCK_MODE": clock, "PROBE_CLOCK": str(root / "clock"),
            })
            result = subprocess.run(["bash", str(probe)], cwd=root / "outside caller", env=environment,
                                    capture_output=True, text=True, timeout=20)
            dispatch = json.loads((root / "dispatch.json").read_text(encoding="utf-8"))
            self.assertEqual(dispatch, {
                "cwd": str(root),
                "argv": ["check", "--mode", "no-new", "--format", "json", "--receipt",
                         str(output / "full-check.receipt.json"), "--output", str(output / "full-check.json")],
            })
            metrics = (root / "receipt/.operator-latency.samples.tsv").read_text(encoding="utf-8")
            receipt = json.loads((root / "receipt/operator-latency.receipt.json").read_text(encoding="utf-8"))
            self.assertFalse(list((root / "target").glob("cargo-allow-operator-latency.*")))
            return result, metrics, receipt, inputs

    def assert_refused(self, diagnostic, *args, **kwargs):
        result, metrics, receipt, _ = self.invoke(*args, **kwargs)
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertIn(diagnostic, result.stderr)
        self.assertNotIn("full-json-probe-complete", result.stdout)
        self.assertEqual(metrics, "")
        self.assertEqual(receipt["result"], "failed")
        self.assertEqual(receipt["samples"], [])
        self.assertEqual(receipt["failure"]["kind"], "instrument_failure")
        self.assertIn(diagnostic, receipt["failure"]["message"])

    def test_valid_command_retains_exact_bytes_and_distinct_receipt(self):
        for sizes in ({}, {"report": REPORT_LIMIT, "receipt": RECEIPT_LIMIT}):
            with self.subTest(sizes=sizes):
                result, metrics, receipt, inputs = self.invoke(sizes=sizes)
                self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
                self.assertIn("full-json-probe-complete", result.stdout)
                fields = metrics.strip().split("\t")
                self.assertEqual(len(fields), 11)
                self.assertEqual(fields[:3], ["warm", "full_check_json", "0"])
                self.assertEqual(fields[3], "artifacts/full-check.json")
                self.assertEqual(fields[5], "artifacts/full-check.receipt.json")
                self.assertEqual(fields[7], "passed")
                for key, digest_field, size_field in (("report", 4, 9), ("receipt", 6, 10)):
                    self.assertEqual(fields[digest_field], hashlib.sha256(inputs[key]).hexdigest())
                    self.assertEqual(int(fields[size_field]), len(inputs[key]))
                self.assertEqual(receipt["result"], "pass")
                self.assertEqual(receipt["schema_version"], 4)
                self.assertEqual(receipt["samples"][0]["cache_mode"], "not_applicable")
                self.assertEqual(receipt["sample_policy"]["warm_process_samples"], 1)

    def test_missing_truncated_duplicate_and_non_json_artifacts_refuse(self):
        values = command_artifacts()
        for index, key in enumerate(("report", "receipt", "reference", "audit")):
            with self.subTest(key=key, mutation="missing"):
                diagnostic = "did not produce" if key in ("report", "receipt") else "report/receipt validation failed"
                self.assert_refused(diagnostic, missing=(key,))
            for label, data, diagnostic in (
                ("truncated", encoded(values[index])[:-2], "report/receipt validation failed"),
                ("duplicate", encoded(values[index]).rstrip()[:-1] + b', "failed": false}', "duplicate JSON key"),
                ("non_json", encoded(values[index]).replace(b'"schema_version": 1', b'"schema_version": NaN'),
                 "non-JSON numeric constant"),
            ):
                with self.subTest(key=key, mutation=label):
                    self.assert_refused(diagnostic, raw={key: data})

    def test_semantic_mismatches_refuse_without_recording_a_passed_row(self):
        cases = (
            ("schema", lambda r, c, p: r.__setitem__("schema_id", "cargo-allow.receipt.v1"), "expected cargo-allow.report.v1"),
            ("schema_bool", lambda r, c, p: r.__setitem__("schema_version", True), "schema_version must be 1"),
            ("status", lambda r, c, p: r.__setitem__("status", "failed"), "expected a passed check result"),
            ("inventory", lambda r, c, p: r["inventory"].__setitem__("files_scanned", 3), "report/receipt inventory differs"),
            ("policy", lambda r, c, p: c.__setitem__("policy_digest", "sha256:v1:" + "c" * 64), "warm_check semantic result"),
            ("findings", lambda r, c, p: r["findings"].pop(), "arrays differ from summary lengths"),
            ("outcomes", lambda r, c, p: r["outcomes"].pop(), "arrays differ from summary lengths"),
            ("counts", lambda r, c, p: r["summary"].__setitem__("matched", 3), "summary differs from receipt counts"),
            ("count_bool", lambda r, c, p: r["summary"].__setitem__("new", False), "summary counts must be nonnegative integers"),
            ("outcome_status", lambda r, c, p: r["outcomes"][0].__setitem__("status", "new"), "outcomes differ from receipt counts"),
            ("unknown_status", lambda r, c, p: r["outcomes"][0].__setitem__("status", "unknown"), "unknown outcome status"),
            ("index", lambda r, c, p: r["outcomes"][0].__setitem__("finding_index", 2), "finding_index is outside"),
            ("index_bool", lambda r, c, p: r["outcomes"][0].__setitem__("finding_index", True), "finding_index is outside"),
        )
        for label, mutate, diagnostic in cases:
            with self.subTest(label=label):
                values = command_artifacts()
                mutate(*values[:3])
                self.assert_refused(diagnostic, values)

    def test_full_report_detail_mutations_refuse_against_unchanged_audit(self):
        cases = (
            ("empty_findings", lambda r: r.__setitem__("findings", [{} for _ in r["findings"]]),
             "missing required detail field"),
            ("duplicated_finding", lambda r: r.__setitem__("findings", [copy.deepcopy(r["findings"][0]) for _ in r["findings"]]),
             "first_audit semantic content"),
            ("erased_outcome_fields", lambda r: r.__setitem__("outcomes", [{key: item[key] for key in ("status", "finding_index")} for item in r["outcomes"]]),
             "missing required detail field"),
            ("null_links", lambda r: [item.__setitem__("finding_index", None) for item in r["outcomes"]],
             "first_audit semantic content"),
            ("reordered_findings", lambda r: r["findings"].reverse(), "first_audit semantic content"),
            ("changed_path", lambda r: r["findings"][0].__setitem__("path", "docs/other.md"), "first_audit semantic content"),
            ("changed_message", lambda r: r["outcomes"][0].__setitem__("message", "substitute"), "first_audit semantic content"),
            ("changed_allow_id", lambda r: r["outcomes"][0].__setitem__("allow_id", "substitute"), "first_audit semantic content"),
            ("changed_candidates", lambda r: r["outcomes"][0].__setitem__("candidate_ids", ["substitute"]), "first_audit semantic content"),
            ("changed_scanner", lambda r: r["rust_scanner"].__setitem__("files_scanned", 0), "first_audit semantic content"),
            ("bool_scanner_count", lambda r: r["rust_scanner"].__setitem__("files_scanned", True), "first_audit semantic content"),
            ("audit_field_on_check", lambda r: r.__setitem__("audit_remediation_roadmap", []), "first_audit semantic content"),
        )
        for label, mutate, diagnostic in cases:
            with self.subTest(label=label):
                values = command_artifacts()
                retained_controls = [encoded(value) for value in values[1:]]
                mutate(values[0])
                self.assertEqual([encoded(value) for value in values[1:]], retained_controls)
                self.assert_refused(diagnostic, values)

    def test_shared_invalid_detail_fields_refuse_before_content_parity(self):
        # Even a matching malformed audit cannot bless erased or ill-typed
        # detail. Field rules come from the existing report schema.
        cases = (
            ("missing_path", lambda r: r["findings"][0].pop("path"), "missing required detail field"),
            ("empty_path", lambda r: r["findings"][0].__setitem__("path", ""), "invalid detail field length"),
            ("line_bool", lambda r: r["findings"][1].__setitem__("line", True), "invalid detail field type"),
            ("line_zero", lambda r: r["findings"][1].__setitem__("line", 0), "invalid detail field minimum"),
            ("unknown_kind", lambda r: r["findings"][0].__setitem__("kind", "invented"), "invalid detail field value"),
            ("missing_message", lambda r: r["outcomes"][0].pop("message"), "missing required detail field"),
            ("score_float", lambda r: r["outcomes"][0].__setitem__("score", 0.0), "invalid detail field type"),
            ("candidate_type", lambda r: r["outcomes"][0].__setitem__("candidate_ids", [None]), "invalid detail field type"),
            ("candidate_empty", lambda r: r["outcomes"][0].__setitem__("candidate_ids", [""]), "invalid detail field length"),
            ("unknown_field", lambda r: r["findings"][0].__setitem__("omitted_detail", True), "unknown detail field"),
        )
        for label, mutate, diagnostic in cases:
            with self.subTest(label=label):
                values = command_artifacts()
                mutate(values[0])
                mutate(values[3])
                self.assert_refused(diagnostic, values)

    def test_audit_control_identity_and_presence_refuse(self):
        values = command_artifacts()
        values[3]["command"] = "check"
        self.assert_refused("expected a cargo-allow audit artifact", values)
        values = command_artifacts()
        values[3].pop("rust_scanner")
        self.assert_refused("missing required report field: first_audit", values)
        values = command_artifacts()
        values[3]["findings"][0]["path"] = "docs/other.md"
        self.assert_refused("first_audit semantic content", values)

    def test_payload_and_existing_command_gates_refuse(self):
        self.assert_refused("8388608B catastrophic payload ceiling", sizes={"report": REPORT_LIMIT + 1})
        self.assert_refused("16384B catastrophic payload ceiling", sizes={"receipt": RECEIPT_LIMIT + 1})
        self.assert_refused("command failed (exit 2)", status=2)
        self.assert_refused("exceeded the 60000ms catastrophic ceiling (60001ms)", clock="over")

    def test_status_count_keys_match_the_existing_report_schema(self):
        schema = json.loads(Path("docs/schemas/report.schema.json").read_text(encoding="utf-8"))
        body = script.split("validate_full_check_json() {", 1)[1].split("<<'PY'\n", 1)[1].split("\nPY", 1)[0]
        assignments = [node for node in ast.walk(ast.parse(body)) if isinstance(node, ast.Assign)
                       and any(isinstance(target, ast.Name) and target.id == "statuses" for target in node.targets)]
        self.assertEqual(len(assignments), 1)
        self.assertEqual(set(ast.literal_eval(assignments[0].value)), set(schema["$defs"]["match_status"]["enum"]))
        self.assertEqual(set(STATUSES), set(schema["$defs"]["match_status"]["enum"]))


class FullCheckUtcControls(unittest.TestCase):
    def invoke(self, days, command_days, *, corrupt=False, command_exit=0,
               prior_archive=False):
        if "\nmeasure_full_check_family() {\n" in script:
            body = script.split("\nmeasure_full_check_family() {\n", 1)[1].split("\n}\n", 1)[0]
            family = "\nmeasure_full_check_family() {\n" + body + "\n}\nmeasure_full_check_family\n"
        else:
            # The unmodified orchestration is also executable as the RED control.
            family = script.split('log "measuring first process audit"\n', 1)[1].split(
                '\nlog "measuring targeted why"', 1)[0]
        with tempfile.TemporaryDirectory(prefix="perf-utc-window-") as directory:
            root = Path(directory)
            (root / "scripts").mkdir()
            (root / "docs/schemas").mkdir(parents=True)
            (root / "docs/schemas/report.schema.json").write_bytes(REPORT_SCHEMA)
            output = root / "receipt/artifacts"
            output.mkdir(parents=True)
            candidate = root / "target/selected/cargo-allow"
            candidate.parent.mkdir(parents=True)
            views = {}
            for day in set(command_days):
                values = command_artifacts()
                if day != "2026-10-10":
                    for value in (values[0], values[3]):
                        value["outcomes"][0].update(status="review_due", message="review is due")
                        value["summary"].update(matched=1, review_due=1)
                        for category in ("by_kind", "by_family"):
                            value["source_inventory"][category][0].update(matched=0, review_items=1)
                    for value in (values[1], values[2]):
                        value["counts"].update(matched=1, review_due=1)
                        value["advisory"].update(review_due=1)
                        value["source_inventory"] = copy.deepcopy(values[0]["source_inventory"])
                if corrupt:
                    values[0]["findings"][0]["path"] = "docs/substituted.md"
                views[day] = dict(zip(("report", "receipt", "reference", "audit"), values))
            (root / "case.json").write_text(json.dumps({
                "days": days, "command_days": command_days, "views": views,
                "command_exit": command_exit,
            }), encoding="utf-8")
            clock = root / "clock.py"
            clock.write_text(
                "import json, os, sys\nfrom pathlib import Path\n"
                "root = Path(os.environ['PROBE_ROOT'])\n"
                "milliseconds = len(sys.argv) > 1\n"
                "values = ([0, 11, 100, 122, 200, 233, 300, 344, 400, 455, 500, 566] if milliseconds "
                "else json.loads((root / 'case.json').read_text())['days'])\n"
                "counter = root / ('ms-count' if milliseconds else 'clock-count')\n"
                "index = int(counter.read_text()) if counter.exists() else 0\n"
                "counter.write_text(str(index + 1))\n"
                "print(values[min(index, len(values) - 1)])\n", encoding="utf-8")
            child = root / "child.py"
            child.write_text(
                "import json, os, sys\nfrom pathlib import Path\n"
                "root = Path(os.environ['PROBE_ROOT']); args = sys.argv[1:]\n"
                "case = json.loads((root / 'case.json').read_text())\n"
                "trace = root / 'dispatch.jsonl'\n"
                "index = len(trace.read_text().splitlines()) if trace.exists() else 0\n"
                "day = case['command_days'][min(index, len(case['command_days']) - 1)]\n"
                "with trace.open('a') as log: log.write(json.dumps({'argv': args, 'day': day}) + '\\n')\n"
                "if case['command_exit'] and index == 1: sys.exit(case['command_exit'])\n"
                "view = case['views'][day]; out = Path(args[args.index('--output') + 1])\n"
                "if args[0] == 'audit': out.write_text(json.dumps(view['audit'], indent=2) + '\\n')\n"
                "else:\n"
                "    machine = args[args.index('--format') + 1] == 'json'\n"
                "    out.write_text(json.dumps(view['report'], indent=2) + '\\n' if machine else 'passed\\n')\n"
                "    receipt = Path(args[args.index('--receipt') + 1])\n"
                "    receipt.write_text(json.dumps(view['receipt' if machine else 'reference'], indent=2) + '\\n')\n",
                encoding="utf-8")
            candidate.write_text("#!/bin/sh\nexec " + shlex.quote(sys.executable) + " "
                                 + shlex.quote(str(child)) + ' "$@"\n', encoding="utf-8")
            candidate.chmod(0o755)
            tools = root / "tools"
            tools.mkdir()
            for name in ("cargo", "rustc"):
                (tools / name).write_text("#!/bin/sh\nexit 127\n", encoding="utf-8")
                (tools / name).chmod(0o755)
            # Fifteen already-controlled rows isolate preservation of the full
            # denominator; only the three real production calls execute here.
            preceding = [("cold", "cache_cold_on"), ("warm", "cache_warm_on"),
                         ("targeted", "cache_disabled_off")]
            following = [("targeted", name) for name in ("why_fast_path", "worklist", "diff_base")]
            following += [("warm", "warm_audit"), ("targeted", "worklist_summary"),
                          ("targeted", "check_summary")]
            following += [("agent_loop", name) for name in (
                "agent_loop_worklist", "agent_loop_why_plan", "agent_loop_add", "agent_loop_check",
                "hooks_wrapped_check", "hooks_bare_check")]
            following += [("cadence", "cadence_explicit_date"),
                          ("incremental", "incremental_one_file_check"),
                          ("delta", "delta_compile_moved_pair"),
                          ("delta", "delta_compile_unchanged_pair")]
            (output / "controlled-existing.txt").write_bytes(b"controlled row\n")
            existing_digest = hashlib.sha256(b"controlled row\n").hexdigest()
            def rows(names):
                return "".join("\t".join((phase, name, "0", "artifacts/controlled-existing.txt",
                    existing_digest, "artifacts/controlled-existing.txt", existing_digest,
                    "passed", "[]", "15", "15")) + "\n" for phase, name in names)
            (root / "prefix.tsv").write_text(rows(preceding), encoding="utf-8")
            (root / "suffix.tsv").write_text(rows(following), encoding="utf-8")
            archive = root / "receipt/utc-rollover-attempt-1"
            if prior_archive:
                archive.mkdir()
                (archive / "canary").write_bytes(b"prior owner\n")
            probe = root / "scripts/perf-budget-smoke.sh"
            probe.write_text(bootstrap + measurement
                + '\nnow_ms() { "${py}" "$PROBE_ROOT/clock.py" ms; }\n'
                + 'utc_day() { "${py}" "$PROBE_ROOT/clock.py"; }\n'
                + 'cat "$PROBE_ROOT/prefix.tsv" >>"${metrics}"\n'
                + family
                + '\ncat "$PROBE_ROOT/suffix.tsv" >>"${metrics}"\n'
                + 'write_receipt "pass" ""\n', encoding="utf-8")
            environment = os.environ.copy()
            environment.update({"PATH": str(tools) + os.pathsep + environment["PATH"],
                "CARGO_ALLOW_BIN": "target/selected/cargo-allow", "PROFILE": "debug",
                "OUTPUT_DIR": str(root / "receipt"), "HARD_CEILING_MS": "60000",
                "PYTHON3": sys.executable, "CDPATH": "", "PERF_AGENT_LOOP_SUMMARY": "",
                "PROBE_ROOT": str(root)})
            result = subprocess.run(["bash", str(probe)], cwd=root, env=environment,
                                    capture_output=True, text=True, timeout=30)
            calls = [json.loads(line) for line in (root / "dispatch.jsonl").read_text().splitlines()]
            receipt = json.loads((root / "receipt/operator-latency.receipt.json").read_text())
            retained = {str(path.relative_to(root / "receipt")): path.read_bytes()
                        for path in (root / "receipt").rglob("*") if path.is_file()}
            print(f"UTC control: exit={result.returncode} calls={len(calls)} rows={len(receipt['samples'])}")
            self.assertFalse(list((root / "target").glob("cargo-allow-operator-latency.*")))
            return result, calls, receipt, retained, preceding, following

    def assert_passed(self, observed, calls):
        result, dispatch, receipt, retained, preceding, following = observed
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        self.assertEqual(len(dispatch), calls)
        self.assertEqual(receipt["result"], "pass")
        names = [sample["name"] for sample in receipt["samples"]]
        self.assertEqual(names, [name for _, name in preceding]
                         + ["first_audit", "warm_check", "full_check_json"]
                         + [name for _, name in following])
        self.assertEqual(len(names), 22)
        self.assertEqual(len(set(names)), 22)
        for index, call in enumerate(dispatch):
            self.assertEqual(call["argv"][0], "audit" if index % 3 == 0 else "check")
        self.assertEqual([sample["elapsed_ms"] for sample in receipt["samples"][3:6]],
                         [11, 22, 33] if calls == 3 else [44, 55, 66])
        for sample in receipt["samples"][3:6]:
            for key, size in (("artifact", "payload_bytes"), ("semantic_artifact", "semantic_payload_bytes")):
                data = retained[sample[key]["path"]]
                self.assertEqual(sample[size], len(data))
                self.assertEqual(sample[key]["sha256"], hashlib.sha256(data).hexdigest())

    def assert_archived_measurements(self, observed, attempt):
        retained = observed[3]
        prefix = f"utc-rollover-attempt-{attempt}/"
        rows = [line.split("\t") for line in retained[prefix + "samples.tsv"].decode().splitlines()]
        self.assertEqual([row[1] for row in rows], ["first_audit", "warm_check", "full_check_json"])
        self.assertEqual([int(row[2]) for row in rows], [11 * index for index in range(3 * attempt - 2, 3 * attempt + 1)])
        for index, row in enumerate(rows):
            self.assertEqual(len(row), 11)
            self.assertEqual(row[7], "observed_not_admitted")
            self.assertEqual(json.loads(row[8]), observed[1][3 * (attempt - 1) + index]["argv"])
            for path_field, digest_field, size_field in ((3, 4, 9), (5, 6, 10)):
                data = retained[prefix + row[path_field]]
                self.assertEqual(row[digest_field], hashlib.sha256(data).hexdigest())
                self.assertEqual(int(row[size_field]), len(data))

    def test_same_day_preserves_one_three_command_attempt(self):
        observed = self.invoke(["2026-10-10"] * 7, ["2026-10-10"] * 3)
        self.assert_passed(observed, 3)
        self.assertFalse(any(name.startswith("utc-rollover-") for name in observed[3]))

    def test_rollover_between_commands_retries_all_three_and_retains_attempt(self):
        old, new = "2026-10-10", "2026-10-11"
        for boundary, command_days in ((3, [old, new, new]), (5, [old, old, new])):
            with self.subTest(boundary=boundary):
                observed = self.invoke([old] * boundary + [new] * (14 - boundary), command_days + [new] * 3)
                self.assert_passed(observed, 6)
                retained = observed[3]
                audit = json.loads(retained["utc-rollover-attempt-1/artifacts/first-audit.json"])
                self.assertEqual(audit["outcomes"][0]["status"], "matched")
                self.assertEqual(json.loads(retained["artifacts/first-audit.json"])["outcomes"][0]["status"], "review_due")
                self.assertIn("utc-rollover-attempt-1/day-observations.tsv", retained)
                self.assertIn("utc-rollover-attempt-1/samples.tsv", retained)
                self.assert_archived_measurements(observed, 1)
                self.assertTrue(any("retry" in item and "warm" in item for item in observed[2]["limitations"]))

    def test_rollover_inside_a_command_is_not_admitted_as_a_stable_interval(self):
        old, new = "2026-10-10", "2026-10-11"
        for boundary, command_days in ((2, [new, new, new]), (6, [old, old, new])):
            with self.subTest(boundary=boundary):
                observed = self.invoke([old] * boundary + [new] * (14 - boundary), command_days + [new] * 3)
                self.assert_passed(observed, 6)
                self.assert_archived_measurements(observed, 1)

    def test_repeated_rollover_refuses_after_two_attempts(self):
        old, new, later = "2026-10-10", "2026-10-11", "2026-10-12"
        observed = self.invoke([old] * 3 + [new] * 7 + [later] * 4,
                               [old, new, new, new, later, later])
        result, calls, receipt, retained, _, _ = observed
        self.assertEqual(result.returncode, 1, result.stdout + result.stderr)
        self.assertEqual(len(calls), 6)
        self.assertIn("UTC day changed during both full-check attempts", result.stderr)
        self.assertEqual([sample["name"] for sample in receipt["samples"]],
                         ["cache_cold_on", "cache_warm_on", "cache_disabled_off"])
        self.assertIn("utc-rollover-attempt-2/day-observations.tsv", retained)
        for attempt in (1, 2):
            self.assert_archived_measurements(observed, attempt)

    def test_ci_upload_selects_all_retained_attempt_files(self):
        old, new, later = "2026-10-10", "2026-10-11", "2026-10-12"
        observed = self.invoke([old] * 3 + [new] * 7 + [later] * 4,
                               [old, new, new, new, later, later])
        workflow = Path(".github/workflows/ci.yml").read_text(encoding="utf-8")
        upload = workflow.split("name: operator-latency-receipt\n", 1)[1].split("if-no-files-found:", 1)[0]
        roots = [Path(line.strip()) for line in upload.split("path: |", 1)[1].splitlines() if line.strip()]
        members = [Path("target/perf-budget") / name for name in observed[3]
                   if name.startswith("utc-rollover-attempt-")]
        self.assertEqual(len(members), 26)
        self.assertTrue(all(any(root == member or root in member.parents for root in roots) for member in members))
        missing_attempt_roots = [root for root in roots if "utc-rollover-attempt-" not in str(root)]
        self.assertFalse(any(root == member or root in member.parents
                             for root in missing_attempt_roots for member in members))

    def test_stable_day_corruption_and_nonzero_command_are_not_retried(self):
        day, tomorrow = "2026-10-10", "2026-10-11"
        for options, expected_calls, diagnostic in (
                ({"corrupt": True}, 3, "first_audit semantic content"),
                ({"command_exit": 1}, 2, "command failed (exit 1)"),
                ({"command_exit": 2}, 2, "command failed (exit 2)")):
            with self.subTest(options=options):
                dates = [day] * 7 if options.get("corrupt") else [day] * 3 + [tomorrow] * 4
                observed = self.invoke(dates, [day, tomorrow, tomorrow] if options.get("command_exit") else [day] * 3,
                                       **options)
                self.assertEqual(observed[0].returncode, 1)
                self.assertIn(diagnostic, observed[0].stderr)
                self.assertEqual(len(observed[1]), expected_calls)
                self.assertFalse(any(name.startswith("utc-rollover-") for name in observed[3]))

    def test_archive_collision_preserves_prior_owner_and_refuses(self):
        old, new = "2026-10-10", "2026-10-11"
        observed = self.invoke([old] * 3 + [new] * 11, [old, new, new, new, new, new], prior_archive=True)
        self.assertEqual(observed[0].returncode, 1)
        self.assertIn("cannot exclusively retain UTC rollover attempt", observed[0].stderr)
        self.assertEqual(len(observed[1]), 3)
        self.assertEqual(observed[3]["utc-rollover-attempt-1/canary"], b"prior owner\n")
        self.assertEqual([name for name in observed[3] if name.startswith("utc-rollover-")],
                         ["utc-rollover-attempt-1/canary"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
PY_FULL_CHECK_JSON

printf 'ok operator-latency harness characterization\n'
