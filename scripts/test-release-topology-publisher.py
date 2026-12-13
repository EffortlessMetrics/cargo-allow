#!/usr/bin/env python3
"""Deterministic checksum contract tests for the topology publisher."""

from __future__ import annotations

from contextlib import redirect_stdout
from collections.abc import Mapping
import hashlib
import importlib.util
import io
import json
import os
import re
import shutil
import shlex
import subprocess
from pathlib import Path
import sys
import tarfile
import tempfile
import textwrap
from types import SimpleNamespace
from typing import Any, Callable


ROOT = Path(__file__).resolve().parent.parent
PUBLISHER_PATH = ROOT / "scripts/release-topology-publisher.py"
SPEC = importlib.util.spec_from_file_location("release_topology_publisher", PUBLISHER_PATH)
if SPEC is None or SPEC.loader is None:
    raise SystemExit("could not load release topology publisher")
PUBLISHER = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(PUBLISHER)

DIGEST = "a" * 64
CANONICAL = f"sha256:{DIGEST}"
TOKEN_KEY = "CARGO_REGISTRY_TOKEN"


def fixture_archive(row, selected, *, drift=None, lock_mode="valid"):
    """A real lock entry, including its subject, for the offline Cargo stub."""
    name = row["cargo_package_name"]
    version = row["package_version"]
    if row["product_family"] != "cargo-allow":
        return name.encode()
    lock = f'version = 4\n[[package]]\nname = "{name}"\nversion = "{version}"\n'
    for shared in selected:
        if shared["product_family"] != "shared" or not shared["candidate_inclusion"]:
            continue
        checksum = shared["expected_registry_checksum"].removeprefix("sha256:")
        key = shared["cargo_package_name"]
        if name == drift and lock_mode == "absent":
            continue
        dep = (
            f'[[package]]\nname = "{key}"\nversion = "{shared["package_version"]}"\n'
            f'source = "registry+https://github.com/rust-lang/crates.io-index"\n'
            f'checksum = "{checksum}"\n'
        )
        if name == drift:
            if lock_mode == "checksum":
                dep = dep.replace(checksum, "0" * 64)
            elif lock_mode == "source":
                dep = dep.replace("github.com", "example.invalid")
            elif lock_mode == "version":
                dep = dep.replace(shared["package_version"], "9.0.0")
            elif lock_mode == "duplicate":
                dep += dep
        lock += dep
    data = lock.encode()
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w:gz") as tar:
        member = tarfile.TarInfo(f"{name}-{version}/Cargo.lock")
        member.size = len(data)
        tar.addfile(member, io.BytesIO(data))
        if lock_mode == "two-locks" and name == drift:
            tar.addfile(member, io.BytesIO(data))
    return out.getvalue()


class TokenBoundaryEnvironment(Mapping[str, str]):
    """Expose the selected key but trap its value outside a real upload."""

    def __init__(self, *, allow_token: bool = False, present: bool = True) -> None:
        self.allow_token = allow_token
        self.present = present
        self.reads = 0

    def __iter__(self):
        return iter(["PATH", "PUBLISHER_CONTROL"] + ([TOKEN_KEY] if self.present else []))

    def __len__(self) -> int:
        return 2 + int(self.present)

    def __getitem__(self, name: str) -> str:
        if name == TOKEN_KEY:
            if not self.present:
                raise KeyError(name)
            self.reads += 1
            assert self.allow_token, "selected token value was retrieved before an upload"
            return "fixture-publication-token"
        return {"PATH": "", "PUBLISHER_CONTROL": "retained"}[name]

    def copy(self) -> dict[str, str]:
        return dict(self)


def exercise_publisher_token_boundary() -> None:
    """Run main and its real helpers; replace only process and registry seams."""
    original = {name: getattr(PUBLISHER, name) for name in ("ROOT", "os", "subprocess", "registry_checksum", "_select_tool")}
    original_argv = sys.argv
    scenarios = 0
    try:
        PUBLISHER._select_tool = lambda _name, _path: sys.executable
        with tempfile.TemporaryDirectory(prefix="publisher-token-boundary-") as temporary:
            cases = [
                ("list", "cargo-allow", ["--list"], "exact", None),
                ("package", "cargo-allow", ["--package-only"], "exact", None),
                ("shared-package", "shared", ["--package-only"], "exact", None),
                ("dry-run", "cargo-allow", [], "exact", None),
                ("preflight", "cargo-allow", ["--registry-preflight"], "exact", None),
                ("publish-preflight", "cargo-allow", ["--publish", "--registry-preflight", "--authorization", "issue:3790"], "exact", None),
                ("missing-shared", "cargo-allow", ["--registry-preflight"], "missing", "shared registry preflight blocked"),
                ("conflicting-shared", "cargo-allow", ["--registry-preflight"], "conflict", "shared registry preflight blocked"),
                ("unavailable-provider", "cargo-allow", ["--registry-preflight"], "unavailable", "fixture provider unavailable"),
                ("publish-missing-shared", "cargo-allow", ["--publish", "--authorization", "issue:3790"], "missing", "shared registry preflight blocked"),
                ("combined-upload", "all", ["--publish", "--authorization", "issue:3790"], "exact", "cannot combine namespace and product publication"),
                ("missing-authorization", "cargo-allow", ["--publish"], "exact", "--authorization is required"),
                ("invalid-authorization", "cargo-allow", ["--publish", "--authorization", "not a reference"], "exact", "authorization must be a bounded"),
                ("cargo-dry-run-failure", "cargo-allow", ["--publish", "--authorization", "issue:3790"], "exact", "command failed (1)"),
                ("missing-token", "cargo-allow", ["--publish", "--authorization", "issue:3790"], "exact", "CARGO_REGISTRY_TOKEN is required"),
                ("publish", "cargo-allow", ["--publish", "--authorization", "issue:3790"], "exact", None),
            ]
            for fault in ("checksum", "source", "version", "duplicate", "absent", "two-locks"):
                refusal = "expected one packaged" if fault == "two-locks" else "Cargo.lock disagrees"
                for label, flags in (
                    ("preflight", ["--registry-preflight"]),
                    ("upload", ["--publish", "--authorization", "issue:3790"]),
                ):
                    cases.append((f"drift-{label}-{fault}", "cargo-allow", flags, "exact", refusal))
            for mode in ("shared", "namespace", "all"):
                for publish in (False, True):
                    cases.append((f"unsupported-preflight-{mode}-{publish}", mode,
                                  ["--registry-preflight"] + (["--publish", "--authorization", "issue:3790"] if publish else []),
                                  "exact", "--registry-preflight requires --mode cargo-allow"))
                for label, flags in (("list", ["--list"]), ("dry-run", []), ("package", ["--package-only"])):
                    if mode != "shared" or label != "package":
                        cases.append((f"{mode}-{label}", mode, flags, "exact", None))
            for mode in PUBLISHER.FAMILY_MODES:
                for incompatible in ("--publish", "--registry-preflight"):
                    cases.append((f"incompatible-{mode}-{incompatible}", mode,
                                  ["--package-only", incompatible], "exact",
                                  "--package-only cannot be combined"))
            for name, mode, flags, registry_state, failure in cases:
                directory = Path(temporary) / name
                directory.mkdir()
                (directory / "Cargo.lock").write_text("fixture lock", encoding="utf-8")
                PUBLISHER.ROOT = directory
                selected = PUBLISHER.load_rows(PUBLISHER.DEFAULT_TOPOLOGY, mode)[1]
                rows = {row["cargo_package_name"]: row for row in selected}
                packages = [
                    {"name": row["cargo_package_name"], "version": row["package_version"], "publish": ["crates-io"], "dependencies": []}
                    for row in selected
                ]
                environment = TokenBoundaryEnvironment(allow_token=name == "publish", present=name != "missing-token")
                PUBLISHER.os = SimpleNamespace(environ=environment)
                commands: list[list[str]] = []
                uploaded: list[str] = []

                def process(command, **kwargs):
                    commands.append(command)
                    child_env = kwargs.get("env")
                    assert child_env is not None, "owned child implicitly inherited selected token"
                    assert child_env["PUBLISHER_CONTROL"] == "retained"
                    is_upload = command[:2] == ["cargo", "publish"] and "--dry-run" not in command
                    if is_upload:
                        assert name == "publish" and child_env[TOKEN_KEY] == "fixture-publication-token"
                        assert environment.reads == len(uploaded) + 1
                        uploaded.append(command[command.index("-p") + 1])
                    else:
                        assert TOKEN_KEY not in child_env, "nonpublishing child received selected token"
                        assert environment.reads == len(uploaded), "selected token was read before dry-run completed"
                    output = ""
                    code = 0
                    if command[:2] == ["cargo", "metadata"]:
                        output = json.dumps({"packages": packages})
                    elif command[:2] == ["cargo", "package"]:
                        assert command[command.index("--target-dir") + 1] == str(directory / "target")
                        archives = directory / "target/package"
                        archives.mkdir(parents=True)
                        for row in selected:
                            fault = name.split("-", 2)[2] if name.startswith("drift-") else "valid"
                            data = fixture_archive(
                                row, selected, drift="allow-diff" if fault == "source" else "cargo-allow",
                                lock_mode=fault,
                            ) if mode == "cargo-allow" else row["cargo_package_name"].encode()
                            (archives / f"{row['cargo_package_name']}-{row['package_version']}.crate").write_bytes(data)
                    elif command[:2] == ["git", "rev-parse"]:
                        output = "a" * 40
                    elif command[:2] == ["cargo", "publish"]:
                        if name == "cargo-dry-run-failure":
                            code = 1
                    else:
                        raise AssertionError(f"unexpected external command: {command}")
                    return subprocess.CompletedProcess(command, code, output)

                def registry(package, _version):
                    row = rows[package]
                    if mode != "cargo-allow":
                        return hashlib.sha256(package.encode()).hexdigest()
                    if row["product_family"] == "shared":
                        if registry_state == "unavailable":
                            PUBLISHER.fail("fixture provider unavailable")
                        if registry_state == "missing":
                            return None
                        if registry_state == "conflict":
                            return "f" * 64
                        return row["expected_registry_checksum"].removeprefix("sha256:")
                    if package in uploaded:
                        return PUBLISHER.sha256_file(directory / "target/package" / f"{package}-{_version}.crate")
                    return None

                PUBLISHER.subprocess = SimpleNamespace(run=process, PIPE=subprocess.PIPE, STDOUT=subprocess.STDOUT)
                PUBLISHER.registry_checksum = registry
                receipt = directory / "receipt.json"
                sys.argv = [str(PUBLISHER_PATH), "--mode", mode, "--receipt", str(receipt), *flags]
                output = io.StringIO()
                with redirect_stdout(output):
                    try:
                        assert PUBLISHER.main() == 0
                    except SystemExit as error:
                        assert failure is not None and failure in str(error), (name, str(error))
                    else:
                        assert failure is None, f"{name} unexpectedly succeeded"
                if name == "publish":
                    assert uploaded == [row["cargo_package_name"] for row in selected if row["product_family"] == "cargo-allow"]
                    assert environment.reads > 0
                    data = json.loads(receipt.read_text(encoding="utf-8"))
                    assert data["complete"] is True
                    assert data["first_irreversible_row"] == min(row["release_order"] for row in selected if row["product_family"] == "cargo-allow")
                    assert all(row["state"] == "published_verified" for row in data["rows"])
                else:
                    assert not uploaded and environment.reads == 0
                if name.startswith("drift-"):
                    assert not any(c[:2] == ["cargo", "publish"] for c in commands)
                    data = json.loads(receipt.read_text(encoding="utf-8"))
                    assert data["complete"] is False and data["rows"] == []
                    assert data["incident_state"] == "none" and data["first_irreversible_row"] is None
                if name in {"missing-token", "cargo-dry-run-failure"}:
                    package_indices = [
                        i for i, command in enumerate(commands)
                        if command[:2] == ["cargo", "package"]
                    ]
                    dry_run_indices = [
                        i for i, command in enumerate(commands)
                        if command[:3] == ["cargo", "publish", "--dry-run"]
                    ]
                    assert package_indices, f"{name} did not reach Cargo packaging"
                    assert dry_run_indices, f"{name} did not reach the Cargo dry-run"
                    assert max(package_indices) < min(dry_run_indices)
                    data = json.loads(receipt.read_text(encoding="utf-8"))
                    assert data["rows"], f"{name} did not retain package rows"
                    assert data["complete"] is False
                    assert data["first_irreversible_row"] is None
                    assert all(row["state"] == "missing" for row in data["rows"])

                    def recover():
                        return PUBLISHER.load_recovery_receipt(
                            receipt, mode=mode,
                            topology=PUBLISHER.load_rows(PUBLISHER.DEFAULT_TOPOLOGY, mode)[0],
                            topology_path=PUBLISHER.DEFAULT_TOPOLOGY,
                            authorization="issue:3790",
                        )

                    if name == "missing-token":
                        assert data["incident_state"] == "none"
                        try:
                            recover()
                        except SystemExit as error:
                            assert "does not preserve a publish incident" in str(error)
                        else:
                            raise AssertionError("missing token created a recovery-eligible incident")
                    else:
                        # Preserve the existing dry-run failure classification;
                        # this repair owns only the missing-token denial.
                        assert data["incident_state"] == "release_incident"
                        assert recover() == data
                if name in {"list", "missing-authorization", "invalid-authorization"}:
                    assert not commands and not receipt.exists()
                if name.startswith(("unsupported-preflight-", "incompatible-")) or "--list" in flags:
                    assert not commands and not receipt.exists()
                if receipt.exists():
                    assert "fixture-publication-token" not in receipt.read_text(encoding="utf-8")
                assert "fixture-publication-token" not in output.getvalue()
                scenarios += 1
    finally:
        sys.argv = original_argv
        for name, value in original.items():
            setattr(PUBLISHER, name, value)
    print(f"publisher selected-token boundary: {scenarios} scenarios passed")



