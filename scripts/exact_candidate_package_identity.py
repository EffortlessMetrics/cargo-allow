"""Exact identities for the candidate crate set and individual .crate archives."""

import importlib.util
import re
import sys
import tomllib
from pathlib import Path


def candidate_crates(root: Path) -> list[str]:
    """Return fixture order after checking the complete V2 selection."""
    fixture = root / "docs/dogfood/fixtures/release/candidate-crate-set.toml"
    with fixture.open("rb") as source:
        data = tomllib.load(source)
    if (
        data.get("schema_id") != "cargo-allow.candidate-crate-set.v1"
        or type(data.get("schema_version")) is not int
        or data["schema_version"] != 1
    ):
        raise ValueError("expected the cargo-allow.candidate-crate-set.v1 schema")
    names = data.get("crates")
    if not isinstance(names, list) or not names or not all(
        isinstance(name, str) and re.fullmatch(r"[A-Za-z0-9_][A-Za-z0-9_-]*", name)
        for name in names
    ):
        raise ValueError("expected a non-empty list of crate names")
    observed = set(names)
    if len(names) != len(observed):
        raise ValueError("duplicate crate name")

    # Use the publisher's read-only selection. The fixture interleaves shared
    # prerequisites differently from publication, but retains each family's
    # relative order. Consumers must emit the fixture's original order.
    spec = importlib.util.spec_from_file_location(
        "release_topology_publisher", Path(__file__).with_name("release-topology-publisher.py")
    )
    if spec is None or spec.loader is None:
        raise ValueError("cannot load the topology publisher")
    publisher = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(publisher)
    _, rows = publisher.load_rows(root / "policy/product-package-topology-v2.toml", "cargo-allow")
    selected = {row["cargo_package_name"] for row in rows}
    if observed != selected:
        raise ValueError(
            f"fixture differs from V2 selection: missing {sorted(selected - observed)}, "
            f"unexpected {sorted(observed - selected)}"
        )
    for family, count in (("cargo-allow", 10), ("shared", 3)):
        expected = [
            row["cargo_package_name"] for row in rows if row["product_family"] == family
        ]
        if len(expected) != count or [name for name in names if name in expected] != expected:
            raise ValueError(f"expected {count} {family} crates in order: {expected}")
    if names[-1] != "cargo-allow":
        raise ValueError("expected cargo-allow last in the fixture")
    return names


def crate_version_from_filename(package_name: str, crate_file: str) -> str:
    """Return the complete version suffix for an exact Cargo archive filename.

    This function intentionally extracts identity only. Cargo package metadata and
    final-packaged-surface reconciliation remain the semantic version authorities.
    """
    if not package_name:
        raise ValueError("package name must not be empty")
    if "/" in package_name or "\\" in package_name:
        raise ValueError(f"package name must be a Cargo package name: {package_name!r}")
    if "/" in package_name or "\\" in package_name:
        raise ValueError(f"package name must be a Cargo package name: {package_name!r}")
    if "/" in crate_file or "\\" in crate_file:
        raise ValueError(f"crate archive must be a filename, got {crate_file!r}")

    suffix = ".crate"
    if not crate_file.endswith(suffix):
        raise ValueError(f"crate archive must end with {suffix}: {crate_file!r}")

    stem = crate_file[: -len(suffix)]
    prefix = f"{package_name}-"
    if not stem.startswith(prefix):
        raise ValueError(
            f"crate archive {crate_file!r} does not match package {package_name!r}"
        )

    version = stem[len(prefix) :]
    if not version:
        raise ValueError(f"crate archive {crate_file!r} has an empty version")
    return version


if __name__ == "__main__":
    try:
        crates = candidate_crates(Path(__file__).resolve().parents[1])
    except (OSError, ValueError) as error:
        raise SystemExit(f"candidate-crate-set.toml: {error}") from error
    # Keep names LF-delimited even when called from Git Bash on Windows.
    sys.stdout.buffer.write(("\n".join(crates) + "\n").encode("ascii"))
