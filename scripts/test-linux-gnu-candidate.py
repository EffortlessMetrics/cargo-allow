#!/usr/bin/env python3
"""Bounded ABI and predecessor falsifiers; no compiler or candidate execution."""
import copy
import importlib.util
import json
import runpy
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

spec = importlib.util.spec_from_file_location("candidate", Path(__file__).with_name("linux-gnu-candidate.py"))
candidate = importlib.util.module_from_spec(spec)
spec.loader.exec_module(candidate)

NEEDS = """Version symbols section '.gnu.version' contains 3 entries:
  000: 0 (*local*) 2 (GLIBC_2.35) 3 (GLIBC_2.9)

Version needs section '.gnu.version_r' contains 1 entry:
 Addr: 0x0000000000000818 Offset: 0x000818 Link: 7 (.dynstr)
  000000: Version: 1  File: libc.so.6  Cnt: 3
  0x0010: Name: GLIBC_2.2.5  Flags: none  Version: 2
  0x0020: Name: GLIBC_2.35  Flags: none  Version: 3
  0x0030: Name: GLIBC_2.9  Flags: none  Version: 4
"""


def elf() -> bytes:
    data = bytearray(64)
    data[:7] = b"\x7fELF\x02\x01\x01"
    struct.pack_into("<HHI", data, 16, 3, 62, 1)
    return bytes(data)


JOURNEY = runpy.run_path(str(Path(__file__).with_name("validate-exact-candidate-install-journey.py")))


def predecessors():
    common = {"schema_version": 2, "repository_commit": "1" * 40, "repository_tree": "2" * 40}
    package = {**common, "schema_id": "cargo-allow.package-candidate.v2", "root_package_version": "0.2.0",
               "cargo_lock_digest": "sha256:" + "a" * 64,
               "rows": [{"logical_id": "cargo-allow", "cargo_package_name": "cargo-allow",
                         "cargo_package_version": "0.2.0", "crate_digest": "sha256:" + "a" * 64,
                         "crate_size_bytes": 123}]}
    install = {**common, "schema_id": "cargo-allow.isolated-install.v2",
               "candidate_artifact_digest": "sha256:" + "d" * 64, "installed_executable_digest": "sha256:" + "f" * 64,
               "installed_version_output": "cargo-allow 0.2.0", "platform": candidate.TARGET,
               "source_checkout_denied": True, "graph_comparison": {"expected_packages": 1, "matched_packages": 1,
                   "missing_packages": [], "unexpected_packages": [], "version_mismatches": [], "path_sources": []},
               "cargo_lock_digest": "sha256:" + "b" * 64, "registry_index_digest": "sha256:" + "3" * 64,
               "external_cache_identity": "lock-scoped", "install_root_identity": "sha256:" + "4" * 64,
               "cargo_home_identity": "sha256:" + "5" * 64, "toolchain": "1.95.0",
               "claim_boundary": "isolated candidate only", "limitations": [],
               "package_rows": [{"package_name": "cargo-allow", "package_version": "0.2.0",
                                 "crate_digest": "sha256:" + "a" * 64,
                                 "index_checksum": "sha256:" + "a" * 64, "resolved_version": "0.2.0"}]}
    qualification = {**common, "schema_id": "cargo-allow.exact-candidate.v2",
                     "candidate_artifact_digest": "sha256:" + "d" * 64, "isolated_install_receipt_digest": "sha256:" + "e" * 64,
                     "installed_executable_digest": "sha256:" + "f" * 64, "installed_version_output": "cargo-allow 0.2.0",
                     "platform": candidate.TARGET, "journey_steps": [
                         {"id": name, "exit_code": 0, "artifact_schema_id": schema}
                         for name, schema in JOURNEY["EXPECTED_JOURNEY_STEPS"].items()],
                     "scanner_completeness": "complete", "cargo_lock_digest": "sha256:" + "c" * 64,
                     "toolchain": "1.95.0", "support_matrix_generation": "current", "diff_base_identity": "b"*40,
                     "claim_boundary": "unpublished candidate only", "limitations": [], "not_included": [],
                     "artifact_schema_results": sorted(schema + ": ok"
                                                       for schema in JOURNEY["EXPECTED_ARTIFACT_SCHEMAS"]),
                     "package_rows": [{"logical_id": "cargo-allow", "package_name": "cargo-allow",
                                       "package_version": "0.2.0", "crate_digest": "sha256:" + "a" * 64}]}
    return [package, install, qualification]


