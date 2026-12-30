#!/usr/bin/env python3
"""Generate and drift-check the cargo-allow writer-surface inventory.

The machine inventory is authoritative.  Markdown is a generated projection.
"""

from __future__ import annotations

from collections import Counter
from dataclasses import dataclass
from pathlib import Path
from typing import Any
import argparse
import hashlib
import json
import os
import re
import sys
import tomllib

SCHEMA = "cargo-allow.writer-surface-inventory.v1"
DISPOSITIONS_SCHEMA = "cargo-allow.writer-surface-dispositions.v1"
GENERATOR = "scripts/writer-surface-inventory.py"

PRODUCT_PACKAGES = [
    "cargo-allow",
    "allow-core",
    "allow-policy",
    "allow-policy-legacy",
    "allow-inventory",
    "allow-files",
    "allow-rust",
    "allow-match",
    "allow-report",
    "allow-diff",
    "effortless-repo-protocol",
    "effortless-repo-snapshot",
    "effortless-repo-edit",
]

EXCLUDED_PACKAGES = [
    "cargo-intent",
    "intent-*",
    "cargo-proof",
    "proof-*",
    "effortless-rust-source-index (dev-dependency only)",
]

DISPOSITIONS = [
    "HeldMutationTarget",
    "ContainedNoOverwriteTarget",
    "ReadOnlyInput",
    "ExplicitExternalLegacyBoundary",
    "NotShippedOrTestOnly",
    "DeferredWithNamedLimitation",
]

PRIMITIVE_FAMILIES = [
    "fs_write",
    "file_create",
    "file_create_new",
    "file_options",
    "open_options",
    "file_write",
    "file_write_all",
    "file_write_fmt",
    "file_set_len",
    "create_dir",
    "create_dir_all",
    "hard_link",
    "symlink",
    "set_permissions",
    "remove_file",
    "remove_dir",
    "remove_dir_all",
    "rename",
    "copy",
]

BACKUP_WRAPPERS = {
    "apply_single_target_preserving_backups": "wrapper_apply_single_target_preserving_backups",
    "write_file_with_fresh_backup": "wrapper_write_file_with_fresh_backup",
}

NAME_MATCHED_WRAPPERS = {
    "apply_single_target": "wrapper_apply_single_target",
    "apply_single_target_with_target": "wrapper_apply_single_target_with_target",
    "apply_single_target_with_target_and_expected_digest": "wrapper_apply_single_target_with_target_and_expected_digest",
    "write_file": "wrapper_write_file",
    "write_file_no_overwrite": "wrapper_write_file_no_overwrite",
    "write_file_create_new_atomic": "wrapper_write_file_create_new_atomic",
    "write_file_create_new_atomic_with_permissions": "wrapper_write_file_create_new_atomic_with_permissions",
}

CANONICAL_WRAPPERS = NAME_MATCHED_WRAPPERS | BACKUP_WRAPPERS

FS_PRIMITIVES = {
    "write": "fs_write",
    "rename": "rename",
    "copy": "copy",
    "remove_file": "remove_file",
    "remove_dir": "remove_dir",
    "remove_dir_all": "remove_dir_all",
    "create_dir": "create_dir",
    "create_dir_all": "create_dir_all",
    "hard_link": "hard_link",
    "symlink": "symlink",
    "symlink_file": "symlink",
    "symlink_dir": "symlink",
    "set_permissions": "set_permissions",
}

ITEMS = {"fn", "mod", "impl", "struct", "enum", "trait", "union"}
MODIFIERS = {"default", "unsafe", "async", "const", "extern", "auto"}
BOUNDARY_TOKENS = {";", "{", "}"}
EVALUATION_KEYS = {"id", "disposition", "semantic_owner", "reason", "follow_up_issue"}


@dataclass(frozen=True)
class Token:
    kind: str
    value: str
    raw: str
    line: int


@dataclass
class ScannedFile:
    rel: str
    package: str
    text: str
    tokens: list[Token]
    pairs: dict[int, int]


RAW_STRING_RE = re.compile(r'(?:b|c)?r(#*)"')
CHAR_RE = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^'\\])'")
OP_RE = re.compile(r"::|->|=>|\.\.=|\.\.|&&|\|\||!=|==|<=|>=|\+=|-=|\*=|/=|%=|&=|\|=|\^=|<<|>>")
NUMBER_RE = re.compile(r"[0-9][A-Za-z0-9_]*")


def tokenize(text: str) -> list[Token]:
    tokens: list[Token] = []
    append = tokens.append
    i = 0
    n = len(text)
    line = 1
    while i < n:
        c = text[i]
        if c == "\n":
            line += 1
            i += 1
            continue
        if c.isspace():
            i += 1
            continue
        if c == "/" and i + 1 < n:
            nxt = text[i + 1]
            if nxt == "/":
                j = text.find("\n", i)
                i = n if j == -1 else j
                continue
            if nxt == "*":
                depth = 1
                j = i + 2
                while j < n and depth:
                    if text.startswith("/*", j):
                        depth += 1
                        j += 2
                    elif text.startswith("*/", j):
                        depth -= 1
                        j += 2
                    else:
                        if text[j] == "\n":
                            line += 1
                        j += 1
                i = j
                continue
        if c in "bcr":
            m = RAW_STRING_RE.match(text, i)
            if m and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
                hashes = m.group(1)
                j = m.end()
                endseq = '"' + hashes
                k = text.find(endseq, j)
                if k == -1:
                    content = text[j:]
                    j = n
                else:
                    content = text[j:k]
                    j = k + len(endseq)
                line += content.count("\n")
                append(Token("literal", "rstr", content, line))
                i = j
                continue
        if c == '"' or (c in "bc" and i + 1 < n and text[i + 1] == '"'):
            start_line = line
            if c != '"':
                i += 1
            i += 1
            content_start = i
            while i < n:
                ch = text[i]
                if ch == "\\":
                    if i + 1 < n and text[i + 1] == "\n":
                        line += 1
                    i += 2
                    continue
                if ch == '"':
                    content = text[content_start:i]
                    i += 1
                    break
                if ch == "\n":
                    line += 1
                i += 1
            else:
                content = text[content_start:i]
            append(Token("literal", "str", content, start_line))
            continue
        if c == "'":
            m = CHAR_RE.match(text, i)
            if m:
                append(Token("literal", "char", m.group(0), line))
                i = m.end()
                continue
            append(Token("punct", "'", "", line))
            i += 1
            continue
        if text.startswith("r#", i) and i + 2 < n and (text[i + 2].isalpha() or text[i + 2] == "_"):
            i += 2
            c = text[i]
        if c.isalpha() or c == "_":
            j = i + 1
            while j < n:
                ch = text[j]
                if ch.isalnum() or ch == "_":
                    j += 1
                else:
                    break
            append(Token("ident", text[i:j], "", line))
            i = j
            continue
        if c.isdigit():
            j = i + 1
            while j < n:
                ch = text[j]
                if ch.isalnum() or ch in "_.":
                    if ch == "." and j + 1 < n and not text[j + 1].isdigit():
                        break
                    j += 1
                else:
                    break
            append(Token("literal", "num", text[i:j], line))
            i = j
            continue
        m = OP_RE.match(text, i)
        if m:
            append(Token("punct", m.group(0), "", line))
            i = m.end()
            continue
        append(Token("punct", c, "", line))
        i += 1
    return tokens

def bracket_pairs(tokens: list[Token]) -> dict[int, int]:
    pairs: dict[int, int] = {}
    stack: list[tuple[str, int]] = []
    openers = {"(": ")", "[": "]", "{": "}"}
    for index, token in enumerate(tokens):
        if token.value in openers:
            stack.append((token.value, index))
        elif token.value in (")", "]", "}"):
            for position in range(len(stack) - 1, -1, -1):
                if openers[stack[position][0]] == token.value:
                    opener = stack[position][1]
                    pairs[opener] = index
                    pairs[index] = opener
                    del stack[position:]
                    break
    return pairs


def load_scanned_file(root: Path, rel: str, package: str) -> ScannedFile:
    path = root / rel
    text = path.read_text(encoding="utf-8")
    tokens = tokenize(text)
    return ScannedFile(rel, package, text, tokens, bracket_pairs(tokens))


def cfg_predicate_posture(values: list[str]) -> str:
    requires = "RequiresTest"
    not_test = "NotTestExact"
    excludes = "ExcludesTest"
    independent = "Independent"

    def entails_not_test(posture: str) -> bool:
        return posture in (not_test, excludes)

    def split_arms(inner: list[str]) -> list[list[str]]:
        arms: list[list[str]] = []
        depth = 0
        arm: list[str] = []
        for value in inner:
            if value == "(":
                depth += 1
                arm.append(value)
            elif value == ")":
                depth -= 1
                arm.append(value)
            elif value == "," and depth == 0:
                if arm:
                    arms.append(arm)
                    arm = []
            else:
                arm.append(value)
        if arm:
            arms.append(arm)
        return arms

    def evaluate(predicate: list[str]) -> str:
        if not predicate:
            return independent
        head = predicate[0]
        if head not in ("not", "all", "any"):
            return requires if head == "test" else independent
        if len(predicate) < 3 or predicate[1] != "(" or predicate[-1] != ")":
            return independent
        inner = predicate[2:-1]
        arms = split_arms(inner)
        postures = [evaluate(arm) for arm in arms]
        if head == "not":
            posture = postures[0] if postures else independent
            if posture == requires:
                return not_test
            if posture == not_test:
                return requires
            return independent
        if head == "all":
            if not postures:
                return independent
            if len(postures) == 1:
                return postures[0]
            if any(entails_not_test(posture) for posture in postures):
                return excludes
            if any(posture == requires for posture in postures):
                return requires
            return independent
        if not postures:
            return independent
        if len(postures) == 1:
            return postures[0]
        if all(posture == requires for posture in postures):
            return requires
        if all(entails_not_test(posture) for posture in postures):
            return excludes
        return independent

    return evaluate(values)

def attribute_info(tokens: list[Token]) -> dict[str, Any]:
    values = [token.value for token in tokens]
    cfg_test = False
    test_fn = False
    path: str | None = None
    if values and values[0] == "cfg":
        if len(values) >= 3 and values[1] == "(" and values[-1] == ")":
            if cfg_predicate_posture(values[2:-1]) == "RequiresTest":
                cfg_test = True
    elif values and values[0] == "path":
        for index, token in enumerate(tokens):
            if token.value == "=" and index + 1 < len(tokens):
                raw = tokens[index + 1].raw
                if raw:
                    path = raw
                break
    elif values and values[-1] == "test":
        if len(values) == 1:
            test_fn = True
        elif len(values) >= 3 and all(
            (index % 2 == 0 and values[index] not in ("::", ","))
            or (index % 2 == 1 and values[index] == "::")
            for index in range(len(values))
        ):
            test_fn = True
    uncertain_path = (
        values[:1] == ["cfg_attr"] and "path" in values
        or values[:1] == ["path"] and (
            not path or len(values) != 3 or values[2] == "str" and "\\" in path
        )
    )
    return {"cfg_test": cfg_test, "test_fn": test_fn, "path": path, "uncertain_path": uncertain_path}


@dataclass(frozen=True)
class ModuleDecl:
    names: tuple[str, ...]
    candidates: tuple[Path, ...]
    cfg_test: bool
    line: int


