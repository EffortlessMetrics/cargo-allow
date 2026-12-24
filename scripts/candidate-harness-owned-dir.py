#!/usr/bin/env python3
"""Allocate and remove marker-owned release-harness directories."""

from __future__ import annotations

import argparse
import errno
import json
import os
import secrets
import shutil
import stat
import subprocess
import tarfile
import tempfile
from io import BytesIO
from pathlib import Path

MARKER = ".candidate-harness-owner.json"
REPARSE_POINT = 0x400
GIT_REPOSITORY_ENVIRONMENT_VARIABLES = (
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_CEILING_DIRECTORIES",
    "GIT_DISCOVERY_ACROSS_FILESYSTEM",
)
GIT_SUBPROCESS_ENVIRONMENT = os.environ.copy()
for variable in GIT_REPOSITORY_ENVIRONMENT_VARIABLES:
    GIT_SUBPROCESS_ENVIRONMENT.pop(variable, None)


def run_git(arguments: list[str], **kwargs):
    return subprocess.run(
        ["git", *arguments],
        env=GIT_SUBPROCESS_ENVIRONMENT,
        **kwargs,
    )


def fail(message: str) -> None:
    raise SystemExit(f"candidate-harness-owned-dir: {message}")


def is_reparse_point(path: Path) -> bool:
    if path.is_symlink():
        return True
    attributes = getattr(path.lstat(), "st_file_attributes", 0)
    return bool(attributes & REPARSE_POINT)


def canonical_existing(path: Path, label: str) -> Path:
    if not str(path).strip() or not path.exists() or is_reparse_point(path):
        fail(f"{label} must be an existing non-symlink directory: {path}")
    resolved = path.resolve(strict=True)
    if not resolved.is_dir():
        fail(f"{label} must be a directory: {resolved}")
    return resolved


def validate_test_root(root: Path, repository: Path) -> Path:
    allowed = canonical_existing(root, "test root")
    repo = canonical_existing(repository, "repository")
    target = repo / "target"
    system_temp = Path(tempfile.gettempdir()).resolve(strict=True)
    if allowed == system_temp:
        fail(f"test root must be a dedicated child, not system temporary root: {allowed}")
    if allowed == repo or repo in allowed.parents or allowed in repo.parents:
        fail(f"test root overlaps repository: {allowed}")
    if target.exists() and (allowed == target or target in allowed.parents or allowed in target.parents):
        fail(f"test root overlaps repository target: {allowed}")
    if allowed.parent == allowed:
        fail(f"test root must not be filesystem root: {allowed}")
    return allowed


def validate_contained_directory(root: Path, directory: Path) -> Path:
    allowed = canonical_existing(root, "allowed root")
    resolved = canonical_existing(directory, "directory")
    try:
        resolved.relative_to(allowed)
    except ValueError as error:
        fail(f"directory must be contained under {allowed}: {resolved}")
    return resolved


def validate_target(repository: Path, target: Path) -> None:
    repo = canonical_existing(repository, "repository")
    expected = repo / "target"
    if target.absolute() != expected.absolute():
        fail(f"target must be the repository target directory: {target}")
    if not target.exists():
        return
    if is_reparse_point(target):
        fail(f"target must not be a symlink or reparse point: {target}")
    if not target.is_dir():
        fail(f"target must be a directory: {target}")
    resolved = target.resolve(strict=True)
    try:
        resolved.relative_to(repo)
    except ValueError as error:
        fail(f"target must be contained under repository: {resolved}")


def validate_caller_directory(path: Path, repository: Path) -> Path:
    repo = canonical_existing(repository, "repository")
    candidate = path.absolute()
    if candidate.exists():
        if is_reparse_point(candidate) or not candidate.is_dir():
            fail(f"caller directory must be a non-symlink directory: {candidate}")
        resolved = candidate.resolve(strict=True)
    else:
        resolved = canonical_existing(candidate.parent, "caller directory parent") / candidate.name
    if resolved == repo or repo in resolved.parents or resolved in repo.parents:
        fail(f"caller directory overlaps repository: {resolved}")
    return resolved