class AbiTests(unittest.TestCase):
    def test_only_needs_are_inspected_with_numeric_ordering(self):
        definitions = "Version definition section '.gnu.version_d' contains 1 entry:\n  Name: GLIBC_99.0 Flags: none\n"
        self.assertEqual(candidate.glibc_needs(definitions + NEEDS), ["2.2.5", "2.9", "2.35"])
        self.assertEqual(candidate.version("2.35.0"), candidate.version("2.35"))

    def test_absent_malformed_and_unknown_requirements_refuse(self):
        for text in ("", "No version information found in this file.", NEEDS + NEEDS,
                     NEEDS.replace("Cnt: 3", "Cnt: 4"), NEEDS.replace("1 entry:", "2 entries:"),
                     NEEDS.replace("GLIBC_2.35", "GLIBC_PRIVATE"),
                     NEEDS.replace("GLIBC_2.35", "GLIBC_ABI_DT_RELR"),
                     NEEDS.replace("GLIBC_", "GCC_")):
            with self.subTest(text=text[:60]), self.assertRaises(ValueError):
                candidate.glibc_needs(text)

    def test_real_file_inspection_accepts_boundary_and_refuses_higher_requirement(self):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "cargo-allow"
            binary.write_bytes(elf())
            for text, accepted in ((NEEDS, True), (NEEDS.replace("2.35", "2.36"), False)):
                result = subprocess.CompletedProcess([], 0, text, "")
                with mock.patch.object(candidate.subprocess, "run", return_value=result) as readelf:
                    if accepted:
                        inspected = candidate.inspect_abi(binary, "2.35")
                        self.assertEqual(inspected["executable_sha256"], candidate.digest_bytes(elf()))
                        self.assertEqual(inspected["required_glibc"][-1], "2.35")
                    else:
                        with self.assertRaisesRegex(ValueError, "above the GLIBC_2.35 baseline"):
                            candidate.inspect_abi(binary, "2.35")
                    self.assertEqual(readelf.call_args.args[0][0:3], ["readelf", "--wide", "--version-info"])

    def test_wrong_architecture_and_non_elf_refuse_without_execution(self):
        arm = bytearray(elf())
        struct.pack_into("<H", arm, 18, 183)
        elf32 = bytearray(elf())
        elf32[4] = 1
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "cargo-allow"
            for data in (b"#!/bin/sh\nexit 0\n", bytes(arm), bytes(elf32)):
                binary.write_bytes(data)
                with mock.patch.object(candidate.subprocess, "run") as execution:
                    with self.assertRaises(ValueError):
                        candidate.inspect_abi(binary, "2.35")
                    execution.assert_not_called()

    def test_inspection_failure_and_binary_drift_refuse(self):
        with tempfile.TemporaryDirectory() as directory:
            binary = Path(directory) / "cargo-allow"
            binary.write_bytes(elf())
            for result in (subprocess.CompletedProcess([], 1, NEEDS, ""),
                           subprocess.CompletedProcess([], 0, NEEDS, "readelf: warning")):
                with mock.patch.object(candidate.subprocess, "run", return_value=result):
                    with self.assertRaisesRegex(ValueError, "inspection failed"):
                        candidate.inspect_abi(binary, "2.35")
            with mock.patch.object(candidate.subprocess, "run", side_effect=FileNotFoundError("readelf")):
                with self.assertRaises(OSError):
                    candidate.inspect_abi(binary, "2.35")
            def replace_during_inspection(*args, **kwargs):
                binary.write_bytes(elf() + b"replacement")
                return subprocess.CompletedProcess([], 0, NEEDS, "")
            with mock.patch.object(candidate.subprocess, "run", side_effect=replace_during_inspection):
                with self.assertRaisesRegex(ValueError, "changed during ABI inspection"):
                    candidate.inspect_abi(binary, "2.35")