def collect_mod_decls(scanned: ScannedFile, current: Path, entry: bool) -> list[ModuleDecl]:
    """Follow inline module bodies, not arbitrary braces or macro arguments."""
    t, pairs = scanned.tokens, scanned.pairs
    decls = []

    def visit(i: int, end: int, directory: Path, path_base: Path,
              names: tuple[str, ...], gated: bool) -> None:
        pending = []
        while i < end:
            value = t[i].value
            if value == "#" and i + 1 < end:
                inner = t[i + 1].value == "!"
                j = i + 1 + int(inner)
                if j in pairs and t[j].value == "[":
                    info = attribute_info(t[j + 1:pairs[j]])
                    if inner:
                        gated |= info["cfg_test"]
                    else:
                        pending.append(info)
                    i = pairs[j] + 1
                    continue
            if value in ("pub", "unsafe"):
                i += 1
                if i in pairs and t[i].value == "(":
                    i = pairs[i] + 1
                continue
            if (value == "mod" and i + 2 < end and t[i + 1].kind == "ident"
                    and t[i + 2].value in ("{", ";")):
                name = t[i + 1].value
                child = names + (name,)
                test = gated or any(a["cfg_test"] for a in pending)
                paths = [a["path"] for a in pending if a["path"]]
                if (len(paths) > 1 or any(a["uncertain_path"] for a in pending)
                        or t[i + 2].value == "{" and i + 2 not in pairs):
                    decls.append(ModuleDecl(child, (), test, t[i].line))
                elif t[i + 2].value == "{":
                    base = path_base / paths[0] if paths else directory / name
                    visit(i + 3, pairs[i + 2], base, base, child, test)
                else:
                    choices = ((path_base / paths[0],) if paths else
                               (directory / f"{name}.rs", directory / name / "mod.rs"))
                    decls.append(ModuleDecl(child, choices, test, t[i].line))
                i += 2
            pending.clear()
            i = pairs.get(i, i) + 1 if t[i].value in ("{", "[", "(") else i + 1

    # Outside an inline module, #[path] is relative to the containing file.
    # A normal foo.rs owns foo/ for implicit children. An entry point, a
    # mod.rs or a file loaded by #[path] instead owns its parent directory.
    directory = current.parent if entry or current.name == "mod.rs" else current.with_suffix("")
    visit(0, len(t), directory, current.parent, (), False)
    return decls


def cargo_targets(
    root: Path, packages: set[str], errors: list[str] | None,
) -> tuple[set[Path], set[Path]]:
    """Read package-local paths without running Cargo or executing a build script."""
    roots, builds = set(), set()
    for package in sorted(packages):
        directory = root / "crates" / package
        manifest = directory / "Cargo.toml"
        try:
            data = tomllib.loads(manifest.read_text(encoding="utf-8")) if manifest.is_file() else {}

            def target(path: str) -> Path:
                if not isinstance(path, str) or not path or Path(path).is_absolute():
                    raise ValueError("invalid package target path")
                return Path(os.path.normpath(directory / path))

            build = data.get("package", {}).get("build", True)
            if build is not False:
                builds.add(target("build.rs" if build is True else build))
            for entry in [data.get("lib", {}), *data.get("bin", [])]:
                if "path" in entry:
                    roots.add(target(entry["path"]))
        except (OSError, ValueError, TypeError, AttributeError) as error:
            message = f"unresolved writer scope: crates/{package}/Cargo.toml ({error})"
            if errors is None:
                raise ValueError(message) from error
            errors.append(message)
    return roots, builds


def compute_file_gates(
    root: Path, scanned_files: dict[str, ScannedFile], roots: set[Path], errors: list[str] | None,
) -> tuple[dict[str, bool], dict[tuple[str, ...], set[tuple[str, ...]]]]:
    by_path = {root / rel: rel for rel in scanned_files}
    gates: dict[str, bool] = {}
    roots = roots.copy()
    for rel in scanned_files:
        path = root / rel
        if not rel.startswith("crates/"):
            continue
        parts = Path(rel).parts
        if parts[2:] in (("src", "lib.rs"), ("src", "main.rs")):
            roots.add(path)
        if parts[2:4] == ("src", "bin") and (len(parts) == 5 or len(parts) == 6 and path.name == "main.rs"):
            roots.add(path)
    queue = [(path, True, False) for path in sorted(roots)]
    seen = set()
    alternate_modules = {}
    while queue:
        path, entry, parent_gated = queue.pop()
        rel = by_path.get(path)
        if rel is None or (path, entry, parent_gated) in seen:
            continue
        seen.add((path, entry, parent_gated))
        # Visit both contexts when a file has several routes. One ordinary
        # product edge outweighs any number of test-only or build routes.
        gates[rel] = gates.get(rel, True) and parent_gated
        scanned = scanned_files[rel]
        for decl in collect_mod_decls(scanned, path, entry):
            matches = [Path(os.path.normpath(p)) for p in decl.candidates]
            matches = [p for p in matches if p in by_path]
            if len(matches) != 1:
                message = (f"unresolved writer scope: {rel}:{decl.line} "
                           f"(module path for {'::'.join(decl.names)})")
                if errors is None:
                    raise ValueError(message)
                errors.append(message)
                continue
            child = matches[0]
            physical = source_module(scanned_files[by_path[child]])
            declared = source_module(scanned) + decl.names
            if physical != declared:
                alternate_modules.setdefault(physical, set()).add(declared)
            queue.append((child, len(decl.candidates) == 1, parent_gated or decl.cfg_test))
    return gates, alternate_modules


def file_target_class(rel: str, gated_test: bool | None, build_script: bool) -> str:
    # Target reachability wins if one file doubles as a build script and a
    # library or binary module. A nested filename alone never implies build.
    if gated_test is False:
        return "production"
    if build_script:
        return "build"
    path = Path(rel)
    parts = path.parts
    tail = parts[2:] if len(parts) > 2 else parts
    if tail[0] == "tests":
        if "fixtures" in tail:
            return "fixture"
        return "test"
    if tail[0] == "benches":
        return "test"
    if tail[0] == "examples":
        return "generated-tool"
    # A reachable src module can ship regardless of its filename.
    if gated_test:
        return "test"
    return "production"


def normalize_tokens(tokens: list[Token]) -> str:
    return " ".join("L" if token.kind == "literal" else token.value for token in tokens)


def impl_name(header: list[Token]) -> str:
    filtered: list[str] = []
    depth = 0
    for token in header:
        if token.value == "<":
            depth += 1
            continue
        if token.value == ">":
            if depth:
                depth -= 1
            continue
        if depth == 0:
            filtered.append(token.value)
    text = " ".join(filtered)
    text = re.sub(r"\s*::\s*", "::", text)
    text = re.sub(r"\s+", " ", text).strip()
    return f"impl {text}"


# These are lexical scopes, not item names. Two sibling blocks can import
# different writers under the same name, even inside a single expression.
EDIT = "effortless_repo_edit"
EXPR_KEYWORDS = {"if", "match", "return", "while", "in", "break", "yield", "else"}
ASSOCIATED = {
    "File::create": "file_create",
    "File::create_new": "file_create_new",
    "File::options": "file_options",
    "File::set_len": "file_set_len",
    "File::set_permissions": "set_permissions",
    "File::write": "file_write",
    "File::write_all": "file_write_all",
    "File::write_fmt": "file_write_fmt",
    "OpenOptions::new": "open_options",
    "Write::write": "file_write",
    "Write::write_all": "file_write_all",
    "Write::write_fmt": "file_write_fmt",
}
ASSOCIATED_METHODS = {key.split("::")[1] for key in ASSOCIATED} | {"open"}
# A glob supplies only names in its namespace. Platform symlinks belong
# to std::os, not std::fs. File and OpenOptions may be used as type names.
WRITER_NAMESPACES = {
    ("std", "fs"): (set(FS_PRIMITIVES) - {"symlink", "symlink_file", "symlink_dir"})
                   | {"File", "OpenOptions"},
    ("std", "os", "unix", "fs"): {"symlink"},
    ("std", "os", "windows", "fs"): {"symlink_file", "symlink_dir"},
    ("std", "io"): {"copy", "Write"},
    ("std", "io", "prelude"): {"Write"},
    ("rustix", "fs"): {"mkdirat"},
    (EDIT,): set(CANONICAL_WRAPPERS),
}

# Count callers of the shared options factory individually, including read
# opens. Its constructor alone cannot distinguish a reader from a writer.
OPTIONS_FACTORIES = {("allow-rust", "scan_cache_store", "cache_open_options")}
OPTIONS_FACTORY = ("<options factory>",)
FILE_HANDLE = ("<file>",)
MAYBE_FILE = ("<possible file>",)
UNKNOWN = ("?",)
UNKNOWN_WRITER = ("<unresolved writer>",)


def writer_operator(target: tuple[str, ...]) -> str | None:
    """Recognize an operator only after resolving the path visible at the call."""
    if not target:
        return None
    if target == OPTIONS_FACTORY:
        return "OpenOptions::new"
    if target == ("rustix", "fs", "mkdirat"):
        return "create_dir"
    if target in (("std", "io", "copy"), ("io", "copy")):
        return "io::copy"
    if target[:-1] == ("std", "io", "prelude", "Write"):
        target = ("std", "io", "Write", target[-1])
    if len(target) >= 2:
        owner = "io" if target[-2] == "Write" else "fs"
        method = "::".join(target[-2:])
        if method in ASSOCIATED and target[:-2] in ((), (owner,), ("std", owner)):
            return method
    prefix, leaf = target[:-1], target[-1]
    if leaf in NAME_MATCHED_WRAPPERS or prefix == (EDIT,) and leaf in BACKUP_WRAPPERS:
        return leaf
    if leaf in FS_PRIMITIVES:
        if prefix == ("crate", "fs"):
            return "?"  # The root binding is outside this file or inactive.
        if prefix in (("std", "fs"), ("fs",), ("std", "os", "unix", "fs"),
                      ("std", "os", "windows", "fs")):
            return leaf
    return None


def use_paths(tokens: list[Token], pairs: dict[int, int], start: int, end: int, prefix=()):
    """Flatten a Rust use tree, retaining the path that each local name denotes."""
    path = list(prefix)
    i = start
    while i <= end:
        value = tokens[i].value
        if value == "{":
            close = pairs.get(i, i)
            yield from use_paths(tokens, pairs, i + 1, close, tuple(path))
            i = close
            path = []
        elif value in (",", "}", ";", "as"):
            if len(path) > len(prefix):
                if len(path) > 1 and path[-1] == "self":
                    path.pop()
                if value == "as" and i + 1 < end:
                    i += 1
                    name = tokens[i].value
                else:
                    name = path[-1]
                if name != "_":
                    yield name, tuple(path)
            path = list(prefix)
        elif value != "::" or not path:
            path.append(value)
        i += 1


def source_module(scanned: ScannedFile) -> tuple[str, ...]:
    """Conventional module path, used only to signal possible cross-file aliases."""
    parts = Path(scanned.rel).with_suffix("").parts[3:]
    if parts and parts[-1] in ("main", "lib", "mod"):
        parts = parts[:-1]
    return (scanned.package,) + parts


@dataclass
class WriterExports:
    possible: dict[tuple[str, ...], set[str]]
    plain_fs: set[tuple[str, ...]]


