#!/usr/bin/env python3
"""Qualify the isolated installation and check its chain again at GNU export."""
from __future__ import annotations

import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

ROOT = Path(__file__).resolve().parent.parent


def sibling(name: str):
    path = ROOT / "scripts" / f"{name}.py"
    spec = importlib.util.spec_from_file_location(name.replace("-", "_"), path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


validator = sibling("validate-exact-candidate-install-journey")
owned = sibling("candidate-harness-owned-dir")
walkthrough = sibling("installed-core-walkthrough")


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def digest(path: Path) -> str:
    with path.open("rb") as source:
        return "sha256:" + hashlib.file_digest(source, "sha256").hexdigest()


def command(*args: str) -> str:
    return subprocess.run(args, cwd=ROOT, check=True, text=True, stdout=subprocess.PIPE).stdout.strip()


def validate_install_inputs(candidate: dict, install: dict, candidate_digest: str,
                            commit: str, tree: str, binary_digest: str, platform: str) -> None:
    """These checks must succeed before any command runs the candidate."""
    for payload, name in ((candidate, "package-candidate"), (install, "isolated-install")):
        require(payload.get("schema_id") == f"cargo-allow.{name}.v2"
                and type(payload.get("schema_version")) is int
                and payload["schema_version"] == 2, f"unsupported {name} generation")
        require(payload.get("repository_commit") == commit and payload.get("repository_tree") == tree,
                f"stale {name} source identity")
    validate_install(install)
    require(install["candidate_artifact_digest"] == candidate_digest, "predecessor receipt digest mismatch")
    require(install["installed_executable_digest"] == binary_digest, "installed binary digest mismatch")
    require(install["installed_version_output"] == "cargo-allow " + candidate["root_package_version"]
            and install["platform"] == platform, "installed version or platform mismatch")
    require(install.get("source_checkout_denied") is True, "source-isolated installation not proven")
    graph = install.get("graph_comparison")
    rows = candidate.get("rows")
    require(isinstance(rows, list) and bool(rows), "candidate rows are empty")
    require(isinstance(graph, dict)
            and type(graph.get("expected_packages")) is int and type(graph.get("matched_packages")) is int
            and graph["expected_packages"] == graph["matched_packages"] == len(rows)
            and all(graph.get(key) == [] for key in
                    ("unexpected_packages", "missing_packages", "version_mismatches", "path_sources")),
            "isolated installation graph is not Complete")
    for row in rows:
        require(isinstance(row, dict) and isinstance(row.get("crate_digest"), str)
                and re.fullmatch(r"sha256:[0-9a-f]{64}", row["crate_digest"]) is not None
                and type(row.get("crate_size_bytes")) is int and row["crate_size_bytes"] > 0,
                "candidate package bytes are not bound")
    expected = {row["cargo_package_name"]: (row["cargo_package_version"], row["crate_digest"]) for row in rows}
    installed = {row["package_name"]: (row["package_version"], row["crate_digest"])
                 for row in install["package_rows"]}
    require(len(expected) == len(rows) and expected == installed, "predecessor package rows disagree")
    require("cargo-allow" in expected and expected["cargo-allow"][0] == candidate["root_package_version"],
            "missing or inconsistent root package")


def package_rows(candidate: dict) -> list[dict]:
    return [{"logical_id": row["logical_id"], "package_name": row["cargo_package_name"],
             "package_version": row["cargo_package_version"], "crate_digest": row["crate_digest"]}
            for row in candidate["rows"]]


def validate_predecessors(payloads: list[dict], digests: list[str],
                          commit: str, tree: str, binary_digest: str, platform: str) -> str:
    candidate, install, qualification = payloads
    validate_install_inputs(candidate, install, digests[0], commit, tree, binary_digest, platform)
    require(qualification.get("schema_id") == "cargo-allow.exact-candidate.v2"
            and type(qualification.get("schema_version")) is int
            and qualification["schema_version"] == 2, "unsupported exact-candidate generation")
    require(qualification.get("repository_commit") == commit and qualification.get("repository_tree") == tree,
            "stale exact-candidate source identity")
    require(qualification.get("candidate_artifact_digest") == digests[0]
            and qualification.get("isolated_install_receipt_digest") == digests[1],
            "predecessor receipt digest mismatch")
    validate_qualification(qualification)
    for field in ("installed_executable_digest", "installed_version_output", "platform", "toolchain"):
        require(qualification[field] == install[field], f"qualified {field} differs from the installation")
    require(qualification["package_rows"] == package_rows(candidate), "qualification package rows disagree")
    # Lock digests retain their owners' different input meanings: normalized
    # workspace, packaged root lock, and raw workspace respectively.
    return candidate["root_package_version"]


def validate_qualification(payload: dict) -> None:
    # Mirror the Complete structural law owned by
    # allow-report/src/artifacts/exact_candidate_receipt_v2.rs. That validator
    # has no CLI entry point; this preflight must not trust the producer alone.
    fields = ("candidate_artifact_digest", "isolated_install_receipt_digest",
              "repository_commit", "repository_tree", "cargo_lock_digest",
              "installed_executable_digest", "installed_version_output", "platform",
              "toolchain", "support_matrix_generation", "diff_base_identity",
              "scanner_completeness", "claim_boundary")
    require(all(isinstance(payload.get(key), str) and payload[key].strip() for key in fields),
            "qualification identity is missing")
    for key in ("candidate_artifact_digest", "isolated_install_receipt_digest",
                "cargo_lock_digest", "installed_executable_digest"):
        require(re.fullmatch(r"sha256:[0-9a-fA-F]{64}", payload[key]) is not None,
                f"qualification {key} is not a sha256 digest")
    rows = payload.get("package_rows")
    require(isinstance(rows, list) and bool(rows), "qualification package rows are empty")
    names = set()
    for row in rows:
        require(isinstance(row, dict)
                and all(isinstance(row.get(key), str) for key in
                        ("logical_id", "package_name", "package_version", "crate_digest")),
                "qualification package row is malformed")
        require(bool(row["logical_id"].strip()) and bool(row["package_name"].strip())
                and row["package_name"] not in names
                and re.fullmatch(r"sha256:[0-9a-fA-F]{64}", row["crate_digest"]) is not None,
                "qualification package identity is incomplete or duplicated")
        names.add(row["package_name"])
    steps = payload.get("journey_steps")
    expected = validator.EXPECTED_JOURNEY_STEPS
    require(isinstance(steps, list) and len(steps) == len(expected)
            and all(isinstance(step, dict) and step.get("id") == name
                    and type(step.get("exit_code")) is int and step["exit_code"] == 0
                    and step.get("artifact_schema_id") == schema
                    for step, (name, schema) in zip(steps, expected.items())),
            "qualified journey is not Complete")
    require(re.fullmatch(r"[0-9a-f]{40}", payload["diff_base_identity"]) is not None,
            "qualification did not retain the actual diff base")
    for key in ("artifact_schema_results", "limitations", "not_included"):
        values = payload.get(key, [] if key == "not_included" else None)
        require(isinstance(values, list) and all(isinstance(item, str) for item in values),
                f"qualification {key} is malformed")
    require(payload["artifact_schema_results"] == sorted(schema + ": ok" for schema in validator.EXPECTED_ARTIFACT_SCHEMAS),
            "qualification artifact schema validation is not ok")
    portable = [payload["installed_version_output"], payload["claim_boundary"],
                *payload["artifact_schema_results"], *payload.get("not_included", [])]
    require(not any(marker in value.lower() for value in portable
                    for marker in ("/home/", "/users/", "c:\\", "/runner/work/", "/cargo-allow/crates/")),
            "qualification carries private absolute path data")
    require(payload["scanner_completeness"] == "complete", "qualified scanner is not Complete")


def validate_install(payload: dict) -> None:
    # Complete law owned by allow-report/src/artifacts/isolated_install_receipt_v2.rs.
    # The legacy Python classifier checks only a subset of that contract.
    fields = ("candidate_artifact_digest", "repository_commit", "repository_tree", "cargo_lock_digest",
              "registry_index_digest", "external_cache_identity", "install_root_identity", "cargo_home_identity",
              "installed_executable_digest", "installed_version_output", "platform", "toolchain", "claim_boundary")
    require(all(isinstance(payload.get(key), str) and payload[key].strip() for key in fields),
            "install identity is missing")
    for key in ("candidate_artifact_digest", "cargo_lock_digest", "registry_index_digest",
                "installed_executable_digest", "install_root_identity", "cargo_home_identity"):
        require(re.fullmatch(r"sha256:[0-9a-fA-F]{64}", payload[key]) is not None,
                f"install {key} is not a sha256 identity")
    require(isinstance(payload.get("limitations"), list)
            and all(isinstance(value, str) for value in payload["limitations"]), "install limitations are malformed")
    rows = payload.get("package_rows")
    require(isinstance(rows, list) and bool(rows), "install package rows are empty")
    names = set()
    portable = [payload["external_cache_identity"], payload["installed_version_output"], payload["claim_boundary"]]
    for row in rows:
        require(isinstance(row, dict) and all(isinstance(row.get(key), str) and row[key].strip()
                for key in ("package_name", "package_version", "crate_digest", "index_checksum")),
                "install package identity is missing")
        require(row["package_name"] not in names
                and all(re.fullmatch(r"sha256:[0-9a-fA-F]{64}", row[key]) is not None
                        for key in ("crate_digest", "index_checksum")), "install package identity is invalid or duplicated")
        resolved = row.get("resolved_version")
        require(isinstance(resolved, str) and bool(resolved.strip()),
                "install resolved version is malformed")
        require(row["index_checksum"] == row["crate_digest"]
                and resolved == row["package_version"], "installed package bytes or version differ")
        names.add(row["package_name"])
        portable.extend((row["package_name"], row["package_version"]))
    require(not any(marker in value.lower() for value in portable for marker in
                    ("/home/", "/users/", "c:\\", "/runner/work/", "\\cargo-allow\\", "/cargo-allow/crates/")),
            "install receipt carries private absolute path data")


def qualify() -> Path:
    # Relative paths are always relative to this checkout, including overrides.
    candidate_path = ROOT / (os.getenv("CANDIDATE_ARTIFACT")
                             or "target/exact-candidate-package-candidate/package-candidate-v2.json")
    install_dir = ROOT / (os.getenv("ISOLATED_INSTALL_DIR") or "target/exact-candidate-isolated-install")
    receipt_path = ROOT / (os.getenv("INSTALL_RECEIPT") or install_dir / "isolated-install.receipt.json")
    binary = ROOT / (os.getenv("INSTALLED_BIN") or install_dir / "install/bin/cargo-allow")
    output = ROOT / (os.getenv("OUTPUT_DIR") or "target/exact-candidate-qualification")
    if not binary.exists() and not binary.name.endswith(".exe"):
        binary = binary.with_name(binary.name + ".exe")
    owned.validate_target(ROOT, ROOT / "target")
    require(binary.is_file() and not owned.is_reparse_point(binary)
            and binary.resolve(strict=True).is_relative_to(ROOT / "target"),
            "expected the isolated executable under target, no workspace fallback is allowed")
    for path in (candidate_path, receipt_path):
        require(path.is_file() and not owned.is_reparse_point(path), f"missing or indirect predecessor {path}")

    commit = command("git", "rev-parse", "HEAD")
    tree = command("git", "rev-parse", "HEAD^{tree}")
    lock = ROOT / "Cargo.lock"
    support = ROOT / "docs/support-matrix.toml"
    inputs = (candidate_path, receipt_path, binary, lock, support)
    before = [digest(path) for path in inputs]
    candidate = validator.load_json(candidate_path)
    install = validator.load_json(receipt_path)
    # Check names, topology, manifests and normalized workspace lock. Package
    # bytes are carried from the isolated install, never rebuilt here.
    command(sys.executable, "scripts/exact-candidate-package-candidate.py", "--mode", "check",
            "--output", str(candidate_path))
    host = dict(line.split(": ", 1) for line in command("rustc", "-vV").splitlines() if ": " in line)
    validate_install_inputs(candidate, install, before[0], commit, tree, before[2], host["host"])
    support_generation = tomllib.loads(support.read_text(encoding="utf-8"))["schema_version"]
    require([digest(path) for path in inputs] == before, "inputs changed during preflight")
    owned.prepare_run(ROOT, output, "qualification")
    work = output / "journey-work"
    work.mkdir()
    print("exact-candidate-qualification: running the supported journey from the isolated binary", flush=True)
    subprocess.run(["bash", "scripts/source-candidate-smoke.sh"], cwd=ROOT, check=True,
                   env={**os.environ, "CARGO_ALLOW_BIN": str(binary), "WORK_DIR": str(work)})
    journey = validator.validate_journey_receipt(
        work / "source-candidate-smoke.receipt.json",
        ROOT / "docs/dogfood/fixtures/release/source-candidate-smoke-receipt.v1.schema.json",
    )
    require(journey["candidate"]["git_head"] == commit
            and journey["candidate"]["workspace_version"] == candidate["root_package_version"]
            and journey["candidate"]["install_method"] == "prebuilt_override"
            and "sha256:" + journey["installed_binary"]["binary_sha256"] == before[2]
            and journey["installed_binary"]["version_output"] == install["installed_version_output"],
            "journey did not use the selected installation")
    steps = journey["journey"]["steps_executed"]
    payload = {
        "schema_id": "cargo-allow.exact-candidate.v2",
        "schema_version": 2,
        "candidate_artifact_digest": before[0],
        "isolated_install_receipt_digest": before[1],
        "repository_commit": commit,
        "repository_tree": tree,
        "cargo_lock_digest": before[3],
        "installed_executable_digest": before[2],
        "installed_version_output": journey["installed_binary"]["version_output"],
        "platform": host["host"],
        "toolchain": install["toolchain"],
        "support_matrix_generation": str(support_generation),
        "package_rows": package_rows(candidate),
        "journey_steps": [{"id": step["id"], "exit_code": step["exit_code"],
                           "artifact_schema_id": step.get("artifact_schema_id")} for step in steps],
        "artifact_schema_results": sorted({step["artifact_schema_id"] + ": ok"
                                           for step in steps if step.get("artifact_schema_id")}),
        "scanner_completeness": "complete",
        "diff_base_identity": journey["journey"]["diff_base"],
        "limitations": [
            "linux hosted claim only; other platforms need their own exact receipts",
            "no publication, tag, attestation, or live registry change occurs",
        ],
        "not_included": [
            "live crates.io installation",
            "sibling-product maturity",
            "unselected platforms",
        ],
        "claim_boundary": (
            "Complete supported first-hour/lifecycle and artifact-contract "
            "evidence for the exact topology-selected cargo-allow candidate "
            "installed outside the monorepo."
        ),
    }
    validate_predecessors([candidate, install, payload], before[:2], commit, tree, before[2], host["host"])
    require([digest(path) for path in inputs] == before and command("git", "rev-parse", "HEAD") == commit,
            "qualification inputs changed during the journey")
    data = (json.dumps(payload, indent=2) + "\n").encode()
    experience = output / "experience"
    walkthrough.write_experience(binary, experience, payload, data)
    # Select the very bytes checked above, including run-specific install
    # paths. upload-artifact can silently omit a missing path in a list.
    for name, raw, expected in (
        ("package-candidate-v2.json", candidate_path.read_bytes(), before[0]),
        ("isolated-install.receipt.json", receipt_path.read_bytes(), before[1]),
        ("exact-candidate.receipt.v2.json", data, walkthrough.sha(data)),
    ):
        require(walkthrough.sha(raw) == expected, f"walkthrough predecessor changed: {name}")
        dest = experience / name
        with dest.open("xb") as stream:
            stream.write(raw)
        require(digest(dest) == expected, f"walkthrough predecessor copy differs: {name}")
    require({path.name for path in experience.iterdir()} == {
        "package-candidate-v2.json", "isolated-install.receipt.json", "exact-candidate.receipt.v2.json",
        "check-installed-candidate.md", "experience-input.json", "release-experience.json",
    }, "unexpected walkthrough artifact members")
    require([digest(path) for path in inputs] == before and command("git", "rev-parse", "HEAD") == commit,
            "qualification inputs changed during the installed walkthrough")
    result = output / "exact-candidate.receipt.v2.json"
    with result.open("xb") as stream:
        stream.write(data)
    return result


if __name__ == "__main__":
    try:
        result_path = qualify()
    except (ValueError, OSError, KeyError, TypeError, subprocess.CalledProcessError) as error:
        raise SystemExit(f"exact-candidate-qualification: {error}") from error
    print(f"exact-candidate-qualification: receipt Complete at {result_path}")