def exercise_invocation_boundary() -> None:
    """Exercise both real owners and detect independently omitted guards."""
    from unittest import mock

    spec = importlib.util.spec_from_file_location(
        "invocation_rehearsal", ROOT / "scripts/release-rehearsal.py",
    )
    if spec is None or spec.loader is None:
        raise AssertionError("cannot load the existing rehearsal producer")
    rehearsal = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(rehearsal)
    real_run = subprocess.run
    environment = TokenBoundaryEnvironment()
    cases = 0
    with tempfile.TemporaryDirectory(prefix="publisher-invocation-") as temporary:
        root = Path(temporary).resolve()
        (root / "Cargo.lock").write_text("selected fixture lock", encoding="utf-8")
        canary = root / "forbidden-child.txt"
        canary_command = [
            sys.executable, "-c",
            "from pathlib import Path; import sys; Path(sys.argv[1]).write_text('attempted', encoding='utf-8')",
            str(canary),
        ]
        child_environment = {}
        if "SYSTEMROOT" in os.environ:
            child_environment["SYSTEMROOT"] = os.environ["SYSTEMROOT"]

        def attempt() -> None:
            real_run(canary_command, cwd=root, env=child_environment, check=True,
                     timeout=15, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)

        def requires_failure(action, message: str) -> None:
            try:
                action()
            except AssertionError as error:
                assert message in str(error), str(error)
            else:
                raise AssertionError("omitting the selected boundary did not fail its control")

        with mock.patch.object(PUBLISHER, "ROOT", root), \
                mock.patch.object(PUBLISHER, "os", SimpleNamespace(environ=environment)):
            # This unchanged run() API is also a meaningful old-source negative:
            # the former adapter executes this harmless, unselected child.
            try:
                PUBLISHER.run(canary_command, env=child_environment)
            except SystemExit as error:
                assert "selected operation" in str(error)
            else:
                raise AssertionError("unselected publisher command reached a child")
            assert not canary.exists()
            with mock.patch.object(PUBLISHER, "_checked_invocation", return_value=(sys.executable, False)):
                PUBLISHER.run(canary_command, env=child_environment)
            assert canary.read_text(encoding="utf-8") == "attempted"
            assert environment.reads == 0
            canary.unlink()
            cases += 1

        all_rows = PUBLISHER.load_rows(PUBLISHER.DEFAULT_TOPOLOGY, "all")[1]
        rows_by_name = {row["cargo_package_name"]: row for row in all_rows}
        packages = [
            {"name": row["cargo_package_name"], "version": row["package_version"],
             "publish": ["crates-io"], "dependencies": []}
            for row in all_rows
        ]
        outer_calls: list[list[str]] = []
        commands: list[list[str]] = []
        denials: list[str] = []

        def reset() -> None:
            outer_calls.clear()
            commands.clear()
            denials.clear()
            canary.unlink(missing_ok=True)
            target = root / "target"
            if target.exists():
                shutil.rmtree(target)

        def process(command, **kwargs):
            commands.append(list(command))
            assert kwargs["cwd"] == root
            assert kwargs["executable"] == sys.executable
            assert TOKEN_KEY not in kwargs["env"]
            if command == ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"]:
                return subprocess.CompletedProcess(command, 0, json.dumps({"packages": packages}))
            if command[:2] == ["cargo", "package"]:
                assert command[command.index("--target-dir") + 1] == str(root / "target")
                excluded = {command[index + 1] for index, value in enumerate(command) if value == "--exclude"}
                destination = root / "target/package"
                destination.mkdir(parents=True)
                for row in all_rows:
                    name = row["cargo_package_name"]
                    if name not in excluded:
                        (destination / f"{name}-{row['package_version']}.crate").write_bytes(
                            fixture_archive(row, all_rows)
                        )
                return subprocess.CompletedProcess(command, 0, "")
            if command in (["git", "rev-parse", "HEAD^{commit}"], ["git", "rev-parse", "HEAD^{tree}"]):
                return subprocess.CompletedProcess(command, 0, "a" * 40)
            attempt()
            return subprocess.CompletedProcess(command, 0, "")

        def registry(name, _version):
            row = rows_by_name[name]
            if row["product_family"] == "shared":
                return row["expected_registry_checksum"].removeprefix("sha256:")
            return PUBLISHER.sha256_file(root / "target/package" / f"{name}-{_version}.crate")

        def outer_process(command, **kwargs):
            outer_calls.append(list(command))
            expected_prefix = [
                sys.executable, (root / "scripts/release-topology-publisher.py").as_posix(),
                "--mode", "cargo-allow",
            ]
            expected_suffixes = [
                ["--package-only", "--receipt", str(root / "target/cargo-allow/rehearsal-candidate-package-set.json")],
                ["--registry-preflight", "--receipt", str(root / "target/cargo-allow/rehearsal-shared-preflight.json")],
            ]
            if command[:4] != expected_prefix or command[4:] not in expected_suffixes:
                attempt()
                return subprocess.CompletedProcess(command, 1, "", "outer forbidden invocation")
            assert kwargs["cwd"] == root
            assert kwargs["executable"] == str(Path(sys.executable).absolute())
            assert TOKEN_KEY not in kwargs["env"]
            with mock.patch.object(PUBLISHER, "os", SimpleNamespace(environ=kwargs["env"])), \
                    mock.patch.object(sys, "argv", command[1:]), \
                    redirect_stdout(io.StringIO()):
                try:
                    code = PUBLISHER.main()
                except SystemExit as error:
                    denials.append(str(error))
                    return subprocess.CompletedProcess(command, 1, "", str(error))
            return subprocess.CompletedProcess(command, code, "", "")

        terminal = SimpleNamespace(run=process, PIPE=subprocess.PIPE, STDOUT=subprocess.STDOUT)
        outer_terminal = SimpleNamespace(
            run=outer_process, SubprocessError=subprocess.SubprocessError,
            TimeoutExpired=subprocess.TimeoutExpired,
        )
        with mock.patch.object(PUBLISHER, "ROOT", root), \
                mock.patch.object(PUBLISHER, "os", SimpleNamespace(environ=environment)), \
                mock.patch.object(PUBLISHER, "subprocess", terminal), \
                mock.patch.object(PUBLISHER, "_select_tool", return_value=sys.executable), \
                mock.patch.object(PUBLISHER, "registry_checksum", side_effect=registry), \
                mock.patch.object(rehearsal, "ROOT", root), \
                mock.patch.object(rehearsal, "os", SimpleNamespace(environ=environment)), \
                mock.patch.object(rehearsal, "subprocess", outer_terminal), \
                mock.patch.object(rehearsal, "_select_tool", return_value=sys.executable):
            selected_version = rows_by_name["cargo-allow"]["package_version"]

            def candidate():
                return rehearsal.run_phase_candidate_package_set({
                    "release_identity": {"version": selected_version},
                })

            # Both guards are active along the original phase -> publisher main
            # -> metadata/package/Git path. Only external terminal seams differ.
            for phase in ("candidate", "shared"):
                reset()
                receipt = {"release_identity": {"version": selected_version}}
                if phase == "candidate":
                    status = rehearsal.run_phase_candidate_package_set(receipt)
                    assert len(receipt["candidate_package_set"]["rows"]) == 10
                    assert all(row["version"] == selected_version and row["size_bytes"] > 0
                               for row in receipt["candidate_package_set"]["rows"])
                else:
                    status = rehearsal.run_phase_shared_prerequisites(receipt)
                    assert len(receipt["shared_prerequisites"]) == 3
                    assert all(row["state"] == "already_published_exact" for row in receipt["shared_prerequisites"])
                assert status == "Complete" and len(outer_calls) == 1 and not denials
                assert any(command[:2] == ["cargo", "package"] for command in commands)
                assert not canary.exists() and environment.reads == 0
                cases += 1

            invoke = rehearsal._run_process
            mutations = [
                lambda command: [command[0], *command[1:3], "shared", *command[4:]],
                lambda command: [command[0], *command[1:3], "all", *command[4:]],
                lambda command: [command[0], *command[1:3], "namespace", *command[4:]],
                lambda command: [*command[:4], "--publish", "--authorization", "issue:3792", *command[5:]],
                lambda command: [*command, "--list"],
                lambda command: [*command[:-1], str(root.parent / "unselected-receipt.json")],
                lambda command: [sys.executable + "-unselected", *command[1:]],
            ]

            def outer_denied() -> None:
                assert candidate() == "InstrumentFailure", "outer invocation was not denied"
                assert not outer_calls and not commands and not canary.exists()

            for mutation in mutations:
                reset()

                def changed(command, **selection):
                    return invoke(mutation(command), **selection)

                with mock.patch.object(rehearsal, "_run_process", side_effect=changed):
                    outer_denied()
                cases += 1
            reset()

            def omitted_outer(command, *, operation, selected=None, **options):
                return outer_process(mutations[3](command), **options)

            with mock.patch.object(rehearsal, "_run_process", side_effect=omitted_outer):
                requires_failure(outer_denied, "outer invocation was not denied")
            assert len(outer_calls) == 1 and canary.read_text(encoding="utf-8") == "attempted"
            assert environment.reads == 0
            cases += 1

            run = PUBLISHER.run
            forbidden = [
                ["cargo", "publish", "-p", "cargo-allow", "--locked"],
                ["cargo", "publish", "--dry-run", "-p", "cargo-allow", "--locked"],
                ["git", "update-ref", "refs/tags/fixture", "a" * 40],
                canary_command,
            ]

            def nested_denied() -> None:
                status = candidate()
                assert not canary.exists(), "nested invocation changed the canary"
                assert status == "Mismatch" and len(outer_calls) == 1
                assert denials and "not selected" in denials[-1]
                assert commands == [["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"]]
                assert not (root / "target/package").exists()
                assert environment.reads == 0

            for replacement in forbidden:
                reset()

                def changed_package(command, **options):
                    return run(replacement if command[:2] == ["cargo", "package"] else command, **options)

                with mock.patch.object(PUBLISHER, "run", side_effect=changed_package):
                    nested_denied()
                cases += 1
            reset()

            def publish_instead(command, **options):
                return run(forbidden[0] if command[:2] == ["cargo", "package"] else command, **options)

            with mock.patch.object(PUBLISHER, "run", side_effect=publish_instead), \
                    mock.patch.object(PUBLISHER, "_checked_invocation", return_value=(sys.executable, False)):
                requires_failure(nested_denied, "nested invocation changed the canary")
            assert canary.read_text(encoding="utf-8") == "attempted"
            assert environment.reads == 0
            cases += 1

            # Direct publisher mode selection must still deny publication for
            # every nonpublishing mode, including --publish --registry-preflight.
            modes = [(mode, flags) for mode in PUBLISHER.FAMILY_MODES for flags in ([], ["--package-only"])]
            modes += [("cargo-allow", ["--registry-preflight"]),
                      ("cargo-allow", ["--publish", "--registry-preflight", "--authorization", "issue:3792"])]
            for mode, flags in modes:
                selected_rows = PUBLISHER.load_rows(PUBLISHER.DEFAULT_TOPOLOGY, mode)[1]
                selected_name = next(
                    row["cargo_package_name"] for row in selected_rows
                    if mode != "cargo-allow" or row["product_family"] == "cargo-allow"
                )
                for dry_run in (False, True):
                    reset()
                    forbidden_publish = ["cargo", "publish"] + (["--dry-run"] if dry_run else [])
                    forbidden_publish += ["-p", selected_name, "--locked"]
                    authority = [] if "--authorization" in flags else ["--authorization", "issue:3792"]
                    argv = [str(PUBLISHER_PATH), "--mode", mode, "--receipt",
                            str(root / "target/direct.json"), *flags, *authority]

                    def changed_mode(command, **options):
                        return run(forbidden_publish if command[:2] == ["cargo", "package"] else command, **options)

                    with mock.patch.object(sys, "argv", argv), \
                            mock.patch.object(PUBLISHER, "run", side_effect=changed_mode), \
                            redirect_stdout(io.StringIO()):
                        try:
                            PUBLISHER.main()
                        except SystemExit as error:
                            assert "not selected" in str(error)
                        else:
                            raise AssertionError(f"{mode}/{flags} admitted a publication command")
                    assert not canary.exists() and environment.reads == 0
                    assert commands == [["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"]]
                    assert PUBLISHER._INVOCATION.get() is None
                    cases += 1

            for alter in (
                lambda command: [*command, "--allow-dirty"],
                lambda command: [*command, "--target-dir", str(root / "unselected-target")],
                lambda command: command[:-2],
            ):
                reset()

                def changed_package_arguments(command, **options):
                    return run(alter(command) if command[:2] == ["cargo", "package"] else command, **options)

                with mock.patch.object(PUBLISHER, "run", side_effect=changed_package_arguments):
                    nested_denied()
                cases += 1

            reset()

            def changed_root(command, **options):
                if command[:2] == ["cargo", "package"]:
                    with mock.patch.object(PUBLISHER, "ROOT", root / "unselected-root"):
                        return run(command, **options)
                return run(command, **options)

            with mock.patch.object(PUBLISHER, "run", side_effect=changed_root):
                assert candidate() == "Mismatch"
            assert denials and "selected operation" in denials[-1]
            assert commands == [["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"]]
            assert not (root / "unselected-root").exists() and not canary.exists()
            assert environment.reads == 0
            cases += 1

            reset()
            package = PUBLISHER.package_workspace

            def explicit_environment(selected, metadata):
                run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"], env=environment)
                package(selected, metadata)

            with mock.patch.object(PUBLISHER, "package_workspace", side_effect=explicit_environment):
                assert candidate() == "Complete"
            assert environment.reads == 0 and not canary.exists()
            assert sum(command[:2] == ["cargo", "metadata"] for command in commands) == 2
            assert PUBLISHER._INVOCATION.get() is None
            cases += 1


            reset()
            selected_args = SimpleNamespace(
                mode="cargo-allow", list=False, publish=True,
                registry_preflight=False, package_only=False,
            )
            read_rows = PUBLISHER.load_rows
            upload = ["cargo", "publish", "-p", "cargo-allow", "--locked"]
            with PUBLISHER._invocation_scope(selected_args) as outer:
                outer.authorization = "issue:3792"
                outer.publish_names = {"cargo-allow"}
                assert PUBLISHER._checked_invocation(upload) == (sys.executable, True)
                with PUBLISHER._invocation_scope() as reader:
                    assert reader is outer
                for fail_read in (False, True):
                    nested_contexts = []

                    def nested_rows(path, mode):
                        inner = PUBLISHER._INVOCATION.get()
                        nested_contexts.append(inner)
                        assert inner is not outer and inner.list_only and not inner.publish
                        try:
                            PUBLISHER.run(upload)
                        except SystemExit as error:
                            assert "selected operation" in str(error)
                        else:
                            raise AssertionError("reentrant list inherited outer publication selection")
                        if fail_read:
                            raise OSError("fixture nested list failure")
                        return read_rows(path, mode)

                    with mock.patch.object(sys, "argv", [str(PUBLISHER_PATH), "--mode", "cargo-allow", "--list"]), \
                            mock.patch.object(PUBLISHER, "load_rows", side_effect=nested_rows), \
                            redirect_stdout(io.StringIO()):
                        if fail_read:
                            try:
                                PUBLISHER.main()
                            except OSError as error:
                                assert str(error) == "fixture nested list failure"
                            else:
                                raise AssertionError("nested list failure did not propagate")
                        else:
                            assert PUBLISHER.main() == 0
                    assert len(nested_contexts) == 1
                    assert PUBLISHER._INVOCATION.get() is outer
                    assert PUBLISHER._checked_invocation(upload) == (sys.executable, True)
                    assert not commands and not canary.exists() and environment.reads == 0
                    cases += 1
            assert PUBLISHER._INVOCATION.get() is None

            observed_contexts = []

            def reader_process(command, **options):
                selected = PUBLISHER._INVOCATION.get()
                observed_contexts.append(selected)
                assert selected.mode is None and not selected.publish
                assert selected.package_command is None and not selected.publish_names
                assert command == ["git", "rev-parse", "HEAD^{commit}"]
                assert options["cwd"] == selected.root and options["executable"] == sys.executable
                assert TOKEN_KEY not in options["env"]
                if len(observed_contexts) == 1:
                    raise OSError("fixture reader terminal failure")
                return subprocess.CompletedProcess(command, 0, "a" * 40)

            with mock.patch.object(PUBLISHER.subprocess, "run", side_effect=reader_process), \
                    mock.patch.object(PUBLISHER, "_select_tool", return_value=sys.executable) as lookup:
                try:
                    PUBLISHER.git_identity("commit")
                except OSError as error:
                    assert str(error) == "fixture reader terminal failure"
                else:
                    raise AssertionError("reader terminal failure did not propagate")
                assert PUBLISHER._INVOCATION.get() is None
                assert lookup.call_count == 2
                cases += 1
                with mock.patch.object(PUBLISHER, "ROOT", root / "later-reader-root"):
                    assert PUBLISHER.git_identity("commit") == "a" * 40
                assert PUBLISHER._INVOCATION.get() is None
                assert lookup.call_count == 4
                assert observed_contexts[0] is not observed_contexts[1]
                assert observed_contexts[0].root == root
                assert observed_contexts[1].root == root / "later-reader-root"
                assert not commands and not canary.exists() and environment.reads == 0
                cases += 1

            # Unused unavailable executables do not block --list. Attempting
            # a tool, or bypassing lookup with an unsupported form, must deny
            # before the real process adapter or any selected-token read.
            with mock.patch.object(PUBLISHER, "_select_tool", return_value=None), \
                    mock.patch.object(sys, "argv", [str(PUBLISHER_PATH), "--mode", "cargo-allow", "--list"]), \
                    redirect_stdout(io.StringIO()):
                assert PUBLISHER.main() == 0
            assert PUBLISHER._INVOCATION.get() is None
            cases += 1
            for value in (None, "", 7, "git", str(root / "invalid\nexecutable")):
                with mock.patch.object(PUBLISHER, "_select_tool", return_value=value), \
                        mock.patch.object(PUBLISHER.subprocess, "run") as child:
                    try:
                        PUBLISHER.git_identity("commit")
                    except SystemExit as error:
                        assert "executable" in str(error)
                    else:
                        raise AssertionError("unsupported selected executable reached a child")
                    child.assert_not_called()
                assert PUBLISHER._INVOCATION.get() is None
                assert environment.reads == 0
                cases += 1
            with mock.patch.object(PUBLISHER, "_PLATFORM_NAME", "nt"), \
                    mock.patch.object(PUBLISHER, "_select_tool", return_value=str(root / "git.cmd")), \
                    mock.patch.object(PUBLISHER.subprocess, "run") as child:
                try:
                    PUBLISHER.git_identity("commit")
                except SystemExit as error:
                    assert "executable form" in str(error)
                else:
                    raise AssertionError("batch executable form reached a child")
                child.assert_not_called()
            assert PUBLISHER._INVOCATION.get() is None
            assert not commands and not canary.exists() and environment.reads == 0
            cases += 1

    print(f"publisher selected-invocation boundary: {cases} cases passed")


