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

CANONICAL_WRAPPERS = {
    "apply_single_target": "wrapper_apply_single_target",
    "apply_single_target_with_target": "wrapper_apply_single_target_with_target",
    "apply_single_target_with_target_and_expected_digest": "wrapper_apply_single_target_with_target_and_expected_digest",
    "write_file": "wrapper_write_file",
    "write_file_no_overwrite": "wrapper_write_file_no_overwrite",
    "write_file_create_new_atomic": "wrapper_write_file_create_new_atomic",
    "write_file_create_new_atomic_with_permissions": "wrapper_write_file_create_new_atomic_with_permissions",
}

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
    aliases: dict[str, str]


RAW_STRING_RE = re.compile(r'(?:b|c)?r(#*)"')
CHAR_RE = re.compile(r"'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^'\\])'")
OP_RE = re.compile(r"::|->|=>|\.\.=|\.\.|&&|\|\||!=|==|<=|>=|\+=|-=|\*=|/=|%=|&=|\|=|\^=|<<|>>")
NUMBER_RE = re.compile(r"[0-9][A-Za-z0-9_]*")
USE_ALIAS_RE = re.compile(
    r"\buse\s+([A-Za-z_][A-Za-z0-9_:]*?)::([A-Za-z_][A-Za-z0-9_]*)\s+as\s+([A-Za-z_][A-Za-z0-9_]*)\s*;"
)
USE_GROUP_ALIAS_RE = re.compile(
    r"\buse\s+([A-Za-z_][A-Za-z0-9_:]*?)::\{([^}]*)\}\s*;"
)


def strip_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", " ", text, flags=re.DOTALL)
    text = re.sub(r"//[^\n]*", " ", text)
    return text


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
    aliases: dict[str, str] = {}
    clean = strip_comments(text)
    for match in USE_ALIAS_RE.finditer(clean):
        original = match.group(2)
        alias = match.group(3)
        if original in FS_PRIMITIVES or original in CANONICAL_WRAPPERS:
            aliases[alias] = original
    for match in USE_GROUP_ALIAS_RE.finditer(clean):
        prefix = match.group(1)
        group = match.group(2)
        for item in group.split(","):
            alias_match = re.search(
                r"([A-Za-z_][A-Za-z0-9_]*)\s+as\s+([A-Za-z_][A-Za-z0-9_]*)",
                item,
            )
            if alias_match is None:
                continue
            original = alias_match.group(1)
            alias = alias_match.group(2)
            if original in FS_PRIMITIVES or original in CANONICAL_WRAPPERS:
                aliases[alias] = original
    return ScannedFile(rel, package, text, tokens, bracket_pairs(tokens), aliases)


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
    return {"cfg_test": cfg_test, "test_fn": test_fn, "path": path}


def collect_mod_decls(scanned: ScannedFile) -> list[dict[str, Any]]:
    tokens = scanned.tokens
    pairs = scanned.pairs
    decls: list[dict[str, Any]] = []
    pending: list[dict[str, Any]] = []
    i = 0
    n = len(tokens)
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
                if not inner:
                    pending.append(attribute_info(tokens[j + 1 : end]))
                i = end + 1
                continue
        if token.kind == "ident" and token.value == "pub":
            i += 1
            if i < n and tokens[i].value == "(":
                i = pairs.get(i, i) + 1
            continue
        if token.kind == "ident" and token.value == "mod" and i + 1 < n and tokens[i + 1].kind == "ident":
            name = tokens[i + 1].value
            j = i + 2
            if j < n and tokens[j].value == ";":
                cfg_test = any(attr["cfg_test"] for attr in pending)
                path = next((attr["path"] for attr in reversed(pending) if attr["path"]), None)
                decls.append({"name": name, "cfg_test": cfg_test, "path": path})
                pending = []
                i = j + 1
                continue
            pending = []
            i += 1
            continue
        if token.kind == "ident" and token.value in MODIFIERS:
            i += 1
            if token.value == "extern" and i < n and tokens[i].kind == "literal":
                i += 1
            continue
        if pending:
            pending = []
        i += 1
    return decls


def module_child_path(current: Path, name: str, path_attr: str | None) -> Path | None:
    if path_attr:
        candidates = [current.parent / path_attr]
        if current.name not in ("lib.rs", "main.rs", "mod.rs"):
            candidates.append(current.parent / current.stem / path_attr)
        for candidate in candidates:
            if candidate.is_file():
                return candidate
        return None
    if current.name in ("lib.rs", "main.rs", "mod.rs"):
        module_dir = current.parent
    else:
        module_dir = current.parent / current.stem
    for candidate in (module_dir / f"{name}.rs", module_dir / name / "mod.rs"):
        if candidate.is_file():
            return candidate
    return None


