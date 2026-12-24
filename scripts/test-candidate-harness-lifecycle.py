#!/usr/bin/env python3
"""Adversarial characterization for candidate-harness owned directories."""

from __future__ import annotations

import json
import errno
import importlib.util
import os
import shlex
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / "scripts" / "candidate-harness-owned-dir.py"
SPEC = importlib.util.spec_from_file_location("candidate_harness_owned_dir", TOOL)
assert SPEC and SPEC.loader
LIFECYCLE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(LIFECYCLE)


def run(
    *args: str,
    expect: int = 0,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        [sys.executable, str(TOOL), *args],
        capture_output=True,
        text=True,
        check=False,
        env=env,
    )
    if result.returncode != expect:
        raise SystemExit(
            f"expected exit {expect}, got {result.returncode}: {args!r}\n{result.stdout}{result.stderr}"
        )
    return result


def reject(*args: str) -> None:
    result = subprocess.run(
        [sys.executable, str(TOOL), *args], capture_output=True, text=True, check=False
    )
    if result.returncode == 0:
        raise SystemExit(f"unsafe operation unexpectedly succeeded: {args!r}")


def check_source_snapshot_cleanup(root: Path, environment: dict[str, str]) -> None:
    """Exercise the actual outer EXIT trap without installing or running Cargo."""
    bash = shutil.which("bash")
    assert bash
    expected_manifest = LIFECYCLE.run_git(
        ["-C", str(ROOT), "show", "HEAD:Cargo.toml"], check=True, capture_output=True,
    ).stdout
    cases = (
        ("caller-root", 0, "", True),
        ("allocated-root", 0, "", False),
        ("child-failure", 42, "", False),
        ("caller-child-failure", 42, "", True),
        ("cleanup-failure", 0, "injected cleanup refusal", False),
        ("caller-cleanup-failure", 0, "injected cleanup refusal", True),
        ("both-failures", 42, "injected cleanup refusal", False),
        ("unsupported-cleanup", 0, "platform does not provide symlink-safe recursive deletion", False),
    )
    for name, child_status, refusal, caller_root in cases:
        case = root / f"outer-cleanup-{name}"
        case.mkdir()
        temporary = case / "temporary"
        temporary.mkdir()
        sentinel = temporary / "caller-owned"
        sentinel.write_bytes(b"preserve caller bytes\n")
        commands = case / "commands"
        commands.mkdir()
        removals = case / "removals.log"
        # Real allocation, snapshot, verification and removal all use the
        # lifecycle tool. Only selected child/removal failures are injected.
        python_shim = commands / "python3"
        python_shim.write_text(
            f"#!{bash}\n"
            f"if [[ \"${{1:-}}\" == {shlex.quote(str(TOOL))} && \"${{2:-}}\" == remove ]]; then\n"
            "  previous=\n"
            "  for argument in \"$@\"; do\n"
            f"    if [[ \"$previous\" == --purpose ]]; then printf '%s\\n' \"$argument\" >> {shlex.quote(str(removals))}; fi\n"
            "    previous=\"$argument\"\n"
            "  done\n"
            + (f"  printf '%s\\n' {shlex.quote(refusal)} >&2\n  exit 73\n" if refusal else "")
            + "fi\n"
            + f"exec {shlex.quote(sys.executable)} \"$@\"\n",
            encoding="utf-8",
        )
        python_shim.chmod(0o700)
        bash_shim = commands / "bash"
        bash_shim.write_text(
            f"#!{bash}\n"
            + (f"if [[ \"${{2:-}}\" == --internal ]]; then exit {child_status}; fi\n" if child_status else "")
            + f"exec {shlex.quote(bash)} \"$@\"\n",
            encoding="utf-8",
        )
        bash_shim.chmod(0o700)
        env = {
            **environment,
            "PATH": str(commands) + os.pathsep + environment.get("PATH", os.defpath),
            "TMPDIR": str(case if caller_root else temporary),
            "CANDIDATE_HARNESS_SNAPSHOT_PROBE": "1",
            "CANDIDATE_HARNESS_TEST_INJECTION": "1",
        }
        for key in ("CANDIDATE_HARNESS_TEST_ROOT", "CARGO_ALLOW_BIN", "WORK_DIR", "CONSUMER_DIR"):
            env.pop(key, None)
        if caller_root:
            env["CANDIDATE_HARNESS_TEST_ROOT"] = str(temporary)
        result = subprocess.run(
            [bash, str(ROOT / "scripts" / "source-candidate-smoke.sh")],
            cwd=ROOT, env=env, capture_output=True, text=True, check=False,
        )
        expected_status = child_status or (73 if refusal else 0)
        if result.returncode != expected_status:
            raise SystemExit(f"{name}: expected exit {expected_status}, got {result.returncode}\n{result.stdout}{result.stderr}")
        if sentinel.read_bytes() != b"preserve caller bytes\n":
            raise SystemExit(f"{name}: cleanup damaged caller sentinel")
        if "command not found" in result.stderr:
            raise SystemExit(f"{name}: cleanup command was unavailable: {result.stderr}")
        attempted = removals.read_text(encoding="utf-8").splitlines() if removals.exists() else []
        # A failed internal child may have refused ownership-checked cleanup.
        # Neither its snapshot nor an owned ancestor may erase that evidence.
        expected_removals = [] if child_status else ["source-candidate-snapshot"]
        if not child_status and not caller_root and not refusal:
            expected_removals.append("source-candidate-test-root")
        if attempted != expected_removals:
            raise SystemExit(f"{name}: unexpected removal order/parent bypass: {attempted!r}")
        remaining = [path for path in temporary.iterdir() if path != sentinel]
        if child_status or refusal:
            diagnostic = "child failed; retaining owned paths" if child_status else refusal
            if diagnostic not in result.stderr or len(remaining) != 1:
                raise SystemExit(f"{name}: failed child/cleanup lost its diagnostic or retained state")
            if caller_root:
                snapshots = remaining
                retained_owned = snapshots
            else:
                owned_root = remaining[0]
                if not owned_root.name.startswith("source-candidate-test-root."):
                    raise SystemExit(f"{name}: owned parent was removed")
                snapshots = list(owned_root.glob("source-candidate-snapshot.*"))
                retained_owned = [owned_root, *snapshots]
            if len(snapshots) != 1 or not snapshots[0].name.startswith("source-candidate-snapshot."):
                raise SystemExit(f"{name}: failed child/cleanup lost its snapshot")
            for retained in retained_owned:
                if not (retained / LIFECYCLE.MARKER).is_file():
                    raise SystemExit(f"{name}: refused directory lost its ownership marker")
            if (snapshots[0] / "Cargo.toml").read_bytes() != expected_manifest:
                raise SystemExit(f"{name}: retained snapshot lost its source bytes")
        elif remaining:
            raise SystemExit(f"{name}: successful cleanup left owned directories: {remaining!r}")
        if not child_status and "disposable snapshot ok" not in result.stdout:
            raise SystemExit(f"{name}: real internal snapshot probe did not run")
    print(f"source-candidate outer cleanup: {len(cases)} controlled paths passed")