def expect_failure(action: Callable[[], Any]) -> None:
    try:
        action()
    except SystemExit:
        return
    raise AssertionError("expected checksum validation failure")


def shared_fixture_rows() -> list[dict[str, Any]]:
    return [
        {
            "logical_id": f"shared-{index}",
            "cargo_package_name": f"effortless-fixture-{index}",
            "package_version": "0.1.0",
            "product_family": "shared",
            "release_order": index,
        }
        for index in (80, 85, 90)
    ]


def exercise_shared_registry_preflight() -> None:
    original = PUBLISHER.registry_checksum
    original_api = PUBLISHER.crate_api
    original_package = PUBLISHER.package_crate
    original_write = PUBLISHER.write_receipt
    try:
        PUBLISHER.package_crate = lambda name, version: (
            ROOT / f"target/package/{name}-{version}.crate",
            DIGEST,
        )
        PUBLISHER.write_receipt = lambda _path, _receipt: None
        receipt = {"incident_state": "none"}
        calls: list[str] = []
        PUBLISHER.registry_checksum = lambda name, _version: calls.append(name) or DIGEST
        rows_with_expected = [
            dict(r, expected_registry_checksum=CANONICAL) for r in shared_fixture_rows()
        ]
        PUBLISHER.shared_registry_preflight(
            rows_with_expected, publish=True, receipt=receipt, receipt_path=ROOT / "unused"
        )
        assert calls == [row["cargo_package_name"] for row in shared_fixture_rows()]
        assert receipt["shared_registry_preflight_complete"] is True
        assert all(item["state"] == "already_published_exact" for item in receipt["shared_registry_preflight"])

        # A visible shared version without retained expected evidence is never
        # labeled exact (#3744 negative control 5); a rehearsal records the
        # evidence_unavailable state instead of failing.
        receipt = {"incident_state": "none"}
        PUBLISHER.shared_registry_preflight(
            shared_fixture_rows(), publish=False, receipt=receipt, receipt_path=ROOT / "unused"
        )
        assert receipt["shared_registry_preflight_complete"] is True
        assert all(item["state"] == "evidence_unavailable" for item in receipt["shared_registry_preflight"])

        # A publishing run fails closed on missing retained evidence before any
        # upload (#3744 negative control 2).
        expect_failure(
            lambda: PUBLISHER.shared_registry_preflight(
                shared_fixture_rows(), publish=True, receipt={"incident_state": "none"}, receipt_path=ROOT / "unused"
            )
        )

        # A malformed retained expected checksum is evidence_unavailable, not a
        # crash and not an exact match.
        rows_malformed_expected = [
            dict(r, expected_registry_checksum="sha256:sha256:") for r in shared_fixture_rows()
        ]
        receipt = {"incident_state": "none"}
        PUBLISHER.shared_registry_preflight(
            rows_malformed_expected, publish=False, receipt=receipt, receipt_path=ROOT / "unused"
        )
        assert all(item["state"] == "evidence_unavailable" for item in receipt["shared_registry_preflight"])
        expect_failure(
            lambda: PUBLISHER.shared_registry_preflight(
                rows_malformed_expected, publish=True, receipt={"incident_state": "none"}, receipt_path=ROOT / "unused"
            )
        )

        # Expected checksum conflict fails closed
        rows_with_conflict = [
            dict(r, expected_registry_checksum="sha256:" + ("b" * 64)) for r in shared_fixture_rows()
        ]
        expect_failure(
            lambda: PUBLISHER.shared_registry_preflight(
                rows_with_conflict, publish=True, receipt={"incident_state": "none"}, receipt_path=ROOT / "unused"
            )
        )

        PUBLISHER.registry_checksum = lambda _name, _version: None
        expect_failure(
            lambda: PUBLISHER.shared_registry_preflight(
                shared_fixture_rows(), publish=True, receipt={"incident_state": "none"}, receipt_path=ROOT / "unused"
            )
        )

        PUBLISHER.registry_checksum = original
        PUBLISHER.crate_api = lambda _name, _version: []
        expect_failure(lambda: PUBLISHER.registry_checksum("fixture", "0.1.0"))
        PUBLISHER.crate_api = lambda _name, _version: {"version": {}}
        expect_failure(lambda: PUBLISHER.registry_checksum("fixture", "0.1.0"))
        exact = {"crate": "fixture", "num": "0.1.0", "checksum": DIGEST, "yanked": False}
        PUBLISHER.crate_api = lambda _name, _version: {"version": exact}
        assert PUBLISHER.registry_checksum("fixture", "0.1.0") == DIGEST
        for changed in (
            exact | {"num": "0.1.1"}, exact | {"crate": "other"},
            exact | {"yanked": True}, exact | {"yanked": 0}, exact | {"yanked": "false"},
            {k: v for k, v in exact.items() if k != "crate"},
            {k: v for k, v in exact.items() if k != "yanked"},
        ):
            PUBLISHER.crate_api = lambda _name, _version, row=changed: {"version": row}
            expect_failure(lambda: PUBLISHER.registry_checksum("fixture", "0.1.0"))
    finally:
        PUBLISHER.registry_checksum = original
        PUBLISHER.crate_api = original_api
        PUBLISHER.package_crate = original_package
        PUBLISHER.write_receipt = original_write


def exercise_preflight_schema_contract() -> None:
    schema = json.loads(
        (ROOT / "docs/schemas/topology-publish-receipt.schema.json").read_text(
            encoding="utf-8"
        )
    )
    items = schema["properties"]["shared_registry_preflight"]["items"]
    branches = items["oneOf"]
    assert any(
        branch["properties"]["state"].get("const") == "missing"
        and branch["properties"]["registry_checksum"].get("type") == "null"
        for branch in branches
    )
    assert any(
        branch["properties"]["state"].get("enum")
        == ["already_published_exact", "checksum_conflict"]
        and branch["properties"]["registry_checksum"].get("type") == "string"
        for branch in branches
    )
    assert any(
        branch["properties"]["state"].get("const") == "evidence_unavailable"
        and branch["properties"]["registry_checksum"].get("type") == "string"
        for branch in branches
    )


def exercise_shared_topology_contract() -> None:
    """Keep the shared rehearsal bound to the four V2 package identities.

    The cargo-allow release candidate intentionally overlaps only three shared
    packages.  The standalone shared rehearsal must remain a distinct,
    complete four-package candidate, including the source-index package that
    is not part of the cargo-allow install closure.
    """
    topology, rows = PUBLISHER.load_rows(PUBLISHER.DEFAULT_TOPOLOGY, "shared")
    assert topology["topology_id"]
    assert [row["cargo_package_name"] for row in rows] == [
        "effortless-repo-protocol",
        "effortless-repo-snapshot",
        "effortless-repo-edit",
        "effortless-rust-source-index",
    ]
    assert [row["release_order"] for row in rows] == [80, 85, 90, 230]
    assert all(row["product_family"] == "shared" for row in rows)
    assert all(row["package_version"] == "0.1.0" for row in rows)

    cargo_allow_rows = PUBLISHER.load_rows(PUBLISHER.DEFAULT_TOPOLOGY, "cargo-allow")[1]
    assert "effortless-rust-source-index" not in {
        row["cargo_package_name"] for row in cargo_allow_rows
    }


def row(state: str, *, local: str, registry: str | None) -> dict[str, Any]:
    return PUBLISHER.receipt_row(
        {
            "logical_id": "fixture-package",
            "cargo_package_name": "fixture-package",
            "package_version": "9.9.9",
            "product_family": "cargo-allow",
            "release_order": 1,
        },
        crate_path=ROOT / "target/package/fixture-package-9.9.9.crate",
        local_checksum=local,
        registry_checksum=registry,
        state=state,
    )


def assert_root_schema_accepts(schema_path: Path, artifact_path: Path) -> dict[str, Any]:
    schema = json.loads(schema_path.read_text(encoding="utf-8"))
    artifact = json.loads(artifact_path.read_text(encoding="utf-8"))
    required = set(schema.get("required", []))
    missing = required - artifact.keys()
    assert not missing, f"artifact misses required schema properties: {sorted(missing)}"
    properties = schema.get("properties", {})
    if schema.get("additionalProperties") is False:
        unexpected = artifact.keys() - properties.keys()
        assert not unexpected, f"artifact has undeclared schema properties: {sorted(unexpected)}"
    for name, rules in properties.items():
        if name not in artifact:
            continue
        if "const" in rules:
            assert artifact[name] == rules["const"], f"{name} violates schema const"
        if "enum" in rules:
            assert artifact[name] in rules["enum"], f"{name} violates schema enum"
    return artifact


def exercise_main_receipt_shapes() -> None:
    original = {
        name: getattr(PUBLISHER, name)
        for name in (
            "cargo_packages",
            "git_identity",
            "load_rows",
            "package_crate",
            "package_workspace",
            "registry_checksum",
            "sha256_text",
            "validate_rows",
            "shared_registry_preflight",
        )
    }
    original_argv = sys.argv
    def fixture_rows(mode: str) -> list[dict[str, Any]]:
        if mode == "shared":
            return [
                {
                    "logical_id": f"shared-{index}",
                    "cargo_package_name": f"effortless-fixture-{index}",
                    "package_version": "0.1.0",
                    "product_family": "shared",
                    "release_order": index,
                }
                for index in range(1, 5)
            ]
        return [
            {
                "logical_id": "fixture-package",
                "cargo_package_name": "fixture-package",
                "package_version": "9.9.9",
                "product_family": "cargo-allow",
                "release_order": 1,
            }
        ]

    try:
        PUBLISHER.cargo_packages = lambda: {
            "fixture-package": {},
            **{f"effortless-fixture-{index}": {} for index in range(1, 5)},
        }
        PUBLISHER.git_identity = lambda _kind: DIGEST
        PUBLISHER.load_rows = lambda _path, mode: (
            {"topology_id": "fixture-topology"},
            fixture_rows(mode),
        )
        PUBLISHER.package_crate = lambda name, version: (
            ROOT / f"target/package/{name}-{version}.crate",
            DIGEST,
        )
        PUBLISHER.package_workspace = lambda _selected, _packages: None
        PUBLISHER.registry_checksum = lambda _name, _version: None
        PUBLISHER.sha256_text = lambda _path: DIGEST
        PUBLISHER.validate_rows = lambda _rows, _packages: None
        PUBLISHER.shared_registry_preflight = lambda *_args, **_kwargs: None

        with tempfile.TemporaryDirectory() as directory:
            receipt = Path(directory) / "topology.json"
            sys.argv = [
                str(PUBLISHER_PATH),
                "--mode",
                "cargo-allow",
                "--receipt",
                str(receipt),
            ]
            with redirect_stdout(io.StringIO()):
                assert PUBLISHER.main() == 0
            topology = assert_root_schema_accepts(
                ROOT / "docs/schemas/topology-publish-receipt.schema.json", receipt
            )
            assert "package_only" not in topology

            sys.argv = [
                str(PUBLISHER_PATH),
                "--mode",
                "shared",
                "--package-only",
                "--receipt",
                str(receipt),
            ]
            with redirect_stdout(io.StringIO()):
                assert PUBLISHER.main() == 0
            shared = assert_root_schema_accepts(
                ROOT / "docs/schemas/shared-package-candidate.v1.schema.json", receipt
            )
            assert shared["package_only"] is True
    finally:
        sys.argv = original_argv
        for name, value in original.items():
            setattr(PUBLISHER, name, value)


