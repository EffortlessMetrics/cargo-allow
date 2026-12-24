#!/usr/bin/env python3
"""Fail-closed crates.io publisher derived from the V2 package topology.

The script never accepts a package name or version from the workflow. It reads
policy/product-package-topology-v2.toml, validates selected rows against Cargo
metadata, packages each exact crate, compares crates.io's checksum when an exact
version already exists, and publishes only missing rows in dependency order.
"""

from __future__ import annotations

import argparse
import contextlib
from contextvars import ContextVar
import hashlib
import json
import os
from os import name as _PLATFORM_NAME, pathsep as _PATH_SEPARATOR
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
try:
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - supported by Python 3.11+
    try:
        import tomli as tomllib
    except ModuleNotFoundError as error:
        raise SystemExit(
            "release-topology-publisher requires Python 3.11+ or the tomli package"
        ) from error
from typing import Any, NoReturn
from urllib.error import HTTPError, URLError
from urllib.parse import quote
from urllib.request import Request, urlopen

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_TOPOLOGY = ROOT / "policy/product-package-topology-v2.toml"
DEFAULT_RECEIPT = ROOT / "target/cargo-allow/topology-publish.receipt.json"
FAMILY_MODES = {
    "shared": {"shared"},
    "namespace": {"shared", "cargo-intent", "cargo-proof"},
    "cargo-allow": {"shared", "cargo-allow"},
    "all": {"shared", "cargo-intent", "cargo-proof", "cargo-allow"},
}
CHECKSUM_PREFIX = "sha256:"
# Only the writer needs a patch. Never rebuild an immutable dependency for
# the cargo-allow package set, even from a checkout with the same version.
SHARED_VERSIONS = {
    "effortless-repo-protocol": "0.1.0",
    "effortless-repo-snapshot": "0.1.0",
    "effortless-repo-edit": "0.1.1",
}
MAX_SHARED_ARCHIVE_BYTES = 10 * 1024 * 1024


def fail(message: str) -> NoReturn:
    raise SystemExit(f"release-topology-publisher: error: {message}")


def bounded_reference(value: str, field: str) -> str:
    if not value or len(value) > 200 or any(
        character not in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._:/#-"
        for character in value
    ):
        fail(f"{field} must be a bounded reference token")
    return value


class _Invocation:
    """Private selection for owned processes; not publication authority."""

    def __init__(self, args: argparse.Namespace | None) -> None:
        self.root = ROOT.resolve()
        search_path = _PATH_SEPARATOR.join(
            str(path if path.is_absolute() else self.root / path)
            for value in os.environ.get("PATH", "").split(_PATH_SEPARATOR)
            if value
            for path in [Path(value)]
        )
        self.tools = {name: _select_tool(name, search_path) for name in ("git", "cargo")}
        self.mode = args.mode if args is not None else None
        self.metadata_allowed = self.mode is not None
        self.list_only = args.list if args is not None else False
        self.publish = bool(args is not None and args.publish and not args.registry_preflight and not args.package_only)
        self.authorization = ""
        self.package_command: list[str] | None = None
        self.publish_names: set[str] = set()


def _select_tool(name: str, search_path: str) -> str | None:
    """Freeze an executable inside explicit lookup roots, including on Windows."""
    found = shutil.which(name, path=search_path)
    if found is None:
        return None
    selected = Path(found).absolute()
    roots = {Path(value).absolute() for value in search_path.split(_PATH_SEPARATOR) if value}
    if selected.parent not in roots:
        return None
    if _PLATFORM_NAME == "nt" and selected.suffix.lower() not in {".exe", ".com"}:
        return None
    return str(selected)


_INVOCATION: ContextVar[_Invocation | None] = ContextVar("publisher_invocation", default=None)


@contextlib.contextmanager
def _invocation_scope(args: argparse.Namespace | None = None):
    current = _INVOCATION.get()
    token = _INVOCATION.set(_Invocation(args)) if args is not None or current is None else None
    try:
        yield _INVOCATION.get()
    finally:
        if token is not None:
            _INVOCATION.reset(token)


def _checked_invocation(command: list[str]) -> tuple[str, bool]:
    context = _INVOCATION.get()
    if context is None or ROOT.resolve() != context.root or context.list_only:
        fail("subprocess invocation has no matching selected operation")
    tool = None
    upload = False
    if command in (["git", "rev-parse", "HEAD^{commit}"], ["git", "rev-parse", "HEAD^{tree}"]):
        tool = "git"
    elif context.metadata_allowed and command == [
        "cargo", "metadata", "--format-version", "1", "--no-deps", "--locked",
    ]:
        tool = "cargo"
    elif context.package_command is not None and command == context.package_command:
        tool = "cargo"
    elif context.publish and context.authorization:
        for name in context.publish_names:
            if command == ["cargo", "publish", "--dry-run", "-p", name, "--locked"]:
                tool = "cargo"
                break
            if command == ["cargo", "publish", "-p", name, "--locked"]:
                tool, upload = "cargo", True
                break
    if tool is None:
        fail("subprocess argv is not selected for this operation")
    executable = context.tools.get(tool)
    if executable is None:
        fail("selected subprocess executable is unavailable")
    if (
        not isinstance(executable, str) or not executable
        or any(char in executable for char in "\r\n\0")
        or not Path(executable).is_absolute()
        or _PLATFORM_NAME == "nt" and Path(executable).suffix.lower() not in {".exe", ".com"}
    ):
        fail("selected subprocess executable form is not supported")
    return executable, upload