def check_isolated_install_restore(root: Path) -> None:
    """Drive the installer through a failed install in a private checkout."""
    for conflict in (False, True):
        parent = root / f"install case {conflict}"
        repo = parent / "tester's checkout"
        temporary = root / f"tester's temporary {conflict}"
        if os.name != "nt":
            temporary /= 'literal "quotes" and \\ and \U0001f980'
        commands = repo / "commands"
        scripts = repo / "scripts"
        source = repo / "crates"
        default = repo / "target/exact-candidate-isolated-install"
        output = repo / "target/install attempt's result"
        for folder in (temporary, commands, scripts, source, default):
            folder.mkdir(parents=True)
        for script in ("candidate-harness-owned-dir.py", "candidate-harness-fields.sh",
                       "exact-candidate-isolated-install.sh"):
            shutil.copyfile(ROOT / "scripts" / script, scripts / script)
        (source / "original").write_bytes(b"original")
        (default / "consumed-rows.json").write_bytes(b"previous")
        (repo / "Cargo.lock").write_bytes(b"fixture")
        with tarfile.open(repo / "cargo-allow-1.crate", "w:gz") as archive:
            archive.add(repo / "Cargo.lock", arcname="cargo-allow-1/Cargo.lock")
        candidate = repo / "package's rows.json"
        candidate.write_text(json.dumps({
            "root_package_version": "1",
            "rows": [{"cargo_package_name": "cargo-allow", "cargo_package_version": "1"}],
        }), encoding="utf-8")
        # Stand in only for building the local registry and invoking Cargo.
        # No real installation or network request is made.
        (scripts / "exact-candidate-assemble-local-registry.py").write_text(
            "import sys, pathlib\n"
            "index = pathlib.Path(sys.argv[sys.argv.index('--output')+1]) / 'index'\n"
            "index.mkdir()\n"
            """(index / "root").write_text('{"name":"cargo-allow","vers":"1","cksum":"fixture"}')\n""",
            encoding="utf-8",
        )
        # Parse both generated Cargo configurations. JSON surrogate pairs
        # and slash-normalized Unix paths are not valid TOML path encodings.
        verifier = commands / "config.py"
        verifier.write_text(
            "import os, sys, tomllib\n"
            "from pathlib import Path\n"
            "home = Path(os.environ['CARGO_HOME'])\n"
            "config = tomllib.loads((home / 'config.toml').read_text(encoding='utf-8'))\n"
            "if sys.argv[1] == 'fetch':\n"
            "    path = config['patch']['crates-io']['cargo-allow']['path']\n"
            "    assert Path(path) == Path.cwd(), path\n"
            "else:\n"
            "    path = config['source']['candidate-local-registry']['local-registry']\n"
            "    assert (Path(path) / 'index/root').read_bytes(), path\n",
            encoding="utf-8",
        )
        cargo = commands / "cargo"
        cargo.write_text(
            "#!/usr/bin/env bash\nset -eu\n"
            'python3 "$(dirname "$0")/config.py" "$1"\n'
            "if [[ $1 == fetch ]]; then exit 0; fi\n"
            "[[ $1 == install && ! -e crates ]] || exit 91\n"
            + ("mkdir crates\nprintf new > crates/recreated\n" if conflict else "")
            + "echo 'controlled failure' >&2\nexit 42\n",
            encoding="utf-8",
        )
        cargo.chmod(0o700)
        env = {key: val for key, val in os.environ.items() if not key.startswith("GIT_")}
        env.update({
            "TMPDIR": str(temporary), "PATH": str(commands) + os.pathsep + os.environ["PATH"],
            "CANDIDATE_ARTIFACT": str(candidate), "PACKAGES_DIR": ".",
            "OUTPUT_DIR": str(output), "CARGO_NET_OFFLINE": "true",
            "GIT_CEILING_DIRECTORIES": str(root),
        })
        install = ["bash", "scripts/exact-candidate-isolated-install.sh"]
        # Neither a standalone directory nor a subdirectory of a different
        # checkout may prepare output or move the source tree.
        if conflict:
            LIFECYCLE.run_git(["init", "-q", str(parent)], check=True)
        refused = subprocess.run(install, cwd=repo, env=env, capture_output=True, text=True)
        assert refused.returncode == 1 and "its own checkout" in refused.stderr
        assert not output.exists() and (source / "original").read_bytes() == b"original"

        LIFECYCLE.run_git(["init", "-q", str(repo)], check=True)
        if not conflict:
            # Native Git can report C:/... while Git Bash uses /c/...
            # Delegate all repository queries except the absolute spelling.
            git = commands / "git"
            git.write_text(
                "#!/usr/bin/env bash\n"
                "if [[ $* == *--show-toplevel* ]]; then echo C:/checkout; exit 0; fi\n"
                'exec ' + shlex.quote(shutil.which("git")) + ' "$@"\n',
                encoding="utf-8",
            )
            git.chmod(0o700)
        result = subprocess.run(install, cwd=repo, env=env, capture_output=True, text=True)
        if result.returncode == 0 or "controlled failure" not in result.stderr:
            raise SystemExit(f"failed to exercise install refusal: {result.stdout}{result.stderr}")
        assert not any(temporary.iterdir())
        assert (default / "consumed-rows.json").read_bytes() == b"previous"
        assert sorted(path.name for path in default.iterdir()) == ["consumed-rows.json"]
        assert json.loads((output / "consumed-rows.json").read_bytes())[0]["index_checksum"] == "fixture"
        assert not (output / "isolated-install.receipt.json").exists()
        stashes = list(repo.glob("crates.cargo-allow-stash-*"))
        if conflict:
            stash, = stashes
            assert str(stash) in result.stderr and "Restore refused" in result.stderr
            assert (stash / "original").read_bytes() == b"original"
            assert [p.name for p in source.iterdir()] == ["recreated"]
            assert (source / "recreated").read_bytes() == b"new"
        else:
            assert "failed with exit 42" in result.stderr
            assert not stashes and (source / "original").read_bytes() == b"original"
    print("isolated install preserves prior outputs and both sides of a restore conflict")