def exercise_cargo_allow_checksum_equality() -> None:
    original = {
        name: getattr(PUBLISHER, name)
        for name in (
            "cargo_packages",
            "git_identity",
            "load_rows",
            "package_crate",
            "package_workspace",
            "registry_checksum",
            "sha256_text",
            "validate_rows",
            "shared_registry_preflight",
            "packaged_lock",
            "run",
            "_select_tool",
            "wait_for_checksum",
        )
    }
    original_argv = sys.argv
    try:
        pinned = [dict(row, expected_registry_checksum=CANONICAL) for row in shared_fixture_rows()]
        PUBLISHER.cargo_packages = lambda: {"cargo-allow": {}}
        PUBLISHER.packaged_lock = lambda _path, _name, _version: [
            {"name": row["cargo_package_name"], "version": row["package_version"],
             "source": "registry+https://github.com/rust-lang/crates.io-index", "checksum": DIGEST}
            for row in pinned
        ]
        PUBLISHER.git_identity = lambda _kind: DIGEST
        PUBLISHER.load_rows = lambda _path, mode: (
            {"topology_id": "fixture-topology"},
            [
                *pinned,
                {
                    "logical_id": "cargo-allow",
                    "cargo_package_name": "cargo-allow",
                    "package_version": "0.2.0-rc.1",
                    "product_family": "cargo-allow",
                    "release_order": 100,
                }
            ],
        )
        PUBLISHER.package_crate = lambda name, version: (
            ROOT / f"target/package/{name}-{version}.crate",
            DIGEST,
        )
        PUBLISHER.package_workspace = lambda _selected, _packages: None
        PUBLISHER.sha256_text = lambda _path: DIGEST
        PUBLISHER.validate_rows = lambda _rows, _packages: None
        PUBLISHER.shared_registry_preflight = lambda *_args, **_kwargs: None
        PUBLISHER.run = lambda *args, **kwargs: ""
        PUBLISHER._select_tool = lambda _name, _path: sys.executable

        # Existing row with matching checksum -> verified_existing
        PUBLISHER.registry_checksum = lambda _name, _version: DIGEST
        with tempfile.TemporaryDirectory() as directory:
            receipt = Path(directory) / "topology.json"
            sys.argv = [
                str(PUBLISHER_PATH),
                "--mode",
                "cargo-allow",
                "--receipt",
                str(receipt),
            ]
            with redirect_stdout(io.StringIO()):
                assert PUBLISHER.main() == 0
            data = json.loads(receipt.read_text(encoding="utf-8"))
            assert data["rows"][0]["state"] == "verified_existing"

        # Existing row with conflicting checksum -> fails closed
        PUBLISHER.registry_checksum = lambda _name, _version: "b" * 64
        with tempfile.TemporaryDirectory() as directory:
            receipt = Path(directory) / "topology.json"
            sys.argv = [
                str(PUBLISHER_PATH),
                "--mode",
                "cargo-allow",
                "--receipt",
                str(receipt),
            ]
            expect_failure(lambda: PUBLISHER.main())

        # Newly published row with conflicting post-upload checksum -> fails closed.
        # A fixture token satisfies the publisher's upload gate so the upload seam
        # (first irreversible row, stubbed publish, post-upload checksum
        # verification) genuinely executes; run() and wait_for_checksum are
        # stubbed below, so nothing leaves the machine.
        PUBLISHER.registry_checksum = lambda _name, _version: None
        PUBLISHER.wait_for_checksum = lambda _name, _version: "b" * 64
        os.environ["CARGO_REGISTRY_TOKEN"] = "fixture-token"
        try:
            with tempfile.TemporaryDirectory() as directory:
                receipt = Path(directory) / "topology.json"
                sys.argv = [
                    str(PUBLISHER_PATH),
                    "--mode",
                    "cargo-allow",
                    "--publish",
                    "--authorization",
                    "issue:3760",
                    "--receipt",
                    str(receipt),
                ]
                expect_failure(lambda: PUBLISHER.main())
                data = json.loads(receipt.read_text(encoding="utf-8"))
                assert data["first_irreversible_row"] == 100
                assert data["incident_state"] == "partial"
        finally:
            os.environ.pop("CARGO_REGISTRY_TOKEN", None)
    finally:
        sys.argv = original_argv
        for name, value in original.items():
            setattr(PUBLISHER, name, value)


def exercise_package_artifact_directory() -> None:
    original_root = PUBLISHER.ROOT
    original_run = PUBLISHER.run
    original_target = os.environ.get("CARGO_TARGET_DIR")
    try:
        with tempfile.TemporaryDirectory() as directory:
            fixture = Path(directory).resolve()
            PUBLISHER.ROOT = fixture / "subject"
            local_package = PUBLISHER.ROOT / "target/package/fixture-package-9.9.9.crate"
            local_package.parent.mkdir(parents=True)
            local_package.write_bytes(b"stale local archive")
            external_target = fixture / "external-target"
            os.environ["CARGO_TARGET_DIR"] = str(external_target)
            commands: list[list[str]] = []

            def package(command: list[str]) -> str:
                commands.append(command)
                target = external_target
                if "--target-dir" in command:
                    target = Path(command[command.index("--target-dir") + 1])
                archive = target / "package/fixture-package-9.9.9.crate"
                archive.parent.mkdir(parents=True, exist_ok=True)
                archive.write_bytes(b"fresh candidate archive")
                return ""

            PUBLISHER.run = package
            PUBLISHER.package_workspace({"fixture-package"}, {"fixture-package": {}, "other": {}})
            archive, digest = PUBLISHER.package_crate("fixture-package", "9.9.9")
            if archive != local_package or archive.read_bytes() != b"fresh candidate archive":
                raise RuntimeError("publisher read stale bytes after packaging to another target")
            if digest != PUBLISHER.sha256_file(local_package):
                raise RuntimeError("publisher checksum does not bind the fresh archive")
            if external_target.exists():
                raise RuntimeError("ambient target redirected the publisher's package artifacts")
            if len(commands) != 1 or commands[0][-2:] != ["--exclude", "other"]:
                raise RuntimeError("package selection changed while binding the output directory")
            local_package.unlink()
            expect_failure(lambda: PUBLISHER.package_crate("fixture-package", "9.9.9"))
    finally:
        PUBLISHER.ROOT = original_root
        PUBLISHER.run = original_run
        if original_target is None:
            os.environ.pop("CARGO_TARGET_DIR", None)
        else:
            os.environ["CARGO_TARGET_DIR"] = original_target



def workflow_run_step(workflow: str, name: str) -> str:
    """Read the actual checked-in shell block, without a second workflow model."""
    marker = f"      - name: {name}\n"
    if workflow.count(marker) != 1:
        raise AssertionError(f"expected one workflow step named {name!r}")
    step = workflow.split(marker, 1)[1].split("\n      - ", 1)[0]
    run_marker = "        run: |\n"
    if step.count(run_marker) != 1:
        raise AssertionError(f"expected one literal run block for {name!r}")
    lines = step.split(run_marker, 1)[1].splitlines()
    script = []
    for line in lines:
        if not line.strip():
            script.append("")
        elif line.startswith("          "):
            script.append(line[10:])
        else:
            break
    if not script:
        raise AssertionError(f"empty run block for {name!r}")
    return "\n".join(script) + "\n"


def workflow_expression(
    expression: str, context: Mapping[str, Any], selected_secret: Mapping[str, str],
    *, step_if: bool = False,
) -> Any:
    """Evaluate the bounded string/Boolean subset used by these env/if fields."""
    # actions/runner@397b032cbf865e9c3ddfab89d533ec19325e1273 evaluates
    # StepEnv before StepIf. Its step-env schema permits job, but not success().
    # Keep lazy operand values and ASCII case-insensitive string equality.
    # Reject other syntax/types rather than silently approximating the runner.
    assert len(expression) <= 4096
    pattern = re.compile(r"&&|\|\||==|!=|[!()]|'(?:[^']|'')*'|[A-Za-z_][A-Za-z0-9_.]*")
    remaining = expression.strip()
    tokens = []
    while remaining:
        match = pattern.match(remaining)
        assert match is not None, f"unsupported workflow expression: {remaining}"
        tokens.append(match.group())
        assert len(tokens) <= 256
        remaining = remaining[match.end():].lstrip()
    position = 0

    def peek():
        return tokens[position] if position < len(tokens) else None

    def take():
        nonlocal position
        assert position < len(tokens), "incomplete workflow expression"
        token = tokens[position]
        position += 1
        return token

    def atom():
        token = take()
        if token == "(":
            node = disjunction()
            assert take() == ")"
            return node
        if token.startswith("'"):
            return ("value", token[1:-1].replace("''", "'"))
        if token in ("true", "false", "null"):
            return ("value", {"true": True, "false": False, "null": None}[token])
        assert re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*(?:\.[A-Za-z_][A-Za-z0-9_]*)*", token)
        if peek() == "(":
            assert step_if and token == "success", "unsupported workflow function context"
            take()
            assert take() == ")"
            return ("success",)
        return ("name", token)

    def unary():
        if peek() == "!":
            take()
            return ("!", unary())
        return atom()

    def equality():
        node = unary()
        while peek() in ("==", "!="):
            node = (take(), node, unary())
        return node

    def conjunction():
        node = equality()
        while peek() == "&&":
            node = (take(), node, equality())
        return node

    def disjunction():
        node = conjunction()
        while peek() == "||":
            node = (take(), node, conjunction())
        return node

    def truthy(value):
        assert value is None or type(value) in (bool, str), "unsupported workflow value"
        return value is not None and value is not False and value != ""

    def evaluate(node):
        operation = node[0]
        if operation == "value":
            return node[1]
        if operation == "name":
            if node[1] == "secrets.CARGO_REGISTRY_TOKEN":
                return selected_secret.get(TOKEN_KEY, "")
            assert node[1] in context, f"unselected workflow context: {node[1]}"
            value = context[node[1]]
            assert value is None or type(value) in (bool, str), "unsupported workflow value"
            return value
        if operation == "success":
            # These are job-level steps; use the job status visible now.
            return context["job.status"] == "success"
        if operation == "!":
            return not truthy(evaluate(node[1]))
        left = evaluate(node[1])
        if operation == "&&":
            return evaluate(node[2]) if truthy(left) else left
        if operation == "||":
            return left if truthy(left) else evaluate(node[2])
        right = evaluate(node[2])
        assert type(left) is type(right), "cross-type workflow comparison is outside this oracle"
        if isinstance(left, str):
            assert left.isascii() and right.isascii(), "non-ASCII workflow comparison is outside this oracle"
            equal = left.lower() == right.lower()
        else:
            equal = left == right
        return equal if operation == "==" else not equal

    tree = disjunction()
    assert position == len(tokens), "trailing workflow expression tokens"
    return evaluate(tree)


def workflow_step_token(
    workflow: str, name: str, context: Mapping[str, Any], selected_secret: Mapping[str, str],
) -> tuple[str, bool]:
    """Read the checked-in env expression, evaluate it, then evaluate step if."""
    marker = f"      - name: {name}\n"
    assert workflow.count(marker) == 1
    block = workflow.split(marker, 1)[1].split("\n      - ", 1)[0]
    env = [
        line.removeprefix("          CARGO_REGISTRY_TOKEN: ")
        for line in block.splitlines() if line.startswith("          CARGO_REGISTRY_TOKEN: ")
    ]
    gates = [line.removeprefix("        if: ") for line in block.splitlines() if line.startswith("        if: ")]
    assert len(env) == len(gates) == 1
    prefix = "$" + "{{ "
    assert env[0].startswith(prefix) and env[0].endswith(" }}")
    value = workflow_expression(env[0][len(prefix):-3], context, selected_secret)
    gate = workflow_expression(gates[0], context, selected_secret, step_if=True)
    assert type(value) is str and type(gate) is bool
    return value, gate


def exercise_workflow_environment_boundary(workflow: str) -> None:
    """Trap selected-secret reads before any execution gate can hide them."""
    token_name = "Require crates.io API token for publication"
    publish_name = "Publish cargo-allow topology rows in dependency order"
    trap = TokenBoundaryEnvironment()
    for expression, expected in (
        ("false && secrets.CARGO_REGISTRY_TOKEN", False),
        ("true || secrets.CARGO_REGISTRY_TOKEN", True),
        ("false || true && 'selected'", "selected"),
        ("(false || true) && 'selected' || 'fallback'", "selected"),
        ("!false && 'selected' || ''", "selected"),
        ("'false' && 'selected'", "selected"),
        ("'' || 'fallback'", "fallback"),
        ("'TRUE' == 'true'", True),
        ("'it''s literal' != 'different'", True),
    ):
        assert workflow_expression(expression, {}, trap) == expected
    assert workflow_expression("success()", {"job.status": "success"}, trap, step_if=True) is True
    assert workflow_expression("success()", {"job.status": "cancelled"}, trap, step_if=True) is False
    for expression in ("success()", "true &&", "unknown.context", "always()", "true false", "1 == 1"):
        try:
            workflow_expression(expression, {}, trap)
        except AssertionError:
            pass
        else:
            raise AssertionError(f"unsupported expression was accepted: {expression}")
    assert trap.reads == 0

    def probe(candidate):
        count = 0
        for event, valid, recovery, requested, authority in (
            ("push", "true", "false", False, True),
            ("workflow_dispatch", "false", "true", True, True),
            ("workflow_dispatch", "false", "false", False, False),
            ("push", "false", "false", False, False),
            ("workflow_dispatch", "false", "false", True, False),
            ("push", "", "", False, False),
            ("workflow_dispatch", "true", "false", False, False),
            ("workflow_dispatch", "true", "false", True, False),
            ("workflow_dispatch", "false", "true", False, False),
            ("push", "false", "true", False, False),
        ):
            # Status is the value visible at env evaluation. A cancellation
            # arriving after this point is not an earlier zero-read proof.
            for status in ("success", "failure", "cancelled", ""):
                for preflight in ("success", "failure", "skipped", "cancelled", ""):
                    context = {
                        "job.status": status,
                        "steps.shared_registry_preflight.outcome": preflight,
                        "github.event_name": event,
                        "needs.authorize.outputs.valid": valid,
                        "needs.authorize.outputs.recovery": recovery,
                        "inputs.publish_recovery": requested,
                    }
                    successful = status == preflight == "success"
                    selected = successful and authority
                    for name in (token_name, publish_name):
                        secret = TokenBoundaryEnvironment(allow_token=selected)
                        value, gate = workflow_step_token(candidate, name, context, secret)
                        assert secret.reads == int(selected), (name, context)
                        assert value == ("fixture-publication-token" if selected else ""), (name, context)
                        expected_gate = successful and (name == publish_name or valid == "true" or recovery == "true")
                        assert gate == expected_gate, (name, context)
                        count += 1
        return count

    count = probe(workflow)
    # Each old env is an independent mutation control. The failure must be
    # the value trap before step-if, not a parser or source-shape rejection.
    for name, old_expression in (
        (token_name, "secrets.CARGO_REGISTRY_TOKEN"),
        (publish_name, "((github.event_name != 'workflow_dispatch' && needs.authorize.outputs.valid == 'true') || inputs.publish_recovery) && secrets.CARGO_REGISTRY_TOKEN || ''"),
    ):
        start = workflow.index(f"      - name: {name}\n")
        end = workflow.index("\n      - ", start + 1)
        block = workflow[start:end]
        lines = [line for line in block.splitlines() if line.startswith("          CARGO_REGISTRY_TOKEN: ")]
        assert len(lines) == 1
        replacement = "          CARGO_REGISTRY_TOKEN: $" + "{{ " + old_expression + " }}"
        mutant = workflow[:start] + block.replace(lines[0], replacement, 1) + workflow[end:]
        assert mutant != workflow
        try:
            probe(mutant)
        except AssertionError as error:
            assert str(error) == "selected token value was retrieved before an upload", str(error)
        else:
            raise AssertionError(f"old selected-secret expression escaped the oracle: {name}")
    print(f"release env-before-if boundary: {count} cases and 2 old-expression controls passed")


