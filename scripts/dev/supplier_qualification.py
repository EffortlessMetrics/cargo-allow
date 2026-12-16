"""Read-only local prototype. Run from a trusted controller checkout.

The caller supplies the SHA-256 of an independently reviewed expectations
file. Possession of that digest is an input assumption, not proof of review.
The candidate argument is a local Git object source; no candidate code runs.
"""
import argparse
import hashlib
import io
import json
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tarfile
import tempfile
import tomllib

NAMES = tuple(f"effortless-repo-{suffix}" for suffix in ("protocol", "snapshot", "edit"))
VERSION = "0.1.1"
READER = Path(__file__).resolve().parents[1] / "test-package-byte-authority.py"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def digest(data):
    return hashlib.sha256(data).hexdigest()


def git(repo, *args):
    return subprocess.check_output(["git", "--no-replace-objects", "-C", repo, *args])


def unique_fields(pairs):
    fields = {}
    for key, value in pairs:
        require(key not in fields, f"duplicate JSON field {key}")
        fields[key] = value
    return fields


def inspect_package(repo, commit, directory, name, checksum, protocol_checksum, verify_archive):
    stem = f"{name}-{VERSION}"
    root = f"crates/{name}"
    raw = (directory / f"{stem}.crate").read_bytes()
    require(digest(raw) == checksum, f"{name}: archive digest mismatch")
    # The maintained reader takes a path. Give it the same authenticated bytes
    # used for the remaining checks, even if the input path is later replaced.
    with tempfile.TemporaryDirectory() as tmp:
        copy = Path(tmp) / "candidate.crate"
        copy.write_bytes(raw)
        vcs = verify_archive(copy, stem, commit)
    require(vcs["path_in_vcs"] == root, f"{name}: wrong VCS root")

    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as archive:
        members = {}
        for entry in archive:
            require(entry.isreg() and entry.name not in members,
                    f"invalid or repeated archive member {entry.name}")
            members[entry.name] = entry

        def read(member):
            path = f"{stem}/{member}"
            require(path in members, f"missing archive member {path}")
            return archive.extractfile(members[path]).read()

        # Cargo's original manifest maps back to the source Cargo.toml. Only
        # these three exact root names are generated; nested names are sources.
        generated = {".cargo_vcs_info.json", "Cargo.toml", "Cargo.lock"}
        licenses = {"LICENSE-MIT", "LICENSE-APACHE"}
        files = {}
        for entry in git(repo, "ls-tree", "-r", "-z", f"{commit}:{root}").split(b"\0"):
            if entry:
                info, path = entry.split(b"\t", 1)
                mode, kind, oid = info.split()
                require(kind == b"blob" and mode in (b"100644", b"100755"),
                        f"{name}: expected regular source files")
                files[path.decode()] = oid.decode()
        classes = {"cargo_generated": [], "canonical_license": [], "git_source": []}
        for member in members.values():
            require(member.name.startswith(stem + "/"), f"{name}: unexpected archive root")
            path = member.name[len(stem) + 1:]
            payload = read(path)
            if path in generated:
                classes["cargo_generated"].append(path)
                continue
            source = "Cargo.toml" if path == "Cargo.toml.orig" else path
            require(source in files, f"{name}: no reviewed source blob for {path}")
            require(payload == git(repo, "cat-file", "blob", files[source]),
                    f"{name}: source bytes differ for {path}")
            if path in licenses:
                require(payload == git(repo, "cat-file", "blob", f"{commit}:{path}"),
                        f"{name}: canonical license mismatch")
                classes["canonical_license"].append(path)
            else:
                classes["git_source"].append(path)
        require(set(classes["canonical_license"]) == licenses, f"{name}: missing canonical license")
        # All three reviewed crates ship every source blob. Cargo moves
        # the original manifest and generates the normalized file in its
        # place. Check both directions, including missing source files.
        expected = (files.keys() - {"Cargo.toml"}) | {"Cargo.toml.orig"}
        archived = set(classes["git_source"]) | set(classes["canonical_license"])
        require(archived == expected, f"{name}: source inventory differs")
        require(set(classes["cargo_generated"]) == generated, f"{name}: missing Cargo metadata")
        original = tomllib.loads(read("Cargo.toml.orig").decode())["package"]
        manifest = tomllib.loads(read("Cargo.toml").decode())
        normalized = manifest["package"]
        for package in (normalized, original):
            require((package["name"], package["version"]) == (name, VERSION),
                    f"{name}: manifest identity mismatch")
        expected_license = "MIT OR Apache-2.0"
        workspace = tomllib.loads(git(repo, "cat-file", "blob", f"{commit}:Cargo.toml").decode())
        require(original.get("license") == {"workspace": True}
                and workspace["workspace"]["package"].get("license") == expected_license
                and normalized.get("license") == expected_license
                and "license-file" not in normalized and "license-file" not in original,
                f"{name}: unexpected license metadata")
        lock_bytes = read("Cargo.lock")
        if name == NAMES[1]:
            req = manifest["dev-dependencies"][NAMES[0]]
            require(req == {"version": f"={VERSION}"}, "snapshot: protocol requirement mismatch")
            rows = [p for p in tomllib.loads(lock_bytes.decode())["package"] if p["name"] == NAMES[0]]
            require(len(rows) == 1 and rows[0]["version"] == VERSION
                    and rows[0].get("source") == "registry+https://github.com/rust-lang/crates.io-index"
                    and rows[0].get("checksum") == protocol_checksum,
                    "snapshot: locked protocol checksum or identity mismatch")
    row = {"name": name, "root": root, "version": VERSION, "archive_sha256": checksum,
           "lock_sha256": digest(lock_bytes), "license": expected_license, "members": classes}
    if name == NAMES[1]:
        row["locked_protocol_sha256"] = protocol_checksum
    return row