def check_reserved_outputs(root: Path) -> None:
    repo = root / "harness output checkout"
    target = repo / "target"
    target.mkdir(parents=True)

    def prepare(lane: str, path: Path, *extra: str, refuse: bool = False) -> None:
        (reject if refuse else run)(
            "prepare-run", "--repository", str(repo), "--lane", lane,
            "--path", str(path), *extra,
        )

    for lane in ("install", "qualification", "rollback", "interop"):
        work = target / lane
        work.mkdir()
        sentinel = work / "user-file"
        sentinel.write_bytes(b"keep")
        consumer = root / "user consumer"
        options = ("--consumer", str(consumer)) if lane == "interop" else ()
        for forbidden in (root, repo, target, work, repo / "unrelated", target / ".." / "other"):
            prepare(lane, forbidden, *options, refuse=True)
        assert sentinel.read_bytes() == b"keep" and not consumer.exists()
        fresh = target / f"empty {lane}"
        fresh.mkdir()
        prepare(lane, fresh, *options)
        assert (fresh / ".candidate-run").is_dir()
        prepare(lane, fresh, *options, refuse=True)
        if lane == "interop":
            assert (consumer / "src").is_dir() and (consumer / "policy").is_dir()
            sentinel = consumer / "untouched"
            sentinel.write_bytes(b"consumer")
            other = root / "other interop"
            prepare(lane, other, *options, refuse=True)
            assert sentinel.read_bytes() == b"consumer" and not other.exists()
            prepare(lane, other, "--consumer", str(other), refuse=True)
            prepare(lane, other, "--consumer", str(target / "consumer"), refuse=True)
            assert not other.exists()
    rollback = root / "explicit rollback"
    older = rollback / "old-install" / "bin" / "cargo-allow"
    older.parent.mkdir(parents=True)
    older.write_bytes(b"retained executable")
    with_old = ("--old-binary", str(older))
    prepare("rollback", target / "unrelated", *with_old, refuse=True)
    for name in ("repository", "preimages", "clean-repository", "artifacts",
                 "exact-upgrade-rollback-journey.receipt.json.staged"):
        with tempfile.TemporaryDirectory(dir=rollback) as occupied:
            conflicting = Path(occupied) / name
            conflicting.write_bytes(b"original")
            prepare("rollback", Path(occupied), "--old-binary", str(conflicting), refuse=True)
            assert conflicting.read_bytes() == b"original"
            prepare("rollback", rollback, *with_old, refuse=True)
    prepare("rollback", rollback, *with_old)
    prepare("rollback", rollback, *with_old, refuse=True)
    assert older.read_bytes() == b"retained executable"
    aliased = target / "linked"
    outside = root / "outside"
    outside.mkdir()
    try:
        aliased.symlink_to(outside, target_is_directory=True)
    except (NotImplementedError, OSError):
        if os.name != "nt":
            raise
    else:
        (outside / "real").mkdir()
        prepare("rollback", aliased, refuse=True)
        prepare("qualification", aliased / "child", refuse=True)
        for lane in ("rollback", "interop"):
            extra = ("--consumer", str(root / "new consumer")) if lane == "interop" else ()
            prepare(lane, aliased / "child", *extra, refuse=True)
            prepare(lane, aliased / "real" / "child", *extra, refuse=True)
        assert sorted(outside.rglob("*")) == [outside / "real"]
    print("fresh install, qualification, interop and rollback directories preserve prior outputs")


