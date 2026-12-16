#!/usr/bin/env python3
"""Characterization tests for the candidate crate selection and .crate identities."""

import json
import shutil
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from exact_candidate_package_identity import candidate_crates, crate_version_from_filename


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = Path("docs/dogfood/fixtures/release/candidate-crate-set.toml")
TOPOLOGY = Path("policy/product-package-topology-v2.toml")


class CandidateSelectionTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        for path in (FIXTURE, TOPOLOGY):
            (self.root / path).parent.mkdir(parents=True)
            shutil.copyfile(ROOT / path, self.root / path)
        self.fixture = self.root / FIXTURE
        self.names = tomllib.loads(self.fixture.read_text(encoding="utf-8"))["crates"]
        self.header = 'schema_id = "cargo-allow.candidate-crate-set.v1"\nschema_version = 1\n'
        self.inline = self.header + "crates = " + json.dumps(self.names)

    def test_live_selection_and_inline_toml_keep_fixture_order(self):
        self.assertEqual(candidate_crates(ROOT), self.names)
        inline = self.inline + " # selected"
        self.fixture.write_bytes(inline.replace("\n", "\r\n").encode("utf-8"))
        self.assertEqual(candidate_crates(self.root), self.names)

    def test_unreadable_or_unusable_fixture_fails(self):
        self.fixture.unlink()
        with self.assertRaises(FileNotFoundError):
            candidate_crates(self.root)
        for text in (
            self.header, self.header + "crates = [", self.header + "crates = []",
            self.header + "crates = [1]", self.header + 'crates = ["../other"]',
            self.inline.replace("schema_version = 1", "schema_version = true"),
            self.inline.replace("cargo-allow.candidate-crate-set.v1", "other"),
        ):
            with self.subTest(text=text), self.assertRaises(ValueError):
                self.fixture.write_text(text, encoding="utf-8")
                candidate_crates(self.root)

    def test_incomplete_duplicate_foreign_and_reordered_fixtures_fail(self):
        names = self.names
        for change, values in {
            "partial": names[1:],
            "duplicate": [names[1]] + names[1:],
            "wrong-family": ["cargo-proof"] + names[1:],
            "out-of-order": [names[1], names[0]] + names[2:],
            "root-before-last-shared": names[:-2] + [names[-1], names[-2]],
        }.items():
            with self.subTest(change=change), self.assertRaises(ValueError):
                text = self.header + "crates = " + json.dumps(values)
                self.fixture.write_text(text, encoding="utf-8")
                candidate_crates(self.root)

    def test_topology_movement_is_detected_without_changing_the_fixture(self):
        path = self.root / TOPOLOGY
        changed = path.read_text(encoding="utf-8").replace(
            "candidate_inclusion = true", "candidate_inclusion = false", 1
        )
        path.write_text(changed, encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "V2 selection"):
            candidate_crates(self.root)


class CrateVersionFromFilenameTests(unittest.TestCase):
    def test_preserves_release_candidate_identity(self) -> None:
        self.assertEqual(
            crate_version_from_filename(
                "allow-core", "allow-core-0.2.0-rc.1.crate"
            ),
            "0.2.0-rc.1",
        )

    def test_preserves_hyphenated_package_and_build_metadata(self) -> None:
        self.assertEqual(
            crate_version_from_filename(
                "effortless-repo-protocol",
                "effortless-repo-protocol-1.2.3-alpha.1+build.7.crate",
            ),
            "1.2.3-alpha.1+build.7",
        )

    def test_rejects_malformed_or_mismatched_filenames(self) -> None:
        cases = [
            ("", "allow-core-0.2.0-rc.1.crate"),
            ("nested/allow-core", "nested/allow-core-0.2.0-rc.1.crate"),
            ("allow-core", "allow-core-0.2.0-rc.1.tar.gz"),
            ("allow-core", "allow-policy-0.2.0-rc.1.crate"),
            ("allow-core", "allow-core-.crate"),
            ("allow-core", "nested/allow-core-0.2.0-rc.1.crate"),
            ("allow-core", r"nested\allow-core-0.2.0-rc.1.crate"),
        ]
        for package_name, crate_file in cases:
            with self.subTest(package_name=package_name, crate_file=crate_file):
                with self.assertRaises(ValueError):
                    crate_version_from_filename(package_name, crate_file)

    def test_consumers_never_split_identity_on_the_final_hyphen(self) -> None:
        scripts_dir = Path(__file__).resolve().parent
        forbidden = ('rsplit("-", 1)', 'rpartition("-")')
        for filename in (
            "exact-candidate-package-set.sh",
            "final-packaged-surface.py",
        ):
            source = (scripts_dir / filename).read_text(encoding="utf-8")
            self.assertIn("crate_version_from_filename", source)
            for token in forbidden:
                with self.subTest(filename=filename, token=token):
                    self.assertNotIn(token, source)

if __name__ == "__main__":
    unittest.main()
