#!/usr/bin/env python3
"""Deterministic contract tests for the credential-free registry observer."""

from __future__ import annotations

import ast
import hashlib
import importlib.util
import json
import socket
import subprocess
import sys
import tempfile
from contextlib import contextmanager, redirect_stderr
from io import StringIO
from pathlib import Path
from typing import Any, Callable
from unittest.mock import patch
from urllib.error import HTTPError, URLError

from release_test_fixtures import write_published_fixture

ROOT = Path(__file__).resolve().parent.parent
ADAPTER_PATH = ROOT / "scripts/final-registry-observation.py"
SPEC = importlib.util.spec_from_file_location("final_registry_observation", ADAPTER_PATH)
if SPEC is None or SPEC.loader is None:
    raise SystemExit("could not load final registry observation adapter")
ADAPTER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ADAPTER)

FAILURES: list[str] = []


def check(condition: bool, message: str) -> None:
    if not condition:
        FAILURES.append(message)
        print(f"FAIL: {message}")


def expect_failure(action: Callable[[], Any], message: str) -> None:
    try:
        action()
    except SystemExit:
        return
    FAILURES.append(message)
    print(f"FAIL: {message}")


class FakeResponse:
    def __init__(self, body: bytes) -> None:
        self._body = body

    def read(self, limit: int = -1) -> bytes:
        return self._body if limit < 0 else self._body[:limit]

    def __enter__(self) -> "FakeResponse":
        return self

    def __exit__(self, *args: Any) -> bool:
        return False


@contextmanager
def stub_transport(handler: Callable[..., Any]):
    original_open = ADAPTER.urlopen
    original_sleep = ADAPTER.time.sleep
    ADAPTER.urlopen = handler
    ADAPTER.time.sleep = lambda _seconds: None
    try:
        yield
    finally:
        ADAPTER.urlopen = original_open
        ADAPTER.time.sleep = original_sleep


@contextmanager
def quiet_stderr():
    buffer = StringIO()
    with redirect_stderr(buffer):
        yield buffer


def version_payload(
    version: str, checksum: str = "a" * 64, yanked: bool = False, name: str = "allow-core"
) -> bytes:
    return json.dumps(
        {"version": {"crate": name, "num": version, "checksum": checksum, "yanked": yanked}}
    ).encode("utf-8")


def crate_payload(name: str) -> bytes:
    return json.dumps({"crate": {"id": name}}).encode("utf-8")


def write_topology(
    path: Path, expected: dict[str, str] | None = None
) -> dict[str, str]:
    orders = ADAPTER.RELEASE_ORDERS
    shared_checksums: dict[str, str] = {}
    lines = ['topology_id = "CARGO-ALLOW-PKG-TOPOLOGY-V2-0001"', ""]
    for index, ((logical, package, version, family), order) in enumerate(
        zip(ADAPTER.SELECTION, orders), start=1
    ):
        lines.extend(
            [
                "[[package]]",
                f'logical_id = "{logical}"',
                f'cargo_package_name = "{package}"',
                f'product_family = "{family}"',
                f'package_version = "{version}"',
                f"release_order = {order}",
                "candidate_inclusion = true",
            ]
        )
        if family == "shared":
            checksum = f"sha256:{index:064x}" if expected is None else expected[package]
            shared_checksums[package] = checksum
            lines.append(f'expected_registry_checksum = "{checksum}"')
        lines.append("")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines), encoding="utf-8")
    return shared_checksums


def test_denominator_matches_final_selection() -> None:
    topology = ROOT / "policy/product-package-topology-v2.toml"
    try:
        ADAPTER.load_denominator(topology)
    except SystemExit as error:
        check("effortless-repo-edit lacks retained expected checksum" in str(error),
              f"unexpected reason for preflight refusal: {error}")
    else:
        check(False, "unpublished writer cannot satisfy final registry evidence")
    with tempfile.TemporaryDirectory() as directory:
        fixture = Path(directory) / "topology.toml"
        write_published_fixture(fixture)
        rows = ADAPTER.load_denominator(fixture)
    check(len(rows) == 13, "denominator must contain exactly 13 rows")
    check(
        [
            (
                row["logical_id"],
                row["cargo_package_name"],
                row["package_version"],
                row["product_family"],
            )
            for row in rows
        ]
        == list(ADAPTER.SELECTION),
        "topology denominator differs from the selected final rows",
    )
    check(
        [int(row["release_order"]) for row in rows] == list(ADAPTER.RELEASE_ORDERS),
        "topology release order differs from the selected final denominator",
    )
    shared = [row for row in rows if row["product_family"] == "shared"]
    check(len(shared) == 3, "denominator must retain three shared prerequisites")
    check(
        all(ADAPTER.check_canonical_digest(row["expected_registry_checksum"]) for row in shared),
        "shared prerequisite checksums must be canonical",
    )


