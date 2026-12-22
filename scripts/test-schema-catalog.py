#!/usr/bin/env python3
"""Check the local schema catalog without building cargo-allow or fetching any URLs."""

from __future__ import annotations

import json
import re
import shutil
import subprocess
import tempfile
import unittest
from html.parser import HTMLParser
from pathlib import Path

SCHEMAS = Path(__file__).resolve().parents[1] / "docs" / "schemas"
DEFAULT = "https://effortlessmetrics.dev/schemas/cargo-allow/"
BLOB = "https://github.com/EffortlessMetrics/cargo-allow/blob/main/docs/schemas/"
RAW = "https://raw.githubusercontent.com/EffortlessMetrics/cargo-allow/main/docs/schemas/"


def document_id(name: str) -> str | None:
    """Preserve existing document identities independently of the payload fields."""
    if name == "merge-group-receipt-v1.schema.json":
        return None
    if name == "shared-package-candidate.v1.schema.json":
        return "https://effortlessmetrics.dev/schemas/cargo-allow." + name
    if name == "cargo-allow.worklist-page-coverage.v1.schema.json":
        return "https://effortlessmetrics.com/schemas/" + name
    if name in (
        "cargo-allow.command-case-evidence.v1.schema.json",
        "cargo-allow.cli-reference.v1.schema.json",
    ):
        return "https://cargo-allow.dev/schemas/" + name
    if name in {
        "candidate-preparation-plan-v1.schema.json",
        "candidate-preparation-receipt-v1.schema.json",
    }:
        return RAW + name
    release_families = (
        "cargo-allow.crates-io-",
        "cargo-allow.final-",
        "cargo-allow.github-release-",
        "cargo-allow.publication-",
        "cargo-allow.release-",
        "extraction-cutover-",
    )
    if name.startswith(release_families) or name in {
        "allow-files-changie-package-admission.schema.json",
        "exact-candidate-receipt-v2.schema.json",
        "final-package-docs.v1.schema.json",
        "github-pr-check-v1.schema.json",
        "index-checksum-control-v1.schema.json",
        "isolated-install-receipt-v2.schema.json",
        "package-candidate-v2.schema.json",
        "rc-publication-incident-v1.schema.json",
        "release-manifest-v2.schema.json",
        "topology-publish-receipt.schema.json",
    }:
        return BLOB + name

    if name == "common.v1.json" or re.search(r"\.v\d+\.schema\.json$", name):
        return DEFAULT + name
    stem = name.removesuffix(".schema.json")
    versioned = {
        "cargo-allow-provider-contract-v1": "provider-contract.v1",
        "resolved-cargo-allow-config-v1": "resolved-cargo-allow-config.v1",
        "support-bundle": "support-bundle.v2",
    }
    return DEFAULT + versioned.get(stem, stem + ".v1") + ".schema.json"


class Catalog(HTMLParser):
    """Read links and documented URI bases from rendered prose."""

    def __init__(self):
        super().__init__()
        self.links: set[str] = set()
        self.inline_code: set[str] = set()
        self.in_pre = False
        self.in_code = False

    def handle_starttag(self, tag, attrs):
        if tag == "pre":
            self.in_pre = True
        elif tag == "code":
            self.in_code = True
        elif tag == "a" and not self.in_pre:
            href = dict(attrs).get("href") or ""
            path = href.partition("#")[0]
            if path.endswith(".json") and ":" not in path and not path.startswith("/"):
                self.links.add(path)

    def handle_endtag(self, tag):
        if tag == "pre":
            self.in_pre = False
        elif tag == "code":
            self.in_code = False

    def handle_data(self, data):
        if self.in_code and not self.in_pre:
            self.inline_code.add(data)


def render_catalog(text: str) -> Catalog:
    # Standalone Markdown mode uses the toolchain's Markdown parser. No
    # crate build or doctest. Supply a title so even the first input line
    # is parsed as Markdown instead of rustdoc title metadata.
    # CommonMark permits tabs after a closing fence. The Markdown
    # parser in rustdoc 1.100 accepts only spaces there. Strip padding
    # on fence lines in this copy, preserving indentation and prose.
    text = re.sub(r"^([ \t>]*(?:`{3,}|~{3,}))[ \t]+$", r"\1", text, flags=re.MULTILINE)
    with tempfile.TemporaryDirectory() as directory:
        source = Path(directory) / "catalog.md"
        source.write_text("% Schema catalog\n\n" + text, encoding="utf-8")
        subprocess.run(
            ["rustdoc", "--markdown-no-toc", "-o", directory, str(source)],
            check=True,
        )
        catalog = Catalog()
        catalog.feed(source.with_suffix(".html").read_text(encoding="utf-8"))
        catalog.close()
        return catalog


def schema_links(text: str) -> set[str]:
    return render_catalog(text).links