with tempfile.TemporaryDirectory(prefix="cargo-allow-owned-dir-test.") as temporary:
    root = Path(temporary).resolve()
    check_reserved_outputs(root)
    allocation = json.loads(
        run("allocate", "--root", str(root), "--purpose", "positive").stdout
    )
    owned = Path(allocation["path"])
    (owned / "payload").write_text("owned\n", encoding="utf-8")
    reject(
        "remove", "--root", str(root), "--path", str(owned),
        "--purpose", "positive", "--token", "wrong",
    )
    if not (owned / "payload").is_file():
        raise SystemExit("marker mismatch removed owned payload")
    if __import__("shutil").rmtree.avoids_symlink_attacks:
        run(
            "remove", "--root", str(root), "--path", str(owned),
            "--purpose", "positive", "--token", allocation["token"],
        )
        if owned.exists():
            raise SystemExit("matching marker did not remove exact owned directory")

        # Deterministic child substitution between validation and deletion.
        race = json.loads(run("allocate", "--root", str(root), "--purpose", "race").stdout)
        race_path = Path(race["path"])
        (race_path / "sentinel").write_text("preserve\n", encoding="utf-8")
        original_rmtree = LIFECYCLE.shutil.rmtree
        original_safe = getattr(original_rmtree, "avoids_symlink_attacks", False)
        def substitute_child(path: Path, *args, **kwargs):
            moved = path.with_name(path.name + ".foreign")
            os.rename(path, moved)
            try:
                path.symlink_to(moved, target_is_directory=True)
            except OSError:
                os.rename(moved, path)
                raise
            return original_rmtree(path, *args, **kwargs)
        substitute_child.avoids_symlink_attacks = original_safe
        LIFECYCLE.shutil.rmtree = substitute_child
        try:
            try:
                LIFECYCLE.remove(root, race_path, "race", race["token"])
            except OSError as error:
                expected_errno = error.errno in {errno.EINVAL, errno.ENOTDIR, errno.ELOOP, errno.EPERM}
                # Python can attach filename after constructing this error,
                # changing str(error) while preserving its exact arguments.
                expected_message = (
                    error.args == ("Cannot call rmtree on a symbolic link",)
                    and error.filename in (None, race_path, str(race_path))
                )
                if not original_safe or not (expected_errno or expected_message):
                    raise
            except SystemExit:
                pass
            else:
                raise SystemExit("TOCTOU child substitution unexpectedly succeeded")
        finally:
            LIFECYCLE.shutil.rmtree = original_rmtree
        foreign = race_path.with_name(race_path.name + ".foreign")
        if not (foreign / "sentinel").is_file():
            raise SystemExit("TOCTOU substitution damaged foreign sentinel")
        if race_path.exists() and not race_path.is_symlink():
            raise SystemExit("TOCTOU substitution unexpectedly replaced race path")
        if race_path.is_symlink():
            race_path.unlink()
        original_rmtree(foreign)
    else:
        # The walker provides symlink-safe deletion where the stdlib does
        # not, so matching removal succeeds on Windows too.
        run(
            "remove", "--root", str(root), "--path", str(owned),
            "--purpose", "positive", "--token", allocation["token"],
        )
        if owned.exists():
            raise SystemExit("matching marker did not remove exact owned directory")

    # CI pre-creates the canonical package-set parent.  Allocation owns only
    # a fresh child and cleanup must leave that parent (and its inputs) intact.
    package_parent = root / "exact-candidate-package-set"
    package_parent.mkdir()
    (package_parent / "packages").mkdir()
    parent_sentinel = package_parent / "packages" / "candidate.crate"
    parent_sentinel.write_bytes(b"precreated\n")
    child = json.loads(
        run("allocate", "--root", str(package_parent), "--purpose", "exact-candidate-package-set").stdout
    )
    child_path = Path(child["path"])
    (child_path / "scratch").write_text("child\n", encoding="utf-8")
    if __import__("shutil").rmtree.avoids_symlink_attacks:
        run("remove", "--root", str(package_parent), "--path", str(child_path),
            "--purpose", "exact-candidate-package-set", "--token", child["token"])
        if child_path.exists():
            raise SystemExit("matching marker did not remove package-set child")
    else:
        run("remove", "--root", str(package_parent), "--path", str(child_path),
            "--purpose", "exact-candidate-package-set", "--token", child["token"])
        if child_path.exists():
            raise SystemExit("matching marker did not remove package-set child")
    if not package_parent.is_dir() or not parent_sentinel.is_file():
        raise SystemExit("parent cleanup removed pre-created package-set input")

    source_parent = root / "source-candidate-smoke"
    source_parent.mkdir()
    source_sentinel = source_parent / "source-candidate-smoke.receipt.json"
    source_sentinel.write_text("precreated\n", encoding="utf-8")
    source_child = json.loads(
        run("allocate", "--root", str(source_parent), "--purpose", "source-candidate-smoke").stdout
    )
    source_child_path = Path(source_child["path"])
    if __import__("shutil").rmtree.avoids_symlink_attacks:
        run("remove", "--root", str(source_parent), "--path", str(source_child_path),
            "--purpose", "source-candidate-smoke", "--token", source_child["token"])
        if source_child_path.exists():
            raise SystemExit("matching marker did not remove source-candidate child")
    else:
        run("remove", "--root", str(source_parent), "--path", str(source_child_path),
            "--purpose", "source-candidate-smoke", "--token", source_child["token"])
        if source_child_path.exists():
            raise SystemExit("matching marker did not remove source-candidate child")
    if not source_parent.is_dir() or source_sentinel.read_text(encoding="utf-8") != "precreated\n":
        raise SystemExit("source-candidate parent cleanup removed pre-created output")

    caller_repo = root / "caller-repo"
    caller_repo.mkdir()
    (caller_repo / "target").mkdir()
    caller_work = caller_repo / "target" / "source-candidate-smoke"
    run("validate-work", "--repository", str(caller_repo), "--target", str(caller_repo / "target"),
        "--path", str(caller_work))
    caller_work.mkdir(parents=True)
    reject("validate-work", "--repository", str(ROOT), "--target", str(ROOT / "target"),
           "--path", str(ROOT))
    reject("validate-work", "--repository", str(ROOT), "--target", str(ROOT / "target"),
           "--path", str(ROOT / "target"))
    caller_consumer = root / "caller-consumer"
    caller_consumer.mkdir()
    claimed = json.loads(
        run("claim", "--path", str(caller_consumer), "--purpose", "source-candidate-consumer").stdout
    )
    if Path(claimed["path"]) != caller_consumer:
        raise SystemExit("caller consumer claim changed the requested path")
    run("remove", "--root", str(caller_consumer.parent), "--path", str(caller_consumer),
        "--purpose", "source-candidate-consumer", "--token", claimed["token"])
    if caller_consumer.exists():
        raise SystemExit("claimed caller consumer was not removed")
    reject("validate-caller", "--repository", str(ROOT), "--path", str(ROOT))
    reject("validate-caller", "--repository", str(ROOT),
           "--path", str(ROOT / "crates" / "cargo-allow"))

    # Target aliases must be rejected before a harness can mkdir through them.
    run("validate-target", "--repository", str(ROOT), "--path", str(ROOT / "target"))
    alias_repo = root / "target-alias-repo"
    alias_repo.mkdir()
    alias_target = root / "target-alias-external"
    alias_target.mkdir()
    alias_sentinel = alias_target / "sentinel"
    alias_sentinel.write_text("preserve\n", encoding="utf-8")
    if hasattr(os, "symlink"):
        target_alias = alias_repo / "target"
        try:
            target_alias.symlink_to(alias_target, target_is_directory=True)
        except OSError:
            pass
        else:
            reject("validate-target", "--repository", str(alias_repo), "--path", str(target_alias))
            if alias_sentinel.read_text(encoding="utf-8") != "preserve\n":
                raise SystemExit("target alias validation changed external sentinel")

    # Restore collision characterization: the shell restore contract must
    # refuse to overwrite a destination that appeared while the stash exists.
    collision_stash = root / "collision.stash"
    collision_destination = root / "collision.destination"
    collision_stash.mkdir()
    (collision_stash / "source").write_text("stash\n", encoding="utf-8")
    collision_destination.mkdir()
    (collision_destination / "sentinel").write_text("preserve\n", encoding="utf-8")
    receipt = collision_destination / "source-candidate-smoke.receipt.json"
    try:
        LIFECYCLE.restore(collision_stash, collision_destination)
    except SystemExit:
        pass
    else:
        raise SystemExit("restore collision unexpectedly overwrote destination")
    if not (collision_stash / "source").is_file() or not (collision_destination / "sentinel").is_file():
        raise SystemExit("restore collision damaged stash or destination sentinel")
    if receipt.exists():
        raise SystemExit("restore collision left a misleading receipt")

    # Harness entrypoints reject broad/overlapping test roots before snapshot
    # allocation, even when probe mode is disabled.
    # `root` is the dedicated disposable valid case. Its broad parent must
    # remain rejected alongside repository/workspace/target/system roots.
    bad_roots = [ROOT, ROOT / "target", ROOT.parent, root.parent, Path(ROOT.anchor)]
    ancestor_sentinel = root.parent / ".cargo-allow-3509-root-sentinel"
    ancestor_sentinel.write_text("preserve\n", encoding="utf-8")
    # Earlier scenarios in this characterization may legitimately exercise
    # the harness at its default location; the assertion is that the
    # rejected roots create no NEW output, not that prior output is absent.
    default_output = ROOT / "target" / "exact-candidate-package-set"
    existed_before = default_output.exists()
    for script in ("exact-candidate-package-set.sh", "source-candidate-smoke.sh"):
        for bad_root in bad_roots:
            result = subprocess.run(
                ["bash", str(ROOT / "scripts" / script)], cwd=ROOT,
                env={**os.environ, "CANDIDATE_HARNESS_TEST_ROOT": str(bad_root)},
                capture_output=True, text=True, check=False,
            )
            if result.returncode == 0:
                raise SystemExit(f"{script} accepted unsafe test root {bad_root}")
        if not existed_before and default_output.exists():
            raise SystemExit("unsafe root validation created candidate output")
    if ancestor_sentinel.read_text(encoding="utf-8") != "preserve\n":
        raise SystemExit("unsafe ancestor root validation changed sentinel")
    ancestor_sentinel.unlink()

    # Inject a destination appearance after the helper's preflight check.
    rename = LIFECYCLE.os.rename
    injected = {"done": False}
    def race_rename(source: Path, destination: Path) -> None:
        if not injected["done"] and destination == root / "rename-race-destination":
            injected["done"] = True
            destination.mkdir()
            (destination / "sentinel").write_text("preserve\n", encoding="utf-8")
        return rename(source, destination)
    LIFECYCLE.os.rename = race_rename
    rename_stash = root / "rename-race-stash"
    rename_destination = root / "rename-race-destination"
    rename_stash.mkdir()
    (rename_stash / "source").write_text("stash\n", encoding="utf-8")
    try:
        try:
            LIFECYCLE.restore(rename_stash, rename_destination)
        except (FileExistsError, SystemExit):
            pass
        except OSError as error:
            if error.errno != errno.ENOTEMPTY:
                raise
        else:
            raise SystemExit("restore rename race unexpectedly succeeded")
    finally:
        LIFECYCLE.os.rename = rename
    if not (rename_stash / "source").is_file() or not (rename_destination / "sentinel").is_file():
        raise SystemExit("restore rename race damaged stash or destination")
    preexisting = root / "preexisting"
    preexisting.mkdir()
    sentinel = preexisting / "sentinel"
    sentinel.write_text("sentinel\n", encoding="utf-8")
    reject("allocate", "--root", str(root), "--purpose", "preexisting", "--durable")
    if sentinel.read_text(encoding="utf-8") != "sentinel\n":
        raise SystemExit("pre-existing sentinel changed")

    reject("remove", "--root", str(root), "--path", str(root), "--purpose", "root", "--token", "x")
    reject("remove", "--root", str(root), "--path", str(root.parent), "--purpose", "ancestor", "--token", "x")
    nested = preexisting / "nested"
    nested.mkdir()
    reject("remove", "--root", str(root), "--path", str(nested), "--purpose", "nested", "--token", "x")
    if hasattr(os, "symlink"):
        alias = root / "alias"
        try:
            alias.symlink_to(preexisting, target_is_directory=True)
        except OSError:
            pass
        else:
            reject("remove", "--root", str(root), "--path", str(alias), "--purpose", "alias", "--token", "x")
            if sentinel.read_text(encoding="utf-8") != "sentinel\n":
                raise SystemExit("symlink negative changed target sentinel")

    snapshot = json.loads(
        run("snapshot", "--root", str(root), "--repository", str(ROOT), "--purpose", "snapshot-auth").stdout
    )
    snap_path = snapshot["path"]
    run("verify", "--root", str(root), "--path", snap_path, "--purpose", "snapshot-auth",
        "--token", snapshot["token"], "--git-head", snapshot["git_head"], "--repository", str(ROOT))
    reject("verify", "--root", str(root), "--path", snap_path, "--purpose", "snapshot-auth",
           "--token", snapshot["token"], "--git-head", "forged", "--repository", str(ROOT))
    reject("verify", "--root", str(root), "--path", str(root), "--purpose", "snapshot-auth",
           "--token", snapshot["token"], "--git-head", snapshot["git_head"], "--repository", str(ROOT))
    run("remove", "--root", str(root), "--path", snap_path,
        "--purpose", "snapshot-auth", "--token", snapshot["token"])

    poison_root = root / "poisoned-git-environment"
    poison_root.mkdir()
    poisoned_git_env = {
        **os.environ,
        "GIT_DIR": str(poison_root / "foreign.git"),
        "GIT_WORK_TREE": str(poison_root / "foreign-worktree"),
        "GIT_COMMON_DIR": str(poison_root / "foreign-common"),
        "GIT_INDEX_FILE": str(poison_root / "foreign-index"),
        "GIT_OBJECT_DIRECTORY": str(poison_root / "foreign-objects"),
        "GIT_ALTERNATE_OBJECT_DIRECTORIES": str(poison_root / "alternate-objects"),
        "GIT_CEILING_DIRECTORIES": str(poison_root),
        "GIT_DISCOVERY_ACROSS_FILESYSTEM": "0",
    }

    if __import__("shutil").rmtree.avoids_symlink_attacks:
        check_isolated_install_restore(root)
        check_source_snapshot_cleanup(root, poisoned_git_env)
        # Exercise both real outer shells. A space used to split the
        # verified snapshot path from the token and selected Git commit.
        probe_root = root / "owner's snapshot directory"
        probe_root.mkdir()
        for script in ("exact-candidate-package-set.sh", "source-candidate-smoke.sh"):
            result = subprocess.run(
                ["bash", str(ROOT / "scripts" / script)],
                cwd=ROOT,
                env={**poisoned_git_env, "CANDIDATE_HARNESS_SNAPSHOT_PROBE": "1", "CANDIDATE_HARNESS_TEST_INJECTION": "1", "CANDIDATE_HARNESS_TEST_ROOT": str(probe_root), "CANDIDATE_HARNESS_TOKEN": "forged", "CANDIDATE_HARNESS_ROOT": str(ROOT), "CANDIDATE_HARNESS_OUTPUT_ROOT": str(ROOT), "CANDIDATE_HARNESS_GIT_HEAD": "forged"},
                capture_output=True,
                text=True,
                check=False,
            )
            if result.returncode != 0 or "disposable snapshot ok" not in result.stdout:
                raise SystemExit(f"snapshot probe failed for {script}:\n{result.stdout}{result.stderr}")

            if list(probe_root.iterdir()):
                raise SystemExit(f"snapshot ownership cleanup failed for {script}")
        # CI supplies the checkout root as PACKAGE_INPUT_DIR.  The package
        # harness must stage its crate inputs into the snapshot-local target,
        # with digest/provenance evidence, before entering the snapshot.
        package_input = root / "ci-checkout"
        package_dir = package_input / "target" / "package-candidate-smoke" / "packages"
        package_dir.mkdir(parents=True)
        (package_dir / "candidate.crate").write_bytes(b"candidate-input\n")
        result = subprocess.run(
            ["bash", str(ROOT / "scripts" / "exact-candidate-package-set.sh")],
            cwd=ROOT,
            env={**poisoned_git_env, "SKIP_PACKAGE": "1", "PACKAGE_INPUT_DIR": str(package_input),
                 "CANDIDATE_HARNESS_SNAPSHOT_PROBE": "1", "CANDIDATE_HARNESS_TEST_INJECTION": "1",
                 "CANDIDATE_HARNESS_TEST_ROOT": str(root)},
            capture_output=True, text=True, check=False,
        )
        if result.returncode != 0 or "disposable snapshot ok" not in result.stdout:
            raise SystemExit(f"checkout-root package staging probe failed:\n{result.stdout}{result.stderr}")

    work = json.loads(
        run(
            "worktree",
            "--root",
            str(root),
            "--repository",
            str(ROOT),
            "--purpose",
            "worktree-auth",
            env=poisoned_git_env,
        ).stdout
    )
    work_path = Path(work["path"])
    observed = subprocess.run(
        ["git", "-C", str(work_path), "rev-parse", "HEAD"],
        capture_output=True, text=True, check=False,
    )
    if observed.returncode != 0 or observed.stdout.strip() != work["git_head"]:
        raise SystemExit(f"worktree HEAD drifted from {work['git_head']}: {observed.stdout}{observed.stderr}")
    reject("worktree", "--root", str(root), "--repository", str(ROOT),
           "--purpose", "worktree-auth", "--head", "forged")
    reject("worktree-remove", "--root", str(root), "--path", str(work_path),
           "--purpose", "worktree-auth", "--token", "wrong")
    reject("remove", "--root", str(root), "--path", str(work_path),
           "--purpose", "worktree-auth", "--token", work["token"])
    if not (work_path / ".candidate-harness-owner.json").is_file():
        raise SystemExit("worktree lost its ownership marker")
    run(
        "worktree-remove",
        "--root",
        str(root),
        "--path",
        str(work_path),
        "--purpose",
        "worktree-auth",
        "--token",
        work["token"],
        env=poisoned_git_env,
    )
    if work_path.exists():
        raise SystemExit("worktree removal left its directory behind")
    listed = subprocess.run(
        ["git", "-C", str(ROOT), "worktree", "list", "--porcelain"],
        capture_output=True, text=True, check=False,
    )
    if listed.returncode != 0:
        raise SystemExit(
            f"git worktree list failed while checking cleanup:\n{listed.stdout}{listed.stderr}"
        )
    if str(work_path) in listed.stdout:
        raise SystemExit("worktree removal left stale registration")
    reject("worktree-remove", "--root", str(root), "--path", str(work_path),
           "--purpose", "worktree-auth", "--token", work["token"])