def token_free_environment(environment: dict[str, str] | None = None) -> dict[str, str]:
    # Filter the selected key before retrieving any values. This is a
    # CARGO_REGISTRY_TOKEN boundary, not proof about other credential sources.
    source = os.environ if environment is None else environment
    return {
        name: source[name]
        for name in source
        if name.upper() != "CARGO_REGISTRY_TOKEN"
    }


def run(command: list[str], *, env: dict[str, str] | None = None) -> str:
    command = list(command)
    executable, upload = _checked_invocation(command)
    if upload and env is None:
        fail("selected publication requires an explicit child environment")
    result = subprocess.run(
        command,
        cwd=ROOT,
        env=env if upload else token_free_environment(env),
        executable=executable,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    if result.returncode != 0:
        sys.stderr.write(result.stdout)
        fail(f"command failed ({result.returncode}): {' '.join(command)}")
    return result.stdout


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def sha256_text(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def git_identity(kind: str) -> str:
    with _invocation_scope():
        return run(["git", "rev-parse", f"HEAD^{{{kind}}}"]).strip()


def load_rows(topology_path: Path, mode: str) -> tuple[dict[str, Any], list[dict[str, Any]]]:
    with topology_path.open("rb") as handle:
        topology = tomllib.load(handle)
    if topology.get("schema_version") != "2.0" or topology.get("authority_generation") != 2:
        fail("topology is not the selected V2 authority")
    families = FAMILY_MODES[mode]
    rows: list[dict[str, Any]] = []
    for raw in topology.get("package", []):
        if raw.get("product_family") not in families or raw.get("publish") is not True:
            continue
        if mode == "cargo-allow" and raw.get("candidate_inclusion") is not True:
            continue
        required = {
            "logical_id",
            "cargo_package_name",
            "product_family",
            "package_version",
            "publication_state",
            "release_order",
        }
        missing = sorted(required - raw.keys())
        if missing:
            fail(f"topology row is missing fields {missing}: {raw}")
        row = dict(raw)
        row["release_order"] = int(row["release_order"])
        rows.append(row)
    rows.sort(key=lambda row: (row["release_order"], row["cargo_package_name"]))
    names = [row["cargo_package_name"] for row in rows]
    orders = [row["release_order"] for row in rows]
    if not rows:
        fail(f"topology selected no rows for mode {mode}")
    if len(names) != len(set(names)):
        fail(f"topology selected duplicate package names for mode {mode}")
    if len(orders) != len(set(orders)):
        fail(f"topology selected duplicate release_order values for mode {mode}")
    return topology, rows


def cargo_packages() -> dict[str, dict[str, Any]]:
    current = _INVOCATION.get()
    with _invocation_scope() as invocation:
        # Direct readers get only this helper's nonpublishing operation.
        # An active selection must already allow metadata; never widen it.
        if current is None:
            invocation.metadata_allowed = True
        metadata = json.loads(run(["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked"]))
    return {package["name"]: package for package in metadata["packages"]}


def validate_rows(rows: list[dict[str, Any]], packages: dict[str, dict[str, Any]]) -> None:
    selected = {row["cargo_package_name"]: row for row in rows}
    order = {name: row["release_order"] for name, row in selected.items()}
    for name, row in selected.items():
        package = packages.get(name)
        if package is None:
            fail(f"topology package {name} is absent from Cargo metadata")
        if package["version"] != row["package_version"]:
            fail(
                f"{name} topology version {row['package_version']} differs from Cargo metadata {package['version']}"
            )
        publish = package.get("publish")
        if isinstance(publish, list) and "crates-io" not in publish:
            fail(f"{name} is selected for publication but its manifest does not allow crates.io")
        for dependency in package.get("dependencies", []):
            if dependency.get("kind") == "dev":
                continue
            dependency_name = dependency["name"]
            dependency_package = packages.get(dependency_name)
            if (
                dependency_package is not None
                and dependency_package.get("source") is None
                and dependency_name not in selected
            ):
                fail(
                    f"publication selection for {name} is not closed: "
                    f"workspace dependency {dependency_name} is not selected"
                )
            if dependency_name not in selected:
                continue
            if order[dependency_name] >= order[name]:
                fail(
                    f"release order is invalid: {name} ({order[name]}) depends on "
                    f"{dependency_name} ({order[dependency_name]})"
                )


def crate_api(name: str, version: str) -> dict[str, Any] | None:
    url = f"https://crates.io/api/v1/crates/{quote(name, safe='')}/{quote(version, safe='')}"
    request = Request(url, headers={"User-Agent": "cargo-allow-release-controller/0.2"})
    for attempt in range(1, 4):
        try:
            with urlopen(request, timeout=30) as response:
                try:
                    payload = json.loads(response.read().decode("utf-8"))
                except (UnicodeDecodeError, json.JSONDecodeError) as error:
                    fail(f"crates.io returned malformed JSON for {name} {version}: {error}")
                if not isinstance(payload, dict):
                    fail(f"crates.io returned a malformed response for {name} {version}")
                return payload
        except HTTPError as error:
            if error.code == 404:
                return None
            transient = error.code == 429 or 500 <= error.code <= 599
            if not transient or attempt == 3:
                fail(f"crates.io returned HTTP {error.code} for {name} {version}")
            print(
                f"transient crates.io HTTP {error.code} for {name} {version}; "
                f"retrying ({attempt}/3)",
                file=sys.stderr,
            )
        except URLError as error:
            if attempt == 3:
                fail(f"crates.io lookup failed for {name} {version}: {error}")
            print(
                f"transient crates.io lookup failure for {name} {version}; "
                f"retrying ({attempt}/3): {error}",
                file=sys.stderr,
            )
        time.sleep(attempt * 2)
    fail(f"crates.io lookup exhausted retries for {name} {version}")


def checksum_digest(value: Any, field: str) -> str:
    if not isinstance(value, str) or len(value) != 64 or any(
        character not in "0123456789abcdef" for character in value
    ):
        fail(f"{field} must be exactly 64 lowercase hexadecimal characters")
    return value


def receipt_checksum(value: str | None, *, field: str) -> str | None:
    if value is None:
        return None
    if not isinstance(value, str):
        fail(f"{field} must be a checksum string")
    digest = value[len(CHECKSUM_PREFIX) :] if value.startswith(CHECKSUM_PREFIX) else value
    return f"{CHECKSUM_PREFIX}{checksum_digest(digest, field)}"


def canonical_receipt_checksum(value: Any, field: str) -> str:
    if not isinstance(value, str) or not value.startswith(CHECKSUM_PREFIX):
        fail(f"{field} must use the canonical sha256:<64 lowercase hex> form")
    canonical = receipt_checksum(value, field=field)
    if canonical != value:
        fail(f"{field} must use the canonical sha256:<64 lowercase hex> form")
    return canonical


def receipt_row(
    row: dict[str, Any],
    *,
    crate_path: Path,
    local_checksum: str,
    registry_checksum: str | None,
    state: str,
) -> dict[str, Any]:
    name = row["cargo_package_name"]
    return {
        "logical_id": row["logical_id"],
        "name": name,
        "version": row["package_version"],
        "family": row["product_family"],
        "release_order": row["release_order"],
        "crate": str(crate_path.relative_to(ROOT)),
        "local_checksum": receipt_checksum(local_checksum, field=f"{name} local checksum"),
        "registry_checksum": receipt_checksum(
            registry_checksum, field=f"{name} registry checksum"
        ),
        "state": state,
    }


def recovery_row_is_exact(prior: dict[str, Any], local_checksum: str) -> bool:
    return prior.get("state") in {"verified_existing", "published_verified"} and prior.get(
        "registry_checksum"
    ) == local_checksum


def registry_checksum(name: str, version: str) -> str | None:
    payload = crate_api(name, version)
    if payload is None:
        return None
    if not isinstance(payload, dict):
        fail(f"crates.io returned a malformed response for {name} {version}")
    version_payload = payload.get("version") or {}
    if not isinstance(version_payload, dict):
        fail(f"crates.io returned a malformed version response for {name} {version}")
    observed_version = version_payload.get("num")
    if not isinstance(observed_version, str):
        fail(f"crates.io response is missing version for {name} {version}")
    if observed_version != version:
        fail(
            f"crates.io returned version {observed_version} for requested {name} {version}"
        )
    if version_payload.get("crate") != name:
        fail(f"crates.io did not identify the requested crate {name} {version}")
    # The version endpoint can return HTTP 200 and a valid checksum even
    # after a yank. Such a row cannot satisfy the dependency preflight.
    if version_payload.get("yanked") is not False:
        fail(f"crates.io did not confirm an unyanked version of {name} {version}")
    checksum = version_payload.get("checksum")
    return checksum_digest(checksum, f"crates.io checksum for {name} {version}")


def package_target_dir() -> Path:
    return ROOT / "target"


def registry_pin(row: dict[str, Any]) -> str | None:
    """Select local product/writer bytes or a retained public prerequisite."""
    if row["product_family"] != "shared":
        return None
    name, version = row["cargo_package_name"], row["package_version"]
    if name not in SHARED_VERSIONS or version != SHARED_VERSIONS[name]:
        fail(f"unexpected shared prerequisite {name} {version}")
    if (
        name == "effortless-repo-edit"
        and row["publication_state"] == "UnpublishedInternal"
        and "expected_registry_checksum" not in row
    ):
        return None
    if row["publication_state"] != "Published":
        fail(f"{name} {version} must have verified publication evidence")
    return canonical_receipt_checksum(row.get("expected_registry_checksum"), f"{name} registry pin")


def local_package_names(rows: list[dict[str, Any]]) -> set[str]:
    return {row["cargo_package_name"] for row in rows if registry_pin(row) is None}


def published_archive(row: dict[str, Any]) -> bytes:
    """Read the pinned archive, independently of the live unyanked check."""
    pin = registry_pin(row)
    if pin is None:
        fail("a local package cannot be used as a published prerequisite")
    name = row["cargo_package_name"]
    filename = f"{name}-{row['package_version']}.crate"
    cache = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo") / "registry/cache"
    cached = next((path for path in sorted(cache.glob(f"*/{filename}")) if path.is_file()), None)
    try:
        if cached is not None:
            with cached.open("rb") as source:
                data = source.read(MAX_SHARED_ARCHIVE_BYTES + 1)
        elif os.environ.get("CARGO_NET_OFFLINE", "").lower() in {"true", "1"}:
            fail(f"offline and missing pinned archive {filename} in {cache}")
        else:
            request = Request(
                f"https://static.crates.io/crates/{name}/{filename}",
                headers={"User-Agent": "cargo-allow-release-controller/0.2"},
            )
            with urlopen(request, timeout=30) as response:
                data = response.read(MAX_SHARED_ARCHIVE_BYTES + 1)
    except OSError as error:
        fail(f"cannot read pinned archive {filename}: {error}")
    if not 0 < len(data) <= MAX_SHARED_ARCHIVE_BYTES or CHECKSUM_PREFIX + hashlib.sha256(data).hexdigest() != pin:
        fail(f"archive {filename} does not match the retained registry checksum")
    return data


def package_workspace(selected: set[str], packages: dict[str, dict[str, Any]]) -> None:
    # Receipts retain worktree-relative archive paths. Bind Cargo's output to
    # the reader's directory even when ambient target configuration differs.
    command = [
        "cargo", "package", "--workspace", "--locked", "--no-verify",
        "--target-dir", str(package_target_dir()),
    ]
    for name in sorted(packages.keys() - selected):
        command.extend(["--exclude", name])
    current = _INVOCATION.get()
    with _invocation_scope() as invocation:
        # The docs receipt producer also calls this helper without the CLI.
        # Preserve an active selection instead of blessing a changed command.
        if current is None:
            invocation.package_command = list(command)
        run(command)


def package_crate(name: str, version: str) -> tuple[Path, str]:
    crate_path = package_target_dir() / "package" / f"{name}-{version}.crate"
    if not crate_path.is_file():
        fail(f"cargo package did not create {crate_path.relative_to(ROOT)}")
    return crate_path, sha256_file(crate_path)


def packaged_lock(archive: Path, name: str, version: str) -> list[dict[str, Any]]:
    """Read the packaged lock without extracting files or following links."""
    expected = f"{name}-{version}/Cargo.lock"
    try:
        with tarfile.open(archive, "r:gz") as package:
            locks = [m for m in package if Path(m.name).name == "Cargo.lock"]
            if len(locks) != 1 or locks[0].name != expected:
                fail(f"{name}: expected one packaged {expected}")
            member = locks[0]
            if not member.isfile() or not 0 < member.size <= 8 * 1024 * 1024:
                fail(f"{name}: expected a bounded regular Cargo.lock")
            handle = package.extractfile(member)
            if handle is None:
                fail(f"{name}: unreadable packaged Cargo.lock")
            with handle:
                lock = tomllib.load(handle)
    except (OSError, EOFError, tarfile.TarError, ValueError) as error:
        fail(f"{name}: invalid packaged Cargo.lock: {error}")
    packages = lock.get("package")
    if not isinstance(packages, list) or not all(
        isinstance(row, dict) and isinstance(row.get("name"), str) for row in packages
    ):
        fail(f"{name}: malformed package list in Cargo.lock")
    subjects = [row for row in packages if row["name"] == name]
    if len(subjects) != 1 or subjects[0].get("version") != version or "source" in subjects[0]:
        fail(f"{name}: packaged Cargo.lock belongs to a different subject")
    return packages


def verify_locked_prerequisites(
    rows: list[dict[str, Any]], packages: dict[str, dict[str, Any]],
    *, prepared_directory: Path | None = None,
) -> None:
    """A rebuilt shared archive can have the public name and version but
    different bytes. Check the locks that downstream Cargo will consume
    against the same topology pins proven by the registry preflight. Only
    local installation tests pass a prepared directory. In that case bind
    the unpublished patch to the actual staged bytes, never a registry pin.
    """
    shared = {
        row["cargo_package_name"]: row for row in rows if row["product_family"] == "shared"
    }
    products = {
        row["cargo_package_name"]: row for row in rows if row["product_family"] == "cargo-allow"
    }
    if len(shared) != 3 or "cargo-allow" not in products:
        fail("missing product or shared prerequisite selection for packaged locks")
    errors = []
    for name, product in products.items():
        version = product["package_version"]
        if prepared_directory is None:
            path, _ = package_crate(name, version)
        else:
            path = prepared_directory / f"{name}-{version}.crate"
        locked = packaged_lock(path, name, version)
        required = {
            dep["name"] for dep in packages[name].get("dependencies", [])
            if dep.get("kind") != "dev" and dep["name"] in shared
        }
        if name == "cargo-allow":
            required.update(shared)
        for key, selected in shared.items():
            found = [row for row in locked if row["name"] == key]
            if not found and key not in required:
                continue
            if prepared_directory is not None and registry_pin(selected) is None:
                local = prepared_directory / f"{key}-{selected['package_version']}.crate"
                checksum = CHECKSUM_PREFIX + sha256_file(local)
            else:
                checksum = canonical_receipt_checksum(
                    selected.get("expected_registry_checksum"), f"{key} registry pin"
                )
            if (
                len(found) != 1
                or found[0].get("version") != selected["package_version"]
                or found[0].get("source") != "registry+https://github.com/rust-lang/crates.io-index"
                or found[0].get("checksum") != checksum.removeprefix(CHECKSUM_PREFIX)
            ):
                errors.append(f"{name} -> {key} {selected['package_version']}")
    if errors:
        fail("packaged Cargo.lock disagrees with verified registry prerequisites: "
             + ", ".join(errors) + ". Rebuild and requalify against the selected registry archives.")


def shared_registry_preflight(
    rows: list[dict[str, Any]],
    *,
    publish: bool,
    receipt: dict[str, Any],
    receipt_path: Path,
) -> None:
    """Prove the shared overlap before the cargo-allow upload loop begins.

    A rehearsal records read-only observations, but a publishing run requires
    all three topology-selected shared rows to be exact against retained namespace
    evidence: the topology row's expected_registry_checksum, reconciled into the
    source-controlled topology by the #3733/#3734 namespace observation chain.
    A missing or malformed expected checksum is evidence_unavailable, never
    already_published_exact (#3744 negative control 5), and any non-exact state
    blocks a publishing run before the first upload. The complete batch is queried
    before returning so a later cargo-allow row can never upload after an
    unexamined or conflicting shared prerequisite.
    """
    shared = [row for row in rows if row["product_family"] == "shared"]
    if len(shared) != 3:
        fail(f"cargo-allow shared preflight expected 3 topology rows, found {len(shared)}")
    evidence: list[dict[str, Any]] = []
    receipt["shared_registry_preflight"] = evidence
    for row in shared:
        name = row["cargo_package_name"]
        version = row["package_version"]
        expected: str | None = row.get("expected_registry_checksum")
        if expected is not None:
            try:
                expected = canonical_receipt_checksum(
                    expected, f"{name} expected registry checksum"
                )
            except SystemExit:
                expected = None
        if row.get("publication_state") == "Published":
            local_checksum = hashlib.sha256(published_archive(row)).hexdigest()
        else:
            _, local_checksum = package_crate(name, version)
        observed = registry_checksum(name, version)
        observed_canonical = (
            canonical_receipt_checksum(
                receipt_checksum(observed, field=f"{name} registry checksum"),
                f"{name} registry checksum",
            )
            if observed is not None
            else None
        )

        if observed is None:
            state = "missing"
        elif expected is None:
            state = "evidence_unavailable"
        elif observed_canonical != expected:
            state = "checksum_conflict"
        else:
            state = "already_published_exact"

        item = {
            "logical_id": row["logical_id"],
            "name": name,
            "version": version,
            "release_order": row["release_order"],
            "local_checksum": receipt_checksum(local_checksum, field=f"{name} local checksum"),
            "registry_checksum": observed_canonical,
            "state": state,
        }
        evidence.append(item)
        write_receipt(receipt_path, receipt)
    if publish:
        offenders = [
            f"{item['name']} {item['version']}={item['state']}"
            for item in evidence
            if item["state"] != "already_published_exact"
        ]
        if offenders:
            if receipt.get("publish"):
                receipt["incident_state"] = "release_incident"
            write_receipt(receipt_path, receipt)
            fail(
                "shared registry preflight blocked before upload: "
                + ", ".join(offenders)
            )
    receipt["shared_registry_preflight_complete"] = True
    write_receipt(receipt_path, receipt)


def write_receipt(path: Path, receipt: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", encoding="utf-8", dir=path.parent, delete=False) as handle:
        json.dump(receipt, handle, indent=2, sort_keys=True)
        handle.write("\n")
        temporary = Path(handle.name)
    temporary.replace(path)


def load_recovery_receipt(
    path: Path,
    *,
    mode: str,
    topology: dict[str, Any],
    topology_path: Path,
    authorization: str,
) -> dict[str, Any]:
    try:
        receipt = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        fail(f"recovery receipt is unreadable or malformed: {error}")
    if not isinstance(receipt, dict):
        fail("recovery receipt must be a JSON object")
    if receipt.get("schema_id") != "cargo-allow.topology-publish-receipt.v1":
        fail("recovery receipt has an unexpected schema")
    if receipt.get("mode") != mode or receipt.get("publish") is not True:
        fail("recovery receipt mode or publication posture does not match the request")
    if receipt.get("authorization", authorization) != authorization:
        fail("recovery receipt authorization differs from the selected authorization")
    if receipt.get("complete") is not False:
        fail("recovery requires an incomplete incident receipt")
    if receipt.get("incident_state") not in {"partial", "release_incident"}:
        fail("recovery receipt does not preserve a publish incident")
    expected = {
        "topology_id": topology["topology_id"],
        "topology_sha256": sha256_text(topology_path),
        "cargo_lock_sha256": sha256_text(ROOT / "Cargo.lock"),
        "commit": git_identity("commit"),
        "tree": git_identity("tree"),
    }
    for field, value in expected.items():
        if receipt.get(field) != value:
            fail(f"recovery receipt {field} differs from the exact candidate")
    rows = receipt.get("rows")
    if not isinstance(rows, list) or not rows:
        fail("recovery receipt has no package-row evidence")
    return receipt


def load_publication_rows(
    path: Path,
    *,
    expected_digest: str,
    topology: dict[str, Any],
    topology_path: Path,
    rows: list[dict[str, Any]],
) -> dict[tuple[str, str], dict[str, Any]]:
    """Bind local repackaging to preserved, exact publication row evidence."""
    expected_digest = canonical_receipt_checksum(expected_digest, "publication receipt digest")
    try:
        data = path.read_bytes()
        if f"sha256:{hashlib.sha256(data).hexdigest()}" != expected_digest:
            fail("publication receipt digest differs from the downloaded evidence")
        receipt = json.loads(data)
    except (OSError, ValueError) as error:
        fail(f"publication receipt is unreadable or malformed: {error}")
    if not isinstance(receipt, dict):
        fail("publication receipt must be a JSON object")
    if (
        receipt.get("schema_id") != "cargo-allow.topology-publish-receipt.v1"
        or receipt.get("schema_version") != 1
        or receipt.get("mode") != "cargo-allow"
        or receipt.get("publish") is not True
        or receipt.get("complete") is not True
        or receipt.get("incident_state") != "none"
    ):
        fail("publication receipt is not complete published evidence")
    canonical_receipt_checksum(receipt.get("authorization"), "publication authorization")
    expected_identity = {
        "topology_id": topology["topology_id"],
        "topology_sha256": sha256_text(topology_path),
        "cargo_lock_sha256": sha256_text(ROOT / "Cargo.lock"),
        "commit": git_identity("commit"),
        "tree": git_identity("tree"),
    }
    for field, value in expected_identity.items():
        if receipt.get(field) != value:
            fail(f"publication receipt {field} differs from the selected candidate")
    expected_rows = {
        (row["cargo_package_name"], row["package_version"]): row
        for row in rows if row["product_family"] == "cargo-allow"
    }
    raw_rows = receipt.get("rows")
    if not isinstance(raw_rows, list):
        fail("publication receipt has no package-row evidence")
    result: dict[tuple[str, str], dict[str, Any]] = {}
    for row in raw_rows:
        if not isinstance(row, dict) or not all(
            isinstance(row.get(field), str) for field in ("name", "version")
        ):
            fail("publication receipt has a malformed package row")
        key = (row["name"], row["version"])
        if key not in expected_rows or key in result:
            fail("publication package set differs from the selected topology")
        expected = expected_rows[key]
        if any(row.get(field) != value for field, value in {
            "logical_id": expected["logical_id"],
            "family": expected["product_family"],
            "release_order": expected["release_order"],
        }.items()):
            fail("publication package identity differs from the selected topology")
        local = canonical_receipt_checksum(row.get("local_checksum"), "published local checksum")
        registry = canonical_receipt_checksum(row.get("registry_checksum"), "published registry checksum")
        if local != registry:
            fail(f"publication row checksum disagreement for {row['name']}")
        if row.get("state") not in {"published_verified", "verified_existing"}:
            fail(f"publication row {row['name']} is not registry-verified")
        result[key] = row
    if result.keys() != expected_rows.keys():
        fail("publication package set differs from the selected topology")
    if "first_irreversible_row" not in receipt:
        fail("publication receipt lacks an irreversible-row marker")
    first_irreversible = receipt["first_irreversible_row"]
    if first_irreversible is None:
        if any(row["state"] != "verified_existing" for row in result.values()):
            fail("publication receipt lacks an irreversible-row marker for newly published rows")
    elif type(first_irreversible) is not int or first_irreversible <= 0:
        fail("publication receipt has an invalid irreversible-row marker")
    return result


def recovery_rows(receipt: dict[str, Any]) -> dict[tuple[str, str], dict[str, Any]]:
    result: dict[tuple[str, str], dict[str, Any]] = {}
    for row in receipt["rows"]:
        if not isinstance(row, dict):
            fail("recovery receipt contains a malformed package row")
        name = row.get("name")
        version = row.get("version")
        if not isinstance(name, str) or not isinstance(version, str):
            fail("recovery receipt package rows require name and version")
        canonical_receipt_checksum(row.get("local_checksum"), f"{name} local checksum")
        if row.get("registry_checksum") is not None:
            canonical_receipt_checksum(
                row.get("registry_checksum"), f"{name} registry checksum"
            )
        key = (name, version)
        if key in result:
            fail(f"recovery receipt contains duplicate package row {name} {version}")
        result[key] = row
    return result


def wait_for_checksum(name: str, version: str) -> str:
    for attempt in range(1, 31):
        observed = registry_checksum(name, version)
        if observed is None:
            print(f"waiting for {name} {version} registry visibility ({attempt}/30)")
            time.sleep(10)
            continue
        return observed
    fail(f"timed out waiting for {name} {version} in crates.io")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--mode", choices=sorted(FAMILY_MODES), required=True)
    parser.add_argument("--publish", action="store_true")
    parser.add_argument(
        "--registry-preflight",
        action="store_true",
        help="verify shared registry rows and packaged dependency locks without publication",
    )
    parser.add_argument(
        "--package-only",
        action="store_true",
        help="package the selected workspace candidate without registry checks or publication",
    )
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--topology", type=Path, default=DEFAULT_TOPOLOGY)
    parser.add_argument("--receipt", type=Path, default=DEFAULT_RECEIPT)
    parser.add_argument("--authorization", default="")
    parser.add_argument(
        "--recovery-receipt",
        type=Path,
        help="incomplete incident receipt from the exact candidate run",
    )
    parser.add_argument(
        "--publication-receipt",
        type=Path,
        help="preserved published receipt whose exact package bytes must be reproduced",
    )
    parser.add_argument(
        "--publication-receipt-sha256",
        default="",
        help="canonical sha256 digest bound when the publication receipt was downloaded",
    )
    args = parser.parse_args()

    if args.package_only and (args.publish or args.registry_preflight):
        fail("--package-only cannot be combined with --publish or --registry-preflight")
    if args.registry_preflight and args.mode != "cargo-allow":
        fail("--registry-preflight requires --mode cargo-allow")
    if args.publish and args.mode == "all":
        fail("--mode all cannot combine namespace and product publication")
    if bool(args.publication_receipt) != bool(args.publication_receipt_sha256):
        fail("--publication-receipt and --publication-receipt-sha256 are required together")
    if args.publication_receipt is not None:
        if args.mode != "cargo-allow" or not args.package_only or args.list:
            fail("publication evidence reconciliation requires --mode cargo-allow --package-only")
        if args.receipt.resolve() == args.publication_receipt.resolve() or (
            args.receipt.exists() and args.publication_receipt.exists()
            and args.receipt.samefile(args.publication_receipt)
        ):
            fail("package receipt must not overwrite the publication receipt")

    with _invocation_scope(args) as invocation:
        return _main_selected(args, invocation)


def _main_selected(args: argparse.Namespace, invocation: _Invocation) -> int:
    topology_path = args.topology.resolve()
    topology, rows = load_rows(topology_path, args.mode)
    if args.list:
        for row in rows:
            print(
                f"{row['release_order']}\t{row['product_family']}\t"
                f"{row['cargo_package_name']}\t{row['package_version']}"
            )
        return 0

    authorization = bounded_reference(args.authorization, "authorization") if args.authorization else ""
    if args.publish and not authorization:
        fail("--authorization is required before publication")
    invocation.authorization = authorization
    recovery_receipt = None
    prior_rows: dict[tuple[str, str], dict[str, Any]] = {}
    if args.recovery_receipt is not None:
        if not invocation.publish:
            fail("a recovery receipt requires --publish")
        recovery_receipt = load_recovery_receipt(
            args.recovery_receipt.resolve(),
            mode=args.mode,
            topology=topology,
            topology_path=topology_path,
            authorization=authorization,
        )
        prior_rows = recovery_rows(recovery_receipt)
    publication_rows: dict[tuple[str, str], dict[str, Any]] = {}
    if args.publication_receipt is not None:
        publication_rows = load_publication_rows(
            args.publication_receipt,
            expected_digest=args.publication_receipt_sha256,
            topology=topology,
            topology_path=topology_path,
            rows=rows,
        )

    packages = cargo_packages()
    validate_rows(rows, packages)
    selected_names = (
        local_package_names(rows) if args.mode == "cargo-allow"
        else {row["cargo_package_name"] for row in rows}
    )
    invocation.package_command = [
        "cargo", "package", "--workspace", "--locked", "--no-verify",
        "--target-dir", str(package_target_dir()),
    ]
    for name in sorted(packages.keys() - selected_names):
        invocation.package_command.extend(["--exclude", name])
    invocation.publish_names = {
        row["cargo_package_name"] for row in rows
        if args.mode != "cargo-allow" or row["product_family"] == "cargo-allow"
    }
    package_workspace(selected_names, packages)
    receipt: dict[str, Any] = {
        "schema_id": (
            "cargo-allow.shared-package-candidate.v1"
            if args.mode == "shared" and args.package_only
            else "cargo-allow.topology-publish-receipt.v1"
        ),
        "schema_version": 1,
        "mode": args.mode,
        "publish": invocation.publish,
        "authorization": authorization,
        "topology_id": topology["topology_id"],
        "topology_sha256": sha256_text(topology_path),
        "cargo_lock_sha256": sha256_text(ROOT / "Cargo.lock"),
        "commit": git_identity("commit"),
        "tree": git_identity("tree"),
        "rows": [],
        "complete": False,
        "incident_state": "none",
        "first_irreversible_row": None,
    }
    if args.registry_preflight:
        # A preflight records only the shared inputs. It never carries
        # product rows or claims publication, even with --publish present.
        receipt["registry_preflight_only"] = True
    if args.mode == "shared" and args.package_only:
        receipt["package_only"] = True
        receipt["claim_boundary"] = (
            "Exact shared package bytes and metadata only; "
            "no registry, support, or publication claim."
        )
    if recovery_receipt is not None:
        receipt["recovery_receipt"] = "validated"
        receipt["incident_state"] = "partial"
    write_receipt(args.receipt, receipt)

    if args.mode == "cargo-allow" and not args.package_only:
        shared_registry_preflight(
            rows,
            publish=args.publish or args.registry_preflight,
            receipt=receipt,
            receipt_path=args.receipt,
        )
        if args.registry_preflight or args.publish:
            # Before *any* product dry-run, upload or token lookup, including
            # recovery. A local lock mismatch is not a publication incident.
            verify_locked_prerequisites(rows, packages)
        if args.registry_preflight:
            receipt["complete"] = True
            write_receipt(args.receipt, receipt)
            print(json.dumps(receipt, indent=2, sort_keys=True))
            return 0

    for row in rows:
        if args.mode == "cargo-allow" and row["product_family"] != "cargo-allow":
            continue
        name = row["cargo_package_name"]
        version = row["package_version"]
        crate_path, local_checksum = package_crate(name, version)
        local_receipt_checksum = receipt_checksum(
            local_checksum, field=f"{name} local checksum"
        )
        prior = prior_rows.get((name, version))
        if prior is not None:
            if prior.get("local_checksum") != local_receipt_checksum:
                fail(f"recovery candidate bytes differ for {name} {version}")
            if recovery_row_is_exact(prior, local_receipt_checksum):
                row_receipt = receipt_row(
                    row,
                    crate_path=crate_path,
                    local_checksum=local_receipt_checksum,
                    registry_checksum=prior.get("registry_checksum"),
                    state="recovered_already_published_exact",
                )
                receipt["rows"].append(row_receipt)
                write_receipt(args.receipt, receipt)
                continue
        if args.package_only:
            if publication_rows and (
                local_receipt_checksum != publication_rows[(name, version)]["registry_checksum"]
            ):
                fail(f"repackaged bytes differ from publication for {name} {version}")
            receipt["rows"].append(
                {
                    "logical_id": row["logical_id"],
                    "name": name,
                    "version": version,
                    "family": row["product_family"],
                    "release_order": row["release_order"],
                    "crate": str(crate_path.relative_to(ROOT)),
                    "local_checksum": local_receipt_checksum,
                    "state": "packaged",
                }
            )
            write_receipt(args.receipt, receipt)
            continue

        observed = registry_checksum(name, version)
        observed_canonical = (
            receipt_checksum(observed, field=f"{name} registry checksum")
            if observed is not None
            else None
        )

        if observed is None:
            state = "missing"
        elif observed_canonical == local_receipt_checksum:
            state = "verified_existing"
        else:
            state = "checksum_conflict"

        row_receipt: dict[str, Any] = receipt_row(
            row,
            crate_path=crate_path,
            local_checksum=local_receipt_checksum,
            registry_checksum=observed_canonical,
            state=state,
        )
        receipt["rows"].append(row_receipt)
        write_receipt(args.receipt, receipt)

        if observed is not None:
            if state == "checksum_conflict":
                receipt["incident_state"] = "release_incident"
                write_receipt(args.receipt, receipt)
                fail(
                    f"existing registry checksum conflict for {name} {version}: "
                    f"expected {local_receipt_checksum}, observed {observed_canonical}"
                )
            continue

        if not args.publish:
            continue

        try:
            run(["cargo", "publish", "--dry-run", "-p", name, "--locked"])
        except SystemExit:
            receipt["incident_state"] = "release_incident"
            write_receipt(args.receipt, receipt)
            raise
        # Only the actual upload receives the selected token. Packaging,
        # registry preflight and Cargo's dry-run have already succeeded
        # without retrieving or forwarding it. A missing token is a local
        # denial, not a new publication incident eligible for recovery.
        _checked_invocation(["cargo", "publish", "-p", name, "--locked"])
        token = os.environ.get("CARGO_REGISTRY_TOKEN", "")
        if not token:
            fail("CARGO_REGISTRY_TOKEN is required before the first upload")
        publish_env = token_free_environment()
        publish_env["CARGO_REGISTRY_TOKEN"] = token
        if receipt["first_irreversible_row"] is None:
            receipt["first_irreversible_row"] = row["release_order"]
        write_receipt(args.receipt, receipt)
        try:
            run(["cargo", "publish", "-p", name, "--locked"], env=publish_env)
        except SystemExit:
            receipt["incident_state"] = "partial"
            write_receipt(args.receipt, receipt)
            raise
        row_receipt["state"] = "uploaded_waiting_for_registry"
        write_receipt(args.receipt, receipt)
        try:
            published_checksum = wait_for_checksum(name, version)
        except SystemExit:
            receipt["incident_state"] = "partial"
            write_receipt(args.receipt, receipt)
            raise
        published_canonical = receipt_checksum(
            published_checksum, field=f"{name} registry checksum"
        )
        row_receipt["registry_checksum"] = published_canonical
        if published_canonical != local_receipt_checksum:
            row_receipt["state"] = "checksum_conflict"
            receipt["incident_state"] = "partial"
            write_receipt(args.receipt, receipt)
            fail(
                f"newly published registry checksum conflict for {name} {version}: "
                f"expected {local_receipt_checksum}, observed {published_canonical}"
            )
        row_receipt["state"] = "published_verified"
        write_receipt(args.receipt, receipt)

    if args.publication_receipt is not None and (
        f"sha256:{sha256_file(args.publication_receipt)}" != args.publication_receipt_sha256
    ):
        fail("publication receipt changed during repackaging")
    receipt["complete"] = True
    write_receipt(args.receipt, receipt)
    print(json.dumps(receipt, indent=2, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