def test_exact_found_does_not_probe_name() -> None:
    calls: list[str] = []

    def handler(request: Any, **_: Any) -> FakeResponse:
        calls.append(request.full_url)
        return FakeResponse(version_payload("0.2.0", checksum="b" * 64, yanked=True))

    with stub_transport(handler):
        response, evidence = ADAPTER.observe_version("allow-core", "0.2.0")
    check(
        response == {"status": "found", "checksum": "sha256:" + "b" * 64, "yanked": True},
        f"exact response was not retained: {response}",
    )
    check(len(calls) == 1, "an exact version response must not trigger a name probe")
    check(evidence["crate_name_request"] is None, "unexpected name-probe evidence")


def test_version_missing_and_name_unavailable_are_distinct() -> None:
    calls: list[str] = []

    def existing_name(request: Any, **_: Any) -> Any:
        calls.append(request.full_url)
        if request.full_url.endswith("/allow-policy/0.2.0"):
            raise HTTPError(request.full_url, 404, "not found", None, None)
        return FakeResponse(crate_payload("allow-policy"))

    with stub_transport(existing_name):
        response, evidence = ADAPTER.observe_version("allow-policy", "0.2.0")
    check(response == {"status": "missing"}, f"existing name must yield missing: {response}")
    check(len(calls) == 2, "missing exact version must trigger exactly one name probe")
    check(
        evidence["crate_name_request"]["outcome"] == "found",
        "name-existence evidence was not retained",
    )

    def absent_name(request: Any, **_: Any) -> Any:
        raise HTTPError(request.full_url, 404, "not found", None, None)

    with stub_transport(absent_name):
        response, evidence = ADAPTER.observe_version("never-published", "0.2.0")
    check(
        response == {"status": "name_unavailable"},
        f"double 404 must stay name_unavailable: {response}",
    )
    check(
        evidence["crate_name_request"]["outcome"] == "not_found",
        "name 404 evidence was not retained",
    )


def test_name_probe_failures_never_become_clean_absence() -> None:
    scenarios: list[tuple[str, Callable[..., Any], str]] = []

    def rate_limited(request: Any, **_: Any) -> Any:
        if request.full_url.endswith("/0.2.0"):
            raise HTTPError(request.full_url, 404, "not found", None, None)
        raise HTTPError(request.full_url, 429, "limited", None, None)

    scenarios.append(("rate limit", rate_limited, "rate_limited"))

    def timed_out(request: Any, **_: Any) -> Any:
        if request.full_url.endswith("/0.2.0"):
            raise HTTPError(request.full_url, 404, "not found", None, None)
        raise socket.timeout("timed out")

    scenarios.append(("timeout", timed_out, "timeout"))

    def malformed(request: Any, **_: Any) -> Any:
        if request.full_url.endswith("/0.2.0"):
            raise HTTPError(request.full_url, 404, "not found", None, None)
        return FakeResponse(b"not-json")

    scenarios.append(("malformed response", malformed, "malformed_response"))

    for label, handler, expected in scenarios:
        with stub_transport(handler), quiet_stderr():
            response, _evidence = ADAPTER.observe_version("allow-files", "0.2.0")
        check(
            response == {"status": expected},
            f"{label} became clean absence: {response}",
        )