def writer_exports(files: dict[str, ScannedFile], alternate_modules) -> WriterExports:
    # A caller in another file cannot prove a re-export's gate or shadows.
    # Either end can rename an operator. Keep ordinary re-exports too.
    sources: dict[tuple[str, ...], set[str]] = {}
    # Carry the method and its original file through type and trait
    # renames. Only expand the resulting name into calls after forwarding.
    methods: dict[tuple[str, ...], set[tuple[str, str]]] = {}
    plain_fs = set()
    forwards = []
    suffixes = dict(WRITER_NAMESPACES)
    for method in ASSOCIATED:
        owner, name = method.split("::")
        module_name = "io" if owner == "Write" else "fs"
        suffixes.setdefault(("std", module_name, owner), set()).add(name)
        if owner == "Write":
            suffixes.setdefault(("std", "io", "prelude", owner), set()).add(name)
    for scanned in files.values():
        if Path(scanned.rel).parts[2] != "src":
            continue
        t, pairs = scanned.tokens, scanned.pairs
        module = source_module(scanned)
        if "use" not in scanned.text and "type" not in scanned.text:
            continue
        aliases: dict[tuple[str, ...], set[tuple[str, ...]]] = {}
        i = 0
        while i < len(t):
            if t[i].value == "mod" and i + 2 < len(t) and t[i + 2].value == "{":
                module += (t[i + 1].value,)
                i += 3
                continue
            if t[i].value == "}":
                module = module[:-1]
            if t[i].value == "type" and i + 3 < len(t) and t[i + 2].value == "=":
                # A directly named File type can be imported by a caller.
                end = i + 3
                while end < len(t) and (t[end].kind == "ident" or t[end].value == "::"):
                    end += 1
                if end < len(t) and t[end].value == ";":
                    target = tuple(x.value for x in t[i + 3:end] if x.kind == "ident")
                    if target:
                        aliases.setdefault(module + (t[i + 1].value,), set()).add(target)
            if t[i].value == "use":
                end = i + 1
                while end < len(t) and t[end].value != ";":
                    end = pairs.get(end, end) + 1
                if end < len(t):
                    for alias, target in use_paths(t, pairs, i + 1, end):
                        if target[:1] == ("::",):
                            target = target[1:]
                        if target:
                            key = module + (alias,)
                            aliases.setdefault(key, set()).add(target)
                            if (target == ("std", "fs") and alias == "fs"
                                    and (not i or t[i - 1].value in (";", "{", "}"))):
                                plain_fs.add(module)
                    i = end
            i = pairs.get(i, i) + 1 if t[i].value in ("(", "[", "{") else i + 1
        for key, targets in aliases.items():
            # Collect the module's declarations before following rename chains.
            pending = [(target, {key}) for target in targets]
            while pending:
                target, seen = pending.pop()
                parent = key[:-1] + target[:1]
                if parent in aliases and parent not in seen:
                    pending.extend((p + target[1:], seen | {parent}) for p in aliases[parent])
                elif target[-1] == "*" and target[:-1] in WRITER_NAMESPACES:
                    for name in WRITER_NAMESPACES[target[:-1]]:
                        sources.setdefault(key[:-1] + (name,), set()).add(scanned.rel)
                elif writer_operator(target) and not (
                    key[-1] == target[-1] and key[-1] in NAME_MATCHED_WRAPPERS
                ):
                    # Unrenamed legacy wrappers are already matched by their
                    # registered leaf at the call, even through a module path.
                    sources.setdefault(key, set()).add(scanned.rel)
                elif target not in suffixes:
                    parent = key[:-1]
                    function_source = scanned.rel
                    if target[0] == "crate":
                        parent = parent[:1]
                    elif target[0] == "super":
                        parent = parent[:-1]
                    elif target[0] != "self":
                        parent += target[:1]
                        if target[-1] != "*":
                            # Limit relative child::Alias forwarding to
                            # known associated methods.
                            function_source = None
                    forwards.append((parent + target[1:], key, function_source))
                for name in suffixes.get(target, ()):
                    if target in WRITER_NAMESPACES:
                        sources.setdefault(key + (name,), set()).add(scanned.rel)
                    else:
                        methods.setdefault(key, set()).add((name, scanned.rel))
    # Propagate only observed names into declared modules. A glob cannot
    # introduce a new name, and cycles stop when no destination changes.
    for table in (sources, methods):
        for key, origins in list(table.items()):
            for n in range(1, len(key)):
                for module in alternate_modules.get(key[:n], ()):
                    table.setdefault(module + key[n:], set()).update(origins)
    while True:
        changed = False
        published = {}
        for key in sources.keys() | methods.keys():
            published.setdefault(key[:-1], set()).add(key[-1])
        for target, key, function_source in forwards:
            if target[-1] == "*":
                names = published.get(target[:-1], ())
            else:
                names = (key[-1],) if target in sources or target in methods else ()
            for name in names:
                origin = target[:-1] + (name,) if target[-1] == "*" else target
                dest = key[:-1] + (name,)
                if function_source and origin in sources and function_source not in sources.get(dest, ()):
                    sources.setdefault(dest, set()).add(function_source)
                    changed = True
                if origin in methods and not methods[origin] <= methods.get(dest, set()):
                    methods.setdefault(dest, set()).update(methods[origin])
                    changed = True
        if not changed:
            break
    for key, bindings in methods.items():
        for name, origin in bindings:
            sources.setdefault(key + (name,), set()).add(origin)
    return WriterExports(sources, plain_fs)


@dataclass(frozen=True)
class Binding:
    path: tuple[str, ...]
    gate: frozenset[str] = frozenset()
    # Unlike imports, locals enter scope only after their initializer.
    start: int = -1
    end: int = -1
    value_only: bool = False


@dataclass(frozen=True)
class QualifiedCall:
    start: int
    owner: tuple[str, ...]
    trait: tuple[str, ...]