def compute_file_gates(root: Path, scanned_files: dict[str, ScannedFile]) -> dict[str, bool]:
    by_path = {root / rel: rel for rel in scanned_files}
    gates: dict[str, bool] = {}
    queue: list[tuple[Path, bool]] = []
    for rel, scanned in scanned_files.items():
        path = root / rel
        if not rel.startswith("crates/"):
            continue
        parts = Path(rel).parts
        if len(parts) >= 3 and parts[2] == "src" and path.name in ("lib.rs", "main.rs"):
            queue.append((path, False))
        if len(parts) >= 4 and parts[2] == "src" and parts[3] == "bin" and path.suffix == ".rs":
            queue.append((path, False))
    while queue:
        path, parent_gated = queue.pop()
        rel = by_path.get(path)
        if rel is None:
            continue
        existing = gates.get(rel)
        if existing is not None and (existing is False or existing == parent_gated):
            continue
        gates[rel] = parent_gated
        for decl in collect_mod_decls(scanned_files[rel]):
            child = module_child_path(path, decl["name"], decl["path"])
            if child is None:
                continue
            child_rel = by_path.get(child)
            if child_rel is None:
                continue
            queue.append((child, parent_gated or decl["cfg_test"]))
    return gates


def file_target_class(rel: str, gated_test: bool) -> str:
    path = Path(rel)
    parts = path.parts
    tail = parts[2:] if len(parts) > 2 else parts
    if "tests" in tail:
        if "fixtures" in tail:
            return "fixture"
        return "test"
    if "benches" in tail:
        return "test"
    if "examples" in tail:
        return "generated-tool"
    if path.name == "build.rs":
        return "build"
    if path.name == "tests.rs" or path.stem.endswith("_tests"):
        return "test"
    if gated_test:
        return "test"
    return "production"


def normalize_tokens(tokens: list[Token]) -> str:
    return " ".join("L" if token.kind == "literal" else token.value for token in tokens)


def handle_variables(tokens: list[Token], start: int, end: int, pairs: dict[int, int]) -> set[str]:
    variables: set[str] = set()
    i = start + 1
    while i < end:
        if tokens[i].kind == "ident" and tokens[i].value == "let":
            if i > start and tokens[i - 1].value in ("if", "while"):
                i += 1
                continue
            j = i + 1
            depth = 0
            equal_index: int | None = None
            while j < end:
                value = tokens[j].value
                if value in ("(", "[", "{"):
                    depth += 1
                elif value in (")", "]", "}"):
                    if depth == 0:
                        break
                    depth -= 1
                elif value == "=" and depth == 0:
                    equal_index = j
                    break
                elif value == ";" and depth == 0:
                    break
                j += 1
            if equal_index is None:
                i += 1
                continue
            pattern_idents = [
                token.value
                for token in tokens[i + 1 : equal_index]
                if token.kind == "ident" and token.value not in ("mut", "ref", "const")
            ]
            rhs_start = equal_index + 1
            j = rhs_start
            depth = 0
            while j < end:
                value = tokens[j].value
                if value in ("(", "[", "{"):
                    depth += 1
                elif value in (")", "]", "}"):
                    if depth == 0:
                        break
                    depth -= 1
                elif value == ";" and depth == 0:
                    break
                j += 1
            rhs = tokens[rhs_start:j]
            is_handle = any(
                token.kind == "ident"
                and token.value in ("create_unique_temp", "create_temp", "tempfile")
                for token in rhs
            )
            if not is_handle:
                for index in range(len(rhs) - 2):
                    if (
                        rhs[index].value == "File"
                        and rhs[index + 1].value == "::"
                        and rhs[index + 2].value in ("create", "create_new", "options")
                    ):
                        is_handle = True
                        break
            if not is_handle:
                for index in range(len(rhs) - 1):
                    if rhs[index].value == "." and rhs[index + 1].value == "open":
                        is_handle = True
                        break
            if is_handle:
                variables.update(pattern_identifiers for pattern_identifiers in pattern_idents)
            i = j if j > i else i + 1
            continue
        i += 1
    return variables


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