# A post-registration HEAD mismatch calls fail(), which raises SystemExit.
# The harness must still remove the Git registration and directory before
# propagating that terminal result.
with tempfile.TemporaryDirectory(
    prefix="cargo-allow-worktree-drift-cleanup."
) as drift_temporary:
    drift_root = Path(drift_temporary).resolve()
    expected_head = "a" * 40
    observed_head = "b" * 40
    removed_worktrees: list[Path] = []
    original_run_git = LIFECYCLE.run_git

    def drifting_run_git(arguments: list[str], **kwargs):
        command = arguments[2:]
        if command[:3] == ["worktree", "add", "--detach"]:
            directory = Path(command[3])
            directory.mkdir()
            return subprocess.CompletedProcess(
                ["git", *arguments], 0, stdout="", stderr=""
            )
        if command == ["rev-parse", "HEAD"]:
            return subprocess.CompletedProcess(
                ["git", *arguments], 0, stdout=observed_head + "\n", stderr=""
            )
        if command[:3] == ["worktree", "remove", "--force"]:
            directory = Path(command[3])
            __import__("shutil").rmtree(directory)
            removed_worktrees.append(directory)
            return subprocess.CompletedProcess(
                ["git", *arguments], 0, stdout="", stderr=""
            )
        raise AssertionError(f"unexpected synthetic Git command: {arguments!r}")

    LIFECYCLE.run_git = drifting_run_git
    try:
        try:
            LIFECYCLE.worktree(
                drift_root, ROOT, "worktree-drift-cleanup", expected_head
            )
        except SystemExit:
            pass
        else:
            raise SystemExit("post-registration worktree drift unexpectedly succeeded")
    finally:
        LIFECYCLE.run_git = original_run_git
    if len(removed_worktrees) != 1 or removed_worktrees[0].exists():
        raise SystemExit("post-registration worktree drift did not clean up exactly once")

