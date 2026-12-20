#!/usr/bin/env python3
"""Check the local schema catalog without building cargo-allow or fetching any URLs."""

from __future__ import annotations

import json
import re
import unittest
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


def schema_links(text: str) -> set[str]:
    # Fenced examples can themselves show shorter fences. Only a complete
    # closing line with the original marker ends the example.
    lines = []
    fence = ""
    for line in text.splitlines():
        marker = re.match(r" {0,3}(`{3,}|~{3,})(.*)", line)
        if fence:
            if marker and marker[1].startswith(fence) and not marker[2].strip(" \t"):
                fence = ""
        elif marker and (marker[1][0] == "~" or "`" not in marker[2]):
            fence = marker[1]
        else:
            lines.append(line)

    # A code span inside a link label still leaves a real link.
    span = r"(?<!`)(`+)(?!`)[^\n]*?(?<!`)\1(?!`)"
    prose = re.sub(r"<!--.*?-->|" + span, "code", "\n".join(lines), flags=re.S)
    pattern = r"(?<![!\\])\[[^\[\]\n]+\]\(([^():\s]+\.json)(?:#[^)\s]*)?\)"
    return set(re.findall(pattern, prose))


class SchemaCatalog(unittest.TestCase):
    def test_index_and_schema_directory_agree(self):
        files = {path.name for path in SCHEMAS.glob("*.json")}
        self.assertIn("common.v1.json", files)
        links = schema_links((SCHEMAS / "README.md").read_text(encoding="utf-8"))
        self.assertEqual(
            files, links, "Link every JSON schema by filename from docs/schemas/README.md"
        )

    def test_document_ids(self):
        seen = {}
        index = (SCHEMAS / "README.md").read_text(encoding="utf-8")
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
                self.assertIn(f"`{base}`", index, "Document this URI base in the catalog")

    def test_only_local_catalog_links_count(self):
        sample = """
[one](one.json), [`two`](two.schema.json#/$defs/foo)
`three.schema.json` and `[example](four.json)`
<!-- [retired](five.json) -->
[external](https://example.com/six.json)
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
            ("  ```", "    ```", " ```"),
        ):
            with self.subTest(opening=opening, inside=inside):
                example = f"{opening}\n{inside}\n[fixture](ghost.json)\n"
                self.assertEqual(schema_links(example), set())
                sample = example + closing + "\n[real](one.json)"
                self.assertEqual(schema_links(sample), {"one.json"})


if __name__ == "__main__":
    unittest.main(verbosity=2)