def scan_file(
    scanned: ScannedFile,
    file_posture: str,
    file_test_gate: bool,
) -> list[dict[str, Any]]:
    tokens = scanned.tokens
    pairs = scanned.pairs
    n = len(tokens)
    file_test = file_posture in ("test", "fixture") or file_test_gate
    frames: list[dict[str, Any]] = [
        {"kind": "root", "name": "", "is_item": True, "test": file_test}
    ]
    pending_items: dict[int, dict[str, Any]] = {}
    scope_info: list[tuple[str, str, bool]] = [("", "", file_test)] * n
    fn_ranges: list[tuple[int, int]] = []
    pending_attrs: list[dict[str, Any]] = []
    prev_sig: int | None = None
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
        return any(frame.get("test") for frame in frames)

    def begin_item(keyword: str, j: int, attrs: list[dict[str, Any]]) -> tuple[bool, int]:
        if j + 1 >= n or tokens[j + 1].kind != "ident":
            return False, j
        name_token = tokens[j + 1]
        name = name_token.value
        if keyword == "mod":
            k = j + 2
            while k < n and tokens[k].value not in ("{", ";"):
                k += 1
            cfg_test = any(attr["cfg_test"] for attr in attrs)
            if k < n and tokens[k].value == "{":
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
                frame["start"] = i
                frames.append(frame)
            else:
                frames.append({"kind": "block", "name": "", "is_item": False, "test": False})
            scope_info[i] = (module_path(), item_path(), active_test())
            prev_sig = i
            i += 1
            continue
        if token.value == "}":
            scope_info[i] = (module_path(), item_path(), active_test())
            if len(frames) > 1:
                frame = frames.pop()
                if frame.get("kind") == "fn" and frame.get("start") is not None:
                    fn_ranges.append((frame["start"], i))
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
            pending_attrs = []
        scope_info[i] = (module_path(), item_path(), active_test())
        prev_sig = i
        i += 1

    handle_vars_by_range = [
        (start, end, handle_variables(tokens, start, end, pairs))
        for start, end in fn_ranges
    ]

    def receiver_is_file_handle(index: int) -> bool:
        if index < 1 or tokens[index - 1].value != ".":
            return False
        receiver_index = index - 2
        if receiver_index < 0 or tokens[receiver_index].kind != "ident":
            return False
        receiver = tokens[receiver_index].value
        for start, end, variables in handle_vars_by_range:
            if start <= index <= end and receiver in variables:
                return True
        return False

    rows: list[dict[str, Any]] = []
    occurrence_counts: Counter[tuple[str, str, str, str, str]] = Counter()

    def close_paren(open_index: int) -> int:
        return pairs.get(open_index, open_index)

    def add_row(
        match_index: int,
        family: str,
        start: int,
        end: int,
        call_kind: str,
    ) -> None:
        if end < start:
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
        if (
            token.kind == "ident"
            and token.value in FS_PRIMITIVES
            and i >= 2
            and tokens[i - 1].value == "::"
            and tokens[i - 2].kind == "ident"
            and tokens[i - 2].value == "fs"
        ):
            if i + 1 < n and tokens[i + 1].value == "(":
                end = close_paren(i + 1)
                add_row(i, FS_PRIMITIVES[token.value], i - 2, end, "direct_primitive")
        if (
            token.kind == "ident"
            and token.value in ("create", "create_new")
            and i >= 2
            and tokens[i - 1].value == "::"
            and tokens[i - 2].value == "File"
            and i + 1 < n
            and tokens[i + 1].value == "("
        ):
            family = "file_create_new" if token.value == "create_new" else "file_create"
            add_row(i, family, i - 2, close_paren(i + 1), "direct_primitive")
        if (
            token.kind == "ident"
            and token.value == "set_len"
            and i >= 2
            and tokens[i - 1].value == "::"
            and tokens[i - 2].value == "File"
            and i + 1 < n
            and tokens[i + 1].value == "("
        ):
            add_row(i, "file_set_len", i - 2, close_paren(i + 1), "direct_primitive")
        if (
            token.kind == "ident"
            and token.value == "options"
            and i >= 2
            and tokens[i - 1].value == "::"
            and tokens[i - 2].value == "File"
            and i + 2 < n
            and tokens[i + 1].value == "("
            and tokens[i + 2].value == ")"
        ):
            j = i + 3
            end = i + 2
            while j + 2 < n and tokens[j].value == "." and tokens[j + 1].kind == "ident" and tokens[j + 2].value == "(":
                end = close_paren(j + 2)
                j = end + 1
            add_row(i, "file_options", i - 2, end, "direct_primitive")
        if (
            token.kind == "ident"
            and token.value == "new"
            and i >= 2
            and tokens[i - 1].value == "::"
            and tokens[i - 2].value == "OpenOptions"
            and i + 2 < n
            and tokens[i + 1].value == "("
            and tokens[i + 2].value == ")"
        ):
            j = i + 3
            end = i + 2
            while j + 2 < n and tokens[j].value == "." and tokens[j + 1].kind == "ident" and tokens[j + 2].value == "(":
                end = close_paren(j + 2)
                j = end + 1
            add_row(i, "open_options", i - 2, end, "direct_primitive")
        if (
            token.kind == "ident"
            and token.value in CANONICAL_WRAPPERS
            and i + 1 < n
            and tokens[i + 1].value == "("
        ):
            prev = tokens[i - 1].value if i > 0 else ""
            if prev not in ("fn", ".", "struct", "enum", "trait", "mod"):
                family = CANONICAL_WRAPPERS[token.value]
                call_kind = "canonical_wrapper_call"
                if scanned.package == "effortless-repo-edit" and scanned.rel.endswith(
                    ("atomic_write.rs", "single_target_apply.rs")
                ):
                    call_kind = "canonical_wrapper_implementation"
                add_row(i, family, i, close_paren(i + 1), call_kind)
        if (
            token.kind == "ident"
            and token.value in scanned.aliases
            and i + 1 < n
            and tokens[i + 1].value == "("
        ):
            prev = tokens[i - 1].value if i > 0 else ""
            if prev not in ("fn", ".", "::", "struct", "enum", "trait", "mod"):
                original = scanned.aliases[token.value]
                if original in FS_PRIMITIVES:
                    add_row(
                        i,
                        FS_PRIMITIVES[original],
                        i,
                        close_paren(i + 1),
                        "aliased_primitive",
                    )
                else:
                    family = CANONICAL_WRAPPERS[original]
                    add_row(
                        i,
                        family,
                        i,
                        close_paren(i + 1),
                        "aliased_canonical_wrapper_call",
                    )
        if (
            token.kind == "ident"
            and token.value in ("write", "write_all", "write_fmt")
            and i >= 2
            and tokens[i - 1].value == "::"
            and tokens[i - 2].value == "Write"
            and i + 1 < n
            and tokens[i + 1].value == "("
        ):
            family = {
                "write": "file_write",
                "write_all": "file_write_all",
                "write_fmt": "file_write_fmt",
            }[token.value]
            add_row(i, family, i - 2, close_paren(i + 1), "ufcs_write")
        if (
            token.kind == "ident"
            and token.value in ("write", "write_all", "write_fmt", "set_len")
            and receiver_is_file_handle(i)
            and i + 1 < n
            and tokens[i + 1].value == "("
        ):
            family = {
                "write": "file_write",
                "write_all": "file_write_all",
                "write_fmt": "file_write_fmt",
                "set_len": "file_set_len",
            }[token.value]
            add_row(i, family, i - 2, close_paren(i + 1), "direct_primitive")
        i += 1
    return rows