def test_name_probe_accepts_large_valid_crate_body() -> None:
    # Crate-name payloads bundle full version history and legitimately exceed
    # the exact-version retention cap. The probe keeps its own bound so an
    # existing name resolves to missing instead of malformed evidence.
    padding = "x" * 65536
    large_valid = json.dumps({"crate": {"id": "allow-diff"}, "history": padding}).encode(
        "utf-8"
    )
    check(
        len(large_valid) > ADAPTER.MAX_RETAINED_BODY_BYTES,
        "fixture must exceed the exact-version cap",
    )

    def handler(request: Any, **_: Any) -> Any:
        if request.full_url.endswith("/allow-diff/0.2.0"):
            raise HTTPError(request.full_url, 404, "not found", None, None)
        return FakeResponse(large_valid)

    with stub_transport(handler):
        response, evidence = ADAPTER.observe_version("allow-diff", "0.2.0")
    check(
        response == {"status": "missing"},
        f"existing name with large metadata must yield missing: {response}",
    )
    check(
        evidence["crate_name_request"]["outcome"] == "found",
        "large name-existence evidence was not retained",
    )

    oversized = json.dumps(
        {"crate": {"id": "allow-diff"}, "history": "x" * (ADAPTER.MAX_CRATE_PROBE_BYTES + 1)}
    ).encode("utf-8")

    def oversized_handler(request: Any, **_: Any) -> Any:
        if request.full_url.endswith("/allow-diff/0.2.0"):
            raise HTTPError(request.full_url, 404, "not found", None, None)
        return FakeResponse(oversized)

    with stub_transport(oversized_handler):
        response, _evidence = ADAPTER.observe_version("allow-diff", "0.2.0")
    check(
        response == {"status": "malformed_response"},
        f"probe beyond its bound must stay malformed: {response}",
    )


def test_version_body_validation_and_bounding() -> None:
    cases = [
        version_payload("0.2.0", name="allow-policy"),
        version_payload("0.2.0-rc.1"),
        version_payload("0.2.0", checksum="A" * 64),
        json.dumps({"version": {"crate": "allow-core", "num": "0.2.0"}}).encode(),
        json.dumps({"version": {
            "crate": "allow-core", "num": "0.2.0", "checksum": "a" * 64, "yanked": "no"
        }}).encode(),
    ]
    for index, body in enumerate(cases):
        with stub_transport(lambda _request, body=body, **_: FakeResponse(body)):
            result = ADAPTER.fetch_endpoint(
                ADAPTER.version_url("allow-core", "0.2.0"),
                lambda payload: ADAPTER.parse_version_payload(payload, "allow-core", "0.2.0"),
            )
        check(
            result["outcome"] == "malformed_response",
            f"malformed version case {index} was accepted: {result}",
        )

    legacy_body = json.dumps({
        "version": {"num": "0.2.0", "checksum": "a" * 64, "yanked": False}
    }).encode()
    with stub_transport(lambda _request, **_: FakeResponse(legacy_body)):
        result = ADAPTER.fetch_endpoint(
            ADAPTER.version_url("allow-core", "0.2.0"),
            lambda payload: ADAPTER.parse_version_payload(payload, "allow-core", "0.2.0"),
        )
    check(result["outcome"] == "found", f"legacy payload without crate field was rejected: {result}")

    oversized = b"{" + b"x" * (ADAPTER.MAX_RETAINED_BODY_BYTES + 1)
    with stub_transport(lambda _request, **_: FakeResponse(oversized)):
        result = ADAPTER.fetch_endpoint(
            ADAPTER.version_url("allow-core", "0.2.0"),
            lambda payload: ADAPTER.parse_version_payload(payload, "allow-core", "0.2.0"),
        )
    check(result["outcome"] == "malformed_response", "oversized body was accepted")
    check(result.get("reason") == "body_too_large", "oversized body reason was lost")
    check("projection" not in result, "oversized response content reached retained evidence")


def test_retries_are_bounded_and_typed() -> None:
    calls = 0

    def rate_limited(request: Any, **_: Any) -> Any:
        nonlocal calls
        calls += 1
        raise HTTPError(request.full_url, 429, "limited", None, None)

    with stub_transport(rate_limited), quiet_stderr():
        result = ADAPTER.fetch_endpoint(ADAPTER.crate_url("allow-core"), lambda value: value)
    check(calls == ADAPTER.MAX_ATTEMPTS, "rate limit did not use the bounded retry count")
    check(result["outcome"] == "rate_limited", "rate limit lost its typed outcome")

    def unavailable(_request: Any, **_: Any) -> Any:
        raise URLError("connection refused")

    with stub_transport(unavailable), quiet_stderr():
        result = ADAPTER.fetch_endpoint(ADAPTER.crate_url("allow-core"), lambda value: value)
    check(
        result["outcome"] == "provider_unavailable",
        "connection refusal became another outcome",
    )