class WriterBindings:
    """Resolve only syntax-visible imports, item names and simple local paths."""

    def __init__(self, scanned: ScannedFile, bodies: dict[int, tuple[str, int]], exports):
        self.package = scanned.package
        self.source = source_module(scanned)
        self.plain_parent_fs = self.source[:-1] in exports.plain_fs
        self.external = {key for key, paths in exports.possible.items()
                         if key[0] == scanned.package and paths - {scanned.rel}}
        self.field_types: dict[tuple[str, ...], dict[str, int]] = {}
        self.tokens = t = scanned.tokens
        self.pairs = pairs = scanned.pairs
        self.parents: dict[int, int] = {}
        self.bodies = bodies
        modules = {keyword: brace for brace, (kind, keyword) in bodies.items() if kind == "mod"}
        self.module_names = {-1: self.source}
        self.guards = {brace: self.gate(keyword) for brace, (_, keyword) in bodies.items()}
        self.scope = [-1] * len(t)
        self.names: dict[tuple[int, str], list[Binding]] = {}
        self.constructors: dict[int, int] = {}
        self.gated_names: set[str] = set()
        # Only a conventional crate root can resolve crate:: from this file.
        target = Path(scanned.rel).parts[2:]
        self.crate_root = target in (("src", "lib.rs"), ("src", "main.rs"), ("build.rs",))
        if target[:2] == ("src", "bin") or target[:1] in (("tests",), ("examples",), ("benches",)):
            tail = target[2:] if target[0] == "src" else target[1:]
            self.crate_root = len(tail) == 1 or len(tail) == 2 and tail[-1] == "main.rs"
        current = -1
        for i, token in enumerate(t):
            self.scope[i] = current
            if token.value == "{":
                self.parents[i] = current
                if i in bodies and bodies[i][0] == "mod":
                    name = t[bodies[i][1] + 1].value
                    self.module_names[i] = self.module_names[self.module(current)] + (name,)
                if i and t[i - 1].value == "]":
                    self.guards[i] = self.gate(i)
                current = i
            elif token.value == "}" and current != -1:
                current = self.parents[current]
            elif token.value == "use":
                end = self.until(i + 1, {";"})
                if end < len(t):
                    gate = self.gate(i)
                    for name, path in use_paths(t, pairs, i + 1, end):
                        self.bind(current, name, Binding(path, gate))
            elif token.value == "extern" and i + 2 < len(t) and t[i + 1].value == "crate":
                name = t[i + 2].value
                alias = t[i + 4].value if i + 4 < len(t) and t[i + 3].value == "as" else name
                self.bind(current, alias, Binding(("::", name), self.gate(i)))
            elif token.value == "type" and i + 3 < len(t) and t[i + 2].value == "=":
                end = self.until(i + 3, {";"})
                start, path = self.path_at(end - 1)
                if start == i + 3 and t[end - 1].kind == "ident":
                    self.bind(current, t[i + 1].value, Binding(path, self.gate(i)))
            elif token.value in ("mod", "fn", "struct", "enum", "trait", "const", "static") and i + 1 < len(t):
                # A lifetime such as &'static std::path::Path declares no item.
                if t[i + 1].kind == "ident" and (not i or t[i - 1].value != "'"):
                    name = t[i + 1].value
                    target = ("<item>", name)
                    if i in modules:
                        target = ("<module>", str(modules[i]))
                    elif token.value == "mod":
                        # A re-export can carry this binding into a different
                        # module. Keep the declaration's crate-relative path.
                        owner = self.module_names[self.module(current)]
                        target = ("<external>", "crate", *owner[1:], name)
                    if (token.value == "fn" and current == -1
                            and (scanned.package, Path(scanned.rel).stem, name) in OPTIONS_FACTORIES):
                        target = OPTIONS_FACTORY
                    if token.value == "struct":
                        target = ("<record>", str(i))
                        if i + 2 < len(t) and t[i + 2].value == "(":
                            fields: dict[str, int] = {}
                            pos = i + 3
                            while pos < pairs.get(i + 2, i + 2):
                                if t[pos].value == "pub":
                                    pos += 1
                                    if t[pos].value == "(":
                                        pos = pairs[pos] + 1
                                fields[str(len(fields))] = pos
                                pos = self.until(pos, {","}) + 1
                            self.field_types[target] = fields
                    if token.value in ("const", "static") and name != "fn":
                        target = self.opaque(i + 2, self.until(i + 2, {";"}))
                    self.bind(current, name, Binding(
                        target, self.gate(i), value_only=token.value in ("fn", "const", "static"),
                    ))
        # Store syntax locations, not global field names. Two modules may
        # declare identically named structs with different field types.
        for brace, (kind, keyword) in bodies.items():
            if kind == "struct":
                fields = {}
                for i in range(brace + 1, pairs.get(brace, brace)):
                    if self.scope[i] == brace and t[i].value == ":":
                        # Conditional declarations can reuse a field name.
                        name = t[i - 1].value
                        fields[name] = i + 1 if name not in fields else -1
                self.field_types[("<record>", str(keyword))] = fields
        self.collect_locals()

    def bind(self, scope: int, name: str, binding: Binding) -> None:
        self.names.setdefault((scope, name), []).append(binding)
        if binding.gate & {"test", "production"}:
            self.gated_names.add(name)

    def until(self, start: int, stops: set[str]) -> int:
        """Find the next separator outside balanced delimiters."""
        i = start
        while i < len(self.tokens) and self.tokens[i].value not in stops:
            if self.tokens[i].value in ("}", "]", ")"):
                break
            i = self.pairs.get(i, i) + 1
        return i

    def gate(self, index: int) -> frozenset[str]:
        t = self.tokens
        i = index - 1
        while i >= 0 and t[i].value in MODIFIERS:
            i -= 1
        if i >= 0 and t[i].value == ")":
            opening = self.pairs.get(i, i)
            if opening > 0 and t[opening - 1].value == "pub":
                i = opening - 1
        if i >= 0 and t[i].value == "pub":
            i -= 1
        gates = set()
        while i >= 0 and t[i].value == "]" and i in self.pairs:
            opening = self.pairs[i]
            if opening == 0 or t[opening - 1].value != "#":
                break
            values = [token.value for token in t[opening + 1:i]]
            if values[:1] == ["cfg"]:
                posture = cfg_predicate_posture(values[2:-1])
                if posture == "RequiresTest":
                    gates.add("test")
                elif values[2:-1] == ["not", "(", "test", ")"]:
                    gates.add("production")
                else:
                    # Preserve literal values. A guard and its direct negation
                    # cannot hold together. Do not guess at unrelated predicates.
                    predicate = t[opening + 3:i - 1]
                    negative = values[2:4] == ["not", "("] and values[-2] == ")"
                    if negative:
                        predicate = predicate[2:-1]
                    gates.add(("!" if negative else "") + "cfg:" + repr(
                        [(x.value, x.raw) for x in predicate]
                    ))
            elif values[:1] == ["cfg_attr"]:
                gates.add("cfg:?")
            elif values == ["test"] and t[index].value == "fn":
                gates.add("test")
            i = opening - 2
        return frozenset(gates)

    def opaque(self, start: int, end: int) -> tuple[str, ...]:
        # Resolve expressions lazily, only if a bound value becomes callable.
        # Imports can occur later in the block than the initializer.
        return ("<expr>", str(start), str(end))

    def expression(self, path, context, seen):
        t = self.tokens
        start = int(path[1])
        if start + 1 < len(t) and t[start + 1].value == "{":
            record = self.declared_type(start, context, seen)
            if record[0] == "<record>":
                return record
        # A direct reference to an existing handle or record field may be
        # rebound locally. Do not infer the return type of a function call.
        stop = int(path[2])
        while start < stop and t[start].value in ("&", "mut", "*"):
            start += 1
        if (start + 1 == stop or start + 3 == stop and t[start + 1].value == ".") and t[start].kind == "ident":
            handle = self.file_at(stop - 1, "test" in context, seen)
            if handle is not False:
                return FILE_HANDLE if handle else MAYBE_FILE
        result = UNKNOWN
        for i in range(int(path[1]), int(path[2])):
            if t[i].kind != "ident":
                continue
            if i + 1 < len(t) and (t[i + 1].value == "(" or i in self.constructors.values()):
                if self.produces_file(i, context, seen):
                    result = FILE_HANDLE
                continue  # Count actual calls at their own operator.
            if i and t[i - 1].value == ".":
                continue
            if i + 2 < len(t) and t[i + 1].value == "::" and t[i + 2].kind == "ident":
                continue
            _, reference = self.path_at(i)
            targets = self.paths(self.scope[i], reference, context, i, seen)
            if UNKNOWN_WRITER in targets or any(writer_operator(p) for p in targets):
                return UNKNOWN_WRITER
        return result

    def produces_file(self, i, context, seen) -> bool:
        t = self.tokens
        if t[i].value in ("create_unique_temp", "create_temp", "tempfile"):
            return True
        if i and t[i - 1].value == ".":
            return t[i].value == "open"
        if t[i].value not in ("create", "create_new", "open"):
            return False
        qualified = self.qualified_at(i)
        if qualified and qualified.trait:
            return False  # A trait's constructor does not establish a File.
        path = qualified.owner + (t[i].value,) if qualified else self.path_at(i)[1]
        targets = self.paths(self.scope[i], path, context, i, seen)
        return any(writer_operator(p) in ("File::create", "File::create_new")
                   or p[-2:] == ("File", "open") and p[:-2] in ((), ("fs",), ("std", "fs"))
                   for p in targets)

    def collect_locals(self) -> None:
        t = self.tokens

        def pattern(start, end, begin, stop, path=UNKNOWN, gate=frozenset()):
            if begin >= stop:
                return
            for k in range(start, end):
                name = t[k].value
                if k + 1 < end and t[k + 1].value in ("(", "{", "::"):
                    continue  # pattern constructor, not a binding
                # A shadow may flow through another alias before it is called.
                # Keep the binding even when its initializer is opaque.
                if t[k].kind == "ident" and name not in ("_", "ref", "mut"):
                    self.bind(self.scope[begin], name, Binding(path, gate, begin, stop))

        def parameters(start, end, begin, stop):
            while start < end:
                colon = self.until(start, {":", ","})
                annotation = ("<typed>", str(colon + 1)) if colon < end and t[colon].value == ":" else UNKNOWN
                pattern(start, min(colon, end), begin, stop, annotation)
                start = self.until(colon, {","}) + 1

        for brace, (kind, keyword) in self.bodies.items():
            if kind == "fn" and brace in self.pairs:
                args = self.until(keyword + 2, {"("})
                if args in self.pairs and args < brace:
                    parameters(args + 1, self.pairs[args], brace + 1, self.pairs[brace])
        scrutinees = {}
        for i, token in enumerate(t):
            if token.value == "let":
                eq = self.until(i + 1, {"=", ">=", ";"})
                if eq < len(t) and t[eq].value == ";":
                    pattern(i + 1, self.until(i + 1, {":", ";"}), eq + 1,
                            self.pairs.get(self.scope[i], len(t)), gate=self.gate(i))
                    continue
                if eq >= len(t):
                    continue
                if i and t[i - 1].value in ("if", "while", "&&"):
                    guard = self.until(eq + 1, {"&&", "{"})
                    brace = self.until(eq + 1, {"{"})
                    pattern(i + 1, eq, guard + 1, self.pairs.get(brace, brace),
                            self.opaque(eq + 1, guard))
                    continue
                end = self.until(eq + 1, {";"})
                stop = self.pairs.get(self.scope[i], len(t))
                lhs = self.until(i + 1, {":", "="})
                if end >= stop:
                    continue
                left, right = eq + 1, end - 1
                while left < right and t[left].value == "(" and self.pairs.get(left) == right:
                    left += 1
                    right -= 1
                start, path = self.path_at(right)
                if lhs != i + 2 or start != left or t[right].kind != "ident":
                    path = self.opaque(left, right + 1)
                if lhs < eq and t[lhs].value == ":" and t[lhs + 1].value != "fn":
                    path = ("<typed>", str(lhs + 1), str(left), str(right + 1))
                pattern(i + 1, lhs, end + 1, stop, path, self.gate(i))
            elif token.value == "for" and i + 1 < len(t):
                sep = self.until(i + 1, {"in", "{", ";"})
                if sep < len(t) and t[sep].value == "in":
                    brace = self.until(sep + 1, {"{"})
                    pattern(i + 1, sep, brace + 1, self.pairs.get(brace, brace),
                            self.opaque(sep + 1, brace))
            elif token.value == "match":
                brace = self.until(i + 1, {"{"})
                scrutinees[brace] = self.opaque(i + 1, brace)
            elif (token.kind == "ident" and i and t[i - 1].value in (";", "{", "}")
                  and i + 1 < len(t) and t[i + 1].value == "="):
                # A deferred assignment or reassignment cannot inherit a
                # previous writer's disposition without knowing its value.
                end = self.until(i + 2, {";"})
                pattern(i, i + 1, end + 1, self.pairs.get(self.scope[i], len(t)),
                        self.opaque(i + 2, end))
            elif token.value == "|" and i and t[i - 1].value in ("=", "(", ",", "move", "{", "return"):
                close = self.until(i + 1, {"|", ";"})
                if close < len(t) and t[close].value == "|":
                    parameters(i + 1, close, close + 1, self.until(close + 1, {",", ";"}))
            elif token.value == "=>" and i + 1 < len(t):
                start = i - 1
                while start >= 0 and t[start].value not in ("{", ",", "=>"):
                    if start < i - 1 and t[start].value == "}":
                        break
                    start = self.pairs.get(start, start) - 1
                guard = self.until(start + 1, {"if", "=>"})
                stop = self.pairs.get(i + 1, i) if t[i + 1].value == "{" else self.until(i + 1, {","})
                pattern(start + 1, guard, guard + 1, stop, scrutinees.get(self.scope[i], UNKNOWN))

    def path_at(self, index: int) -> tuple[int, tuple[str, ...]]:
        t = self.tokens
        start = index
        path = [t[index].value]
        while start >= 1 and t[start - 1].value == "::":
            if start < 2 or t[start - 2].kind != "ident" or t[start - 2].value in EXPR_KEYWORDS:
                path.append("::")
                start -= 1
                break
            start -= 2
            path.append(t[start].value)
        return start, tuple(reversed(path))

    def qualified_at(self, index: int) -> QualifiedCall | None:
        """Read <Type>::method and <Type as Trait>::method, including type aliases."""
        t = self.tokens
        if (index < 4 or t[index].value not in ASSOCIATED_METHODS
                or t[index - 1].value != "::" or t[index - 2].value != ">"):
            return None
        end = marker = index - 2
        i, depth = end - 1, 0
        while i >= 0:
            value = t[i].value
            if value == "<" and not depth:
                break
            if value in (">", ">>"):
                depth += len(value)
            elif value == "<":
                depth -= 1
            elif value == "as" and not depth:
                marker = i
            elif value in (";", "{", "}"):
                return None
            i -= 1
        if i < 0 or i and t[i - 1].value == "::":
            return None  # Vec::<T>::new has a type argument, not a qualified self.

        def path(start: int, stop: int) -> tuple[str, ...]:
            while start < stop:
                if t[start].value in ("&", "&&", "mut", "'"):
                    start += 2 if t[start].value == "'" else 1
                elif t[start].value == "(" and self.pairs.get(start) == stop - 1:
                    start, stop = start + 1, stop - 1
                else:
                    break
            # A concrete generic owner such as Vec<u8> retains its own name.
            parts = []
            if start < stop and t[start].value == "::":
                parts.append("::")
                start += 1
            while start < stop and t[start].kind == "ident":
                parts.append(t[start].value)
                if start + 1 == stop or t[start + 1].value == "<":
                    return tuple(parts)
                if t[start + 1].value != "::":
                    break
                start += 2
            return UNKNOWN

        return QualifiedCall(i, path(i + 1, marker), path(marker + 1, end) if marker < end else ())

    def module(self, scope: int) -> int:
        while scope != -1 and self.bodies.get(scope, (None,))[0] != "mod":
            scope = self.parents[scope]
        return scope

    def external_alias(self, path: tuple[str, ...], scope: int = -1) -> bool:
        if not self.external:
            return False
        # A relative path starts at its enclosing inline module. Otherwise
        # outer::child::Dest loses "outer" on descent into the child.
        module = self.module_names[self.module(scope)]
        if path[:1] == ("crate",):
            module, path = module[:1], path[1:]
        elif path[:1] == ("self",):
            path = path[1:]
        while path[:1] == ("super",):
            module, path = module[:-1], path[1:]
        return module + path in self.external

    def paths(
        self, scope: int, path: tuple[str, ...], context: set[str],
        position: int = -1, seen: frozenset[tuple[int, str, int]] = frozenset(),
    ) -> set[tuple[str, ...]]:
        """Return possible paths. Never choose the last import in source order."""
        name, *rest = path
        if name == "::":
            return {path[1:]}
        if name == "crate" and (self.package, *rest) in OPTIONS_FACTORIES:
            return {OPTIONS_FACTORY}
        if name == "crate" and self.external_alias(path):
            return {UNKNOWN_WRITER}
        if name == "crate" and rest and self.crate_root and (-1, rest[0]) in self.names:
            rooted = self.paths(-1, tuple(rest), context, seen=seen)
            if rooted != {tuple(rest)}:  # no visible binding must not imply std::fs
                return rooted
        if name in ("self", "super") and rest:
            scope = self.module(scope)
            if name == "super":
                if scope == -1:
                    return {UNKNOWN_WRITER} if self.external_alias(path) else {path}
                scope = self.module(self.parents[scope])
            return self.paths(scope, tuple(rest), context, seen=seen)
        key = (scope, name, position)
        if key in seen or len(seen) >= 32:
            return {UNKNOWN}
        seen = seen | {key}
        inactive = {"test", "production"} - context
        inactive.update(g[1:] if g.startswith("!") else "!" + g for g in context)
        candidates = set()
        while True:
            visible = [
                b for b in self.names.get((scope, name), ())
                if not b.gate & inactive
                and not (rest and b.value_only)
                and (b.start == -1 or not rest and b.start <= position < b.end)
            ]
            if visible:
                latest = max(b.start for b in visible)
                for b in visible:
                    if b.start != latest:
                        continue
                    if b.path[0] == "<expr>":
                        targets = {self.expression(b.path, context, seen)}
                    elif b.path[0] == "<typed>":
                        declared = self.declared_type(int(b.path[1]), context, seen)
                        if declared == UNKNOWN and len(b.path) == 4:
                            declared = self.expression(("<expr>", *b.path[2:]), context, seen)
                        targets = {declared}
                    elif rest and self.external_alias(b.path + tuple(rest), scope):
                        targets = {UNKNOWN_WRITER}
                    elif (b.path in (UNKNOWN, UNKNOWN_WRITER, OPTIONS_FACTORY)
                          or b.path[0] in ("<item>", "<module>", "<external>", "<record>")):
                        targets = {b.path}
                    elif b.path == (name,) and b.start == -1:
                        targets = {(name,)}
                    else:
                        targets = self.paths(scope, b.path, context, b.start - 1, seen)
                        if UNKNOWN in targets and b.path[-1] in BACKUP_WRAPPERS:
                            return {UNKNOWN_WRITER}
                        if b.start >= 0 and targets == {b.path} and len(b.path) == 1:
                            targets = {UNKNOWN}
                    # An alias of an opaque value can itself shadow a writer.
                    # Retain that evidence until the final call is resolved.
                    if UNKNOWN in targets or not b.gate <= context:
                        candidates.add(UNKNOWN)
                        if b.start >= 0 and b.path != path:
                            previous = self.paths(scope, path, context, b.start - 1, seen)
                            # A definitive new local hides an earlier file handle.
                            if b.gate <= context:
                                previous = previous - {FILE_HANDLE}
                            candidates.update(previous)
                    for target in targets:
                        if target in (UNKNOWN, UNKNOWN_WRITER):
                            candidates.add(target)
                        elif target[0] == "<external>" and self.external_alias(target[1:] + tuple(rest), scope):
                            candidates.add(UNKNOWN_WRITER)
                        elif target[0] == "<module>" and rest:
                            # A re-export can rename the writer again inside
                            # an inline module. Follow bindings, not spellings.
                            inner = int(target[1])
                            if (inner, rest[0]) in self.names or (inner, "*") in self.names:
                                candidates.update(self.paths(inner, tuple(rest), context, seen=seen))
                            else:
                                candidates.add(target + tuple(rest))
                        else:
                            candidates.add(target + tuple(rest))
                # Conditional items/imports may be absent. In that case Rust
                # still sees same-scope globs before considering outer scopes.
                if latest >= 0 or any(b.gate <= context for b in visible):
                    return candidates
            definite_glob = False
            for b in self.names.get((scope, "*"), ()):
                if b.gate & inactive:
                    continue
                imported = set()
                if self.external_alias(b.path[:-1] + path, scope):
                    # A top-level super::* preserves an unconditional parent
                    # use std::fs. A renamed or gated import still needs review.
                    if (scope == -1 and b.path == ("super", "*") and self.plain_parent_fs
                            and path[:1] == ("fs",) and writer_operator(path)):
                        imported.add(("std",) + path)
                    else:
                        imported.add(UNKNOWN_WRITER)
                if b.path == ("super", "*") and scope != -1:
                    imported.update(self.paths(scope, ("super",) + path, context, seen=seen))
                elif b.path == ("crate", "*") and scope != -1:
                    # A glob only contributes names actually bound at the root.
                    # A separate module file cannot prove the crate binding.
                    rooted = self.paths(-1, path, context, seen=seen)
                    if rooted != {path}:
                        imported.update(rooted)
                        if not self.crate_root:
                            imported.add(UNKNOWN)
                elif len(b.path) > 1:
                    for prefix in self.paths(scope, b.path[:-1], context, seen=seen):
                        if prefix[:1] == ("<module>",):
                            inner = int(prefix[1])
                            if (inner, name) in self.names or (inner, "*") in self.names:
                                imported.update(self.paths(inner, path, context, seen=seen))
                        elif prefix[:1] == ("<external>",) and self.external_alias(prefix[1:] + path, scope):
                            imported.add(UNKNOWN_WRITER)
                        elif name in WRITER_NAMESPACES.get(prefix, ()):
                            imported.add(prefix + path)
                        elif prefix == ("fs",) and name in FS_PRIMITIVES:
                            imported.add(UNKNOWN_WRITER)
                if imported:
                    candidates.update(imported)
                    if b.gate <= context:
                        definite_glob = True
                    else:
                        candidates.add(UNKNOWN)
            if definite_glob:
                return candidates
            if scope == -1 or self.bodies.get(scope, (None,))[0] == "mod":
                break
            scope = self.parents[scope]
        return candidates or {path}

    def context(self, index: int, test: bool) -> set[str]:
        context = {"test" if test else "production"}
        outer = self.scope[index]
        while outer != -1:
            if outer in self.guards:
                context.update(self.guards[outer] - {"cfg:?", "test", "production"})
            outer = self.parents[outer]
        return context

    def declared_type(self, start: int, context: set[str], seen=frozenset()) -> tuple[str, ...]:
        """Only direct paths and references carry a file or record identity."""
        t = self.tokens
        while start < len(t) and t[start].value in ("&", "&&", "mut", "'", "("):
            if t[start].value == "(" and self.until(start + 1, {","}) != self.pairs.get(start):
                return UNKNOWN  # A tuple is not a parenthesized single type.
            start += 2 if t[start].value == "'" else 1
        if start >= len(t):
            return UNKNOWN
        end = start + 1 if t[start].value == "::" else start
        while end + 2 < len(t) and t[end + 1].value == "::" and t[end + 2].kind == "ident":
            end += 2
        if end >= len(t) or t[end].kind != "ident":
            return UNKNOWN
        _, path = self.path_at(end)
        targets = self.paths(self.scope[start], path, context, seen=seen)
        if len(targets) == 1:
            sole = next(iter(targets))
            if sole[0] == "<record>":
                return sole
            if sole in (("std", "fs", "File"), ("fs", "File")):
                return FILE_HANDLE
        # An intermediate glob can hide the type's path in this file. Also
        # check its declared name against the cross-file export evidence.
        for target in targets | {path}:
            if target[:1] == ("<external>",):
                target = target[1:]
            if self.external_alias(target + ("create",), self.scope[start]):
                return MAYBE_FILE
        if targets & {("std", "fs", "File"), ("fs", "File"), ("File",), UNKNOWN_WRITER}:
            return MAYBE_FILE
        return UNKNOWN

    def receiver_type(self, index: int, context: set[str]) -> tuple[str, ...]:
        """Resolve self in a local impl, including impl Trait for Type."""
        scope = self.scope[index]
        while scope != -1:
            kind, keyword = self.bodies.get(scope, (None, -1))
            if kind == "impl":
                start = keyword + 1
                if self.tokens[start].value == "<":
                    start = self.until(start + 1, {">"}) + 1
                for i in range(start, scope):
                    if self.tokens[i].value == "where":
                        break
                    if self.tokens[i].value == "for":
                        start = i + 1
                return self.declared_type(start, context)
            scope = self.parents[scope]
        return UNKNOWN

    def file_at(self, j: int, test: bool, seen=frozenset()) -> bool | None:
        # Follow the visible local binding, including a nested let or shadow.
        # A chained File::create(path)?.set_len(n) has no local name.
        t = self.tokens
        if j < 0:
            return False
        context = self.context(j, test)
        if t[j].kind == "ident" or t[j].value == "num":
            if j >= 2 and t[j - 1].value == ".":
                receiver = t[j - 2].value
                records = ({self.receiver_type(j, context)} if receiver == "self"
                           else self.paths(self.scope[j], (receiver,), context, j, seen))
                targets = set()
                field_name = t[j].raw if t[j].value == "num" else t[j].value
                for record in records:
                    field = self.field_types.get(record, {}).get(field_name)
                    if field is not None and field >= 0:
                        targets.add(self.declared_type(field, context, seen))
                    else:
                        # A field on an opaque or external record can be a
                        # file even when the receiver was created elsewhere.
                        targets.add(MAYBE_FILE)
            else:
                targets = self.paths(self.scope[j], (t[j].value,), context, j, seen)
            if MAYBE_FILE in targets or FILE_HANDLE in targets and len(targets) > 1:
                return None
            return FILE_HANDLE in targets
        if t[j].value == "?":
            j -= 1
        if j in self.pairs and t[j].value == ")" and self.pairs[j] > 0:
            previous = self.constructors.get(self.pairs[j], self.pairs[j] - 1)
            if t[previous].kind == "ident" and t[previous].value not in EXPR_KEYWORDS:
                return self.produces_file(previous, context, seen)
            if t[previous].value not in (")", "]", "!"):
                return self.file_at(j - 1, test, seen)
        return False

    def writer(self, index: int, test: bool, qualified: QualifiedCall | None) -> str | None:
        if qualified is None:
            return self.writer_path(index, test, self.path_at(index)[1])
        owner, trait = qualified.owner, qualified.trait
        method = self.tokens[index].value
        if owner == ("Self",):
            receiver = self.receiver_type(index, self.context(index, test))
            if receiver in (UNKNOWN, MAYBE_FILE):
                return "?"
            if receiver == FILE_HANDLE:
                owner = ("::", "std", "fs", "File")
        if owner in (UNKNOWN, ("_",)) or trait == UNKNOWN:
            return "?"
        direct = self.writer_path(index, test, owner + (method,))
        if not trait or direct in (None, "?"):
            return direct
        # The trait and the type resolve separately. A local Write trait
        # on File, or std::io::Write on a Vec, is not a filesystem writer.
        via = self.writer_path(index, test, trait + (method,))
        return via if via in ("?", "Write::" + method) else None

    def writer_path(self, index: int, test: bool, path: tuple[str, ...]) -> str | None:
        scope = self.scope[index]
        context = self.context(index, test)
        targets = self.paths(scope, path, context, index)

        writers = {writer_operator(target) for target in targets}
        if len(writers) > 1 or UNKNOWN_WRITER in targets:
            return "?"
        if targets == {path} and writers == {None}:
            if len(path) == 1 and path[0] in BACKUP_WRAPPERS:
                return "?"
            if path[0] in self.gated_names:
                other = {"production" if test else "test"}
                if any(writer_operator(p) for p in self.paths(scope, path, other, index)):
                    return "?"
        if UNKNOWN in targets:
            # A local parameter, pattern or conditional import can hide a
            # writer. The hidden binding is evidence of ambiguity, not credit.
            imported = self.paths(scope, path, context)
            if any(writer_operator(p) for p in imported | targets) or path[-1] in BACKUP_WRAPPERS:
                return "?"
        return writers.pop()