def discover_rows(root: Path) -> tuple[list[dict[str, Any]], dict[str, Any]]:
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
    file_gates = compute_file_gates(root, scanned_files)
    rows: list[dict[str, Any]] = []
    source_hasher = hashlib.sha256()
    for rel, package in files:
        scanned = scanned_files[rel]
        posture = file_target_class(rel, file_gates.get(rel, False))
        source_hasher.update(rel.encode("utf-8"))
        source_hasher.update(b"\0")
        source_hasher.update(scanned.text.encode("utf-8"))
        source_hasher.update(b"\0")
        rows.extend(scan_file(scanned, posture, file_gates.get(rel, False)))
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
                "Write::write_fmt, and .set_len on locally derived file handles), import-aliased "
                "direct primitives, plus calls to the canonical effortless-repo-edit wrapper "
                "registry: "
                + ", ".join(sorted(CANONICAL_WRAPPERS))
                + "."
            ),
            "primitive_families": PRIMITIVE_FAMILIES + sorted(CANONICAL_WRAPPERS.values()),
            "exclusions": [
                "target/**, vendor/**, generated build output",
                "Cargo build scripts (build.rs) are scanned and classified as build/non-shipped when present",
                "test/fixture/example/benchmark Rust files remain in the denominator with target_class test/fixture/generated-tool and disposition NotShippedOrTestOnly rather than being filtered out",
                "inline cfg(test) modules and #[test] functions are classified by syntax/cfg gate, not by file path alone",
                "read-only File::options/OpenOptions sites remain as rows with ReadOnlyInput disposition",
                "non-Rust scripts/workflows and sibling cargo-intent/cargo-proof products are outside this first Rust slice",
                "macro formatting writes (write!/writeln!) are attributed to the originating open/create row rather than emitted as a second row",
            ],
        },
        "claim_boundary": (
            "This is the checked writer denominator and drift guard for the cargo-allow "
            "product closure. Inventory membership does not prove writer atomicity, target "
            "safety, or collision freedom; it does not fix writer behavior."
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
    rows, metadata = discover_rows(root)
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
        print(summary_line(artifact))
        return 1
    print(summary_line(artifact))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