class SchemaCatalog(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        if not shutil.which("rustdoc"):
            raise RuntimeError("Install rustdoc and put it on PATH to check the schema catalog")
        index = (SCHEMAS / "README.md").read_text(encoding="utf-8")
        cls.catalog = render_catalog(index)

    def test_index_and_schema_directory_agree(self):
        files = {path.name for path in SCHEMAS.glob("*.json")}
        self.assertIn("common.v1.json", files)
        self.assertEqual(
            files,
            self.catalog.links,
            "Link every JSON schema by filename from docs/schemas/README.md",
        )

    def test_document_ids(self):
        seen = {}
        for path in sorted(SCHEMAS.glob("*.json")):
            with self.subTest(schema=path.name):
                schema = json.loads(path.read_text(encoding="utf-8"))
                self.assertIsInstance(schema, dict)
                expected = document_id(path.name)
                if expected is None:
                    self.assertNotIn("$id", schema)
                    continue
                actual = schema.get("$id")
                self.assertIsInstance(actual, str)
                self.assertNotIn(actual, seen, f"Duplicate $id also used by {seen.get(actual)}")
                seen[actual] = path.name
                self.assertEqual(actual, expected, "Review schema URI compatibility")
                base = actual.rsplit("/", 1)[0] + "/"
                self.assertIn(
                    base, self.catalog.inline_code, "Document this URI base in the catalog"
                )

    def test_only_local_catalog_links_count(self):
        sample = """
[one](one.json), [`two`](two.schema.json#/$defs/foo)
`three.schema.json` and `[example](four.json)`
<!-- [retired](five.json) -->
[external](https://example.com/six.json)
![image](nine.json)
[remote](//example.com/ten.json)
```text
[fixture](seven.json)
```
``[example](eight.json)``
"""
        self.assertEqual(schema_links(sample), {"one.json", "two.schema.json"})

    def test_fenced_examples(self):
        for opening, inside, closing in (
            ("~~~~text", "~~~", "~~~~"),
            ("````python", "```", "````"),
            ("```", "~~~", "  ````\t"),
            ("~~~", "~~~more", "~~~"),
            ("~~~md", "~~~\tnotes", "  ~~~~ \t \t "),
            ("```text", "``", "```\t\t"),
            ("  ```", "    ```", " ```"),
        ):
            with self.subTest(opening=opening, inside=inside):
                example = f"{opening}\n{inside}\n[fixture](ghost.json)\n"
                self.assertEqual(schema_links(example), set())
                sample = example + closing + "\n[real](one.json)"
                self.assertEqual(schema_links(sample), {"one.json"})

    def test_comments_and_fences_keep_their_own_boundaries(self):
        for example in (
            "<!--\n```\n-->",
            "  <!--\n\n~~~~\n[fixture](ghost.json)\n  -->",
            "```\n<!--\n```",
            "~~~md\n<!--\n[fixture](ghost.json)\n~~~",
        ):
            with self.subTest(example=example):
                sample = example + "\n\n[real](one.json)"
                self.assertEqual(schema_links(sample), {"one.json"})

    def test_code_spans_and_indented_examples(self):
        for example in (
            "`example\n[fixture](ghost.json)`",
            "``a ` shorter run\n[fixture](ghost.json)``",
            "    [fixture](ghost.json)",
            "\t[fixture](ghost.json)",
            "literal `<!--` and `[fixture](ghost.json)`",
        ):
            with self.subTest(example=example):
                sample = example + "\n[`real`](one.json)"
                self.assertEqual(schema_links(sample), {"one.json"})

        # An unmatched opener cannot swallow links in a later block.
        for boundary in ("\n\n", "\n- ", "\n```\n```\n", "\n<!-- comment -->\n"):
            with self.subTest(boundary=boundary):
                sample = "`open" + boundary + "[real](one.json)`"
                self.assertEqual(schema_links(sample), {"one.json"})

    def test_nested_lists_and_headings(self):
        for sample in (
            "- Schemas\n\n    - [real](one.json)",
            "1. Schemas\n\n    1. [real](one.json)",
            "`open\n---\n[real](one.json)`",
            "`open\n===\n[real](one.json)`",
            "> [real](one.json)\n>\n>     [fixture](ghost.json)",
            "> ~~~md\n> [fixture](ghost.json)\n> ~~~\t\n> [real](one.json)",
            "| Schema |\n| --- |\n| [real](one.json) |",
            "[real][schema]\n\n[schema]: one.json",
        ):
            with self.subTest(sample=sample):
                self.assertEqual(schema_links(sample), {"one.json"})

    def test_examples_cannot_stand_in_for_documented_bases(self):
        sample = f"`{DEFAULT}`\n\n<!-- `{RAW}` -->\n\n    {BLOB}\n"
        self.assertEqual(render_catalog(sample).inline_code, {DEFAULT})


if __name__ == "__main__":
    unittest.main(verbosity=2)
