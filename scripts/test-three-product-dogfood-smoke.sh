#!/usr/bin/env bash
# Characterization checks for scripts/three-product-dogfood-smoke.sh.
# Pass --built to exercise the three built binaries or CARGO_*_BIN overrides.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

python3 - "${ROOT}/docs/dogfood/receipts/three-product-dogfood-pass.example.json" <<'PY'
import json, sys
from pathlib import Path

receipt = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
assert receipt.get("schema_id") == "cargo-allow.three-product-dogfood.v1"
assert receipt.get("result") == "Passed"
assert "no_physical_repository_extraction" in receipt.get("claim_boundary", [])
print("ok three-product-dogfood characterization")
PY

if [[ "${1:-}" == --built ]]; then
  python3 - <<'PY'
import json
import os
from pathlib import Path
import subprocess
import tempfile
import tomllib

with tempfile.TemporaryDirectory(prefix="three-product-smoke-") as tmp:
    consumer = Path(tmp) / "consumer checkout"
    work = Path(tmp) / "retained evidence"
    consumer.mkdir()
    work.mkdir()
    env = dict(os.environ, CONSUMER_DIR=str(consumer), WORK_DIR=str(work))
    command = ["bash", "scripts/three-product-dogfood-smoke.sh"]
    for directory, name in ((consumer, "CONSUMER_DIR"), (work, "WORK_DIR")):
        sentinel = directory / "prior.json"
        sentinel.write_bytes(b"unrelated")
        refusal = subprocess.run(command, env=env, capture_output=True, text=True)
        assert refusal.returncode != 0 and f"fresh {name}" in refusal.stderr, refusal
        assert sentinel.read_bytes() == b"unrelated"
        sentinel.unlink()

    subprocess.run(command, env=env, check=True)
    original = consumer / "target/three-product-dogfood/precommit.json"
    assert original.read_bytes() == (work / "precommit.json").read_bytes()
    report = json.loads(original.read_bytes())
    assert report["phase"] == "precommit" and report["result_class"] == "FindingsBlocking"
    assert any(row["path"] == "precommit-staged.txt" for row in report["staged_changes"])
    receipt = json.loads((work / "three-product-dogfood.receipt.json").read_bytes())
    assert receipt["result"] == "Passed"
    inventory = Path("tests/fixtures/three-product-dogfood/pipeline-stages-v1.toml")
    stages = tomllib.loads(inventory.read_text(encoding="utf-8"))["stages"]
    assert receipt["stages"] == [
        {"id": row["id"], "execution": row["execution"], "result": "Passed"}
        for row in stages
    ]
    print("ok fresh consumer, staged blocking report and retained evidence")
PY
fi