def scan_file(
    scanned: ScannedFile,
    file_posture: str,
    file_test_gate: bool,
    errors: list[str] | None = None,
    exports: WriterExports | None = None,
) -> list[dict[str, Any]]:
    tokens = scanned.tokens
    pairs = scanned.pairs
    n = len(tokens)
    file_test = file_posture in ("test", "fixture") or file_test_gate
    frames: list[dict[str, Any]] = [
        {"kind": "root", "name": "", "is_item": True, "test": file_test}
    ]
    pending_items: dict[int, dict[str, Any]] = {}
    bodies: dict[int, tuple[str, int]] = {}
    scope_info: list[tuple[str, str, bool]] = [("", "", file_test)] * n
    pending_attrs: list[dict[str, Any]] = []
    prev_sig: int | None = None
    test_statement_end = -1
    uncertain_arm: set[int] = set()
    i = 0

    def module_path() -> str:
        return "::".join(frame["name"] for frame in frames if frame["kind"] == "mod" and frame["name"])

    def item_path() -> str:
        parts = [
            frame["name"]
            for frame in frames
            if frame["kind"] in ("fn", "impl") and frame["name"]
        ]
        return "::".join(parts)

    def active_test() -> bool:
        return i < test_statement_end or any(frame.get("test") for frame in frames)

    def test_gate_end(start: int) -> int:
        # The first field follows a brace. Require a field separator here,
        # since a brace can also introduce an ordinary statement block.
        element = prev_sig is not None and tokens[prev_sig].value in ("(", "[", ",")
        if prev_sig is not None and tokens[prev_sig].value == "{" and start + 1 < n:
            element = tokens[start + 1].value in (":", ",")
        arm = block_end = None
        angles = 0
        inputs = False
        end = start
        while end < n and tokens[end].value not in (";", "}", ")", "]"):
            value = tokens[end].value
            if value == "=>":
                if arm is not None:
                    # No intervening comma. A plain block has a proven end.
                    # For other bodies the next arm's guard may already have
                    # begun. Refuse affected calls, never the following body.
                    if tokens[arm].value == "{":
                        return pairs.get(arm, arm) + 1
                    uncertain_arm.update(range(arm, end))
                    return end
                arm = end + 1
                element = True
                block_end = None
                angles, inputs = 0, False
            elif element:
                previous = tokens[end - 1].value
                if value == "<" and (angles or previous in ("::", "=>", ":") or end == start):
                    angles += 1
                elif value in (">", ">>"):
                    angles = max(0, angles - len(value))
                elif value == "|" and (inputs or end == start or previous in ("move", "async", "=>", ":")):
                    inputs = not inputs
                elif value == "," and not angles and not inputs:
                    break
            elif value == "{" and block_end is None:
                # A later arrow can prove this was a struct pattern.
                block_end = pairs.get(end, end) + 1
            end = pairs.get(end, end) + 1
        return block_end or end

    def begin_item(keyword: str, j: int, attrs: list[dict[str, Any]]) -> tuple[bool, int]:
        if j + 1 >= n or (tokens[j + 1].kind != "ident" and keyword != "impl"):
            return False, j
        name_token = tokens[j + 1]
        name = name_token.value
        if keyword == "mod":
            k = j + 2
            while k < n and tokens[k].value not in ("{", ";"):
                k += 1
            cfg_test = any(attr["cfg_test"] for attr in attrs)
            if k < n and tokens[k].value == "{":
                bodies[k] = ("mod", j)
                pending_items[k] = {
                    "kind": "mod",
                    "name": name,
                    "is_item": True,
                    "test": cfg_test,
                }
            return True, j
        if keyword == "fn":
            k = j + 2
            paren = 0
            bracket = 0
            while k < n:
                value = tokens[k].value
                if value == "(":
                    paren += 1
                elif value == ")":
                    paren -= 1
                elif value == "[":
                    bracket += 1
                elif value == "]":
                    bracket -= 1
                elif paren == 0 and bracket == 0 and value in ("{", ";"):
                    break
                k += 1
            cfg_test = any(attr["cfg_test"] for attr in attrs)
            test_fn = any(attr["test_fn"] for attr in attrs)
            if k < n and tokens[k].value == "{":
                bodies[k] = ("fn", j)
                pending_items[k] = {
                    "kind": "fn",
                    "name": name,
                    "is_item": True,
                    "test": cfg_test or test_fn,
                }
            return True, j
        if keyword in ("impl", "struct", "enum", "trait", "union"):
            k = j + 2 if keyword != "impl" else j + 1
            if keyword == "impl":
                header: list[Token] = []
                seen_where = False
                paren = 0
                bracket = 0
                while k < n:
                    value = tokens[k].value
                    if value == "(":
                        paren += 1
                    elif value == ")":
                        paren -= 1
                    elif value == "[":
                        bracket += 1
                    elif value == "]":
                        bracket -= 1
                    elif paren == 0 and bracket == 0 and value in ("{", ";"):
                        break
                    if paren == 0 and bracket == 0 and value == "where":
                        seen_where = True
                    if not seen_where:
                        header.append(tokens[k])
                    k += 1
                item_name = impl_name(header)
            else:
                k = j + 2
                paren = 0
                bracket = 0
                while k < n:
                    value = tokens[k].value
                    if value == "(":
                        paren += 1
                    elif value == ")":
                        paren -= 1
                    elif value == "[":
                        bracket += 1
                    elif value == "]":
                        bracket -= 1
                    elif paren == 0 and bracket == 0 and value in ("{", ";"):
                        break
                    k += 1
                item_name = name
            cfg_test = any(attr["cfg_test"] for attr in attrs)
            if k < n and tokens[k].value == "{":
                if keyword in ("struct", "impl"):
                    bodies[k] = (keyword, j)
                pending_items[k] = {
                    "kind": keyword,
                    "name": item_name,
                    "is_item": True,
                    "test": cfg_test,
                }
            return True, j
        return False, j

    while i < n:
        token = tokens[i]
        if token.value == "#" and i + 1 < n:
            j = i + 1
            inner = False
            if tokens[j].value == "!":
                inner = True
                j += 1
            if j < n and tokens[j].value == "[":
                end = pairs.get(j, j)
                attr = attribute_info(tokens[j + 1 : end])
                if inner:
                    if attr["cfg_test"]:
                        frames[-1]["test"] = True
                else:
                    pending_attrs.append(attr)
                i = end + 1
                continue
        if token.value == "{":
            if i in pending_items:
                frame = pending_items.pop(i)
                frames.append(frame)
            else:
                frames.append({
                    "kind": "block", "name": "", "is_item": False,
                    "test": any(a["cfg_test"] for a in pending_attrs),
                })
                pending_attrs = []
            scope_info[i] = (module_path(), item_path(), active_test())
            prev_sig = i
            i += 1
            continue
        if token.value == "}":
            scope_info[i] = (module_path(), item_path(), active_test())
            if len(frames) > 1:
                frames.pop()
            prev_sig = i
            i += 1
            continue
        if token.kind == "ident" and (prev_sig is None or tokens[prev_sig].value in BOUNDARY_TOKENS):
            j = i
            while j < n:
                current = tokens[j]
                if current.kind != "ident":
                    break
                if current.value == "pub":
                    j += 1
                    if j < n and tokens[j].value == "(":
                        j = pairs.get(j, j) + 1
                    continue
                if current.value in MODIFIERS:
                    modifier = current.value
                    j += 1
                    if modifier == "extern" and j < n and tokens[j].kind == "literal":
                        j += 1
                    continue
                break
            if j < n and tokens[j].kind == "ident" and tokens[j].value in ITEMS:
                keyword = tokens[j].value
                handled, keyword_index = begin_item(keyword, j, pending_attrs)
                if handled:
                    pending_attrs = []
                    prev_sig = keyword_index
                    i = keyword_index + 1
                    continue
        if pending_attrs:
            if any(a["cfg_test"] for a in pending_attrs):
                test_statement_end = max(test_statement_end, test_gate_end(i))
            pending_attrs = []
        scope_info[i] = (module_path(), item_path(), active_test())
        prev_sig = i
        i += 1

    bindings = WriterBindings(scanned, bodies, exports or WriterExports({}, set()))

    rows: list[dict[str, Any]] = []
    occurrence_counts: Counter[tuple[str, str, str, str, str]] = Counter()

    def close_paren(open_index: int) -> int:
        return pairs.get(open_index, open_index)

    def has_file(receiver: int, operator: int) -> bool:
        result = bindings.file_at(receiver, scope_info[operator][2])
        if result is None:
            error = f"unresolved writer scope: {scanned.rel}:{tokens[operator].line} (file receiver)"
            if errors is None:
                raise ValueError(error)
            errors.append(error)
        return bool(result)

    def add_row(
        match_index: int,
        family: str,
        start: int,
        end: int,
        call_kind: str,
    ) -> None:
        if end < start:
            return
        if match_index in uncertain_arm:
            error = (f"unresolved writer scope: {scanned.rel}:{tokens[match_index].line} "
                     "(add a comma after the cfg(test) match arm)")
            if errors is None:
                raise ValueError(error)
            errors.append(error)
            return
        mod_path, item, is_test = scope_info[match_index]
        call_tokens = tokens[start : end + 1]
        normalized = normalize_tokens(call_tokens)
        digest = hashlib.sha256(normalized.encode("utf-8")).hexdigest()
        occurrence_key = (scanned.rel, mod_path, item, family, normalized)
        occurrence_counts[occurrence_key] += 1
        occurrence = occurrence_counts[occurrence_key]
        identity_material = (
            f"{scanned.package}\n{scanned.rel}\n{mod_path}\n{item}\n"
            f"{family}\n{normalized}\n{occurrence}"
        )
        row_hash = hashlib.sha256(identity_material.encode("utf-8")).hexdigest()[:24]
        row_id = f"wsi1:{row_hash}"
        posture = file_posture
        if posture == "production" and (is_test or file_test_gate):
            posture = "test"
        rows.append(
            {
                "id": row_id,
                "package": scanned.package,
                "source_path": scanned.rel,
                "module_path": mod_path,
                "containing_item": item,
                "primitive_family": family,
                "call_kind": call_kind,
                "target_class": posture,
                "source_line": tokens[match_index].line,
                "normalized_call_sha256": digest,
                "normalized_call_excerpt": normalized[:160],
                "occurrence": occurrence,
            }
        )

    i = 0
    while i < n:
        token = tokens[i]
        if token.kind == "ident" and i + 1 < n:
            prev = tokens[i - 1].value if i else ""
            qualified = bindings.qualified_at(i) if prev == "::" else None
            opening = i + 1
            if opening + 1 < n and tokens[opening].value == "::" and tokens[opening + 1].value == "<":
                # Skip balanced explicit type arguments, including nested >>.
                opening += 2
                angles = 1
                while opening < n and angles:
                    value = tokens[opening].value
                    if value == "<":
                        angles += 1
                    elif value in (">", ">>"):
                        angles -= len(value)
                    elif value == ";":
                        break
                    opening = pairs.get(opening, opening) + 1
            if opening < n and tokens[opening].value == ")":
                start = qualified.start if qualified else bindings.path_at(i)[0]
                if start > 1 and tokens[start - 1].value == "*" and tokens[start - 2].value == "(":
                    start -= 1
                while opening < n and pairs.get(opening) == start - 1:
                    # A grouped path is callable. In choose(save)(...), save
                    # is an argument, not the operator of the second call.
                    if start >= 2:
                        before = tokens[start - 2]
                        if before.kind == "ident" and before.value not in EXPR_KEYWORDS:
                            break
                        if before.value in (")", "]", "!"):
                            break
                    start -= 1
                    opening += 1
            if (
                opening < n and tokens[opening].value == "("
                and prev not in ("fn", ".", "struct", "enum", "trait", "mod")
            ):
                # A grouped path or explicit type arguments can separate
                # a qualified constructor's name from its argument list.
                if qualified and token.value in ("open", "create", "create_new"):
                    bindings.constructors[opening] = i
                original = bindings.writer(i, scope_info[i][2], qualified)
                if i in uncertain_arm and original is None:
                    original = bindings.writer(i, False, qualified)
                if original == "?":
                    error = f"unresolved writer scope: {scanned.rel}:{token.line} ({token.value})"
                    if errors is None:
                        raise ValueError(error)
                    errors.append(error)
                elif original in ASSOCIATED:
                    family = ASSOCIATED[original]
                    end = close_paren(opening)
                    if family in ("file_options", "open_options"):
                        j = end + 1
                        while (j + 2 < n and tokens[j].value == "."
                               and tokens[j + 1].kind == "ident" and tokens[j + 2].value == "("):
                            end = close_paren(j + 2)
                            j = end + 1
                    kind = "ufcs_write" if original.startswith("Write::") else "direct_primitive"
                    if family == "open_options" and token.value != "new":
                        kind = "options_factory_call"
                    start = qualified.start if qualified else i - 2 if prev == "::" else i
                    add_row(i, family, start, end, kind)
                elif original == "io::copy":
                    end = close_paren(opening)
                    destination = end - 2 if tokens[end - 1].value == "," else end - 1
                    if has_file(destination, i):
                        add_row(i, "copy", i - 2 if prev == "::" else i, end, "file_handle_copy")
                elif original in FS_PRIMITIVES:
                    kind = "direct_primitive" if prev == "::" else "aliased_primitive"
                    add_row(i, FS_PRIMITIVES[original], i - 2 if prev == "::" else i,
                            close_paren(opening), kind)
                elif original in CANONICAL_WRAPPERS:
                    kind = "canonical_wrapper_call"
                    if original != token.value:
                        kind = "aliased_canonical_wrapper_call"
                    elif scanned.package == "effortless-repo-edit" and scanned.rel.endswith(
                        ("atomic_write.rs", "single_target_apply.rs")
                    ):
                        kind = "canonical_wrapper_implementation"
                    add_row(i, CANONICAL_WRAPPERS[original], i, close_paren(opening), kind)
        if (
            token.kind == "ident"
            and token.value in ("write", "write_all", "write_fmt", "set_len", "set_permissions")
            and i + 1 < n
            and tokens[i + 1].value == "("
            and i >= 2 and tokens[i - 1].value == "."
            and has_file(i - 2, i)
        ):
            start = i - 2
            if tokens[start].value == "?":
                start -= 1
            while start in pairs and tokens[start].value == ")" and pairs[start] > 0:
                start = pairs[start] - 1
                if start < 2 or tokens[start - 1].value != ".":
                    break
                start -= 2
            if start >= 2 and tokens[start - 1].value == ".":
                start -= 2
            family = ASSOCIATED["File::" + token.value]
            add_row(i, family, start, close_paren(i + 1), "direct_primitive")
        i += 1
    return rows


