"""Carry the exact support decision into package and upgrade evidence.

Only the Rust consumer verifies the maintainer's ruling. Producers recompute
its digest from the same table and refuse a stale or missing projection.
"""

import hashlib
import json
from pathlib import Path
import tomllib


def support_policy_digest(root: Path) -> str:
    with (root / "docs/support-matrix.toml").open("rb") as source:
        matrix = tomllib.load(source)
    policy = matrix.get("support_policy")
    if not isinstance(policy, dict) or not policy or policy.get("product") != "cargo-allow":
        raise ValueError("missing cargo-allow support policy")
    rust = matrix.get("rust")
    if not isinstance(rust, dict) or not policy.get("msrv") or policy["msrv"] != rust.get("msrv"):
        raise ValueError("support policy does not match the matrix Rust version")
    encoded = json.dumps(policy, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    digest = "sha256:v1:" + hashlib.sha256(encoded.encode("utf-8")).hexdigest()
    if digest != matrix.get("support_policy_digest"):
        raise ValueError("support policy digest is stale")
    return digest


if __name__ == "__main__":
    try:
        print(support_policy_digest(Path(__file__).resolve().parents[1]))
    except (OSError, TypeError, ValueError) as error:
        raise SystemExit(f"release support: {error}") from error