class QualificationTests(unittest.TestCase):
    """Use real receipts and a fake child. No builds, installs or network."""

    def setUp(self):
        spec = importlib.util.spec_from_file_location(
            "qualification", Path(__file__).with_name("exact-candidate-qualification.py"))
        self.module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.module)
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = self.module.ROOT = Path(temp.name).resolve()
        target = self.root / "target"
        target.mkdir()
        self.output = target / "selected run"
        self.binary = target / "cargo-allow"
        self.binary.write_bytes(b"selected candidate")
        (self.root / "Cargo.lock").write_bytes(b"original lock")
        schema = Path("docs/dogfood/fixtures/release/source-candidate-smoke-receipt.v1.schema.json")
        (self.root / schema).parent.mkdir(parents=True)
        (self.root / schema).write_bytes((candidate.ROOT / schema).read_bytes())
        (self.root / "docs/support-matrix.toml").write_text("schema_version = 1\n")
        self.package = target / "package.json"
        self.install = target / "install.json"
        package, install, _ = predecessors()
        self.package.write_text(json.dumps(package))
        install.update(candidate_artifact_digest=self.module.digest(self.package),
                       installed_executable_digest=self.module.digest(self.binary))
        self.original = install
        self.install.write_text(json.dumps(install))
        example = candidate.ROOT / "docs/dogfood/receipts/source-candidate-smoke-pass.example.json"
        self.journey = json.loads(example.read_bytes())
        self.journey["candidate"].update(git_head="1" * 40, workspace_version="0.2.0",
                                         install_method="prebuilt_override")
        self.journey["installed_binary"].update(binary_sha256=self.module.digest(self.binary)[7:],
                                                version_output="cargo-allow 0.2.0")
        self.journey["journey"]["diff_base"] = "d" * 40
        env = dict(OUTPUT_DIR=str(self.output), INSTALLED_BIN=str(self.binary),
                   CANDIDATE_ARTIFACT=str(self.package.relative_to(self.root)),
                   INSTALL_RECEIPT=str(self.install))
        for patch in (mock.patch.dict("os.environ", env),
                      mock.patch.object(self.module, "command", side_effect=self.command)):
            patch.start()
            self.addCleanup(patch.stop)

    def command(self, *args):
        if args[0] == sys.executable:
            self.assertIn("--mode", args)
            self.assertIn("check", args)
            self.assertEqual(str(self.package), args[-1])
            return ""
        return {("git", "rev-parse", "HEAD"): "1" * 40,
                ("git", "rev-parse", "HEAD^{tree}"): "2" * 40,
                ("rustc", "-vV"): "host: " + candidate.TARGET}[args]

    def journey_child(self, argv, *, env, cwd, check):
        self.assertEqual(argv, ["bash", "scripts/source-candidate-smoke.sh"])
        self.assertEqual(cwd, self.root)
        self.assertTrue(check)
        self.assertEqual(Path(env["CARGO_ALLOW_BIN"]), self.binary)
        receipt = Path(env["WORK_DIR"]) / "source-candidate-smoke.receipt.json"
        receipt.write_text(json.dumps(self.journey))

    def test_inconsistent_install_refuses_before_launch_or_output(self):
        for label, change in (
            ("zero", lambda i: i["graph_comparison"].update(matched_packages=0, expected_packages=0)),
            ("partial", lambda i: i["graph_comparison"].pop("missing_packages")),
            ("duplicate", lambda i: i["package_rows"].append(i["package_rows"][0])),
            ("lost", lambda i: i["package_rows"].pop()),
            ("tree", lambda i: i.update(repository_tree="0" * 40)),
            ("head", lambda i: i.update(repository_commit="0" * 40)),
            ("index", lambda i: i["package_rows"][0].update(index_checksum="sha256:" + "0" * 64)),
            ("version", lambda i: i.update(installed_version_output="cargo-allow 0.1.11")),
            ("path", lambda i: i["graph_comparison"].update(path_sources=["allow-core"])),
            ("generation", lambda i: i.update(schema_version=True)),
            ("lock", lambda i: i.update(cargo_lock_digest="sha256:" + "p" * 64)),
            ("denial", lambda i: i.update(source_checkout_denied=False)),
            ("executable", lambda i: i.update(installed_executable_digest="sha256:" + "0" * 64)),
            ("resolved", lambda i: i["package_rows"][0].update(resolved_version="0.3.0")),
        ):
            with self.subTest(label=label), mock.patch.object(subprocess, "run") as child:
                install = copy.deepcopy(self.original)
                change(install)
                self.install.write_text(json.dumps(install))
                with self.assertRaises(ValueError):
                    self.module.qualify()
                child.assert_not_called()
                self.assertFalse(self.output.exists())

    def test_complete_journey_keeps_actual_base_and_preserves_prior_output(self):
        with (mock.patch.object(subprocess, "run", side_effect=self.journey_child) as child,
              mock.patch.object(self.module.walkthrough, "observe", return_value=self.observations()) as run):
            receipt = self.module.qualify()
            run.assert_called_once_with(self.binary)
            folder = self.output / "experience"
            originals = {
                "package-candidate-v2.json": self.package, "isolated-install.receipt.json": self.install,
                "exact-candidate.receipt.v2.json": receipt,
                "check-installed-candidate.md": self.module.walkthrough.GUIDE,
            }
            self.assertEqual({p.name for p in folder.iterdir()},
                             set(originals) | {"release-experience.json", "experience-input.json"})
            for name, source in originals.items():
                artifact = folder / name
                self.assertFalse(artifact.is_symlink())
                self.assertEqual(artifact.read_bytes(), source.read_bytes())
            record = folder / "experience-input.json"
            result = json.loads((folder / "release-experience.json").read_bytes())
            self.assertEqual(result["input_digest"], self.module.digest(record))
            self.assertEqual(json.loads(record.read_bytes())["journey_digest"], self.module.digest(receipt))
            self.assertEqual(len(result["limitations"]), 2)
            saved = receipt.read_bytes()
            result = json.loads(saved)
            self.assertEqual(result["diff_base_identity"], self.journey["journey"]["diff_base"])
            self.assertEqual(result["journey_steps"], self.journey["journey"]["steps_executed"])
            with self.assertRaisesRegex(SystemExit, "choose a fresh OUTPUT_DIR"):
                self.module.qualify()
            child.assert_called_once()
            self.assertEqual(receipt.read_bytes(), saved)

    def test_changed_install_is_not_repackaged_as_the_verified_predecessor(self):
        def change_install(binary):
            self.assertEqual(binary, self.binary)
            self.install.write_bytes(self.install.read_bytes() + b" ")
            return self.observations()

        with (mock.patch.object(subprocess, "run", side_effect=self.journey_child),
              mock.patch.object(self.module.walkthrough, "observe", side_effect=change_install)):
            with self.assertRaisesRegex(ValueError, "predecessor changed: isolated-install"):
                self.module.qualify()
        self.assertFalse((self.output / "exact-candidate.receipt.v2.json").exists())
        self.assertFalse((self.output / "experience" / "isolated-install.receipt.json").exists())

    def test_walkthrough_rejects_an_omitted_step_false_green_changed_output_or_policy(self):
        walkthrough = self.module.walkthrough
        for field, index, replacement in (("exit_code", 6, 0), ("stdout", 7, ["{}"]),
                ("policy", 5, "absent"), ("tracked", 6, []), ("command", 1, "cargo-allow audit"),
                ("stderr", 6, []), ("source", 13, "old")):
            records = self.observations()
            records[index][field] = replacement
            with self.subTest(field=field), mock.patch.object(walkthrough, "observe", return_value=records):
                with self.assertRaisesRegex(ValueError, field + " differs"):
                    self.exercise_walkthrough()
                self.assertFalse(self.output.exists())
        with mock.patch.object(walkthrough, "observe", return_value=self.observations()[:-1]):
            with self.assertRaisesRegex(ValueError, "missing walkthrough step"):
                self.exercise_walkthrough()

    def test_walkthrough_checks_guide_before_execution_and_rereads_binary(self):
        walkthrough = self.module.walkthrough
        guide = self.root / "other-guide.md"
        guide.write_bytes(walkthrough.GUIDE.read_bytes() + b"changed")
        with mock.patch.object(walkthrough, "GUIDE", guide), mock.patch.object(walkthrough, "observe") as run:
            with self.assertRaisesRegex(ValueError, "guide changed"):
                self.exercise_walkthrough()
            run.assert_not_called()

        def changed(path):
            path.write_bytes(b"replaced")
            return self.observations()

        with mock.patch.object(walkthrough, "observe", side_effect=changed):
            with self.assertRaisesRegex(ValueError, "inputs changed"):
                self.exercise_walkthrough()
        self.assertFalse(self.output.exists())

    @unittest.skipUnless(sys.platform.startswith("linux"), "the installed-core producer targets Linux GNU")
    def test_walkthrough_exposes_only_git_to_the_installed_candidate(self):
        # An unrelated cargo-intent on the operator's PATH changes doctor.
        # Check the child's environment without launching a candidate.
        tools = self.root / "optional tools"
        tools.mkdir()
        git = Path(shutil.which("git")).resolve(strict=True)
        for name in ("git", "cargo-intent"):
            (tools / name).symlink_to(git)

        class Inspected(Exception):
            pass

        def inspect(argv, *, env, cwd, **kwargs):
            self.assertEqual(argv, ["git", "init", "-q"])
            path = env["PATH"]
            self.assertIsNone(shutil.which("cargo-intent", path=path))
            self.assertEqual(Path(shutil.which("git", path=path)).resolve(strict=True), git)
            self.assertEqual([p.name for p in Path(path).iterdir()], ["git"])
            self.assertFalse(Path(path).is_relative_to(cwd))
            raise Inspected

        with (mock.patch.dict("os.environ", PATH=str(tools)),
              mock.patch.object(subprocess, "run", side_effect=inspect), self.assertRaises(Inspected)):
            self.module.walkthrough.observe(self.binary)

    def test_walkthrough_stops_before_launch_without_a_private_git_path(self):
        with (mock.patch("shutil.which", return_value=None),
              mock.patch.object(subprocess, "run") as launch):
            with self.assertRaisesRegex(ValueError, "requires Git"):
                self.module.walkthrough.observe(self.binary)
            if sys.platform.startswith("linux"):
                parent = self.root / "multiple:paths"
                parent.mkdir()
                with mock.patch.object(tempfile, "tempdir", str(parent)):
                    with self.assertRaisesRegex(ValueError, "PATH separator"):
                        self.module.walkthrough.observe(self.binary)
            launch.assert_not_called()

    def test_walkthrough_replaces_quoted_root_without_hiding_other_command_text(self):
        root = Path("/scratch/a project's walkthrough")
        argument = r"'/scratch/a project'\''s walkthrough'"
        command = "cargo-allow audit --root " + argument
        for raw in (command, json.dumps(command), str(root)):
            portable = self.module.walkthrough.normalize_root(raw.encode(), root)
            self.assertIn("<ROOT>", portable)
            self.assertNotIn("scratch", portable)
            if raw != str(root):
                self.assertIn("cargo-allow audit --root <ROOT>", portable)
        other = b"cargo-allow check --root /somewhere/else"
        self.assertEqual(self.module.walkthrough.normalize_root(other, root), other.decode())

    def observations(self):
        return json.loads(self.module.walkthrough.ORACLE.read_bytes())["commands"]

    def exercise_walkthrough(self):
        contract = json.loads(self.module.walkthrough.ORACLE.read_bytes())
        contract["installed_executable_digest"] = self.module.digest(self.binary)
        self.module.walkthrough.write_experience(self.binary, self.output, contract, b"fixture")

    def test_replacement_after_launch_does_not_publish_a_receipt(self):
        def replace_binary(*args, **kwargs):
            self.journey_child(*args, **kwargs)
            self.binary.write_bytes(b"different bytes")

        with mock.patch.object(subprocess, "run", side_effect=replace_binary):
            with self.assertRaisesRegex(ValueError, "inputs changed"):
                self.module.qualify()
        self.assertFalse((self.output / "exact-candidate.receipt.v2.json").exists())

    def test_different_source_head_refuses_an_otherwise_valid_journey(self):
        self.journey["candidate"]["git_head"] = "9" * 40
        with mock.patch.object(subprocess, "run", side_effect=self.journey_child):
            with self.assertRaisesRegex(ValueError, "selected installation"):
                self.module.qualify()
        self.assertFalse((self.output / "exact-candidate.receipt.v2.json").exists())