def discover_rows(
    root: Path, errors: list[str] | None = None,
) -> tuple[list[dict[str, Any]], dict[str, Any]]:
    crate_root = root / "crates"
    files: list[tuple[str, str]] = []
    if crate_root.is_dir():
        for package in PRODUCT_PACKAGES:
            package_dir = crate_root / package
            if not package_dir.is_dir():
                continue
            for path in sorted(
                package_dir.rglob("*.rs"), key=lambda path: path.relative_to(root).as_posix()
            ):
                rel = path.relative_to(root).as_posix()
                parts = Path(rel).parts
                if parts and parts[0] == "target":
                    continue
                files.append((rel, package))
    scanned_files = {
        rel: load_scanned_file(root, rel, package) for rel, package in files
    }
    roots, builds = cargo_targets(root, {package for _, package in files}, errors)
    file_gates, alternate_modules = compute_file_gates(root, scanned_files, roots, errors)
    exports = writer_exports(scanned_files, alternate_modules)
    rows: list[dict[str, Any]] = []
    source_hasher = hashlib.sha256()
    for rel, package in files:
        scanned = scanned_files[rel]
        posture = file_target_class(rel, file_gates.get(rel), root / rel in builds)
        source_hasher.update(rel.encode("utf-8"))
        source_hasher.update(b"\0")
        source_hasher.update(scanned.text.encode("utf-8"))
        source_hasher.update(b"\0")
        rows.extend(scan_file(scanned, posture, file_gates.get(rel, False), errors, exports))
    rows.sort(
        key=lambda row: (
            row["package"],
            row["source_path"],
            row["source_line"],
            row["primitive_family"],
            row["id"],
        )
    )
    metadata = {
        "source_digest": f"sha256:{source_hasher.hexdigest()}",
        "source_files_scanned": len(files),
    }
    return rows, metadata


