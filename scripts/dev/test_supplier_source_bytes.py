"""Regression control for a benign, independently pinned local qualification fixture."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", required=True, type=Path)
    parser.add_argument("--archives", required=True, type=Path)
    parser.add_argument("--expectations", required=True, type=Path)
    parser.add_argument("--expected-sha256", required=True)
    args = parser.parse_args()
    adapter = Path(__file__).with_name("supplier_qualification.py")
    command = [sys.executable, str(adapter), "--repo", str(args.repo)]
    original = args.expectations.read_bytes()
    if hashlib.sha256(original).hexdigest() != args.expected_sha256:
        raise ValueError("original expectations checksum differs")
    subprocess.run(command + ["--archives", str(args.archives), "--expectations", str(args.expectations),
                              "--expected-sha256", args.expected_sha256], check=True, stdout=subprocess.DEVNULL)
    name = "effortless-repo-edit"
    stem = name + "-0.1.1"
    selected = stem + "/src/lib.rs"
    with tempfile.TemporaryDirectory() as tmp:
        directory = Path(tmp)
        for path in args.archives.glob("*.crate"):
            if path.name != stem + ".crate":
                (directory / path.name).symlink_to(path.resolve())
        changed = directory / (stem + ".crate")
        modified = False
        with tarfile.open(args.archives / changed.name) as src, tarfile.open(changed, "w:gz") as dst:
            for member in src:
                payload = src.extractfile(member).read()
                if member.name == selected:
                    if not payload.startswith(b"//! Repository"):
                        raise ValueError("unexpected source fixture")
                    payload = payload.replace(b"//! Repository", b"//! repository", 1)
                    modified = True
                dst.addfile(member, io.BytesIO(payload))
        if not modified:
            raise ValueError("fixture member missing")
        pins = json.loads(original)
        pins["archives"][name] = hashlib.sha256(changed.read_bytes()).hexdigest()
        altered = directory / "synthetic-expectations.json"
        altered.write_text(json.dumps(pins))
        result = subprocess.run(command + ["--archives", str(directory), "--expectations", str(altered),
                                "--expected-sha256", hashlib.sha256(altered.read_bytes()).hexdigest()],
                                text=True, capture_output=True)
        reason = "supplier inspection refused: effortless-repo-edit: source bytes differ for src/lib.rs"
        if result.returncode != 1 or result.stdout or result.stderr.strip() != reason:
            raise RuntimeError(f"unexpected control result: {result.returncode}, {result.stderr}")
        print("Original fixture accepted. Changed one source byte with identical tar member metadata.")
        print("Fresh synthetic archive and expectations digests supplied. Exit 1, empty receipt output.")
        print(reason)


if __name__ == "__main__":
    main()