def test_observation_fixes_owner_and_authority_as_unproven() -> None:
    row = {"cargo_package_name": "allow-match", "package_version": "0.2.0"}
    with stub_transport(
        lambda _request, **_: FakeResponse(version_payload("0.2.0", checksum="c" * 64, name="allow-match"))
    ):
        observation, evidence = ADAPTER.observe_row(row, 1_700_000_000)
    check(observation["owner"] == "permission_not_proven", "owner was escalated")
    check(observation["publish_authority"] == "not_proven", "authority was escalated")
    check(
        observation["owner_provenance"]["source"]
        == "rule:public-read-does-not-prove-owner",
        "owner limitation provenance is not explicit",
    )
    check(
        observation["authority_provenance"]["source"]
        == "rule:public-read-does-not-prove-publish-authority",
        "authority limitation provenance is not explicit",
    )
    check(
        observation["version_provenance"]["evidence_digest"]
        == ADAPTER.digest_value(evidence),
        "version provenance does not bind the retained evidence row",
    )


def test_adapter_process_boundary_is_credential_free() -> None:
    source = ADAPTER_PATH.read_text(encoding="utf-8")
    tree = ast.parse(source)
    imported: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            imported.update(alias.name.split(".", 1)[0] for alias in node.names)
        elif isinstance(node, ast.ImportFrom) and node.module:
            imported.add(node.module.split(".", 1)[0])
    check("os" not in imported, "adapter imports process-environment access")
    check("subprocess" not in imported, "adapter starts a credential-inheriting subprocess")
    check("CARGO_REGISTRY_TOKEN" not in source, "adapter names a registry token")
    check("--owner-state" not in source, "caller can assert owner state without evidence")
    check("--authority-state" not in source, "caller can assert authority without evidence")
    check("--receipt-out" not in source, "observer still shells into a receipt evaluator")
    check(
        "--mark-missing-as-visibility-pending" not in source,
        "unbound global visibility hint remains available",
    )

    seen: list[Any] = []

    def handler(request: Any, **_: Any) -> FakeResponse:
        seen.append(request)
        return FakeResponse(version_payload("0.2.0"))

    with stub_transport(handler):
        ADAPTER.observe_version("allow-core", "0.2.0")
    check(bool(seen), "expected one stubbed public request")
    for request in seen:
        names = {name.lower() for name, _value in request.header_items()}
        check(names == {"user-agent"}, f"unexpected request headers: {names}")


def run_observer(
    topology: Path, shared_checksums: dict[str, str], candidate: Path, merged_out: Path
) -> int:
    observations_out = topology.parent / "observations.json"
    evidence_out = topology.parent / "evidence.json"

    def handler(request: Any, **_: Any) -> Any:
        url = request.full_url
        for _logical, package, version, family in ADAPTER.SELECTION:
            if url.endswith(f"/{package}/{version}"):
                if family == "shared":
                    checksum = shared_checksums[package].removeprefix("sha256:")
                    return FakeResponse(version_payload(version, checksum=checksum, name=package))
                raise HTTPError(url, 404, "not found", None, None)
            if url.endswith(f"/{package}"):
                return FakeResponse(crate_payload(package))
        raise AssertionError(f"unexpected URL {url}")

    with stub_transport(handler):
        return ADAPTER.main(
            [
                "--topology",
                str(topology),
                "--observations-out",
                str(observations_out),
                "--evidence-out",
                str(evidence_out),
                "--candidate-input",
                str(candidate),
                "--input-out",
                str(merged_out),
            ]
        )