def exercise_workflow_token_boundary(workflow: str | None = None) -> None:
    """Check env before runner gates and execute the real strict preflight."""
    if workflow is None:
        workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    job = workflow.split("\n  publish:\n", 1)[1].split("\n  build:", 1)[0]
    # #2267: publication additionally gates on the cross-platform
    # source-candidate smoke aggregate. The original preflight/authorize
    # execution gates must stay present in the chain either way.
    assert (
        "    needs: [preflight, authorize]\n" in job
        or "    needs: [preflight, authorize, source-candidate-smoke-aggregate]\n" in job
    )
    assert "    if:" not in job.split("    steps:\n", 1)[0]
    preflight_name = "Prove shared registry preflight before upload"
    token_name = "Require crates.io API token for publication"
    publish_name = "Publish cargo-allow topology rows in dependency order"
    assert job.index(preflight_name) < job.index(token_name) < job.index(publish_name)
    # Keep both execution gates. They run after env evaluation and do not
    # themselves prevent selection of the secret into a skipped step's env.
    gate = "if: success() && steps.shared_registry_preflight.outcome == 'success'"
    for name in (token_name, publish_name):
        block = job.split(f"      - name: {name}\n", 1)[1].split("\n      - ", 1)[0]
        expected_gate = gate
        if name == token_name:
            expected_gate += " && (needs.authorize.outputs.valid == 'true' || needs.authorize.outputs.recovery == 'true')"
        assert [line.strip() for line in block.splitlines() if line.strip().startswith("if:")] == [expected_gate]
        assert "continue-on-error:" not in block
    preflight_block = job.split(f"      - name: {preflight_name}\n", 1)[1].split("\n      - ", 1)[0]
    assert "        id: shared_registry_preflight\n" in preflight_block
    assert "        if:" not in preflight_block and "continue-on-error:" not in preflight_block
    # The selected secret must not be materialized at workflow/job scope or
    # in any earlier step. Later unrelated jobs are outside this assertion.
    assert "secrets.CARGO_REGISTRY_TOKEN" not in workflow.split(f"      - name: {preflight_name}\n", 1)[0]
    assert "CARGO_REGISTRY_TOKEN" not in preflight_block
    exercise_workflow_environment_boundary(workflow)
    preflight = workflow_run_step(workflow, preflight_name)
    require = workflow_run_step(workflow, token_name)
    bash = shutil.which("bash")
    assert bash is not None, "workflow boundary requires bash"
    commands = '''git() {
      case "$*" in
        "rev-parse HEAD^{commit}") printf '%s\\n' "$OBSERVED_COMMIT" ;;
        "rev-parse HEAD^{tree}") printf '%s\\n' "$OBSERVED_TREE" ;;
        *) return 97 ;;
      esac
    }
    python3() {
      [ "$*" = 'scripts/release-topology-publisher.py --mode cargo-allow --registry-preflight --receipt target/cargo-allow/shared-registry-preflight.receipt.json' ] || return 98
      [ "${CARGO_REGISTRY_TOKEN+x}" != x ] || return 99
      printf 'strict-preflight\\n'
      return "$PROVIDER_EXIT"
    }
    '''
    scenarios = 0
    with tempfile.TemporaryDirectory(prefix="workflow-token-boundary-") as temporary:
        for name, provider_exit, changed_subject, authorized in (
            ("authorized", "0", "", True),
            ("dispatch", "0", "", False),
            ("missing", "1", "", True),
            ("conflict", "1", "", True),
            ("unavailable", "1", "", True),
            ("wrong-commit", "0", "commit", True),
            ("wrong-tree", "0", "tree", True),
        ):
            environment = {
                "PATH": "", "PROVIDER_EXIT": provider_exit,
                "RELEASE_COMMIT": "a" * 40, "RELEASE_TREE": "b" * 40,
                "OBSERVED_COMMIT": "c" * 40 if changed_subject == "commit" else "a" * 40,
                "OBSERVED_TREE": "c" * 40 if changed_subject == "tree" else "b" * 40,
            }
            if os.name == "nt" and "SYSTEMROOT" in os.environ:
                environment["SYSTEMROOT"] = os.environ["SYSTEMROOT"]
            selected_secret = TokenBoundaryEnvironment(allow_token=name == "authorized")
            result = subprocess.run(
                [bash, "--noprofile", "--norc", "-c", commands + preflight],
                cwd=temporary, env=environment, capture_output=True, text=True, timeout=10,
            )
            assert (result.returncode == 0) == (name in {"authorized", "dispatch"}), result.stdout + result.stderr
            context = {
                "job.status": "success" if result.returncode == 0 else "failure",
                "steps.shared_registry_preflight.outcome": "success" if result.returncode == 0 else "failure",
                "github.event_name": "push" if authorized else "workflow_dispatch",
                "needs.authorize.outputs.valid": "true" if authorized else "false",
                "needs.authorize.outputs.recovery": "false",
                "inputs.publish_recovery": False,
            }
            token, should_require = workflow_step_token(workflow, token_name, context, selected_secret)
            assert should_require == (result.returncode == 0 and authorized)
            if should_require:
                environment[TOKEN_KEY] = token
                required = subprocess.run(
                    [bash, "--noprofile", "--norc", "-c", require],
                    cwd=temporary, env=environment, capture_output=True, text=True, timeout=10,
                )
                assert required.returncode == 0, required.stdout + required.stderr
            assert selected_secret.reads == int(name == "authorized")
            publish_secret = TokenBoundaryEnvironment(allow_token=name == "authorized")
            token, should_publish = workflow_step_token(workflow, publish_name, context, publish_secret)
            assert should_publish == (result.returncode == 0)
            assert publish_secret.reads == int(name == "authorized")
            assert token == ("fixture-publication-token" if name == "authorized" else "")
            scenarios += 1
    print(f"release workflow pre-token boundary: {scenarios} scenarios passed")


def exercise_workflow_dispatch(workflow: str | None = None) -> None:
    """Execute rehearsal/publication branches with no credential or real publisher."""
    if workflow is None:
        workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    bash = shutil.which("bash")
    python = shutil.which("python3")
    if bash is None or python is None:
        raise AssertionError("workflow contract requires bash and python3")
    authorize = workflow_run_step(workflow, "Validate release authorization before token access")
    publish = workflow_run_step(workflow, "Publish cargo-allow topology rows in dependency order")
    if re.search(r"\$\{\{", authorize + publish):
        raise AssertionError("workflow contract has an unbound expression")

    scenarios = 0
    with tempfile.TemporaryDirectory(prefix="release-workflow-dispatch-") as temporary:
        root = Path(temporary)
        # Call absolute tool paths through functions: an executable shebang
        # cannot represent a Bash installation path containing spaces.
        tool_paths = {"python3": python, "mkdir": shutil.which("mkdir"), "jq": shutil.which("jq")}
        if not all(tool_paths.values()):
            raise AssertionError("workflow contract requires mkdir and jq")
        commands = "\n".join(
            f"{name}() {{ {shlex.quote(Path(path).as_posix())} \"$@\"; }}"
            for name, path in tool_paths.items() if path is not None
        )
        commands += '\ngit() {\ncase "$*" in\n'
        commands += '  "rev-parse HEAD^{commit}") printf "%s\\n" "$OBSERVED_COMMIT" ;;\n'
        commands += '  "rev-parse HEAD^{tree}") printf "%s\\n" "$OBSERVED_TREE" ;;\n'
        commands += '  *) return 97 ;;\nesac\n}\n'

        def invoke(script: str, name: str, *, runner: str = bash, **overrides: str) -> tuple[subprocess.CompletedProcess[str], Path]:
            directory = root / name
            directory.mkdir()
            scripts = directory / "scripts"
            scripts.mkdir()
            (scripts / "release-topology-publisher.py").write_text(
                "import json, os, pathlib, sys\n"
                "assert not os.environ.get('CARGO_REGISTRY_TOKEN')\n"
                "path = pathlib.Path('publisher-calls.jsonl')\n"
                "with path.open('a', encoding='utf-8') as stream:\n"
                "    stream.write(json.dumps(sys.argv[1:]) + '\\n')\n",
                encoding="utf-8",
            )
            env = {
                "PATH": "",
                "EVENT": "workflow_dispatch", "GITHUB_RUN_ID": "4423",
                "TAG": "",
                "VERSION": "0.2.0",
                "COMMIT": "a" * 40,
                "TREE": "b" * 40,
                "RECOVERY": "false",
                "DRY_RUN": "true",
                "RELEASE_VERSION": "0.2.0",
                "RELEASE_COMMIT": "a" * 40,
                "RELEASE_TREE": "b" * 40,
                "OBSERVED_COMMIT": "a" * 40,
                "OBSERVED_TREE": "b" * 40,
                "GATE_AUTHORIZATION_DIGEST": "",
                "RECOVERY_AUTHORIZATION": "",
                "RECOVERY_RECEIPT": "incident-receipt.json",
                "GITHUB_OUTPUT": (directory / "outputs").as_posix(),
            }
            if os.name == "nt" and "SYSTEMROOT" in os.environ:
                env["SYSTEMROOT"] = os.environ["SYSTEMROOT"]
            env.update(overrides)
            completed = subprocess.run(
                [runner, "--noprofile", "--norc", "-c", commands + script],
                cwd=directory, env=env, text=True, capture_output=True, timeout=10,
            )
            return completed, directory

        for recovery in ("false", "true"):
            result, directory = invoke(authorize, f"identity-{recovery}", RECOVERY=recovery)
            assert result.returncode == 0, result.stdout + result.stderr
            identity = json.loads((directory / "target/cargo-allow/release-operation-identity.json").read_text())
            assert identity["commit"] == "a" * 40 and identity["tree"] == "b" * 40
            assert identity["version"] == "0.2.0" and identity["authorization_digest"] == ""
            assert identity["workflow_run_id"] == 4423 and identity["tag"] == ""
            assert identity["recovery"] is (recovery == "true")
            outputs = dict(line.split("=", 1) for line in (directory / "outputs").read_text().splitlines())
            assert outputs["valid"] == "false" and outputs["authorization_digest"] == ""
            assert outputs["rehearsal"] == ("false" if recovery == "true" else "true")
            assert outputs["recovery"] == recovery
            assert not (directory / "publisher-calls.jsonl").exists()
            scenarios += 1

        result, directory = invoke(publish, "dry-run")
        assert result.returncode == 0, result.stdout + result.stderr
        calls = [json.loads(line) for line in (directory / "publisher-calls.jsonl").read_text().splitlines()]
        assert calls == [["--mode", "cargo-allow", "--receipt", "target/cargo-allow/topology-publish.receipt.json"]]
        scenarios += 1

        for name, overrides in (
            ("clean-without-authority", {"DRY_RUN": "false"}),
            ("recovery-without-authority", {"DRY_RUN": "false", "RECOVERY": "true", "GATE_AUTHORIZATION_DIGEST": CANONICAL}),
            ("missing-version", {"RELEASE_VERSION": ""}),
            ("recovery-wrong-commit", {"DRY_RUN": "false", "RECOVERY": "true", "RECOVERY_AUTHORIZATION": "incident:4423", "OBSERVED_COMMIT": "c" * 40}),
            ("recovery-wrong-tree", {"DRY_RUN": "false", "RECOVERY": "true", "RECOVERY_AUTHORIZATION": "incident:4423", "OBSERVED_TREE": "c" * 40}),
        ):
            result, directory = invoke(publish, name, **overrides)
            assert result.returncode != 0, f"{name} unexpectedly succeeded"
            assert not (directory / "publisher-calls.jsonl").exists(), f"{name} reached publisher"
            scenarios += 1

        publishing_cases = [("clean", "false", bash), ("recovery", "true", bash)]
        if os.name == "posix":
            # Native Windows exercises its real Git Bash path above; POSIX
            # can also exercise a spaced interpreter path through a symlink.
            spaced = root / "Program Files" / "bash"
            spaced.parent.mkdir()
            spaced.symlink_to(bash)
            publishing_cases.append(("spaced-bash-recovery", "true", str(spaced)))
        for name, recovery, runner in publishing_cases:
            result, directory = invoke(
                publish, f"authorized-{name}", runner=runner, DRY_RUN="false", RECOVERY=recovery,
                GATE_AUTHORIZATION_DIGEST=CANONICAL, RECOVERY_AUTHORIZATION="incident:4423",
            )
            assert result.returncode == 0, result.stdout + result.stderr
            calls = [json.loads(line) for line in (directory / "publisher-calls.jsonl").read_text().splitlines()]
            expected = ["--mode", "cargo-allow", "--publish", "--authorization", "incident:4423" if recovery == "true" else CANONICAL,
                        "--receipt", "target/cargo-allow/topology-publish.receipt.json"]
            if recovery == "true":
                expected += ["--recovery-receipt", "incident-receipt.json"]
            assert calls == [expected]
            scenarios += 1
    print(f"release workflow dispatch contract: {scenarios} scenarios passed")


