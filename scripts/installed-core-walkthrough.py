#!/usr/bin/env python3
"""Exercise the installed 0.2 core on a private, disposable Git repository."""

from __future__ import annotations

from datetime import date, datetime, timedelta, timezone
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import tomllib


ROOT = Path(__file__).resolve().parent.parent
GUIDE = ROOT / "docs/how-to/check-installed-candidate.md"
ORACLE = ROOT / "crates/cargo-allow/src/cli/installed_core_v2.json"
SOURCE = "pub fn load(value: Option<u8>) -> u8 { value.unwrap() }\n"
REPAIRED = SOURCE.replace("unwrap()", "unwrap_or_default()")
POLICY = "policy/allow.toml"
COMMANDS = (
    "--version", "doctor", "audit", "audit --format json", "init --dry-run", "init",
    "check --mode no-new", "check --mode no-new --format json",
    "worklist", "worklist --format json",
    "why --kind panic --path src/lib.rs --line 1",
    "why --kind panic --path src/lib.rs --line 1 --format json",
    "check --mode no-new", "check --mode no-new --format json", "list",
)
LIMITATIONS = ["#2466: external adoption unproven", "#3151: exhaustive installed examples unproven"]


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def sha(data: bytes) -> str:
    return "sha256:" + hashlib.sha256(data).hexdigest()


def normalize_root(raw: bytes, root: Path) -> str:
    """Redact the full POSIX argument and its JSON spelling before plain paths."""
    path = str(root)
    quoted = "'" + path.replace("'", "'\\''") + "'"
    value = raw.decode()
    for spelling in (quoted, path):
        value = value.replace(json.dumps(spelling, ensure_ascii=False)[1:-1], "<ROOT>")
        value = value.replace(spelling, "<ROOT>")
    return value


def observe(binary: Path) -> list[dict]:
    """Never execute guide text. Stage only the two files in the example."""
    binary = binary.resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="installed-core-") as directory:
        scratch = Path(directory).resolve()
        require(not scratch.is_relative_to(ROOT), "walkthrough must run outside the checkout")
        root = scratch / "repository"
        root.mkdir()
        # Doctor reports optional tools on PATH. Test the installed core
        # without importing the operator's tool set into the transcript.
        tools = scratch / "bin"
        require(os.pathsep not in str(tools), "choose a temporary directory without a PATH separator")
        tools.mkdir()
        git_path = shutil.which("git")
        if git_path is None:
            raise ValueError("the installed walkthrough requires Git")
        (tools / "git").symlink_to(Path(git_path).resolve(strict=True))
        env = {"PATH": str(tools), "LC_ALL": "C", "NO_COLOR": "1",
               "GIT_CONFIG_NOSYSTEM": "1", "GIT_CONFIG_GLOBAL": os.devnull,
               "GIT_TERMINAL_PROMPT": "0"}

        def git(*args: str) -> bytes:
            return subprocess.run(["git", *args], cwd=root, env=env, check=True,
                                  capture_output=True, timeout=20).stdout

        git("init", "-q")
        (root / "src").mkdir()
        source = root / "src/lib.rs"
        source.write_bytes(SOURCE.encode())
        git("add", "--", "src/lib.rs")
        policy = root / POLICY
        records = []
        original = None
        started = datetime.now(timezone.utc).date()
        for index, command in enumerate(COMMANDS):
            if index == 6:
                git("add", "--", POLICY)
            if index == 12:
                source.write_bytes(REPAIRED.encode())
            process = subprocess.run([str(binary), *command.split()], env=env, cwd=root,
                                     capture_output=True, timeout=30)
            require(process.returncode == (1 if index in (6, 7) else 0),
                    f"step {index + 1} ({command}) exited {process.returncode}")
            require(not source.is_symlink() and source.read_bytes() ==
                    (SOURCE if index < 12 else REPAIRED).encode(), "command changed example source")
            require(not policy.is_symlink() and not policy.parent.is_symlink(), "linked policy")
            if index == 5:
                original = policy.read_bytes()
                row, = tomllib.loads(original.decode())["allow"]
                created = date.fromisoformat(row["created"])
                review = date.fromisoformat(row["review_after"])
                require(started <= created <= datetime.now(timezone.utc).date()
                        and review == created + timedelta(days=365), "starter dates differ")
            require((policy.read_bytes() if policy.exists() else None) == original,
                    "unexpected policy change")
            files = {p.relative_to(root).as_posix() for p in root.rglob("*")
                     if p.relative_to(root).parts[0] not in (".git", "target")
                     and (p.is_symlink() or not p.is_dir())}
            require(files == ({"src/lib.rs"} if index < 5 else {"src/lib.rs", POLICY}),
                    "unexpected file set")
            tracked = git("ls-files", "-z").split(b"\0")[:-1]
            require(tracked == ([b"src/lib.rs"] if index < 6 else [POLICY.encode(), b"src/lib.rs"]),
                    "unexpected Git inventory")

            def portable(raw: bytes) -> str:
                value = normalize_root(raw, root)
                if original is not None:
                    value = value.replace(created.isoformat(), "<CREATED>")
                    value = value.replace(review.isoformat(), "<REVIEW>")
                return value

            records.append({"command": "cargo-allow " + command, "exit_code": process.returncode,
                            "stdout": portable(process.stdout).splitlines(keepends=True),
                            "stderr": portable(process.stderr).splitlines(keepends=True),
                            "source": sha(source.read_bytes()),
                            "policy": "absent" if original is None else sha(portable(original).encode()),
                            "tracked": [name.decode() for name in tracked]})
        return records