class BindingTests(unittest.TestCase):
    def validate(self, payloads):
        return candidate.validate_predecessors(payloads, ["sha256:" + item * 64 for item in "de0"],
                                               "1" * 40, "2" * 40, "sha256:" + "f" * 64)

    def test_bound_predecessors_preserve_distinct_lock_digest_meanings(self):
        self.assertEqual(self.validate(predecessors()), "0.2.0")

    def test_each_stale_generation_source_or_digest_refuses(self):
        for index in range(3):
            for field in ("schema_id", "schema_version", "repository_commit", "repository_tree"):
                data = predecessors()
                data[index][field] = "wrong"
                with self.subTest(index=index, field=field), self.assertRaises(ValueError):
                    self.validate(data)
        for index, field in ((1, "candidate_artifact_digest"), (2, "candidate_artifact_digest"),
                             (2, "isolated_install_receipt_digest"), (1, "installed_executable_digest"),
                             (2, "installed_executable_digest"), (1, "installed_version_output"),
                             (2, "platform")):
            data = predecessors()
            data[index][field] = "wrong"
            with self.subTest(index=index, field=field), self.assertRaises(ValueError):
                self.validate(data)

    def test_each_journey_step_and_its_schema_are_required(self):
        steps = predecessors()[2]["journey_steps"]
        for index, step in enumerate(steps):
            for change in ("drop", "duplicate", "failed", "schema", "wrong-id"):
                data = predecessors()
                altered = data[2]["journey_steps"]
                if change == "drop":
                    altered.pop(index)
                elif change == "duplicate":
                    altered.insert(index, step)
                elif change == "failed":
                    altered[index]["exit_code"] = 1
                elif change == "schema":
                    altered[index]["artifact_schema_id"] = "cargo-allow.unexpected.v1"
                else:
                    altered[index]["id"] = "other"
                with self.subTest(step=step["id"], change=change), self.assertRaises(ValueError):
                    self.validate(data)
        for field, value in (("artifact_schema_results", []), ("artifact_schema_results", ["other: ok"]),
                             ("diff_base_identity", "baseline-commit"), ("toolchain", "1.0.0")):
            data = predecessors()
            data[2][field] = value
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                self.validate(data)

    def test_qualification_structural_gaps_refuse(self):
        mutations = [("artifact_schema_results", ["cargo-allow.check-receipt.v2: failed"]),
                     ("package_rows", []), ("cargo_lock_digest", ""),
                     ("cargo_lock_digest", "sha256:" + "z" * 64),
                     ("toolchain", " "), ("support_matrix_generation", ""),
                     ("diff_base_identity", ""), ("claim_boundary", ""),
                     ("journey_steps", [{"id": " ", "exit_code": 0}])]
        for field, value in mutations:
            data = predecessors()
            data[2][field] = value
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                self.validate(data)

    def test_qualification_package_identity_and_portable_fields_refuse(self):
        for field, value in (("logical_id", ""), ("package_name", " "), ("crate_digest", "short")):
            data = predecessors()
            data[2]["package_rows"][0][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.validate(data)
        data = predecessors()
        data[2]["package_rows"] *= 2
        with self.assertRaises(ValueError):
            self.validate(data)
        for path in ("/home/runner/secret", "/Users/local", "C:\\work", "/runner/work/project",
                     "/cargo-allow/crates/private"):
            for field in ("claim_boundary", "artifact_schema_results", "not_included"):
                data = predecessors()
                data[2][field] = path if field == "claim_boundary" else [path + ": ok"]
                with self.subTest(field=field, path=path), self.assertRaises(ValueError):
                    self.validate(data)

    def test_malformed_candidate_bytes_and_numeric_types_refuse(self):
        for field, value in (("crate_digest", "bad"), ("crate_size_bytes", 0),
                             ("crate_size_bytes", True), ("crate_size_bytes", 123.0)):
            data = predecessors()
            data[0]["rows"][0][field] = value
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                self.validate(data)
        for index in range(3):
            data = predecessors()
            data[index]["schema_version"] = 2.0
            with self.subTest(index=index), self.assertRaises(ValueError):
                self.validate(data)
        for value in (True, 1.0):
            data = predecessors()
            data[1]["graph_comparison"] = {"expected_packages": value, "matched_packages": value}
            with self.subTest(value=value), self.assertRaises(ValueError):
                self.validate(data)

    def test_existing_candidate_derivation_is_read_only_and_refuses_drift(self):
        with tempfile.TemporaryDirectory() as directory:
            artifact = Path(directory) / "candidate.json"
            subprocess.run([sys.executable, "scripts/exact-candidate-package-candidate.py", "--mode", "derive",
                            "--output", str(artifact)], cwd=candidate.ROOT, check=True, capture_output=True)
            original = artifact.read_bytes()
            candidate.validate_candidate_derivation(artifact)
            self.assertEqual(artifact.read_bytes(), original)
            for field, value in (("rows", []), ("topology_id", ""), ("cargo_lock_digest", "short")):
                data = json.loads(original)
                data[field] = value
                changed = json.dumps(data).encode()
                artifact.write_bytes(changed)
                with self.subTest(field=field), self.assertRaises(subprocess.CalledProcessError):
                    candidate.validate_candidate_derivation(artifact)
                self.assertEqual(artifact.read_bytes(), changed)
    def test_non_complete_predecessors_refuse(self):
        mutations = [(1, "source_checkout_denied", False),
                     (1, "graph_comparison", {"expected_packages": 0, "matched_packages": 0}),
                     (1, "graph_comparison", {"expected_packages": 13, "matched_packages": 12}),
                     (1, "graph_comparison", {"expected_packages": 13, "matched_packages": 13, "path_sources": ["allow-core"]}),
                     (2, "journey_steps", []), (2, "journey_steps", [{"exit_code": 1}]),
                     (2, "journey_steps", [{"exit_code": False}]), (2, "scanner_completeness", "partial")]
        for index, field, value in mutations:
            data = predecessors()
            data[index][field] = copy.deepcopy(value)
            with self.subTest(field=field, value=value), self.assertRaises(ValueError):
                self.validate(data)

    def test_install_structural_gaps_refuse(self):
        for field, value in (("package_rows", []), ("toolchain", ""), ("cargo_lock_digest", "short"),
                             ("registry_index_digest", ""), ("external_cache_identity", "/home/local"),
                             ("install_root_identity", "path"), ("cargo_home_identity", ""),
                             ("claim_boundary", " ")):
            data = predecessors()
            data[1][field] = value
            with self.subTest(field=field), self.assertRaises(ValueError):
                self.validate(data)
        for field, value in (("package_name", ""), ("package_version", ""), ("crate_digest", "bad"),
                             ("index_checksum", "bad"), ("resolved_version", " ")):
            data = predecessors()
            data[1]["package_rows"][0][field] = value
            with self.subTest(row_field=field), self.assertRaises(ValueError):
                self.validate(data)
        data = predecessors()
        data[1]["package_rows"] *= 2
        with self.assertRaises(ValueError):
            self.validate(data)

    def test_cross_receipt_package_rows_and_counts_must_match(self):
        for index, rows_key, field in ((0, "rows", "crate_digest"), (1, "package_rows", "package_version"),
                                      (1, "package_rows", "index_checksum"), (2, "package_rows", "logical_id")):
            data = predecessors()
            data[index][rows_key][0][field] = "sha256:" + "9" * 64
            with self.subTest(index=index, field=field), self.assertRaises(ValueError):
                self.validate(data)
        data = predecessors()
        data[1]["graph_comparison"] = {"expected_packages": 2, "matched_packages": 2}
        with self.assertRaises(ValueError):
            self.validate(data)


if __name__ == "__main__":
    unittest.main()