def test_main_emits_bound_evidence_and_merged_input() -> None:
    with tempfile.TemporaryDirectory() as raw_tmp:
        tmp = Path(raw_tmp)
        topology = tmp / "topology.toml"
        shared_checksums = write_topology(topology)
        observations_out = tmp / "observations.json"
        evidence_out = tmp / "evidence.json"
        candidate = tmp / "candidate.json"
        merged_out = tmp / "merged.json"
        contexts = {
            "candidate_digest": "sha256:" + "1" * 64,
            "denominator_digest": "sha256:" + "2" * 64,
            "workflow_digest": "sha256:" + "3" * 64,
            "principal": "fixture",
            "environment": "fixture",
            "owner_team_digest": "sha256:" + "4" * 64,
            "release_controls_digest": "sha256:" + "5" * 64,
            "provider_state_digest": "sha256:" + "0" * 64,
        }
        candidate.write_text(
            json.dumps(
                {
                    "observed_context": dict(contexts),
                    "current_context": dict(contexts),
                    "evaluated_at_unix_seconds": 1,
                    "observations": [{} for _ in range(13)],
                }
            ),
            encoding="utf-8",
        )

        code = run_observer(topology, shared_checksums, candidate, merged_out)
        check(code == 0, "main observer run failed")
        observations = json.loads(observations_out.read_text(encoding="utf-8"))
        evidence = json.loads(evidence_out.read_text(encoding="utf-8"))
        merged = json.loads(merged_out.read_text(encoding="utf-8"))
        check(len(observations) == 13, "observer did not emit the exact denominator")
        check(
            [entry["version"]["status"] for entry in observations[:8] + observations[11:]]
            == ["missing"] * 10,
            "unpublished final rows did not remain missing",
        )
        check(
            all(entry["version"]["status"] == "found" for entry in observations[8:11]),
            "shared prerequisites were not observed exactly",
        )
        provider_digest = evidence["provider_state_digest"]
        check(ADAPTER.check_canonical_digest(provider_digest), "provider digest is malformed")
        check(
            merged["observed_context"]["provider_state_digest"] == provider_digest
            and merged["current_context"]["provider_state_digest"] == provider_digest,
            "merged input is not bound to observed provider state",
        )
        check(merged["observations"] == observations, "merged observations differ")
        check(
            len(evidence["rows"]) == 13 and len(evidence["limitation_rules"]) == 2,
            "retained evidence artifact is incomplete",
        )


def test_extra_observations_are_preserved_in_order() -> None:
    extras = [
        {
            "package_name": "unexpected-crate",
            "package_version": "9.9.9",
            "version": {"status": "missing"},
        },
        {
            "package_name": "allow-core",
            "package_version": "0.2.0",
            "version": {"status": "malformed_response"},
        },
    ]
    check(
        ADAPTER.validate_extra_observations(json.loads(json.dumps(extras))) == extras,
        "surplus observations were reordered or normalized",
    )


def test_candidate_pairing_and_shape_fail_closed() -> None:
    with tempfile.TemporaryDirectory() as raw_tmp:
        tmp = Path(raw_tmp)
        candidate = tmp / "candidate.json"
        candidate.write_text(json.dumps({"observations": []}), encoding="utf-8")
        expect_failure(
            lambda: ADAPTER.merge_candidate_input(
                candidate, [], 100, "sha256:" + "1" * 64
            ),
            "candidate with wrong denominator was accepted",
        )
        parser = ADAPTER.build_parser()
        parsed = parser.parse_args(
            [
                "--observations-out",
                str(tmp / "observations.json"),
                "--evidence-out",
                str(tmp / "evidence.json"),
            ]
        )
        check(parsed.candidate_input is None and parsed.input_out is None, "unexpected pairing")