def validate_work_directory(path: Path, repository: Path, target: Path) -> Path:
    repo = canonical_existing(repository, "repository")
    target_root = canonical_existing(target, "target")
    candidate_path = path.absolute()
    if candidate_path.exists():
        if is_reparse_point(candidate_path) or not candidate_path.is_dir():
            fail(f"work directory must be a non-symlink directory: {candidate_path}")
        candidate = candidate_path.resolve(strict=True)
    else:
        candidate = canonical_existing(candidate_path.parent, "work directory parent") / candidate_path.name
    if candidate == repo or candidate in repo.parents:
        fail(f"work directory overlaps repository root or ancestor: {candidate}")
    if candidate == target_root or target_root not in candidate.parents:
        fail(f"work directory must be a strict child of target: {candidate}")
    return candidate


def prepare_run(repository: Path, path: Path, lane: str, consumer: Path | None = None,
                old_binary: Path | None = None) -> None:
    """Reserve fresh outputs without resetting a caller's existing directory.

    All checks precede directory creation. An explicit rollback binary may
    already live in the work directory, outside this run's output names.
    """
    repo = canonical_existing(repository, "repository")
    target = repo / "target"
    validate_target(repo, target)
    if (consumer is not None) != (lane == "interop") or (old_binary and lane != "rollback"):
        fail("unexpected consumer or rollback input for this run")

    def reject_aliases(raw: Path) -> None:
        # Checking only the final directory would let an intermediate link
        # redirect a repository path into an unrelated location. macOS puts
        # system temporary files below the /tmp and /var aliases.
        for parent in raw.absolute().parents:
            if parent == repo:
                break
            if parent in (Path("/tmp"), Path("/var")) and parent.resolve() == Path("/private") / parent.name:
                break
            if os.path.lexists(parent) and is_reparse_point(parent):
                fail(f"indirect path through {parent}: {raw}")

    def destination(raw: Path, label: str, *, external: bool) -> Path:
        reject_aliases(raw)
        if not raw.name or ".." in raw.parts or raw.is_symlink():
            fail(f"{label} requires a dedicated directory without links or '..': {raw}")
        candidate = raw.absolute()
        if candidate.exists():
            resolved = canonical_existing(candidate, label)
        else:
            resolved = canonical_existing(candidate.parent, f"{label} parent") / candidate.name
        if resolved.parent == resolved or resolved == repo or resolved in repo.parents:
            fail(f"{label} overlaps the checkout or its ancestors: {raw}")
        if external:
            return validate_caller_directory(candidate, repo)
        if repo in resolved.parents or lane in ("install", "qualification"):
            return validate_work_directory(candidate, repo, target)
        return validate_caller_directory(candidate, repo)

    work = destination(path, "work directory", external=False)
    other = destination(consumer, "consumer directory", external=True) if consumer else None
    if other and (other == work or other in work.parents or work in other.parents):
        fail("consumer and work directories must be disjoint")
    if other and other.exists() and any(other.iterdir()):
        fail(f"choose a new or empty CONSUMER_DIR, preserving {other}")

    retained = None
    if old_binary:
        reject_aliases(old_binary)
        if not old_binary.is_file() or is_reparse_point(old_binary):
            fail("OLD_BIN must be a regular non-symlink file")
        source = old_binary.resolve(strict=True)
        if work not in source.parents:
            fail(f"OLD_BIN must be under {work}")
        retained = work / source.relative_to(work).parts[0]
        if retained.name.casefold() in {
            "clean-repository", "repository", "artifacts", "preimages", ".candidate-run",
            "exact-upgrade-rollback-journey.receipt.json",
            "exact-upgrade-rollback-journey.receipt.json.staged",
        } or is_reparse_point(retained):
            fail("OLD_BIN overlaps an output path or an alias")
    if work.exists() and any(child != retained for child in work.iterdir()):
        variable = "OUTPUT_DIR" if lane in ("install", "qualification") else "WORK_DIR"
        fail(f"choose a fresh {variable}, preserving the existing contents of {work}")

    # Creation is exclusive even if two runs passed the same empty-path check.
    try:
        if not work.exists():
            work.mkdir(mode=0o700)
        (work / ".candidate-run").mkdir(mode=0o700)
        if other:
            if not other.exists():
                other.mkdir(mode=0o700)
            (other / "src").mkdir(mode=0o700)
            (other / "policy").mkdir(mode=0o700)
    except OSError as error:
        fail(f"cannot reserve fresh run directories, existing files preserved: {error}")