def inspect(repo, directory, expectations, expected_sha):
    data = expectations.read_bytes()
    require(digest(data) == expected_sha, "reviewed expectations digest mismatch")
    pin = json.loads(data, object_pairs_hook=unique_fields)
    require(set(pin) == {"base", "commit", "tree", "paths", "archives"}, "invalid expectations")
    for field in ("base", "commit", "tree"):
        require(re.fullmatch(r"[0-9a-f]{40}", pin[field]), f"invalid {field} object ID")
    commit = pin["commit"]
    for field, rev in [("commit", "HEAD"), ("tree", f"{commit}^{{tree}}")]:
        require(git(repo, "rev-parse", rev).decode().strip() == pin[field], f"wrong {field}")
    require(git(repo, "rev-list", "--parents", "-1", commit).decode().split() == [commit, pin["base"]],
            "wrong base or multiple parents")
    paths = git(repo, "diff-tree", "--no-renames", "--no-commit-id", "--name-only", "-r", "-z",
                pin["base"], commit).decode().split("\0")[:-1]
    require(sorted(paths) == sorted(pin["paths"]), "changed paths differ from reviewed inventory")
    roots = tuple(f"crates/{name}/" for name in NAMES)
    require(all(p == "Cargo.lock" or p.startswith(roots) for p in paths), "out-of-scope change")
    require(set(pin["archives"]) == set(NAMES), "expected exactly the three suppliers")
    require({p.name for p in directory.glob("*.crate")} == {f"{n}-{VERSION}.crate" for n in NAMES},
            "archive inventory differs from the three selected suppliers")
    verify = runpy.run_path(str(READER))["verify_archive"]
    rows = []
    for name in NAMES:
        rows.append(inspect_package(repo, commit, directory, name, pin["archives"][name],
                                    rows[0]["archive_sha256"] if rows else None, verify))
    return {"schema_id": "dev.supplier-archive-inspection.v1", "authority": "none",
            "scope": "local artifact inspection only", "product_authority": False,
            "publication_authority": False, "expectations_sha256": expected_sha,
            "base": pin["base"], "commit": commit, "tree": pin["tree"], "packages": rows}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for option in ("repo", "archives", "expectations"):
        parser.add_argument("--" + option, type=Path, required=True)
    parser.add_argument("--expected-sha256", required=True)
    args = parser.parse_args()
    try:
        receipt = inspect(args.repo, args.archives, args.expectations, args.expected_sha256)
    except (ValueError, KeyError, OSError, TypeError, subprocess.CalledProcessError, tarfile.TarError) as exc:
        sys.exit(f"supplier inspection refused: {exc}")
    print(json.dumps(receipt, indent=2))