def exercise_authorization_source() -> None:
    """Exercise the tag consumer with local observations and no provider or credentials."""
    workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    script = workflow_run_step(workflow, "Validate release authorization before token access")
    assert "${{" not in script
    bash = shutil.which("bash")
    assert bash, "release authorization controls require bash"
    commands = ""
    for name in ("cat", "jq", "mkdir", "sed", "tr"):
        tool = shutil.which(name)
        assert tool, f"release authorization controls require {name}"
        commands += f'{name}() {{ {shlex.quote(tool)} "$@"; }}\n'
    commands += r"""
date() { printf '115\n'; }
git() {
  case "$*" in
    "fetch origin refs/tags/v0.2.0:refs/tags/v0.2.0") ;;
    "rev-parse refs/tags/v0.2.0^{commit}") printf '%s\n' "$COMMIT" ;;
    "rev-parse refs/tags/v0.2.0^{tree}") printf '%s\n' "$TREE" ;;
    "rev-parse refs/tags/v0.2.0^{tag}") printf '%s\n' annotated ;;
    "cat-file -p annotated") printf '%s\n' "$MESSAGE" ;;
    *) return 97 ;;
  esac
}
gh() {
  case "$*" in
    "api repos/fixture/repository/actions/runs/123") printf '%s\n' "$RUN_OBSERVATION" ;;
    "run download 123 --name release-authorization --dir target/cargo-allow/authorization --repo fixture/repository")
      for file in authorization.json expected-context.json freeze.receipt.json; do
        printf '{}\n' > "target/cargo-allow/authorization/$file"
      done ;;
    *) return 97 ;;
  esac
}
cargo() {
  [[ "$*" == "run -p cargo-allow --locked --quiet -- release-authorization --document "* ]] || return 97
  [[ "$*" == *" --expected-authorization-digest $DIGEST --observed-at-unix-seconds 115 "* ]] || return 98
  printf '{"result":"complete","authorization_digest":"%s"}\n' "$COMPILED" > target/cargo-allow/authorization.compiled.receipt.json
}
"""
    producer = {
        "id": 123, "repository": {"id": 42}, "head_repository": {"id": 42},
        "event": "workflow_dispatch", "head_sha": "a" * 40,
        "status": "completed", "conclusion": "success",
    }
    reference = "authorization-run-id: 123"
    binding = "authorization-digest: sha256:" + DIGEST.upper()
    annotation = f"cargo-allow 0.2.0\n\n{reference}\n{binding}"
    scenarios = [
        ("consistent-bundle", annotation, {}, CANONICAL),
        ("dispatch-only", "", {}, CANONICAL),
        ("comment-bundle", annotation, {"event":"issue_comment"}, CANONICAL),
        ("no-digest", reference, {}, CANONICAL),
        ("no-run", binding, {}, CANONICAL),
        ("malformed-run", annotation.replace("123", "123x"), {}, CANONICAL),
        ("multiple-runs", annotation + "\n" + reference, {}, CANONICAL),
        ("multiple-digests", annotation + "\n" + binding, {}, CANONICAL),
        ("wrong-digest", annotation, {}, "sha256:" + "b" * 64),
    ]
    for name, change in (
        ("different-run", {"id": 124}), ("fork", {"head_repository": {"id": 1}}),
        ("wrong-repo", {"repository": {"id": 1}}), ("pr", {"event": "pull_request"}),
        ("stale", {"head_sha": "c" * 40}), ("failed", {"conclusion": "failure"}),
        ("unfinished", {"status": "in_progress"}),
    ):
        scenarios.append((name, annotation, change, CANONICAL))
    with tempfile.TemporaryDirectory(prefix="authorization-consumer-") as temporary:
        for name, message, change, compiled in scenarios:
            directory = Path(temporary) / name
            directory.mkdir()
            output = directory / "output"
            result = subprocess.run(
                [bash, "--noprofile", "--norc", "-c", commands + script],
                cwd=directory, text=True, capture_output=True, timeout=10,
                env={
                    "PATH": "", "GITHUB_REPOSITORY": "fixture/repository", "GITHUB_REPOSITORY_ID": "42",
                    "GITHUB_OUTPUT": output.as_posix(), "GITHUB_RUN_ID": "77", "RECOVERY": "false",
                    "EVENT": "workflow_dispatch" if name == "dispatch-only" else "push",
                    "VERSION": "0.2.0", "TAG": "v0.2.0", "COMMIT": "a" * 40, "TREE": "b" * 40,
                    "DIGEST": CANONICAL, "COMPILED": compiled, "MESSAGE": message,
                    "RUN_OBSERVATION": json.dumps(producer | change),
                },
            )
            receipt = directory / "target/cargo-allow/authorization.compiled.receipt.json"
            if name == "dispatch-only":
                assert result.returncode == 0, result
                assert "rehearsal=true" in output.read_text().splitlines()
                assert "valid=false" in output.read_text().splitlines()
                assert not receipt.exists()
                continue
            assert result.returncode != 0 and not output.exists(), (name, result)
            if name in {"consistent-bundle", "comment-bundle"}:
                assert "independent authority and durable one-use selection" in result.stdout, result
                assert json.loads(receipt.read_text())["authorization_digest"] == CANONICAL
            elif name == "wrong-digest":
                assert "compiled authorization digest mismatch" in result.stdout, result
            else:
                assert not (directory / "target/cargo-allow/authorization/authorization.json").exists(), name
    print(f"release workflow authorization source: {len(scenarios)} scenarios passed")


def exercise_workflow_receipts() -> None:
    """Opaque ref names stay data. Decode the actual workflow's JSON, including typed fields."""
    workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    for checkout in workflow.split("      - uses: actions/checkout@")[1:]:
        assert "persist-credentials: false" in checkout.split("\n      - ", 1)[0]
    bash = shutil.which("bash")
    assert bash
    commands = ""
    for tool in ("jq", "mkdir"):
        path = shutil.which(tool)
        assert path, f"missing {tool}"
        commands += f'{tool}() {{ {shlex.quote(Path(path).as_posix())} "$@"; }}\n'
    for event, recovery in (("workflow_dispatch", False), ("workflow_dispatch", True), ("push", False)):
        tag = "" if event == "workflow_dispatch" and not recovery else "v0.2.0"
        ref = tag if event == "push" else 'review/candidate-"A"&$literal'
        ctx = {
            "github.event_name": event, "inputs.publish_recovery": recovery,
            "matrix.os": "windows-latest", "steps.registry_token.outputs.source": "fixture",
            "needs.preflight.outputs.version": "0.2.0", "needs.preflight.outputs.tag": tag,
            "needs.preflight.outputs.commit": "a" * 40, "needs.preflight.outputs.tree": "b" * 40,
            "needs.preflight.outputs.recovery": str(recovery).lower(),
            "needs.preflight.outputs.authorization": "issue:77" if recovery else "",
            "needs.preflight.outputs.recovery_receipt_run_id": "77" if recovery else "",
            "needs.authorize.outputs.authorization_digest": CANONICAL if event == "push" else "",
        }
        for name in ("publish", "install-smoke"):
            step = f"Record {name} receipt"
            script = workflow_run_step(workflow, step)
            assert "${{" not in script
            block = workflow.split(f"      - name: {step}\n", 1)[1].split("        run: |", 1)[0]
            env = {
                "PATH": "", "GITHUB_EVENT_NAME": event, "GITHUB_REF_NAME": ref,
                "GITHUB_SHA": "c" * 40, "GITHUB_RUN_ID": "991",
            }
            if os.name == "nt" and "SYSTEMROOT" in os.environ:
                env["SYSTEMROOT"] = os.environ["SYSTEMROOT"]
            if name == "install-smoke":
                env["RELEASE_VERSION"] = "0.2.0"
            for key, expr in re.findall(r"^          (\w+): \$\{\{ (.+) \}\}$", block, re.MULTILINE):
                val = workflow_expression(expr, ctx, {})
                env[key] = str(val).lower() if isinstance(val, bool) else val
            with tempfile.TemporaryDirectory(prefix="release-receipt-") as tmp:
                result = subprocess.run(
                    [bash, "--noprofile", "--norc", "-c", commands + script],
                    cwd=tmp, env=env, text=True, capture_output=True, timeout=10,
                )
                assert result.returncode == 0, result
                path = Path(tmp) / f"target/cargo-allow/release-{name}.receipt.json"
                receipt = json.loads(path.read_text(encoding="utf-8"))
                expected = {
                    "event": event, "ref": ref, "sha": "c" * 40,
                    "version": "0.2.0", "workflow_run_id": 991,
                }
                if name == "publish":
                    expected.update(
                        tag=tag, candidate_commit="a" * 40, candidate_tree="b" * 40,
                        authorization="issue:77" if recovery else "",
                        authorization_digest=CANONICAL if event == "push" else "",
                        recovery_receipt_run_id="77" if recovery else "", auth="fixture",
                        recovery=recovery, dry_run=event == "workflow_dispatch" and not recovery,
                    )
                    assert type(receipt["recovery"]) is bool and type(receipt["dry_run"]) is bool
                else:
                    expected["os"] = "windows-latest"
                assert receipt == expected, (receipt, expected)
    print("workflow JSON receipts: 6 scenarios passed")


def exercise_binary_tree_lookup() -> None:
    """A failed tree lookup must stop the job before any consumer is called."""
    workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    runner = shutil.which("bash")
    assert runner
    for name in (
        "Package tagged Linux executable archive",
        "Verify tagged Linux executable archive",
        "Verify tagged Linux executable attestation",
    ):
        script = workflow_run_step(workflow, name)
        commands = r"""
git() {
    [[ "$*" == "rev-parse ${GITHUB_SHA}^{tree}" ]] || return 99
    if [[ "$LOOKUP" == fail ]]; then return 17; fi
    printf '%s\n' "$EXPECTED_TREE"
}
bash() { echo "consumed ${RELEASE_TREE}"; }
gh()   { :; }
jq()   { :; }
"""
        for lookup in ("pass", "fail"):
            result = subprocess.run(
                [runner, "--noprofile", "--norc", "-c", commands + script],
                capture_output=True, text=True, check=False,
                env={
                    "PATH": "", "LOOKUP": lookup, "EXPECTED_TREE": "b" * 40,
                    "GITHUB_REPOSITORY": "fixture/repository", "GITHUB_SHA": "a" * 40,
                    "RELEASE_VERSION": "0.2.0", "OUTPUT_DIR": "assets",
                    "GITHUB_REF": "refs/tags/v0.2.0", "ATTESTATION_BUNDLE": "bundle",
                    "GITHUB_SERVER_URL": "https://github.com",
                    "GITHUB_RUN_ID": "42", "GITHUB_RUN_ATTEMPT": "1",
                },
            )
            if lookup == "pass":
                assert result.returncode == 0 and result.stdout.strip(), (name, result)
                assert set(result.stdout.splitlines()) == {"consumed " + "b" * 40}, result
            else:
                assert result.returncode == 17 and not result.stdout, (name, result)
    print("release binary tree lookup: 6 scenarios passed")


def exercise_signed_artifacts() -> None:
    """Run the exact post-signing guards with controlled GitHub CLI readbacks."""
    workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    runner = shutil.which("bash")
    assert runner and shutil.which("jq"), "release provenance fixtures need Bash and jq"
    run = "https://github.com/fixture/repository/actions/runs/42/attempts/3"

    def proof(certificate=run, statement=run):
        return json.dumps([{"verificationResult": {
            "signature": {"certificate": {"runInvocationURI": certificate}},
            "statement": {"predicate": {"runDetails": {"metadata": {
                "invocationId": statement,
            }}}},
        }}])

    valid = proof()
    options = {
        "PATH": os.environ["PATH"], "GITHUB_SERVER_URL": "https://github.com",
        "GITHUB_REPOSITORY": "fixture/repository", "GITHUB_SHA": "a" * 40,
        "GITHUB_RUN_ID": "42", "GITHUB_RUN_ATTEMPT": "3", "GITHUB_REF": "refs/tags/v0.2.0",
        "RELEASE_VERSION": "0.2.0", "OUTPUT_DIR": "assets",
        "ATTESTATION_BUNDLE": "local proof.json", "LOCAL": valid, "PUBLIC": valid,
    }
    cases = [
        ("current", {}), ("absent", {"ATTESTATION_BUNDLE": ""}),
        ("wrong tag", {"GITHUB_REF": "refs/tags/v0.2.0-rc.1"}),
        ("no output", {"LOCAL": ""}), ("invalid JSON", {"PUBLIC": "{"}),
        ("no match", {"PUBLIC": "[]"}), ("multiple documents", {"PUBLIC": valid + valid}),
        ("old local certificate", {"LOCAL": proof(certificate=run[:-1] + "2")}),
        ("old public statement", {"PUBLIC": proof(statement=run.replace("/42/", "/41/"))}),
        ("split evidence", {"PUBLIC": json.dumps([
            *json.loads(proof(certificate="elsewhere")), *json.loads(proof(statement="elsewhere")),
        ])}),
        ("local failure after output", {"FAIL": "local"}),
        ("public failure after output", {"FAIL": "public"}),
    ]
    stubs = r"""
git() { printf '%040d\n' 1; }
bash() { [[ "$ATTESTATION_VERIFIED" == true ]] && echo installed; }
gh() {
    local expected=(attestation verify "$ARTIFACT" --repo fixture/repository
        --signer-workflow fixture/repository/.github/workflows/release.yml@refs/tags/v0.2.0
        --source-digest "$GITHUB_SHA" --source-ref refs/tags/v0.2.0
        --deny-self-hosted-runners --format json)
    local arg
    for arg in "${expected[@]}"; do
        [[ "$1" == "$arg" ]] || return 90
        shift
    done
    if [[ "$#" == 2 && "$1" == --bundle && "$2" == 'local proof.json' ]]; then
        echo local >&2
        printf '%s' "$LOCAL"
        [[ "${FAIL:-}" != local ]]
    elif [[ "$#" == 0 ]]; then
        echo public >&2
        printf '%s' "$PUBLIC"
        [[ "${FAIL:-}" != public ]]
    else
        return 91
    fi
}
"""
    with tempfile.TemporaryDirectory() as tmp:
        target = Path(tmp) / "target/cargo-allow"
        target.mkdir(parents=True)
        manifest = target / "release-manifest-v2.json"
        manifest.write_bytes(b"{}")
        (target / "release-manifest-v2.sha256").write_text(
            hashlib.sha256(b"{}").hexdigest() + "  " + manifest.name + "\n", encoding="ascii"
        )
        for step, artifact, producer in (
            ("Verify tagged Linux executable attestation",
             "assets/cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz", "archive_attestation"),
            ("Verify manifest checksum after attestation", manifest.name, "manifest_attestation"),
        ):
            section = workflow.split(f"      - name: {step}\n", 1)[1].split("\n      - ", 1)[0]
            assert f"ATTESTATION_BUNDLE: ${{{{ steps.{producer}.outputs.bundle-path }}}}" in section
            script = workflow_run_step(workflow, step)
            for name, changes in cases:
                result = subprocess.run(
                    [runner, "--noprofile", "--norc", "-c", stubs + script],
                    cwd=tmp, env={**options, **changes, "ARTIFACT": artifact},
                    capture_output=True, text=True, check=False,
                )
                assert (result.returncode == 0) == (name == "current"), (step, name, result)
                if name == "current":
                    assert result.stderr.splitlines() == ["local", "public"], result
                assert ("installed" in result.stdout) == (
                    name == "current" and producer == "archive_attestation"
                ), (step, name, result)
    print(f"release provenance: {len(cases) * 2} scenarios passed")


