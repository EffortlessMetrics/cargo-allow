"""Regression control for a benign, independently pinned local qualification fixture."""
import argparse
import hashlib
import io
import json
import shutil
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
    command = [sys.executable, "-I", str(adapter), "--repo", str(args.repo)]
    original = args.expectations.read_bytes()
    if hashlib.sha256(original).hexdigest() != args.expected_sha256:
        raise ValueError("original expectations checksum differs")
    subprocess.run(command + ["--archives", str(args.archives), "--expectations", str(args.expectations),
                              "--expected-sha256", args.expected_sha256], check=True, stdout=subprocess.DEVNULL)
    name = "effortless-repo-edit"
    stem = name + "-0.1.1"
    for member, action, failure in (
        ("src/lib.rs", "change", "source bytes differ for src/lib.rs"),
        ("src/atomic_write.rs", "omit", "source inventory differs"),
    ):
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp)
            for path in args.archives.glob("*.crate"):
                if path.name != stem + ".crate":
                    shutil.copyfile(path, directory / path.name)
            changed = directory / (stem + ".crate")
            modified = False
            with tarfile.open(args.archives / changed.name) as src, tarfile.open(changed, "w:gz") as dst:
                for entry in src:
                    payload = src.extractfile(entry).read()
                    if entry.name == f"{stem}/{member}":
                        modified = True
                        if action == "omit":
                            continue
                        if not payload.startswith(b"//! Repository"):
                            raise ValueError("unexpected source fixture")
                        payload = payload.replace(b"//! Repository", b"//! repository", 1)
                    dst.addfile(entry, io.BytesIO(payload))
            if not modified:
                raise ValueError("fixture member missing")
            # Re-pin both digests. Only an independent comparison with Git
            # can detect the missing or altered source file.
            pins = json.loads(original)
            pins["archives"][name] = hashlib.sha256(changed.read_bytes()).hexdigest()
            altered = directory / "synthetic-expectations.json"
            altered.write_text(json.dumps(pins))
            result = subprocess.run(command + ["--archives", str(directory), "--expectations", str(altered),
                                    "--expected-sha256", hashlib.sha256(altered.read_bytes()).hexdigest()],
                                    text=True, capture_output=True)
            reason = f"supplier inspection refused: {name}: {failure}"
            if result.returncode != 1 or result.stdout or result.stderr.strip() != reason:
                raise RuntimeError(f"unexpected {action} result: {result.returncode}, {result.stderr}")
            print(f"Refused {action} of {member} with fresh digests and no receipt.")
    return 0


if __name__ == "__main__":
    main()