def claim(directory: Path, purpose: str) -> tuple[Path, str]:
    validate_purpose(purpose)
    owned = canonical_existing(directory, "claim directory")
    if any(owned.iterdir()):
        fail(f"refusing to claim non-empty directory: {owned}")
    token = secrets.token_hex(32)
    write_marker(owned, purpose, token, caller_claim=True)
    return owned, token


def validate_purpose(purpose: str) -> None:
    if not purpose or any(character not in "abcdefghijklmnopqrstuvwxyz0123456789-" for character in purpose):
        fail(f"invalid purpose {purpose!r}")


def write_marker(directory: Path, purpose: str, token: str, **metadata: object) -> None:
    marker = directory / MARKER
    marker.write_text(json.dumps({"purpose": purpose, "token": token, **metadata}) + "\n", encoding="utf-8")
    os.chmod(directory, stat.S_IRWXU)
    os.chmod(marker, stat.S_IRUSR | stat.S_IWUSR)


def allocate(root: Path, purpose: str, durable: bool) -> tuple[Path, str]:
    validate_purpose(purpose)
    allowed = canonical_existing(root, "allowed root")
    directory = allowed / purpose if durable else Path(tempfile.mkdtemp(prefix=f"{purpose}.", dir=allowed))
    if durable:
        try:
            directory.mkdir(mode=0o700)
        except FileExistsError:
            fail(f"refusing pre-existing durable directory: {directory}")
    token = secrets.token_hex(32)
    write_marker(directory, purpose, token)
    return directory.resolve(strict=True), token