def test_manifest_bridge(binary: str) -> None:
    """Only the HTTP responses, clock and candidate bytes are synthetic."""
    fixture = json.load(sys.stdin)
    preflight = fixture["input"]
    shared = {
        row["package_name"]: row["expected_checksum"]
        for row in preflight["shared_authorities"]
    }
    candidate = preflight["candidate"]
    command = [
        binary, "release-manifest",
        "--version", "0.2.0", "--tag", "v0.2.0",
        "--repository", "EffortlessMetrics/cargo-allow",
        "--commit", candidate["repository_commit"], "--tree", candidate["repository_tree"],
        "--workflow-run-id", "101", "--workflow-attempt", "1",
        "--require-result", "incomplete_pre_publication",
    ]
    merge = ADAPTER.merge_candidate_input

    def next_version(*args: Any) -> dict[str, Any]:
        data = merge(*args)
        data["schema_version"] = 2
        return data

    def omit_row(*args: Any) -> dict[str, Any]:
        data = merge(*args)
        data["observations"].pop()
        return data

    retained: dict[str, bytes] = {}
    for producer in (merge, next_version, omit_row, merge):
        clean = producer is merge
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name, content in fixture["files"].items():
                path = (root / name).resolve()
                if not path.is_relative_to(root.resolve()):
                    raise ValueError("fixture path escapes the temporary directory")
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(bytes(content))
            topology = root / "topology.toml"
            write_topology(topology, shared)
            seed = root / "candidate.json"
            seed.write_text(json.dumps(preflight), encoding="utf-8")
            merged = root / "preflight-inputs.json"
            with (
                patch.object(ADAPTER, "now_seconds", return_value=preflight["evaluated_at_unix_seconds"]),
                patch.object(ADAPTER, "merge_candidate_input", producer),
            ):
                check(run_observer(topology, shared, seed, merged) == 0, "observer failed")
            data = json.loads(merged.read_bytes())
            check(data["schema_id"] == "cargo-allow.final-registry-preflight.v1", "wrong input schema")
            check(data["schema_version"] == (2 if producer is next_version else 1), "wrong generation")
            check(len(data["observations"]) == (12 if producer is omit_row else 13), "wrong denominator")
            check(all(
                row["owner"] == "permission_not_proven" and row["publish_authority"] == "not_proven"
                for row in data["observations"]
            ), "public observation granted permission")
            manifest = root / "release-manifest-v2.json"
            generated = subprocess.run(
                [*command, "--registry-observation", str(merged), "--output", str(manifest),
                 "--auth-source", "crates_io_api_token", "--result-out", str(root / "result.json")],
                capture_output=True, text=True, check=False,
            )
            if clean:
                generated.check_returncode()
                payload = json.loads(manifest.read_bytes())["payload"]
                check(len(payload["package_rows"]) == 13, "wrong selected package set")
                check(len(payload["consumed_evidence"]) == 16, "missing retained inputs")
                check(payload["consumed_evidence"][0] == {
                    "path": merged.name,
                    "schema_id": data["schema_id"],
                    "producer": "scripts/final-registry-observation.py",
                    "result_class": "residual_authority_risk",
                    "sha256": "sha256:" + hashlib.sha256(merged.read_bytes()).hexdigest(),
                }, "wrong preflight credit")
                files = {p.name: p.read_bytes() for p in (manifest, manifest.with_suffix(".sha256"))}
                check(not retained or files == retained, "restored producer changed the manifest")
                retained = files
            else:
                check(generated.returncode != 0 and not manifest.exists()
                      and "expected ten absent versions" in generated.stderr,
                      "wrong preflight input did not block generation")
                for name, content in retained.items():
                    (root / name).write_bytes(content)
            result = root / "replay.json"
            replay = subprocess.run(
                [*command, "--manifest", str(manifest), "--result-out", str(result)],
                capture_output=True, text=True, check=False,
            )
            check((replay.returncode == 0) == clean, f"unexpected replay status: {replay.stderr}")
            expected = "incomplete_pre_publication" if clean else "checksum_conflict"
            check(json.loads(result.read_bytes())["result"] == expected, "wrong replay result")
    if FAILURES:
        raise SystemExit(1)
    print("checked observer generation, denominator and retained replay")


def main() -> int:
    test_denominator_matches_final_selection()
    test_exact_found_does_not_probe_name()
    test_version_missing_and_name_unavailable_are_distinct()
    test_name_probe_failures_never_become_clean_absence()
    test_name_probe_accepts_large_valid_crate_body()
    test_version_body_validation_and_bounding()
    test_retries_are_bounded_and_typed()
    test_observation_fixes_owner_and_authority_as_unproven()
    test_adapter_process_boundary_is_credential_free()
    test_main_emits_bound_evidence_and_merged_input()
    test_extra_observations_are_preserved_in_order()
    test_candidate_pairing_and_shape_fail_closed()
    if FAILURES:
        print(f"{len(FAILURES)} contract failure(s)", file=sys.stderr)
        return 1
    print("final registry observation adapter: all contract tests passed")
    return 0


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--manifest-bridge":
        test_denominator_matches_final_selection()
        test_manifest_bridge(sys.argv[2])
    else:
        raise SystemExit(main())