def write_experience(binary: Path, output: Path, journey: dict, journey_bytes: bytes) -> None:
    """Run only after the qualification owner has admitted this exact executable."""
    guide = GUIDE.read_bytes()
    oracle = json.loads(ORACLE.read_bytes())
    commands = ["cargo-allow " + command for command in COMMANDS]
    require([line for line in guide.decode().splitlines() if line.startswith("cargo-allow ")]
            == commands and sha(guide) == oracle["documentation_digest"],
            "installed walkthrough guide changed, review its commands and expected output")
    for key in ("journey_steps", "artifact_schema_results"):
        require(journey[key] == oracle[key], f"installed lifecycle {key} differs")
    require(sha(binary.read_bytes()) == journey["installed_executable_digest"],
            "selected binary changed before the walkthrough")
    observations = observe(binary)
    require(sha(binary.read_bytes()) == journey["installed_executable_digest"]
            and GUIDE.read_bytes() == guide and json.loads(ORACLE.read_bytes()) == oracle,
            "walkthrough inputs changed during execution")
    require(len(observations) == len(oracle["commands"]) == len(commands), "missing walkthrough step")
    for expected, observed in zip(oracle["commands"], observations, strict=True):
        for key in sorted(set(observed) | set(expected)):
            require(key in expected and key in observed and expected[key] == observed[key],
                    f"{observed['command']}: {key} differs from the reviewed walkthrough")
    original = {
        "schema_id": "cargo-allow.release-experience-input.v2", "schema_version": 2,
        "candidate_digest": journey["candidate_artifact_digest"],
        "install_digest": journey["isolated_install_receipt_digest"],
        "journey_digest": sha(journey_bytes),
        "binary_digest": journey["installed_executable_digest"],
        "documentation_digest": sha(guide), "commands": observations,
    }
    raw = (json.dumps(original, ensure_ascii=False, indent=2) + "\n").encode()
    receipt = {
        "schema_id": "cargo-allow.release-experience.v2", "schema_version": 2,
        "scope": "installed_core_0_2", "result": "complete",
        "repository_commit": journey["repository_commit"], "repository_tree": journey["repository_tree"],
        "input_digest": sha(raw), "limitations": LIMITATIONS,
    }
    output.mkdir()
    for name, data in (("check-installed-candidate.md", guide), ("experience-input.json", raw),
                       ("release-experience.json", (json.dumps(receipt, indent=2) + "\n").encode())):
        with (output / name).open("xb") as stream:
            stream.write(data)
    print(f"installed core: {len(observations)} commands matched, including two expected failures")