def parse_ledger(path: Path) -> tuple[dict[str, dict[str, Any]], list[str]]:
    errors: list[str] = []
    try:
        data = tomllib.loads(path.read_text(encoding="utf-8"))
    except OSError as error:
        return {}, [f"disposition ledger unreadable: {error}"]
    except tomllib.TOMLDecodeError as error:
        return {}, [f"disposition ledger invalid TOML: {error}"]
    if data.get("schema") != DISPOSITIONS_SCHEMA:
        errors.append(f"disposition ledger schema must be {DISPOSITIONS_SCHEMA}")
    raw_entries = data.get("disposition")
    if raw_entries is None:
        raw_entries = []
    if not isinstance(raw_entries, list):
        return {}, errors + ["disposition ledger must contain [[disposition]] entries"]
    entries: dict[str, dict[str, Any]] = {}
    for index, entry in enumerate(raw_entries, start=1):
        if not isinstance(entry, dict):
            errors.append(f"disposition entry {index} is not a table")
            continue
        unknown = sorted(set(entry) - EVALUATION_KEYS)
        if unknown:
            errors.append(
                f"disposition entry {index} has unknown fields: {', '.join(unknown)}"
            )
        row_id = entry.get("id")
        if not isinstance(row_id, str) or not row_id.strip():
            errors.append(f"disposition entry {index} has an invalid id")
            continue
        if row_id in entries:
            errors.append(f"duplicate disposition id: {row_id}")
            continue
        disposition = entry.get("disposition")
        if disposition not in DISPOSITIONS:
            errors.append(f"disposition {row_id} has invalid disposition: {disposition!r}")
        for field in ("semantic_owner", "reason"):
            value = entry.get(field)
            if not isinstance(value, str) or not value.strip():
                errors.append(f"disposition {row_id} requires a non-empty {field}")
        follow_up = entry.get("follow_up_issue")
        if follow_up is not None:
            if not isinstance(follow_up, str) or not re.fullmatch(r"#\d+", follow_up):
                errors.append(
                    f"disposition {row_id} follow_up_issue must be a #<issue> reference"
                )
        if disposition == "DeferredWithNamedLimitation" and not follow_up:
            errors.append(
                f"disposition {row_id} DeferredWithNamedLimitation requires follow_up_issue"
            )
        if not isinstance(disposition, str) or (follow_up is not None and not isinstance(follow_up, str)):
            # Never pass an unhashable TOML array or table to the summary.
            continue
        entries[row_id] = {key: entry.get(key) for key in EVALUATION_KEYS}
    return entries, errors


def classify_rows(
    rows: list[dict[str, Any]],
    ledger: dict[str, dict[str, Any]],
) -> tuple[list[dict[str, Any]], list[str]]:
    errors: list[str] = []
    discovered_ids = {row["id"] for row in rows}
    for row_id in sorted(set(ledger) - discovered_ids):
        errors.append(f"stale disposition row (no matching source call site): {row_id}")
    classified: list[dict[str, Any]] = []
    for row in rows:
        entry = ledger.get(row["id"])
        output = dict(row)
        if entry is not None:
            if row["target_class"] != "production":
                errors.append(
                    "disposition ledger contains non-production row: "
                    f"{row['id']} ({row['source_path']}:{row['source_line']} "
                    f"target_class={row['target_class']})"
                )
            if (
                row["target_class"] == "production"
                and entry["disposition"] == "NotShippedOrTestOnly"
            ):
                errors.append(
                    "production writer cannot be classified NotShippedOrTestOnly in ledger: "
                    f"{row['id']} ({row['source_path']}:{row['source_line']})"
                )
            output.update(
                {
                    "disposition": entry["disposition"],
                    "semantic_owner": entry["semantic_owner"],
                    "reason": entry["reason"],
                    "follow_up_issue": entry.get("follow_up_issue"),
                }
            )
        elif row["target_class"] == "production":
            errors.append(
                "unclassified production writer: "
                f"{row['id']} ({row['source_path']}:{row['source_line']} "
                f"{row['primitive_family']} in {row['containing_item'] or row['module_path']})"
            )
            output.update(
                {
                    "disposition": None,
                    "semantic_owner": None,
                    "reason": None,
                    "follow_up_issue": None,
                }
            )
        else:
            output.update(
                {
                    "disposition": "NotShippedOrTestOnly",
                    "semantic_owner": "not-shipped",
                    "reason": (
                        f"Non-shipped {row['target_class']} row: test/fixture/example "
                        "source, not compiled into the shipped cargo-allow product path."
                    ),
                    "follow_up_issue": None,
                }
            )
        output["production"] = row["target_class"] == "production"
        classified.append(output)
    return classified, errors


