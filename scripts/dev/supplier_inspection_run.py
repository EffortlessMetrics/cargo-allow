"""Emit canonical inspection and run-record JSON lines after all checks succeed."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
DEV = ROOT / "scripts/dev"
REPO = "EffortlessMetrics/cargo-allow"
REF = "refs/heads/main"
WORKFLOW = ".github/workflows/supplier-inspection.yml"


def canonical(value):
    """Sorted compact ASCII JSON, no trailing LF in the digest."""
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode("ascii")


def run_context():
    env = os.environ
    head = subprocess.check_output(
        ["git", "--no-replace-objects", "-C", ROOT, "rev-parse", "HEAD"], text=True
    ).strip()
    expected = {"GITHUB_REPOSITORY": REPO, "GITHUB_EVENT_NAME": "push", "GITHUB_REF": REF,
                "GITHUB_SHA": head, "GITHUB_WORKFLOW_SHA": head,
                "GITHUB_WORKFLOW_REF": f"{REPO}/{WORKFLOW}@{REF}"}
    for key, value in expected.items():
        if env[key] != value:
            raise ValueError(f"unexpected {key}")
    payload = json.loads(Path(env["GITHUB_EVENT_PATH"]).read_bytes())
    if (payload["repository"]["full_name"], payload["ref"], payload["after"]) != (REPO, REF, head):
        raise ValueError("push payload differs from controller context")
    for key in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT"):
        if not re.fullmatch(r"[1-9][0-9]*", env[key]):
            raise ValueError(f"invalid {key}")
    return {"controller_commit": head, "repository": env["GITHUB_REPOSITORY"],
            "event": env["GITHUB_EVENT_NAME"], "ref": env["GITHUB_REF"],
            "workflow_ref": env["GITHUB_WORKFLOW_REF"], "workflow_sha": env["GITHUB_WORKFLOW_SHA"],
            "run_id": env["GITHUB_RUN_ID"], "run_attempt": env["GITHUB_RUN_ATTEMPT"]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--archives", type=Path, required=True)
    parser.add_argument("--verify-record", type=Path, help="compare a prior companion to this run")
    parser.add_argument("--output-dir", type=Path, help="create a fresh directory for the validated pair")
    args = parser.parse_args()
    context = run_context()
    inspect = runpy.run_path(str(DEV / "supplier_qualification.py"))["inspect"]
    receipt = inspect(args.repo, args.archives, DEV / "supplier_qualification.example.json",
                      os.environ["PIN_SHA256"])
    output = canonical(receipt)
    record = canonical({"schema_id": "dev.supplier-inspection-run.v1", "authority": "none",
                        "product_authority": False, "publication_authority": False,
                        **context, "expectations_sha256": receipt["expectations_sha256"],
                        "supplier_commit": receipt["commit"], "supplier_tree": receipt["tree"],
                        "canonical_output_sha256": hashlib.sha256(output).hexdigest()})
    if args.verify_record and args.verify_record.read_bytes() != record + b"\n":
        raise ValueError("record differs from this run and subject")
    if args.output_dir:
        args.output_dir.mkdir(mode=0o700)
        for name, data in (("inspection.json", output), ("inspection-run.json", record)):
            with (args.output_dir / name).open("xb") as stream:
                stream.write(data + b"\n")
    else:
        sys.stdout.buffer.write(output + b"\n" + record + b"\n")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, OSError, subprocess.CalledProcessError) as exc:
        sys.exit(f"supplier run refused: {exc}")