def exercise_publication_handoff() -> None:
    """Execute the downloaded-receipt → package → manifest workflow handoff.

    Cargo packaging, Git identities and registry observations are local
    instruments. The actual publisher, workflow blocks and the typed
    `cargo-allow release-manifest` authority (#2497) run unchanged; an
    unexpected provider or process call fails the fixture. The harness
    builds the real cargo-allow binary once and the `cargo` stub executes
    it directly so the manifest step exercises the true typed producer
    and validator instead of a fixture projection.
    """
    workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
    names = (
        "Verify publish receipt agrees with the publish outputs",
        "Package crates for manifest checksums",
        "Generate release manifest",
    )
    verify_step = "Require the typed Complete manifest before attestation"
    scripts = {name: workflow_run_step(workflow, name) for name in (*names, verify_step)}
    bash = shutil.which("bash")
    python = shutil.which("python3")
    cargo = shutil.which("cargo")
    utilities = {name: shutil.which(name) for name in
                 ("dirname", "mkdir", "date", "sha256sum", "awk", "basename", "cat")}
    if bash is None or python is None or cargo is None or not all(utilities.values()):
        raise AssertionError(
            "manifest handoff requires Bash, Python, Cargo and release-shell utilities"
        )
    # The manifest step is semantically owned by the typed Rust command
    # (#2497). Build it once against the real workspace; the stub below
    # refuses any other cargo invocation so no hidden Cargo operation runs.
    build = subprocess.run(
        [cargo, "build", "--manifest-path", str(ROOT / "Cargo.toml"),
         "-p", "cargo-allow", "--locked", "--quiet"],
        text=True, capture_output=True, timeout=1200,
    )
    if build.returncode != 0:
        raise AssertionError("typed manifest authority failed to build: " + build.stderr)
    harness_binary = Path(os.environ.get("CARGO_TARGET_DIR") or ROOT / "target") / "debug" / (
        "cargo-allow.exe" if os.name == "nt" else "cargo-allow"
    )
    if not harness_binary.is_file():
        raise AssertionError("built cargo-allow binary is missing: " + str(harness_binary))
    commands = "\n".join(
        f'{name}() {{ {shlex.quote(Path(path).as_posix())} "$@"; }}'
        for name, path in utilities.items() if path is not None
    )
    commands += f'\npython3() {{ {shlex.quote(Path(python).as_posix())} scripts/workflow-python.py "$@"; }}\n'
    commands += 'bash() { ( source "$@" ); }\n'
    commands += 'cargo() {\n'
    commands += '  if [ "${1:-}" != "run" ]; then\n'
    commands += '    printf "unexpected cargo invocation: %s\\n" "$*" >&2\n'
    commands += '    return 97\n'
    commands += '  fi\n'
    commands += '  shift\n'
    commands += '  while [ "${1:-}" != "--" ]; do\n'
    commands += '    case "${1:-}" in\n'
    commands += '      -p|--package|--manifest-path) shift 2 ;;\n'
    commands += '      --locked|--quiet) shift ;;\n'
    commands += '      *) printf "unexpected cargo run flag: %s\\n" "${1:-}" >&2; return 97 ;;\n'
    commands += '    esac\n'
    commands += '  done\n'
    commands += '  shift\n'
    commands += f'  {shlex.quote(harness_binary.resolve().as_posix())} "$@"\n'
    commands += '}\n'
    commands += 'git() {\n'
    commands += '  if [ "$*" = "rev-parse $GITHUB_SHA^{tree}" ]; then printf "%s\\n" "$FIXTURE_TREE";\n'
    commands += '  else printf "unexpected Git operation\\n" >&2; return 97; fi\n}\n'
    commit, tree = "a" * 40, "b" * 40
    authorization = "sha256:" + "c" * 64
    topology_path = ROOT / "policy/product-package-topology-v2.toml"
    topology, selected_rows = PUBLISHER.load_rows(topology_path, "cargo-allow")
    package_rows = [row for row in selected_rows if row["product_family"] == "cargo-allow"]
    package_bytes = {
        row["cargo_package_name"]: fixture_archive(row, selected_rows)
        for row in selected_rows
    }
    digest = lambda data: "sha256:" + hashlib.sha256(data).hexdigest()
    published = {
        "schema_id": "cargo-allow.topology-publish-receipt.v1",
        "schema_version": 1,
        "mode": "cargo-allow",
        "publish": True,
        "authorization": authorization,
        "topology_id": topology["topology_id"],
        "topology_sha256": hashlib.sha256(topology_path.read_bytes()).hexdigest(),
        "cargo_lock_sha256": hashlib.sha256((ROOT / "Cargo.lock").read_bytes()).hexdigest(),
        "commit": commit,
        "tree": tree,
        "complete": True,
        "incident_state": "none",
        "first_irreversible_row": package_rows[0]["release_order"],
        "rows": [
            {
                "logical_id": row["logical_id"],
                "name": row["cargo_package_name"],
                "version": row["package_version"],
                "family": "cargo-allow",
                "release_order": row["release_order"],
                "crate": f"target/package/{row['cargo_package_name']}-{row['package_version']}.crate",
                "local_checksum": digest(package_bytes[row["cargo_package_name"]]),
                "registry_checksum": digest(package_bytes[row["cargo_package_name"]]),
                "state": "published_verified",
            }
            for row in package_rows
        ],
    }
    shim = textwrap.dedent("""
        import hashlib, importlib.util, json, os, pathlib, subprocess, sys
        assert not os.environ.get("CARGO_REGISTRY_TOKEN")
        def record(value):
            with pathlib.Path("instrument-calls.jsonl").open("a", encoding="utf-8") as out:
                out.write(json.dumps(value) + "\\n")
        def forbidden(*args, **kwargs):
            raise AssertionError("unexpected external operation")
        command = sys.argv[1:]
        if command[0] == "scripts/release-topology-publisher.py":
            spec = importlib.util.spec_from_file_location("publisher", command[0])
            publisher = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(publisher)
            _, rows = publisher.load_rows(publisher.DEFAULT_TOPOLOGY, "cargo-allow")
            publisher.git_identity = lambda kind: os.environ["FIXTURE_" + kind.upper()]
            publisher.cargo_packages = lambda: {
                row["cargo_package_name"]: {"name": row["cargo_package_name"],
                    "version": row["package_version"], "dependencies": []} for row in rows
            }
            def package(selected, packages):
                record(["package", sorted(selected)])
                if os.environ.get("FAIL_PACKAGE") == "true":
                    raise SystemExit("fixture packaging failed")
                directory = publisher.package_target_dir() / "package"
                directory.mkdir(parents=True, exist_ok=True)
                for name in selected:
                    data = (pathlib.Path("fixture-packages") / name).read_bytes()
                    if name == os.environ.get("CORRUPT_PACKAGE"):
                        data += b"changed"
                    (directory / (name + "-" + packages[name]["version"] + ".crate")).write_bytes(data)
            publisher.package_workspace = package
            publisher.run = forbidden
            publisher.crate_api = forbidden
            publisher.registry_checksum = forbidden
            publisher.urlopen = forbidden
            if os.environ.get("PUBLISH_EXISTING") == "true":
                # Exercise the real publisher with read-only registry instruments.
                # Any attempted Cargo upload still reaches forbidden().
                os.environ["CARGO_REGISTRY_TOKEN"] = "fixture-token"
                by_name = {row["cargo_package_name"]: row for row in rows}
                def existing_checksum(name, version):
                    record(["registry", name, version])
                    row = by_name[name]
                    assert version == row["package_version"]
                    if row["product_family"] == "shared":
                        return row["expected_registry_checksum"].removeprefix("sha256:")
                    return hashlib.sha256((pathlib.Path("fixture-packages") / name).read_bytes()).hexdigest()
                publisher.registry_checksum = existing_checksum
            sys.argv = command
            raise SystemExit(publisher.main())
        if command[0] == "-c":
            sys.argv = [command[0], *command[2:]]
            exec(compile(command[1], "checked-in workflow expression", "exec"))
        else:
            raise AssertionError("unexpected Python entrypoint: " + repr(command))
        """)
    scenarios = 0
    with tempfile.TemporaryDirectory(prefix="release-manifest-handoff-") as temporary:
        root = Path(temporary)

        def fixture(name: str) -> tuple[Path, Path, dict[str, str]]:
            directory = root / name
            (directory / "scripts").mkdir(parents=True)
            (directory / "policy").mkdir()
            shutil.copy2(ROOT / "scripts/release-topology-publisher.py", directory / "scripts")
            shutil.copy2(topology_path, directory / "policy")
            shutil.copy2(ROOT / "Cargo.lock", directory)
            (directory / "fixture-packages").mkdir()
            for package_name, content in package_bytes.items():
                (directory / "fixture-packages" / package_name).write_bytes(content)
            (directory / "scripts/workflow-python.py").write_text(shim, encoding="utf-8")
            evidence = directory / "target/cargo-allow"
            evidence.mkdir(parents=True)
            receipt = evidence / "topology-publish.receipt.json"
            receipt.write_text(json.dumps(published, indent=2) + "\n", encoding="utf-8")
            (evidence / "release-publish.receipt.json").write_text(json.dumps({
                "version": "0.2.0", "authorization_digest": authorization,
            }), encoding="utf-8")
            assets = evidence / "release-assets"
            assets.mkdir()
            binary = {
                "schema_version": 1, "version": "0.2.0", "tag": "v0.2.0",
                "commit": commit, "tree": tree,
                "target_triple": "x86_64-unknown-linux-gnu",
                "archive_name": "cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz",
                "archive_format": "tar.gz", "executable_name": "cargo-allow",
                "archive_sha256": "sha256:" + "d" * 64,
                "executable_sha256": "sha256:" + "e" * 64,
            }
            for filename, schema in (
                ("release-binary.receipt.json", "cargo-allow.release-binary-package.v1"),
                ("release-binary-install.receipt.json", "cargo-allow.release-binary-install.v1"),
            ):
                (assets / filename).write_text(json.dumps({
                    **binary, "schema_id": schema, "attestation_verified": True,
                }), encoding="utf-8")
            context = {
                "needs.publish.outputs.version": "0.2.0",
                "needs.publish.outputs.authorization_digest": authorization,
                "needs.publish.outputs.auth_source": "crates_io_api_token",
                "github.repository": "EffortlessMetrics/cargo-allow",
                "github.ref_name": "v0.2.0", "github.sha": commit, "github.run_id": "4427",
                "steps.publication_receipt.outputs.topology_sha256": "",
            }
            return directory, receipt, context

        def invoke(directory: Path, context: dict[str, str], name: str, **overrides: str) -> subprocess.CompletedProcess[str]:
            env = {
                "PATH": "", "FIXTURE_COMMIT": commit, "FIXTURE_TREE": tree,
                "RELEASE_VERSION": "0.2.0", "GITHUB_SHA": commit,
                "GITHUB_OUTPUT": (directory / "outputs").as_posix(),
            }
            if os.name == "nt" and "SYSTEMROOT" in os.environ:
                env["SYSTEMROOT"] = os.environ["SYSTEMROOT"]
            step = workflow.split(f"      - name: {name}\n", 1)[1].split("\n      - ", 1)[0]
            if "        env:\n" in step:
                for line in step.split("        env:\n", 1)[1].splitlines():
                    if not line.startswith("          "):
                        break
                    if line.lstrip().startswith("#"):
                        continue
                    key, value = line.strip().split(": ", 1)
                    match = re.fullmatch(r"\$\{\{ (.*?) \}\}", value)
                    env[key] = context[match[1]] if match else value.strip('"')
            env.update(overrides)
            return subprocess.run(
                [bash, "--noprofile", "--norc", "-c", commands + scripts[name]],
                cwd=directory, env=env, text=True, capture_output=True, timeout=30,
            )

        def bind(directory: Path, context: dict[str, str]) -> None:
            result = invoke(directory, context, names[0])
            assert result.returncode == 0, result.stdout + result.stderr
            outputs = directory / "outputs"
            if outputs.exists():
                values = dict(line.split("=", 1) for line in outputs.read_text().splitlines())
                context["steps.publication_receipt.outputs.topology_sha256"] = values["topology_sha256"]

        def fail_at(directory: Path, context: dict[str, str], name: str, expected: str, **overrides: str) -> None:
            result = invoke(directory, context, name, **overrides)
            diagnostic = result.stdout + result.stderr
            assert result.returncode != 0, f"{expected}: unexpectedly succeeded"
            assert expected in diagnostic, diagnostic
            assert not (directory / "target/cargo-allow/release-manifest-v2.json").exists()

        directory, receipt, context = fixture("published")
        original = receipt.read_bytes()
        bind(directory, context)
        result = invoke(directory, context, names[1])
        assert result.returncode == 0, result.stdout + result.stderr
        assert receipt.read_bytes() == original, "package step overwrote downloaded publication receipt"
        assert context["steps.publication_receipt.outputs.topology_sha256"] == digest(original)
        packaged = json.loads((directory / "target/cargo-allow/topology-repackage.receipt.json").read_text())
        assert packaged["publish"] is False and packaged["authorization"] == ""
        assert all(row["state"] == "packaged" for row in packaged["rows"])
        result = invoke(directory, context, names[2])
        assert result.returncode == 0, result.stdout + result.stderr
        manifest = json.loads((directory / "target/cargo-allow/release-manifest-v2.json").read_text())
        assert receipt.read_bytes() == original
        assert manifest["authorization_reference"] == "workflow/4427/crates-io"
        assert "authorization_digest" not in manifest
        result_receipt = json.loads(
            (directory / "target/cargo-allow/release-manifest-v2.result.json").read_text()
        )
        assert result_receipt["schema"] == "cargo-allow.release-manifest-result.v1"
        assert result_receipt["result"] == "complete"
        assert result_receipt["required_result"] == "complete"
        assert result_receipt["manifest_sha256"] == digest(
            (directory / "target/cargo-allow/release-manifest-v2.json").read_bytes()
        )
        assert manifest["payload"]["publication_posture"] == "published"
        assert manifest["payload"]["candidate_digest"] == digest(original)
        assert manifest["payload"]["consumed_evidence"][0]["sha256"] == digest(original)
        assert [row["registry_checksum"] for row in manifest["payload"]["package_rows"]] == [
            row["registry_checksum"] for row in published["rows"]
        ]
        scenarios += 1

        # Use the actual generation output, never a digest recovered from
        # the manifest under test. Exercise the pre-attestation job's argv.
        outputs = dict(line.split("=", 1) for line in (directory / "outputs").read_text().splitlines())
        assert outputs["manifest_sha256"] == result_receipt["manifest_sha256"]
        context["steps.release_manifest.outputs.manifest_sha256"] = outputs["manifest_sha256"]
        result = invoke(directory, context, verify_step)
        assert result.returncode == 0, result.stdout + result.stderr
        verified = receipt.parent / "release-manifest-v2.verified.result.json"
        assert json.loads(verified.read_bytes())["result"] == "complete"
        scenarios += 1

        manifest_path = receipt.parent / "release-manifest-v2.json"
        for path in (manifest_path, receipt, receipt.parent / "release-assets/release-binary.receipt.json",
                     receipt.parent / "release-assets/release-binary-install.receipt.json"):
            saved = path.read_bytes()
            path.write_bytes(saved + b"\n")
            result = invoke(directory, context, verify_step)
            assert result.returncode != 0, f"accepted byte drift in {path}"
            assert json.loads(verified.read_bytes())["result"] == "checksum_conflict"
            if path != manifest_path:
                path.unlink()
                result = invoke(directory, context, verify_step)
                assert result.returncode != 0, f"accepted absent receipt {path}"
                assert json.loads(verified.read_bytes())["result"] == "missing_artifact"
                scenarios += 1
            path.write_bytes(saved)
            scenarios += 1

        # Rebind the outer digest to isolate the evidence checks. A
        # well-shaped false digest, duplicate role, or redirected path
        # must still fail even when the envelope digest itself matches.
        saved = manifest_path.read_bytes()
        for mutation, expected in (("digest", "checksum_conflict"), ("duplicate", "identity_conflict"),
                                   ("redirect", "identity_conflict")):
            changed = json.loads(saved)
            claims = changed["payload"]["consumed_evidence"]
            if mutation == "digest":
                claims[1]["sha256"] = "sha256:" + "0" * 64
            elif mutation == "duplicate":
                claims[1] = claims[0]
            else:
                claims[1]["path"] = "../not-a-workflow-input.json"
            changed["artifact_references"] = [entry["path"] for entry in claims]
            altered = json.dumps(changed).encode()
            manifest_path.write_bytes(altered)
            result = invoke(directory, context, verify_step, EXPECTED_MANIFEST_SHA256=digest(altered))
            assert result.returncode != 0, f"accepted changed evidence: {mutation}"
            assert json.loads(verified.read_bytes())["result"] == expected
            scenarios += 1
        manifest_path.write_bytes(saved)

        # The convenience wrapper must forward the gate's authorization
        # digest to the same typed public-entry command.
        shutil.copy2(ROOT / "scripts/generate-release-manifest.sh", directory / "scripts")
        generate = scripts[names[2]]
        scripts[names[2]] = "bash scripts/generate-release-manifest.sh\n"
        try:
            result = invoke(directory, context, names[2], VERSION="0.2.0", TREE=tree)
            assert result.returncode == 0, result.stdout + result.stderr
            result = invoke(directory, context, names[2], VERSION="0.2.0", TREE=tree,
                            AUTHORIZATION_DIGEST="sha256:" + "0" * 64)
            assert result.returncode != 0 and "authorization differs" in result.stderr
        finally:
            scripts[names[2]] = generate
        scenarios += 2

        # Seed a second handoff with an actual completed publisher receipt.
        # Every immutable row already exists exactly, so no upload marker exists.
        directory, receipt, context = fixture("all-verified-existing")
        package_script = scripts[names[1]]
        scripts[names[1]] = (
            "python3 scripts/release-topology-publisher.py --mode cargo-allow "
            "--publish --authorization " + authorization
            + " --receipt target/cargo-allow/topology-publish.receipt.json\n"
        )
        try:
            result = invoke(directory, context, names[1], PUBLISH_EXISTING="true")
        finally:
            scripts[names[1]] = package_script
        assert result.returncode == 0, result.stdout + result.stderr
        observed = json.loads(receipt.read_text())
        assert observed["publish"] is True and observed["complete"] is True
        assert observed["incident_state"] == "none"
        assert observed["first_irreversible_row"] is None
        assert all(row["state"] == "verified_existing" for row in observed["rows"])
        original = receipt.read_bytes()
        bind(directory, context)
        for name in names[1:]:
            result = invoke(directory, context, name)
            assert result.returncode == 0, result.stdout + result.stderr
        assert receipt.read_bytes() == original
        manifest = json.loads((directory / "target/cargo-allow/release-manifest-v2.json").read_text())
        assert manifest["payload"]["publication_posture"] == "published"
        assert manifest["payload"]["candidate_digest"] == digest(original)
        assert [row["registry_checksum"] for row in manifest["payload"]["package_rows"]] == [
            row["registry_checksum"] for row in observed["rows"]
        ]
        scenarios += 1

        directory, receipt, context = fixture("mixed-existing-and-published")
        value = json.loads(receipt.read_text())
        value["rows"][0]["state"] = "verified_existing"
        value["first_irreversible_row"] = value["rows"][1]["release_order"]
        receipt.write_text(json.dumps(value), encoding="utf-8")
        original = receipt.read_bytes()
        bind(directory, context)
        for name in names[1:]:
            result = invoke(directory, context, name)
            assert result.returncode == 0, result.stdout + result.stderr
        assert receipt.read_bytes() == original
        scenarios += 1

        # Both consumers must reject absent or malformed markers; explicit null
        # is meaningful only when every validated row was already present.
        for name, mutate in (
            ("null-marker-with-upload", lambda value: value.update(first_irreversible_row=None)),
            ("null-marker-mixed", lambda value: (
                value.update(first_irreversible_row=None),
                value["rows"][0].update(state="verified_existing"),
            )),
            ("missing-marker", lambda value: value.pop("first_irreversible_row")),
            ("zero-marker", lambda value: value.update(first_irreversible_row=0)),
            ("negative-marker", lambda value: value.update(first_irreversible_row=-1)),
            ("boolean-marker", lambda value: value.update(first_irreversible_row=True)),
            ("false-marker", lambda value: value.update(first_irreversible_row=False)),
            ("float-marker", lambda value: value.update(first_irreversible_row=1.0)),
            ("string-marker", lambda value: value.update(first_irreversible_row="100")),
            ("existing-missing-marker", lambda value: (
                value.pop("first_irreversible_row"),
                [row.update(state="verified_existing") for row in value["rows"]],
            )),
        ):
            directory, receipt, context = fixture(name)
            value = json.loads(receipt.read_text())
            mutate(value)
            receipt.write_text(json.dumps(value), encoding="utf-8")
            original = receipt.read_bytes()
            bind(directory, context)
            for consumer in names[1:]:
                fail_at(directory, context, consumer, "irreversible-row marker")
                assert receipt.read_bytes() == original
                assert not (directory / "instrument-calls.jsonl").exists()
                scenarios += 1

        directory, receipt, context = fixture("ambient-target")
        original = receipt.read_bytes()
        bind(directory, context)
        ambient_target = directory / "external-target"
        for name in names[1:]:
            result = invoke(directory, context, name, CARGO_TARGET_DIR=str(ambient_target))
            assert result.returncode == 0, result.stdout + result.stderr
        assert receipt.read_bytes() == original
        assert not ambient_target.exists(), "ambient target redirected release archive evidence"
        manifest = json.loads((directory / "target/cargo-allow/release-manifest-v2.json").read_text())
        assert manifest["payload"]["publication_posture"] == "published"
        assert manifest["payload"]["candidate_digest"] == digest(original)
        scenarios += 1

        for name, mutate, expected in (
            ("candidate", lambda value: value.update(publish=False), "publication receipt is not complete published evidence"),
            ("incomplete", lambda value: value.update(complete=False), "publication receipt is not complete published evidence"),
            ("incident", lambda value: value.update(incident_state="partial"), "publication receipt is not complete published evidence"),
            ("checksum-conflict", lambda value: value["rows"][0].update(registry_checksum="sha256:" + "0" * 64), "publication row checksum disagreement"),
            ("missing-row", lambda value: value["rows"].pop(), "publication package set differs"),
        ):
            directory, receipt, context = fixture(name)
            value = json.loads(receipt.read_text())
            mutate(value)
            receipt.write_text(json.dumps(value), encoding="utf-8")
            original = receipt.read_bytes()
            bind(directory, context)
            fail_at(directory, context, names[1], expected)
            assert receipt.read_bytes() == original
            scenarios += 1

        for name, overrides, expected in (
            ("repackaged-mismatch", {"CORRUPT_PACKAGE": package_rows[0]["cargo_package_name"]}, "repackaged bytes differ from publication"),
            ("package-failure", {"FAIL_PACKAGE": "true"}, "fixture packaging failed"),
        ):
            directory, receipt, context = fixture(name)
            original = receipt.read_bytes()
            bind(directory, context)
            fail_at(directory, context, names[1], expected, **overrides)
            assert receipt.read_bytes() == original
            scenarios += 1

        directory, receipt, context = fixture("tampered-before-package")
        bind(directory, context)
        receipt.write_bytes(receipt.read_bytes() + b"\n")
        fail_at(directory, context, names[1], "publication receipt digest differs")
        assert not (directory / "instrument-calls.jsonl").exists()
        scenarios += 1

        directory, receipt, context = fixture("tampered-before-manifest")
        bind(directory, context)
        result = invoke(directory, context, names[1])
        assert result.returncode == 0, result.stdout + result.stderr
        receipt.write_bytes(receipt.read_bytes() + b"\n")
        fail_at(directory, context, names[2], "topology receipt digest differs")
        scenarios += 1

        directory, receipt, context = fixture("candidate-at-public-entry")
        value = json.loads(receipt.read_text())
        value["publish"] = False
        receipt.write_text(json.dumps(value), encoding="utf-8")
        context["steps.publication_receipt.outputs.topology_sha256"] = digest(receipt.read_bytes())
        fail_at(directory, context, names[2], "public release requires published topology evidence")
        scenarios += 1

        directory, receipt, context = fixture("missing-publication")
        context["steps.publication_receipt.outputs.topology_sha256"] = digest(receipt.read_bytes())
        receipt.unlink()
        fail_at(directory, context, names[2], "invalid receipt")
        scenarios += 1

        for name, overrides, expected in (
            ("missing-bound-digest", {"EXPECTED_TOPOLOGY_RECEIPT_SHA256": ""}, "public release requires the downloaded topology receipt digest"),
            ("wrong-authorization", {"AUTHORIZATION_DIGEST": "sha256:" + "f" * 64}, "publication authorization differs"),
            ("missing-authorization", {"AUTHORIZATION_DIGEST": ""}, "publication authorization differs"),
        ):
            directory, receipt, context = fixture(name)
            context["steps.publication_receipt.outputs.topology_sha256"] = digest(receipt.read_bytes())
            fail_at(directory, context, names[2], expected, **overrides)
            scenarios += 1

        directory, receipt, context = fixture("archive-drift")
        bind(directory, context)
        result = invoke(directory, context, names[1])
        assert result.returncode == 0, result.stdout + result.stderr
        (directory / published["rows"][0]["crate"]).write_bytes(b"changed after packaging")
        fail_at(directory, context, names[2], "package archive differs from publication")
        scenarios += 1

        # The selected release identity is manifest law (#3752/#2497): a
        # --version that differs from the receipt rows must refuse the
        # manifest gate before any attestation can run. The publisher never
        # consumes the selected version, so only the typed authority sees it.
        directory, receipt, context = fixture("wrong-selected-identity")
        bind(directory, context)
        result = invoke(directory, context, names[1])
        assert result.returncode == 0, result.stdout + result.stderr
        fail_at(directory, context, names[2], "is not the selected release identity",
                RELEASE_VERSION="0.1.11")
        scenarios += 1

        for name in ("same-output-path", "hard-linked-output"):
            directory, receipt, context = fixture(name)
            original = receipt.read_bytes()
            bind(directory, context)
            package_script = scripts[names[1]]
            if name == "same-output-path":
                scripts[names[1]] = package_script.replace(
                    "--receipt target/cargo-allow/topology-repackage.receipt.json",
                    "--receipt target/cargo-allow/topology-publish.receipt.json",
                )
            else:
                os.link(receipt, directory / "target/cargo-allow/topology-repackage.receipt.json")
            try:
                fail_at(directory, context, names[1], "must not overwrite the publication receipt")
                assert receipt.read_bytes() == original
                assert not (directory / "instrument-calls.jsonl").exists()
            finally:
                scripts[names[1]] = package_script
            scenarios += 1

        # The public-entry posture is pinned by the workflow itself (a typed
        # flag, not an environment string), so a candidate receipt cannot be
        # waved through here; candidate-at-public-entry proves the refusal.

    print(f"release publication handoff contract: {scenarios} scenarios passed")