# A refusal inside the deletion walker must not unlink the ownership marker
# first: the operator's retry has to load the marker and refuse the same entry
# again instead of failing on a now-unmarked directory.
with tempfile.TemporaryDirectory(prefix="cargo-allow-marker-order.") as order_temporary:
    order_root = Path(order_temporary).resolve()
    order_allocation = json.loads(
        run("allocate", "--root", str(order_root), "--purpose", "marker-order").stdout
    )
    order_owned = Path(order_allocation["path"])
    (order_owned / "payload").write_text("owned\n", encoding="utf-8")
    original_scandir = LIFECYCLE.os.scandir
    original_chmod = LIFECYCLE.os.chmod

    class MarkerFirstScandir:
        """Yield the ownership marker before every other entry."""

        def __init__(self, path):
            self._entries = list(original_scandir(path))

        def __enter__(self):
            self._entries.sort(key=lambda entry: entry.name != LIFECYCLE.MARKER)
            return iter(self._entries)

        def __exit__(self, *exc_info):
            self._entries.clear()
            return False

    def refusing_chmod(path, mode):
        if Path(path).name == "payload":
            raise PermissionError(errno.EACCES, "simulated refusal", str(path))
        return original_chmod(path, mode)

    LIFECYCLE.os.scandir = MarkerFirstScandir
    LIFECYCLE.os.chmod = refusing_chmod
    try:
        try:
            LIFECYCLE.remove_tree(order_owned, owned_root=True)
        except (SystemExit, OSError):
            pass
        else:
            raise SystemExit("marker-order refusal unexpectedly succeeded")
    finally:
        LIFECYCLE.os.scandir = original_scandir
        LIFECYCLE.os.chmod = original_chmod
    if not (order_owned / LIFECYCLE.MARKER).is_file():
        raise SystemExit("refusal unlinked the ownership marker before the refused entry")
    if not (order_owned / "payload").is_file():
        raise SystemExit("marker-order refusal deleted owned payload")
    LIFECYCLE.remove(order_root, order_owned, "marker-order", order_allocation["token"])
    if order_owned.exists():
        raise SystemExit("marker-order recovery did not remove the owned directory")

print("ok candidate harness owned-directory containment")