def load_marker(directory: Path) -> dict[str, object]:
    try:
        marker = directory / MARKER
        if marker.is_symlink():
            fail(f"refusing symlink marker: {marker}")
        value = json.loads(marker.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        fail(f"missing or malformed ownership marker for {directory}: {error}")
    if not isinstance(value, dict):
        fail(f"ownership marker must be an object: {directory / MARKER}")
    return value


def remove_tree(directory: Path, *, owned_root: bool = False) -> None:
    """Delete a tree, refusing symlinks and reparse points (best effort).

    shutil.rmtree guarantees symlink-safe traversal only where
    avoids_symlink_attacks is true. Elsewhere this walker refuses symlinks and
    reparse points before descending or deleting, which protects against
    aliases that already exist in the tree.

    This is NOT the stdlib guarantee: the checks and the following
    scandir/chmod/unlink calls are path-based, so an entry swapped for a
    symlink or junction between the check and its use is still followed.
    Callers must only use this on directories no untrusted process can modify
    concurrently.

    With owned_root, the ownership marker is removed last, so a refusal on any
    other entry leaves a retryable, still-marked directory behind.
    """
    with os.scandir(directory) as entries:
        for entry in entries:
            metadata = entry.stat(follow_symlinks=False)
            if entry.is_symlink() or bool(getattr(metadata, "st_file_attributes", 0) & REPARSE_POINT):
                fail(f"refusing symlink or reparse point during deletion: {entry.path}")
            if owned_root and entry.name == MARKER:
                continue
            if entry.is_dir(follow_symlinks=False):
                remove_tree(Path(entry.path))
            else:
                os.chmod(entry.path, stat.S_IWRITE)
                os.unlink(entry.path)
    if owned_root:
        os.unlink(directory / MARKER)
    os.rmdir(directory)


def remove(root: Path, directory: Path, purpose: str, token: str) -> None:
    validate_purpose(purpose)
    allowed = canonical_existing(root, "allowed root")
    if not directory.exists() or directory.is_symlink():
        fail(f"owned directory must exist and must not be a symlink: {directory}")
    resolved = directory.resolve(strict=True)
    if resolved.parent != allowed:
        fail(f"owned directory must be a direct child of {allowed}: {resolved}")
    marker = load_marker(resolved)
    if marker.get("worktree") is True:
        fail(f"use worktree-remove for worktree directories: {resolved}")
    if (
        resolved.name != purpose
        and not resolved.name.startswith(f"{purpose}.")
        and marker.get("caller_claim") is not True
    ):
        fail(f"owned directory name does not match purpose {purpose!r}: {resolved.name}")
    if marker.get("purpose") != purpose or marker.get("token") != token:
        fail(f"ownership marker mismatch for {resolved}")
    if resolved.resolve(strict=True).parent != canonical_existing(root, "allowed root"):
        fail(f"owned directory parent changed before deletion: {resolved}")
    if shutil.rmtree.avoids_symlink_attacks:
        shutil.rmtree(resolved)
    else:
        remove_tree(resolved, owned_root=True)


def restore(stash: Path, destination: Path) -> None:
    if not stash.exists() or stash.is_symlink() or not stash.is_dir():
        fail(f"restore stash must be an existing non-symlink directory: {stash}")
    if destination.exists() or destination.is_symlink():
        fail(f"refusing to overwrite existing restore destination: {destination}")
    destination.parent.mkdir(parents=True, exist_ok=True)
    try:
        os.rename(stash, destination)
    except OSError as error:
        # Stash roots live under the system temp directory while
        # destinations live under the repository's target/ tree; on runner
        # images where those are different filesystems, os.rename raises
        # EXDEV ("Invalid cross-device link"). Fall back to a copy+delete
        # move, which preserves the guard above (the destination did not
        # exist) and the stash's contents.
        if error.errno != errno.EXDEV:
            raise
        shutil.copytree(stash, destination, symlinks=True)
        shutil.rmtree(stash)


def snapshot(root: Path, repository: Path, purpose: str) -> tuple[Path, str, str]:
    repo = canonical_existing(repository, "repository")
    directory, token = allocate(root, purpose, False)
    try:
        head = run_git(
            [ "-C", str(repo), "rev-parse", "HEAD"],
            check=True, capture_output=True, text=True,
        ).stdout.strip()
        # Keep tar bytes on a pipe.  The helper's stdout is a JSON protocol
        # consumed by the shell harness; binary archive data must never leak
        # into that stream.
        archive_result = run_git(
            [ "-C", str(repo), "archive", "--format=tar", head],
            check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        archive = archive_result.stdout
        with tarfile.open(fileobj=BytesIO(archive), mode="r:") as bundle:
            for member in bundle.getmembers():
                target = (directory / member.name).resolve()
                if directory not in target.parents:
                    fail(f"archive member escapes snapshot: {member.name}")
            bundle.extractall(directory, filter="data")
        write_marker(directory, purpose, token, git_head=head, repository=str(repo))
        return directory, token, head
    except Exception:
        if directory.exists():
            if shutil.rmtree.avoids_symlink_attacks:
                remove(root, directory, purpose, token)
        raise


def worktree_head(repository: Path) -> str:
    repo = canonical_existing(repository, "repository")
    head = run_git(
        [ "-C", str(repo), "rev-parse", "HEAD"],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    if len(head) != 40 or any(
        character not in "0123456789abcdef" for character in head
    ):
        fail(f"repository HEAD is not a canonical commit: {head!r}")
    return head


def worktree(root: Path, repository: Path, purpose: str, head: str | None) -> tuple[Path, str, str]:
    """Check out an isolated detached git worktree at an exact head.

    Unlike snapshot(), the worktree keeps its git metadata, so tools that
    bind bytes to the version-control subject (notably `cargo package` via
    `.cargo_vcs_info.json`) observe the true head instead of omitting it.
    """
    validate_purpose(purpose)
    allowed = canonical_existing(root, "allowed root")
    repo = canonical_existing(repository, "repository")
    resolved_head = head.strip() if head else worktree_head(repo)
    if len(resolved_head) != 40 or any(
        character not in "0123456789abcdef" for character in resolved_head
    ):
        fail(f"worktree head is not a canonical commit: {resolved_head!r}")
    directory = None
    for _ in range(16):
        candidate = allowed / f"{purpose}.{secrets.token_hex(8)}"
        if not candidate.exists() and not candidate.is_symlink():
            directory = candidate
            break
    if directory is None:
        fail(f"could not reserve a worktree directory under {allowed}")
    token = secrets.token_hex(32)
    try:
        run_git(
            [ "-C", str(repo), "worktree", "add", "--detach", str(directory), resolved_head],
            check=True, capture_output=True, text=True,
        )
        observed = run_git(
            [ "-C", str(directory), "rev-parse", "HEAD"],
            check=True, capture_output=True, text=True,
        ).stdout.strip()
        if observed != resolved_head:
            fail(f"worktree HEAD drifted from {resolved_head}: {observed}")
        write_marker(
            directory, purpose, token,
            git_head=resolved_head, repository=str(repo), worktree=True,
        )
        return directory.resolve(strict=True), token, resolved_head
    except BaseException:
        # fail() raises SystemExit; cleanup must still run after registration.
        run_git(
            [ "-C", str(repo), "worktree", "remove", "--force", str(directory)],
            capture_output=True, text=True,
        )
        if directory.exists():
            if shutil.rmtree.avoids_symlink_attacks:
                remove(root, directory, purpose, token)
        raise


def worktree_remove(root: Path, directory: Path, purpose: str, token: str) -> None:
    """Remove a harness-owned worktree without leaving stale registration.

    Plain remove() must never touch worktree directories: recursive deletion
    would orphan the worktree registration in the repository metadata.
    """
    validate_purpose(purpose)
    allowed = canonical_existing(root, "allowed root")
    if not directory.exists() or directory.is_symlink():
        fail(f"owned worktree must exist and must not be a symlink: {directory}")
    resolved = directory.resolve(strict=True)
    if resolved.parent != allowed:
        fail(f"owned worktree must be a direct child of {allowed}: {resolved}")
    marker = load_marker(resolved)
    if marker.get("purpose") != purpose or marker.get("token") != token:
        fail(f"ownership marker mismatch for {resolved}")
    if marker.get("worktree") is not True:
        fail(f"worktree removal refused for non-worktree directory: {resolved}")
    repository = marker.get("repository")
    if not isinstance(repository, str) or not repository.strip():
        fail(f"worktree marker lacks its repository: {resolved}")
    run_git(
        [ "-C", repository, "worktree", "remove", "--force", str(resolved)],
        check=True, capture_output=True, text=True,
    )
    if resolved.exists():
        fail(f"worktree removal left its directory behind: {resolved}")


def main() -> int:
    parser = argparse.ArgumentParser()
    subparsers = parser.add_subparsers(dest="command", required=True)
    allocate_parser = subparsers.add_parser("allocate")
    allocate_parser.add_argument("--root", type=Path, required=True)
    allocate_parser.add_argument("--purpose", required=True)
    allocate_parser.add_argument("--durable", action="store_true")
    remove_parser = subparsers.add_parser("remove")
    remove_parser.add_argument("--root", type=Path, required=True)
    remove_parser.add_argument("--path", type=Path, required=True)
    remove_parser.add_argument("--purpose", required=True)
    remove_parser.add_argument("--token", required=True)
    snapshot_parser = subparsers.add_parser("snapshot")
    snapshot_parser.add_argument("--root", type=Path, required=True)
    snapshot_parser.add_argument("--repository", type=Path, required=True)
    snapshot_parser.add_argument("--purpose", required=True)
    worktree_parser = subparsers.add_parser("worktree")
    worktree_parser.add_argument("--root", type=Path, required=True)
    worktree_parser.add_argument("--repository", type=Path, required=True)
    worktree_parser.add_argument("--purpose", required=True)
    worktree_parser.add_argument("--head", required=False, default=None)
    worktree_remove_parser = subparsers.add_parser("worktree-remove")
    worktree_remove_parser.add_argument("--root", type=Path, required=True)
    worktree_remove_parser.add_argument("--path", type=Path, required=True)
    worktree_remove_parser.add_argument("--purpose", required=True)
    worktree_remove_parser.add_argument("--token", required=True)
    verify_parser = subparsers.add_parser("verify")
    verify_parser.add_argument("--root", type=Path, required=True)
    verify_parser.add_argument("--path", type=Path, required=True)
    verify_parser.add_argument("--purpose", required=True)
    verify_parser.add_argument("--token", required=True)
    verify_parser.add_argument("--git-head")
    verify_parser.add_argument("--repository", type=Path)
    restore_parser = subparsers.add_parser("restore")
    restore_parser.add_argument("--stash", type=Path, required=True)
    restore_parser.add_argument("--destination", type=Path, required=True)
    root_parser = subparsers.add_parser("validate-test-root")
    root_parser.add_argument("--root", type=Path, required=True)
    root_parser.add_argument("--repository", type=Path, required=True)
    contained_parser = subparsers.add_parser("validate-contained")
    contained_parser.add_argument("--root", type=Path, required=True)
    contained_parser.add_argument("--path", type=Path, required=True)
    target_parser = subparsers.add_parser("validate-target")
    target_parser.add_argument("--repository", type=Path, required=True)
    target_parser.add_argument("--path", type=Path, required=True)
    caller_parser = subparsers.add_parser("validate-caller")
    caller_parser.add_argument("--repository", type=Path, required=True)
    caller_parser.add_argument("--path", type=Path, required=True)
    work_parser = subparsers.add_parser("validate-work")
    work_parser.add_argument("--repository", type=Path, required=True)
    work_parser.add_argument("--target", type=Path, required=True)
    work_parser.add_argument("--path", type=Path, required=True)
    claim_parser = subparsers.add_parser("claim")
    claim_parser.add_argument("--path", type=Path, required=True)
    claim_parser.add_argument("--purpose", required=True)
    run = subparsers.add_parser("prepare-run")
    run.add_argument("--repository", type=Path, required=True)
    run.add_argument("--lane", choices=["install", "qualification", "interop", "rollback"], required=True)
    run.add_argument("--path", type=Path, required=True)
    run.add_argument("--old-binary", type=Path)
    run.add_argument("--consumer", type=Path)
    args = parser.parse_args()
    if args.command == "prepare-run":
        prepare_run(args.repository, args.path, args.lane, args.consumer, args.old_binary)
        return 0
    if args.command == "allocate":
        directory, token = allocate(args.root, args.purpose, args.durable)
        print(json.dumps({"path": str(directory), "purpose": args.purpose, "token": token}))
        return 0
    if args.command == "snapshot":
        directory, token, head = snapshot(args.root, args.repository, args.purpose)
        print(json.dumps({"path": str(directory), "purpose": args.purpose, "token": token, "git_head": head}))
        return 0
    if args.command == "worktree":
        directory, token, head = worktree(args.root, args.repository, args.purpose, args.head)
        print(json.dumps({"path": str(directory), "purpose": args.purpose, "token": token, "git_head": head}))
        return 0
    if args.command == "worktree-remove":
        worktree_remove(args.root, args.path, args.purpose, args.token)
        return 0
    if args.command == "verify":
        allowed = canonical_existing(args.root, "allowed root")
        directory = canonical_existing(args.path, "owned directory")
        if directory.parent != allowed:
            fail(f"owned directory must be a direct child of {allowed}: {directory}")
        marker = load_marker(directory)
        if marker.get("purpose") != args.purpose or marker.get("token") != args.token:
            fail(f"ownership marker mismatch for {directory}")
        if args.git_head is not None and marker.get("git_head") != args.git_head:
            fail(f"snapshot git head mismatch for {directory}")
        if args.repository is not None:
            repository = canonical_existing(args.repository, "repository")
            if marker.get("repository") != str(repository):
                fail(f"snapshot repository mismatch for {directory}")
        return 0
    if args.command == "restore":
        restore(args.stash, args.destination)
        return 0
    if args.command == "validate-test-root":
        print(validate_test_root(args.root, args.repository))
        return 0
    if args.command == "validate-contained":
        print(validate_contained_directory(args.root, args.path))
        return 0
    if args.command == "validate-target":
        validate_target(args.repository, args.path)
        return 0
    if args.command == "validate-caller":
        print(validate_caller_directory(args.path, args.repository))
        return 0
    if args.command == "validate-work":
        print(validate_work_directory(args.path, args.repository, args.target))
        return 0
    if args.command == "claim":
        directory, token = claim(args.path, args.purpose)
        print(json.dumps({"path": str(directory), "purpose": args.purpose, "token": token}))
        return 0
    remove(args.root, args.path, args.purpose, args.token)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