def build_artifact(
    rows: list[dict[str, Any]],
    metadata: dict[str, Any],
) -> dict[str, Any]:
    disposition_counts = Counter(
        row["disposition"] for row in rows if isinstance(row["disposition"], str)
    )
    production_rows = [row for row in rows if row["production"]]
    production_disposition_counts = Counter(row["disposition"] for row in production_rows)
    target_class_counts = Counter(row["target_class"] for row in rows)
    follow_up_counts = Counter(
        row["follow_up_issue"] or "none" for row in production_rows
    )
    summary = {
        "total_rows": len(rows),
        "production_rows": len(production_rows),
        "non_production_rows": len(rows) - len(production_rows),
        "unclassified_production_rows": sum(
            1 for row in production_rows if row["disposition"] is None
        ),
        "target_class_counts": dict(sorted(target_class_counts.items())),
        "disposition_counts": {
            disposition: disposition_counts.get(disposition, 0)
            for disposition in DISPOSITIONS
        },
        "production_disposition_counts": {
            disposition: production_disposition_counts.get(disposition, 0)
            for disposition in DISPOSITIONS
        },
        "production_follow_up_counts": dict(sorted(follow_up_counts.items())),
    }
    return {
        "schema": SCHEMA,
        "schema_id": "WriterSurfaceInventoryV1",
        "generator": GENERATOR,
        "authority": (
            "Generated from current Rust source plus the reviewed disposition ledger "
            "policy/writer-surface-dispositions.toml; do not hand-edit this file or "
            "the generated Markdown projection."
        ),
        "scope": {
            "crates": PRODUCT_PACKAGES,
            "excluded_crates": EXCLUDED_PACKAGES,
            "language": "Rust source under crates/<package>/**/*.rs for the cargo-allow product closure",
            "semantic_denominator": (
                "Direct filesystem mutation calls (std::fs writes/removes/renames/copies/"
                "directory/link/symlink/permission mutations, File::create, File::create_new, "
                "File::options, OpenOptions::new, File::write/Write::write/Write::write_all/"
                "Write::write_fmt, .set_len, .set_permissions and io::copy to source-visible "
                "file handles including direct parameters and local record fields, "
                "rustix::fs::mkdirat, and calls to allow-rust's "
                "scan_cache_store::cache_open_options), import-aliased "
                "direct primitives, plus calls to the canonical effortless-repo-edit wrapper "
                "registry: "
                + ", ".join(sorted(CANONICAL_WRAPPERS))
                + "."
            ),
            "primitive_families": PRIMITIVE_FAMILIES + sorted(CANONICAL_WRAPPERS.values()),
            "exclusions": [
                "target/**, vendor/**, generated build output",
                "Cargo build entries use package.build or package-root build.rs. A reachable product module takes precedence",
                "test/fixture/example/benchmark Rust files remain in the denominator with target_class test/fixture/generated-tool and disposition NotShippedOrTestOnly rather than being filtered out",
                "inline cfg(test) modules and #[test] functions are classified by syntax/cfg gate, not by file path alone",
                "read-only File::options/OpenOptions sites remain as rows with ReadOnlyInput disposition",
                "non-Rust scripts/workflows and sibling cargo-intent/cargo-proof products are outside this first Rust slice",
                "macro formatting writes (write!/writeln!) are attributed to the originating open/create row rather than emitted as a second row",
            ],
        },
        "claim_boundary": (
            "This source inventory checks the listed direct operations in the cargo-allow "
            "product closure. Detected ambiguous bindings block generation and checking. "
            "It does not expand macros, infer arbitrary return types, resolve all module "
            "or feature combinations, or prove writer atomicity, target safety or collision freedom."
        ),
        "follow_on_owners": {
            "#3720": (
                "receipt, report, general-output, artifact-set, and release-output target "
                "convergence and collision preflight"
            ),
            "#3721": (
                "spec-system secondary bootstrap, backup/restore/cleanup, lock/cache/temp "
                "secondary writers, multi-file writer settlement, and hosted Windows limits"
            ),
        },
        "source_identity": metadata,
        "summary": summary,
        "rows": rows,
    }


def render_markdown(artifact: dict[str, Any]) -> str:
    summary = artifact["summary"]
    lines: list[str] = []
    lines.append("# Writer Surface Inventory V1 (Generated)")
    lines.append("")
    lines.append("<!-- Generated by scripts/writer-surface-inventory.py; do not hand-edit. -->")
    lines.append("")
    lines.append(
        "This is a generated projection of "
        "`docs/release/evidence/writer-surface-inventory.v1.json`. The JSON machine "
        "artifact, current source, and reviewed disposition ledger "
        "`policy/writer-surface-dispositions.toml` are authoritative."
    )
    lines.append("")
    lines.append("## Claim boundary")
    lines.append("")
    lines.append(artifact["claim_boundary"])
    lines.append("")
    lines.append("## Scope and denominator")
    lines.append("")
    lines.append(f"- Crates scanned: {', '.join(artifact['scope']['crates'])}")
    lines.append(f"- Excluded crates: {', '.join(artifact['scope']['excluded_crates'])}")
    lines.append(f"- Semantic denominator: {artifact['scope']['semantic_denominator']}")
    lines.append(f"- Source files scanned: {artifact['source_identity']['source_files_scanned']}")
    lines.append(f"- Source content digest: `{artifact['source_identity']['source_digest']}`")
    lines.append("")
    lines.append("Exclusions and attribution rules:")
    lines.append("")
    for exclusion in artifact["scope"]["exclusions"]:
        lines.append(f"- {exclusion}")
    lines.append("")
    lines.append("## Summary")
    lines.append("")
    lines.append("| Metric | Count |")
    lines.append("| --- | ---: |")
    lines.append(f"| Total rows scanned | {summary['total_rows']} |")
    lines.append(f"| Production rows | {summary['production_rows']} |")
    lines.append(f"| Non-production rows | {summary['non_production_rows']} |")
    lines.append(f"| Unclassified production rows | {summary['unclassified_production_rows']} |")
    lines.append("")
    lines.append("| Disposition | All rows | Production rows |")
    lines.append("| --- | ---: | ---: |")
    for disposition in DISPOSITIONS:
        lines.append(
            f"| {disposition} | {summary['disposition_counts'][disposition]} | "
            f"{summary['production_disposition_counts'][disposition]} |"
        )
    lines.append("")
    lines.append("Production rows by follow-up owner:")
    lines.append("")
    for issue, count in summary["production_follow_up_counts"].items():
        lines.append(f"- {issue}: {count}")
    lines.append("")
    lines.append("Follow-on owners:")
    lines.append("")
    for issue, description in artifact["follow_on_owners"].items():
        lines.append(f"- {issue}: {description}")
    lines.append("")
    production_rows = [row for row in artifact["rows"] if row["production"]]
    lines.append("## Production rows")
    lines.append("")
    lines.append(
        "| Row ID | Location | Containing item | Family | Disposition | Owner | Follow-up |"
    )
    lines.append("| --- | --- | --- | --- | --- | --- | --- |")
    for row in production_rows:
        item = row["containing_item"] or row["module_path"] or "-"
        follow_up = row["follow_up_issue"] or "-"
        lines.append(
            f"| `{row['id']}` | `{row['source_path']}:{row['source_line']}` | "
            f"`{item}` | `{row['primitive_family']}` | {row['disposition']} | "
            f"{row['semantic_owner']} | {follow_up} |"
        )
    lines.append("")
    lines.append("## Non-production rows (NotShippedOrTestOnly)")
    lines.append("")
    lines.append("Non-production rows remain in the machine denominator with explicit disposition.")
    lines.append("")
    non_production = [row for row in artifact["rows"] if not row["production"]]
    grouped: dict[str, list[dict[str, Any]]] = {}
    for row in non_production:
        grouped.setdefault(row["source_path"], []).append(row)
    lines.append("| Path | Rows | Target class | Families |")
    lines.append("| --- | ---: | --- | --- |")
    for path in sorted(grouped):
        path_rows = grouped[path]
        classes = sorted({row["target_class"] for row in path_rows})
        families = sorted({row["primitive_family"] for row in path_rows})
        lines.append(
            f"| `{path}` | {len(path_rows)} | {', '.join(classes)} | "
            f"{', '.join(f'`{family}`' for family in families)} |"
        )
    lines.append("")
    return "\n".join(lines)


def json_bytes(artifact: dict[str, Any]) -> bytes:
    # Keep metadata readable while emitting one compact, deterministic JSON row
    # per line so the authoritative machine artifact stays diff-friendly.
    lines = ["{"]
    keys = list(artifact.keys())
    for index, key in enumerate(keys):
        value = artifact[key]
        comma = "," if index + 1 < len(keys) else ""
        if key == "rows":
            lines.append('  "rows": [')
            rows = value
            for row_index, row in enumerate(rows):
                row_comma = "," if row_index + 1 < len(rows) else ""
                lines.append(
                    "    "
                    + json.dumps(row, ensure_ascii=True, separators=(",", ":"))
                    + row_comma
                )
            lines.append(f"  ]{comma}")
        else:
            rendered = json.dumps(value, indent=2, ensure_ascii=True)
            rendered_lines = rendered.splitlines()
            lines.append(f'  {json.dumps(key)}: {rendered_lines[0]}')
            for continuation in rendered_lines[1:]:
                lines.append("  " + continuation)
            if len(rendered_lines) == 1:
                lines[-1] = lines[-1] + comma
            else:
                lines[-1] = lines[-1] + comma
    lines.append("}")
    return ("\n".join(lines) + "\n").encode("utf-8")


def classify_for_root(
    root: Path,
    ledger_path: Path,
) -> tuple[list[dict[str, Any]], dict[str, Any], list[str]]:
    ledger, errors = parse_ledger(ledger_path)
    rows, metadata = discover_rows(root, errors)
    classified, classification_errors = classify_rows(rows, ledger)
    errors.extend(classification_errors)
    artifact = build_artifact(classified, metadata)
    return classified, artifact, errors


def check_inventory(
    root: Path,
    ledger_path: Path,
    json_path: Path,
    markdown_path: Path,
) -> tuple[dict[str, Any], list[str]]:
    _, artifact, errors = classify_for_root(root, ledger_path)
    expected_json = json_bytes(artifact)
    expected_markdown = render_markdown(artifact).encode("utf-8")
    # Generated artifacts are committed with LF, but a Windows checkout with
    # autocrlf can convert them to CRLF without changing repository content.
    def checkout_bytes(data: bytes) -> bytes:
        return data.replace(b"\r\n", b"\n")

    try:
        actual_json = checkout_bytes(json_path.read_bytes())
    except OSError as error:
        errors.append(f"generated JSON artifact unreadable: {error}")
    else:
        if actual_json != expected_json:
            errors.append(
                f"generated JSON artifact drift: {json_path}; rerun {GENERATOR}"
            )
    try:
        actual_markdown = checkout_bytes(markdown_path.read_bytes())
    except OSError as error:
        errors.append(f"generated Markdown artifact unreadable: {error}")
    else:
        if actual_markdown != expected_markdown:
            errors.append(
                f"generated Markdown artifact drift: {markdown_path}; rerun {GENERATOR}"
            )
    return artifact, errors


def write_text_lf(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)


def generate_inventory(
    root: Path,
    ledger_path: Path,
    json_path: Path,
    markdown_path: Path,
) -> tuple[dict[str, Any], list[str]]:
    _, artifact, errors = classify_for_root(root, ledger_path)
    if errors:
        return artifact, errors
    write_text_lf(json_path, json_bytes(artifact).decode("utf-8"))
    write_text_lf(markdown_path, render_markdown(artifact))
    return artifact, []


def summary_line(artifact: dict[str, Any]) -> str:
    summary = artifact["summary"]
    disposition_bits = " ".join(
        f"{disposition}={summary['disposition_counts'][disposition]}"
        for disposition in DISPOSITIONS
    )
    return (
        f"writer surface inventory: total={summary['total_rows']} "
        f"production={summary['production_rows']} "
        f"non_production={summary['non_production_rows']} "
        f"unclassified={summary['unclassified_production_rows']} "
        f"{disposition_bits}"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument(
        "--ledger",
        type=Path,
        default=Path("policy/writer-surface-dispositions.toml"),
    )
    parser.add_argument(
        "--json",
        type=Path,
        default=Path("docs/release/evidence/writer-surface-inventory.v1.json"),
    )
    parser.add_argument(
        "--markdown",
        type=Path,
        default=Path("docs/release/writer-surface-inventory.generated.md"),
    )
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    root = args.root.resolve()
    ledger_path = args.ledger if args.ledger.is_absolute() else root / args.ledger
    json_path = args.json if args.json.is_absolute() else root / args.json
    markdown_path = args.markdown if args.markdown.is_absolute() else root / args.markdown
    if args.check:
        artifact, errors = check_inventory(root, ledger_path, json_path, markdown_path)
    else:
        artifact, errors = generate_inventory(root, ledger_path, json_path, markdown_path)
    if errors:
        for error in sorted(set(errors)):
            print(f"error: {error}", file=sys.stderr)
        unresolved = sum(error.startswith("unresolved writer scope:") for error in errors)
        suffix = f" unresolved_scope={unresolved}" if unresolved else ""
        print(summary_line(artifact) + suffix)
        return 1
    print(summary_line(artifact))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