def main() -> None:
    assert PUBLISHER.receipt_checksum(DIGEST, field="fresh local checksum") == CANONICAL
    assert PUBLISHER.receipt_checksum(CANONICAL, field="published registry checksum") == CANONICAL
    assert PUBLISHER.receipt_checksum(None, field="missing registry checksum") is None

    fresh = row("missing", local=DIGEST, registry=None)
    published = row("published_verified", local=DIGEST, registry=DIGEST)
    recovered = row("recovered_already_published_exact", local=CANONICAL, registry=CANONICAL)
    for receipt_row in (fresh, published, recovered):
        assert receipt_row["local_checksum"] == CANONICAL
        if receipt_row["registry_checksum"] is not None:
            assert receipt_row["registry_checksum"] == CANONICAL

    accepted = PUBLISHER.recovery_rows({"rows": [recovered]})
    assert accepted[("fixture-package", "9.9.9")]["local_checksum"] == CANONICAL
    prior = dict(recovered)
    prior["state"] = "published_verified"
    assert PUBLISHER.recovery_row_is_exact(prior, CANONICAL)

    for registry_checksum in (None, "sha256:" + ("b" * 64)):
        incomplete = dict(prior)
        incomplete["registry_checksum"] = registry_checksum
        assert not PUBLISHER.recovery_row_is_exact(incomplete, CANONICAL)

    for malformed in (
        DIGEST,
        "sha256:" + ("A" * 64),
        "sha256:" + ("a" * 63),
        "sha256:sha256:" + DIGEST,
    ):
        invalid = dict(recovered)
        invalid["local_checksum"] = malformed
        expect_failure(lambda invalid=invalid: PUBLISHER.recovery_rows({"rows": [invalid]}))

    exercise_publisher_token_boundary()
    exercise_invocation_boundary()
    exercise_workflow_token_boundary()
    exercise_workflow_dispatch()
    exercise_authorization_source()
    exercise_workflow_receipts()
    exercise_binary_tree_lookup()
    exercise_signed_artifacts()
    exercise_package_artifact_directory()
    exercise_main_receipt_shapes()
    exercise_shared_registry_preflight()
    exercise_preflight_schema_contract()
    exercise_shared_topology_contract()
    exercise_cargo_allow_checksum_equality()
    source = PUBLISHER_PATH.read_text(encoding="utf-8")
    main_start = source.index("def main()")
    assert source.index("shared_registry_preflight(", main_start) < source.index(
        'run(["cargo", "publish"', main_start
    )

    print("topology publisher checksum contract: passed")


if __name__ == "__main__":
    if sys.argv[1:] == ["--manifest-handoff"]:
        exercise_publication_handoff()
    elif sys.argv[1:] == ["--token-boundary"]:
        exercise_publisher_token_boundary()
        exercise_workflow_token_boundary()
    elif sys.argv[1:]:
        raise SystemExit("supported test modes: --manifest-handoff, --token-boundary")
    else:
        main()
