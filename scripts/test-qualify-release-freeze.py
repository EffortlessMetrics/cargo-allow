#!/usr/bin/env python3
"""Intercept the real qualifier/provider; --cargo-allow adds actual Rust gates.

The ordinary Python suite tests HTTP selection and bounded transport only. Its
bridge probe records inputs and makes no eligibility decision. The separately
invoked native suite prepares and qualifies through the actual Rust binary;
missing native tooling is an error, never a successful skip.
"""

from __future__ import annotations

import argparse
import contextlib
import copy
from email.utils import format_datetime
from datetime import datetime, timezone
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest import mock
from urllib.parse import urlsplit

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parent.parent


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError("fixture module unavailable")
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


TOPOLOGY_FIXTURE = load("release_test_fixtures", ROOT / "scripts/release_test_fixtures.py")
BASE_FIXTURE = load("freeze_provider_fixture", ROOT / "scripts/test-release-operation-store.py")
DRIVER = load("freeze_qualifier", ROOT / "scripts/qualify-release-freeze.py")
STORE = DRIVER.store
BASE_FIXTURE.STORE = STORE
NOW = BASE_FIXTURE.NOW
HEAD = "a" * 40
TREE = "b" * 40
BASE = "c" * 40
REVIEWED = "d" * 40
API_BASE = BASE_FIXTURE.BASE


class World(BASE_FIXTURE.Provider):
    def __init__(self, directory, *, head=HEAD, tree=TREE, base=BASE, reviewed=REVIEWED,
                 graph=None, graph_digest="sha256:v1:" + "1" * 64):
        super().__init__()
        self.directory = directory
        self.head, self.tree, self.base, self.reviewed = head, tree, base, reviewed
        self.refs["refs/heads/main"] = head
        self.commits.update({sha:{"sha":sha, "tree":{"sha":tree}, "parents":[{"sha":base}]}
                             for sha in {head, base, reviewed}})
        self.commits[head]["parents"] = [{"sha":base}, {"sha":reviewed}]
        self.objects = {}
        self.routes = {}
        self.review = {"id":606, "commit_id":reviewed, "state":"COMMENTED",
                       "user":{"id":404, "login":"release-operator"},
                       "body":"Selected exact synthetic independent source review.",
                       "submitted_at":BASE_FIXTURE.date(NOW - 20)}
        self.record = {
            "schema_id":"cargo-allow.post-merge-qualification.v1", "schema_version":1,
            "qualification_id":"synthetic-qualified-source",
            "reviewed":{"base_sha":base, "head_sha":reviewed, "merge_base_sha":base, "tree_sha":tree},
            "merged":{"pr_number":1, "merge_commit_sha":head, "merge_tree_sha":tree,
                      "current_main_commit_sha":head, "current_main_tree_sha":tree,
                      "merge_method":"MergeCommit", "merge_parents":[base, reviewed]},
            "changed_files":[], "semantic_owners":["#2501"], "premerge_evidence_digest":graph_digest,
            "preserved_evidence_nodes":([] if graph is None else graph["required_node_ids"]),
            "invalidated_evidence_nodes":[], "required_rerun_set":[],
            "created_at_utc":BASE_FIXTURE.date(NOW - 3), "claim_boundary":["synthetic typed fixture"], "limitations":[],
        }
        graph = {"protocol_probe":"the bridge is not evaluated in Python-only controls"} if graph is None else graph
        reviewed_object = self.add_object(501, {"reviewed-graph.json":BASE_FIXTURE.encode(graph)},
                                         [{"logical_id":"reviewed-graph", "role":"EvidenceGraph", "path":"reviewed-graph.json"}],
                                         commit=reviewed, run=91, job=93)
        original = self.add_object(505, {"one.json":b"same", "two.json":b"same"},
                                  [{"logical_id":"first", "role":"BoundedData", "path":"one.json"},
                                   {"logical_id":"second", "role":"BoundedData", "path":"two.json"}])
        self.selection = {
            "repository_id":41, "anchor_commit":head, "anchor_tree":tree,
            "download_hosts":["artifacts.example.test"], "qualification_actor":{"id":404, "login":"release-operator"},
            "native_review":{"pr_number":1, "review_id":606, "actor_id":404, "actor_login":"release-operator",
                             "body_digest":BASE_FIXTURE.digest(self.review["body"].encode())},
            "reviewed_graph":reviewed_object, "artifacts":[original],
            "authorization_window_end_utc":BASE_FIXTURE.date(NOW + 300),
            "maximum_observation_age_seconds":600,
        }
        self.sync_source()

    def sync_source(self):
        self.source_body = BASE_FIXTURE.encode(self.record)
        self.source["body"] = self.source_body.decode()
        self.selection["qualification_source"] = self.source_input()

    def add_object(self, object_id, files, members, *, commit=None, run=101, job=303, prepared=False, core=False):
        identity = {**BASE_FIXTURE.producer(), "commit_sha":commit or self.head, "tree_sha":self.tree,
                    "run_id":run, "job_id":str(job)}
        metadata = copy.deepcopy(self.artifact)
        metadata.update({"id":object_id, "name":f"selected-{object_id}",
                         "created_at":BASE_FIXTURE.date(NOW if prepared else NOW - 10),
                         "workflow_run":{"id":run, "repository_id":41, "head_repository_id":41,
                                         "head_sha":identity["commit_sha"]}})
        attempt = {**self.run, "id":run, "head_sha":identity["commit_sha"]}
        job_record = {**self.jobs[0], "id":job, "run_id":run, "head_sha":identity["commit_sha"]}
        if core:
            attempt["path"] = identity["workflow_path"] = ".github/workflows/ci.yml"
            metadata["name"] = "installed-core-experience"
        if prepared:
            job_record.update({"status":"in_progress", "conclusion":None, "completed_at":None})
        transfer = {**self.transfer(), "transfer_id":f"original-{object_id}", "role":"SelectedEvidenceBundle",
                    "stable_artifact_id":str(object_id), "producer":identity,
                    "provider_artifact_name":metadata["name"], "created_at_utc":metadata["created_at"],
                    "files":[{"path":path, "size_bytes":len(data), "sha256":BASE_FIXTURE.digest(data)}
                             for path, data in files.items()]}
        path = self.directory / f"transfer-{object_id}.json"
        path.write_bytes(BASE_FIXTURE.encode(transfer))
        self.objects[object_id] = {"files":dict(files), "zip":BASE_FIXTURE.archive(files), "metadata":metadata,
                                   "transfer":transfer, "attempt":attempt, "job":job_record}
        return {"artifact_id":object_id, "transfer_path":str(path), "expected_producer":copy.deepcopy(identity), "members":members}

    def refresh_object(self, object_id):
        obj = self.objects[object_id]
        obj["zip"] = BASE_FIXTURE.archive(obj["files"])
        obj["transfer"]["files"] = [{"path":path, "size_bytes":len(data), "sha256":BASE_FIXTURE.digest(data)}
                                    for path, data in obj["files"].items()]
        (self.directory / f"transfer-{object_id}.json").write_bytes(BASE_FIXTURE.encode(obj["transfer"]))

    def route(self, request):
        method, url, headers, body, timeout, limit = request
        parsed = urlsplit(url)
        if method != "GET" or body is not None:
            raise AssertionError("qualifier attempted a mutation")
        if parsed.hostname == "artifacts.example.test":
            object_id = int(parsed.path.strip("/").removesuffix(".zip"))
            if "Authorization" in headers:
                raise AssertionError("credential forwarded to storage")
            return STORE.HttpResponse(200, {}, self.objects[object_id]["zip"])
        path = parsed.path.removeprefix(API_BASE)
        if path in self.routes:
            value = self.routes[path]
        elif path == "":
            value = {"id":41, "full_name":STORE.REPOSITORY}
        elif path.startswith("/git/commits/"):
            value = self.commits[path.rsplit("/", 1)[-1]]
        elif path.startswith("/compare/"):
            value = {"merge_base_commit":{"sha":self.base}}
        elif path == "/pulls/1":
            value = {"number":1, "merged":True, "merge_commit_sha":self.head,
                     "head":{"sha":self.reviewed}, "base":{"ref":"main", "repo":{"id":41}}}
        elif path == "/pulls/1/reviews/606":
            value = self.review
        elif path.startswith("/actions/artifacts/"):
            tail = path.removeprefix("/actions/artifacts/").split("/")
            object_id = int(tail[0])
            if len(tail) == 2 and tail[1] == "zip":
                return STORE.HttpResponse(302, {
                    "Location":f"https://artifacts.example.test/{object_id}.zip?sig=synthetic",
                    "Date":format_datetime(datetime.fromtimestamp(NOW, timezone.utc), usegmt=True),
                }, b"{}")
            value = self.objects[object_id]["metadata"]
        elif path.startswith("/actions/runs/"):
            run = int(path.split("/")[3])
            objects = [item for item in self.objects.values() if item["attempt"]["id"] == run]
            if path.endswith("/jobs"):
                jobs = {item["job"]["id"]:item["job"] for item in objects}
                value = {"total_count":len(jobs), "jobs":list(jobs.values())}
            else:
                value = objects[0]["attempt"]
        else:
            original = super().route(request)
            return STORE.HttpResponse(original.status, {**original.headers, "Date":format_datetime(datetime.fromtimestamp(NOW, timezone.utc), usegmt=True)}, original.body)
        return BASE_FIXTURE.response(200, value, {"Date":format_datetime(datetime.fromtimestamp(NOW, timezone.utc), usegmt=True)})

    def qualifier(self, *, clock=lambda: NOW, **kwargs):
        return DRIVER.Qualifier(self.selection, selection_dir=self.directory,
                                credential=lambda:BASE_FIXTURE.FAKE_CREDENTIAL, transport=self, clock=clock, **kwargs)


class ProtocolTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory(prefix="qualifier-protocol-")
        self.root = Path(self.directory.name)
        self.world = World(self.root)
        self.bridge_calls = []

    def tearDown(self):
        self.assertEqual(self.world.unexpected, [])
        self.assertTrue(all(call[0] == "GET" for call in self.world.calls))
        self.directory.cleanup()

    def bridge_probe(self, phase, wire, evidence, out):
        self.bridge_calls.append((phase, copy.deepcopy(wire), evidence))
        out.mkdir(parents=True, exist_ok=True)
        # No typed result or eligibility is invented by this protocol probe.
        return {"stage":"prepared" if phase == "prepare" else "qualified-computation", "freeze_state":"Incomplete"}

    def test_real_read_sequence_and_original_numeric_member_mapping(self):
        result = self.world.qualifier().run("prepare", self.root / "out", self.bridge_probe)
        self.assertEqual(result["freeze_state"], "Incomplete")
        self.assertEqual(len(self.bridge_calls), 1)
        _, wire, _ = self.bridge_calls[0]
        self.assertEqual(wire["artifacts"][0]["transfer"], self.world.objects[505]["transfer"])
        self.assertEqual([member["path"] for member in wire["artifacts"][0]["members"]], ["one.json", "two.json"])
        self.assertEqual([member["bytes"] for member in wire["artifacts"][0]["members"]], [list(b"same"), list(b"same")])
        self.assertNotIn("readback_verified", wire["artifacts"][0])
        self.assertEqual(json.loads((self.root / "out/final-freeze.readback-input.json").read_bytes()), wire)
        main_reads = [call for call in self.world.calls if call[1].endswith("/git/ref/heads/main")]
        self.assertGreaterEqual(len(main_reads), 4)
        self.assertNotIn(BASE_FIXTURE.FAKE_CREDENTIAL, json.dumps(result))

    def test_non_archive_budget_still_spans_all_original_objects(self):
        # Both objects fit separately. Including the selected archive must
        # not add a single byte to the remaining members' aggregate budget.
        name = "cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz"
        files = {f"part-{i}": b"x" * (2 * 1024 * 1024) for i in range(4)}
        members = [{"logical_id":p, "role":"PackageArchive", "path":p} for p in files]
        files[name] = b"archive"
        members.append({"logical_id":"linux-archive", "role":"ReleaseAsset", "path":name})
        self.world.selection["artifacts"].append(self.world.add_object(506, files, members))
        with self.assertRaisesRegex(STORE.StoreError, "selected freeze set exceeds"):
            self.world.qualifier().run("prepare", self.root / "over", self.bridge_probe)
        self.assertFalse(self.bridge_calls)
        self.assertFalse((self.root / "over").exists())

    def test_main_review_merge_source_and_date_are_observed_independently(self):
        for defect in ("main", "review_head", "review_actor", "review_body", "parents", "merge_base", "source", "date", "job"):
            with self.subTest(defect=defect):
                self.world = World(self.root)
                if defect == "main": self.world.refs["refs/heads/main"] = "e" * 40
                elif defect == "review_head": self.world.review["commit_id"] = "e" * 40
                elif defect == "review_actor": self.world.review["user"]["id"] = 405
                elif defect == "review_body": self.world.review["body"] += " changed"
                elif defect == "parents": self.world.commits[HEAD]["parents"] = [{"sha":BASE}]
                elif defect == "merge_base": self.world.routes[f"/compare/{BASE}...{REVIEWED}"] = {"merge_base_commit":{"sha":"e" * 40}}
                elif defect == "source": self.world.source["body"] += " changed"
                elif defect == "date":
                    self.world.after = lambda request, result: STORE.HttpResponse(result.status, {}, result.body)
                else: self.world.objects[505]["job"]["status"] = "in_progress"
                with self.assertRaises(STORE.StoreError):
                    self.world.qualifier().run("prepare", self.root / ("out-" + defect), self.bridge_probe)
                self.assertEqual(self.bridge_calls, [])

    def test_reloaded_matching_artifact_never_substitutes_for_second_main_read(self):
        def moves_main(phase, wire, evidence, out):
            result = self.bridge_probe(phase, wire, evidence, out)
            self.world.refs["refs/heads/main"] = "e" * 40
            return result
        with self.assertRaises(STORE.StoreError):
            self.world.qualifier().run("prepare", self.root / "out", moves_main)
        self.assertFalse((self.root / "out/final-freeze.provider-observation.json").exists())

    def test_factual_flags_and_omitted_mapping_cannot_be_supplied_as_selection(self):
        for field, value in (("Current", True), ("readback_verified", True), ("replay_feasible", True)):
            with self.subTest(field=field):
                self.world.selection[field] = value
                with self.assertRaises(STORE.StoreError): self.world.qualifier()
                del self.world.selection[field]
        self.world.selection["artifacts"][0]["members"].pop()
        with self.assertRaises(STORE.StoreError):
            self.world.qualifier().run("prepare", self.root / "out", self.bridge_probe)
        self.assertEqual(self.bridge_calls, [])

    def test_no_ambient_credential_or_transport_error_is_reported(self):
        def unavailable(_request):
            raise OSError(BASE_FIXTURE.FAKE_CREDENTIAL)
        self.world.before = unavailable
        with mock.patch.dict(os.environ, {"GH_TOKEN":"ambient-must-not-be-used"}), self.assertRaises(STORE.StoreError) as failure:
            self.world.qualifier().run("prepare", self.root / "out", self.bridge_probe)
        self.assertNotIn(BASE_FIXTURE.FAKE_CREDENTIAL, str(failure.exception))
        self.assertNotIn("ambient-must-not-be-used", str(failure.exception))

    def test_second_member_corruption_and_expiry_are_not_masked(self):
        for defect in ("bytes", "expired", "alias", "producer", "oversize"):
            with self.subTest(defect=defect):
                self.world = World(self.root)
                if defect == "bytes": self.world.objects[505]["zip"] = BASE_FIXTURE.archive({"one.json":b"same", "two.json":b"evil"})
                elif defect == "expired": self.world.objects[505]["metadata"]["expires_at"] = BASE_FIXTURE.date(NOW)
                elif defect == "alias": self.world.selection["artifacts"][0]["members"][1]["path"] = "one.json"
                elif defect == "producer": self.world.selection["artifacts"][0]["expected_producer"]["run_attempt"] = 2
                else:
                    self.world.objects[505]["files"]["two.json"] = b"x" * (STORE.Limits().file_bytes + 1)
                    self.world.refresh_object(505)
                with self.assertRaises(STORE.StoreError):
                    self.world.qualifier().run("prepare", self.root / ("out-" + defect), self.bridge_probe)
                self.assertEqual(self.bridge_calls, [])

    def test_prior_success_cannot_survive_a_reused_output_directory(self):
        out = self.root / "out"
        self.world.qualifier().run("prepare", out, self.bridge_probe)
        before = (out / "final-freeze.provider-observation.json").read_bytes()
        calls = len(self.world.calls)
        with self.assertRaises(STORE.StoreError):
            self.world.qualifier().run("prepare", out, self.bridge_probe)
        self.assertEqual(len(self.world.calls), calls)
        self.assertEqual((out / "final-freeze.provider-observation.json").read_bytes(), before)

    def test_native_bridge_outputs_publish_only_as_a_validated_complete_set(self):
        for phase in ("prepare", "qualify"):
            for defect in ("positive", "main", "window", "child", "stage", "write", "collision"):
                with self.subTest(phase=phase, defect=defect):
                    self.world = World(self.root)
                    if phase == "qualify":
                        prepared = self.world.add_object(507, {
                            "final-freeze.receipt.json": b'{"protocol_probe":true}',
                            "final-freeze.evidence-graph.json": b'{"protocol_probe":true}',
                        }, [
                            {"logical_id":"final-freeze-receipt", "role":"FreezeReceipt", "path":"final-freeze.receipt.json"},
                            {"logical_id":"final-freeze-evidence-graph", "role":"EvidenceGraph", "path":"final-freeze.evidence-graph.json"},
                        ], run=103, job=305, prepared=True)
                        self.world.selection["artifacts"].append(prepared)
                    out = self.root / ("publish-" + phase + "-" + defect)
                    names = ["final-freeze.receipt.json", "final-freeze.evidence-graph.json"]
                    if phase == "qualify":
                        names += ["final-freeze.composition.json", "final-freeze.custody.json", "final-freeze.replay-inputs.json"]
                    # The actual native_bridge invokes this Python interpreter
                    # as its selected executable. Its first argument names this
                    # real child script on every supported host. These payloads
                    # are explicitly Incomplete probes, not native Rust proof.
                    child = '''import json
from pathlib import Path
import sys
phase = sys.argv[1]
out = Path(sys.argv[sys.argv.index("--out-dir") + 1])
out.mkdir(parents=True, exist_ok=True)
result = {"stage":"prepared" if phase == "prepare" else "qualified-computation",
          "freeze_state":"Incomplete", "protocol_probe":True}
'''
                    child += "names = " + repr(names) + "\n"
                    child += "defect = " + repr(defect) + "\n"
                    child += '''if defect == "stage":
    result["stage"] = "unexpected"
for name in names:
    (out / name).write_text(json.dumps(result) + "\\n")
if defect == "write":
    (out / "final-freeze.provider-observation.json").mkdir()
print(json.dumps(result))
raise SystemExit(1 if defect == "child" else 0)
'''
                    (self.root / "release-freeze").write_text(child)
                    invoke = DRIVER.native_bridge(Path(sys.executable), self.root)
                    clock = {"wall":NOW, "tick":10.0}
                    invocations = []

                    def bridge(selected_phase, wire, evidence, private_out):
                        invocations.append(private_out)
                        self.assertEqual(list(out.iterdir()), [])
                        result = invoke(selected_phase, wire, evidence, private_out)
                        self.assertTrue(all((private_out / name).is_file() for name in names))
                        self.assertEqual(list(out.iterdir()), [])
                        if defect == "main":
                            self.world.refs["refs/heads/main"] = "e" * 40
                        elif defect == "window":
                            clock.update(wall=NOW + 300, tick=310.0)
                        elif defect == "collision":
                            (out / "reservation-owner.txt").write_bytes(b"preserve unrelated bytes")
                        return result

                    qualifier = self.world.qualifier(clock=lambda:clock["wall"], monotonic=lambda:clock["tick"])
                    if defect == "positive":
                        result = qualifier.run(phase, out, bridge)
                        self.assertEqual(result["freeze_state"], "Incomplete")
                        self.assertTrue(all((out / name).is_file() for name in names))
                        self.assertEqual(json.loads((out / "final-freeze.provider-observation.json").read_bytes()), result)
                        self.assertTrue((out / "final-freeze.readback-input.json").is_file())
                    else:
                        with self.assertRaises(STORE.StoreError):
                            qualifier.run(phase, out, bridge)
                        self.assertFalse(any((out / name).exists() for name in names))
                        self.assertFalse((out / "final-freeze.provider-observation.json").exists())
                        if defect == "collision":
                            self.assertEqual((out / "reservation-owner.txt").read_bytes(), b"preserve unrelated bytes")
                        else:
                            self.assertFalse(out.exists())
                    self.assertEqual(len(invocations), 1)
                    self.assertEqual(list(self.root.glob(".cargo-allow-freeze-output-*")), [])
                    self.assertEqual(self.world.unexpected, [])
                    self.assertTrue(all(call[0] == "GET" for call in self.world.calls))

    def test_each_authenticated_nested_read_requires_fresh_uncached_provider_time(self):
        targets = (
            ("main", lambda url: url.endswith("/git/ref/heads/main"), 1),
            ("repository", lambda url: url == STORE.API + API_BASE, 1),
            ("source", lambda url: "/issues/comments/" in url, 1),
            ("metadata-before", lambda url: url.endswith("/actions/artifacts/505"), 1),
            ("metadata-after", lambda url: url.endswith("/actions/artifacts/505"), 2),
            ("attempt", lambda url: url.endswith("/actions/runs/101/attempts/1"), 1),
            ("job-before", lambda url: "/actions/runs/101/attempts/1/jobs?" in url, 1),
            ("job-completed", lambda url: "/actions/runs/101/attempts/1/jobs?" in url, 2),
            ("download-redirect", lambda url: url.endswith("/actions/artifacts/505/zip"), 1),
        )
        for label, matches, occurrence in targets:
            for defect in ("valid", "missing", "malformed", "stale", "future", "cached"):
                with self.subTest(route=label, defect=defect):
                    self.world = World(self.root)
                    self.bridge_calls = []
                    seen = []
                    injected = []

                    def change_selected_response(request, response):
                        if not matches(request[1]):
                            return response
                        seen.append(request[1])
                        if len(seen) != occurrence:
                            return response
                        injected.append(True)
                        if defect == "valid":
                            return response
                        headers = {key:value for key, value in response.headers.items()
                                   if key.lower() not in {"date", "age"}}
                        if defect == "malformed":
                            headers["Date"] = "not a provider date"
                        elif defect == "stale":
                            headers["Date"] = "Thu, 01 Jan 1970 00:00:00 GMT"
                        elif defect == "future":
                            headers["Date"] = format_datetime(datetime.fromtimestamp(NOW + 10, timezone.utc), usegmt=True)
                        elif defect == "cached":
                            headers["Date"] = format_datetime(datetime.fromtimestamp(NOW, timezone.utc), usegmt=True)
                            headers["Age"] = "86400"
                        return STORE.HttpResponse(response.status, headers, response.body)

                    self.world.after = change_selected_response
                    out = self.root / (label + "-" + defect)
                    if defect == "valid":
                        result = self.world.qualifier().run("prepare", out, self.bridge_probe)
                        self.assertEqual(result["freeze_state"], "Incomplete")
                        self.assertEqual(len(self.bridge_calls), 1)
                        self.assertTrue((out / "final-freeze.provider-observation.json").is_file())
                    else:
                        with self.assertRaises(STORE.StoreError) as failure:
                            self.world.qualifier().run("prepare", out, self.bridge_probe)
                        self.assertEqual(failure.exception.kind, "instrument_failure" if defect in {"missing", "malformed"} else "provider_unavailable")
                        self.assertEqual(self.bridge_calls, [])
                        self.assertFalse((out / "final-freeze.provider-observation.json").exists())
                    self.assertEqual(injected, [True])
                    self.assertEqual(self.world.unexpected, [])
                    self.assertTrue(all(call[0] == "GET" for call in self.world.calls))

    def test_computation_and_final_observations_reject_clock_rollback_and_elapsed_time(self):
        for defect in ("forward", "wall-rollback", "monotonic-elapsed", "monotonic-rollback", "window-ended",
                       "wall-unavailable", "monotonic-unavailable"):
            with self.subTest(defect=defect):
                self.world = World(self.root)
                self.bridge_calls = []
                state = {"wall":NOW, "tick":10.0, "main_reads":0}

                def advance_before_computation(request):
                    if request[1].endswith("/git/ref/heads/main"):
                        state["main_reads"] += 1
                        if state["main_reads"] == 3:
                            state["wall"] = NOW + 100

                def after_computation(phase, wire, evidence, out):
                    result = self.bridge_probe(phase, wire, evidence, out)
                    self.assertEqual(wire["observed_at_utc"], BASE_FIXTURE.date(NOW + 100))
                    if defect == "forward": state["wall"] = NOW + 101
                    elif defect == "wall-rollback": state["wall"] = NOW + 5
                    elif defect == "monotonic-elapsed": state["tick"] = 611.0
                    elif defect == "monotonic-rollback": state["tick"] = 9.0
                    elif defect == "window-ended": state["wall"] = NOW + 300
                    elif defect == "wall-unavailable": state["wall"] = float("nan")
                    else: state["tick"] = float("nan")
                    return result

                self.world.before = advance_before_computation
                qualifier = self.world.qualifier(clock=lambda:state["wall"], monotonic=lambda:state["tick"])
                out = self.root / defect
                if defect == "forward":
                    result = qualifier.run("prepare", out, after_computation)
                    self.assertEqual(result["provider_observed_at_utc"], BASE_FIXTURE.date(NOW + 101))
                else:
                    with self.assertRaises(STORE.StoreError):
                        qualifier.run("prepare", out, after_computation)
                    self.assertFalse((out / "final-freeze.provider-observation.json").exists())
                self.assertEqual(len(self.bridge_calls), 1)
                self.assertEqual(self.world.unexpected, [])
                self.assertTrue(all(call[0] == "GET" for call in self.world.calls))

    def test_qualifier_provider_rejects_mutating_methods_before_transport(self):
        qualifier = self.world.qualifier()
        for method in ("POST", "PATCH", "DELETE"):
            with self.subTest(method=method), self.assertRaises(STORE.StoreError):
                qualifier.client._api(method, "/git/refs", {"ref":"refs/heads/forbidden"})
        self.assertEqual(self.world.calls, [])


def git(root, *args, input=None):
    clean = {key:value for key, value in os.environ.items() if key not in {
        "GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES"}}
    result = subprocess.run(["git", "-C", str(root), *args], input=input, capture_output=True, env=clean, timeout=20, check=True)
    return result.stdout.decode().strip()


def rehearsal(subject):
    producer = load("qualifier_rehearsal_producer", ROOT / "scripts/release-rehearsal.py")
    def identity(receipt, **_kwargs):
        receipt["release_identity"] = {"schema":"cargo-allow.release-identity.v1", "version":"0.2.0", "tag":"v0.2.0",
            "tag_source":"derived_from_version", "channel":"stable", "rc_ordinal":None, "github_prerelease":False}
        return producer.PHASE_COMPLETE
    with contextlib.ExitStack() as stack:
        stack.enter_context(mock.patch.dict(os.environ, {}, clear=True))
        stack.enter_context(mock.patch.object(producer, "resolve_commit", return_value=subject["commit"]))
        stack.enter_context(mock.patch.object(producer, "require_clean_checkout"))
        stack.enter_context(mock.patch.object(producer, "compute_sha256", side_effect=[subject["lock"], subject["topology"]]))
        stack.enter_context(mock.patch.object(producer, "run_phase_release_identity", side_effect=identity))
        for name in ("candidate_package_set", "shared_prerequisites", "publisher_state_machine", "docs_and_support", "manifest_and_assets", "workflow_graph_permissions", "escaped_defect_corpus"):
            stack.enter_context(mock.patch.object(producer, "run_phase_" + name, return_value=producer.PHASE_COMPLETE))
        receipt = producer.build_rehearsal_receipt("HEAD")
    # Canonical-shape #3793 corpus fixture: admission shape only, never proof.
    row_statuses = {1:"phase_binding", 2:"typed_identity", 3:"fault_injected", 4:"fault_injected",
                    5:"fault_injected", 6:"fault_injected", 7:"fault_injected", 8:"pending_upstream",
                    9:"phase_binding", 10:"fault_injected", 11:"typed_identity", 12:"phase_binding",
                    13:"pending_upstream", 14:"pending_upstream", 15:"pending_upstream", 16:"fault_injected"}
    row_owners = {8:"#2498", 13:"#3759/#3761", 14:"#3726", 15:"#2496/#2497/#3785"}
    receipt["escaped_defect_corpus"] = {
        "schema": "cargo-allow.release-rehearsal-escaped-defect-corpus.v1",
        "fixture_matrix": "scripts/test-release-escaped-defect-corpus.py",
        "rows": [{"incident_id": f"RC1-ESCAPE-{number:03d}", "defect": "fixture escaped defect",
                  "seam": "fixture production seam", "owner": row_owners.get(number, "#3786/#3787"),
                  "status": status,
                  "result": "recorded_pending" if status == "pending_upstream" else "proven",
                  "claim_boundary": "fixture claim boundary"}
                 for number, status in row_statuses.items()],
        "claim_boundary": "fixture corpus claim boundary",
    }
    return receipt


PRODUCTS = ["allow-core", "allow-policy", "allow-policy-legacy", "allow-inventory", "allow-files", "allow-rust",
            "allow-match", "allow-report", "allow-diff", "cargo-allow"]


def write_fixture_inputs(root):
    topology = root / "policy/product-package-topology-v2.toml"
    topology.parent.mkdir(parents=True, exist_ok=True)
    TOPOLOGY_FIXTURE.write_published_fixture(topology)
    for path in ("docs/support-matrix.toml", "docs/release/evidence/rc1-publication-incident.v1.json"):
        target = root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes((ROOT / path).read_bytes())


def source_files(root, commit, tree):
    digest = lambda path: BASE_FIXTURE.digest((root / path).read_bytes())
    subject = {"commit":commit, "tree":tree, "lock":digest("Cargo.lock"), "topology":digest("policy/product-package-topology-v2.toml")}
    files = {f"packages/{name}-0.2.0.crate":f"synthetic exact archive {name}".encode() for name in PRODUCTS}
    rows = [{"name":name, "version":"0.2.0", "crate_file":f"{name}-0.2.0.crate",
             "size_bytes":len(files[f"packages/{name}-0.2.0.crate"]), "sha256":BASE_FIXTURE.digest(files[f"packages/{name}-0.2.0.crate"])} for name in PRODUCTS]
    topology = tomllib.loads((root / "policy/product-package-topology-v2.toml").read_text())
    policy = tomllib.loads((root / "docs/support-matrix.toml").read_text(encoding="utf-8"))["support_policy_digest"]
    rows.extend({"name":row["cargo_package_name"], "version":row["package_version"], "crate_file":"shared",
                 "size_bytes":0, "sha256":row["expected_registry_checksum"]}
                for row in topology["package"] if row.get("product_family") == "shared" and row.get("candidate_inclusion"))
    documents = {
        "candidate-preparation":{"readiness":"stale", "reasons":["no transition to prepare"], "input_identity":{"head_commit":commit}},
        "package-set":{"schema_id":"cargo-allow.exact-candidate-package-set.v1", "result":"Passed",
                       "candidate":{"workspace_version":"0.2.0"}, "package_set":{"crates":rows}},
        "package-docs":{"support_policy_digest":policy, "basis":{"commit":commit, "tree":tree, "cargo_lock_sha256":subject["lock"],
                                    "topology_sha256":subject["topology"], "release_identity":{"version":"0.2.0"}}},
        "rehearsal":rehearsal(subject),
        "install-journey":{"candidate":{"version":"0.2.0"}, "result":"Passed"},
        "upgrade-rollback":{"support_policy_digest":policy, "candidate":{"version":"0.2.0"}, "result":"Passed"},
        "controls":{"state":"Feasible", "commit":commit, "tree":tree},
    }
    members = [{"logical_id":name, "role":"PackageArchive", "path":f"packages/{name}-0.2.0.crate"} for name in PRODUCTS]
    for role, document in documents.items():
        path = role + ".json"
        files[path] = BASE_FIXTURE.encode(document)
        members.append({"logical_id":"evidence:" + role, "role":"Evidence:" + role, "path":path})
    files["release-manifest-v2.json"] = b'{"version":"0.2.0","fixture":"exact bytes only; no manifest semantic claim"}'
    members.append({"logical_id":"release-manifest-v2", "role":"ReleaseManifest", "path":"release-manifest-v2.json"})
    return files, members


def compose_diagnostic(binary, root, files, members, out):
    evidence = root / "target/local-evidence"
    for path, data in files.items():
        target = evidence / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    argv = [str(binary), "release-freeze", "compose", "--out-dir", str(out)]
    for member in members:
        role = member["role"]
        if role.startswith("Evidence:"):
            argv.extend(["--evidence", role.removeprefix("Evidence:") + "=" + str(evidence / member["path"])])
        elif role == "ReleaseManifest":
            argv.extend(["--evidence", "release-manifest=" + str(evidence / member["path"])])
    clean = {key:value for key, value in os.environ.items() if key not in {
        "GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "CARGO_ALLOW_ROOT", "CARGO_ALLOW_CONFIG", "GH_TOKEN", "GITHUB_TOKEN", "CARGO_REGISTRY_TOKEN"}}
    result = subprocess.run(argv, cwd=root, env=clean, capture_output=True, timeout=60, check=False)
    if result.returncode == 0 or not (out / "final-freeze.replay-inputs.json").is_file():
        raise AssertionError("actual unqualified composer failed outside its retained Incomplete verdict: " + result.stderr.decode(errors="replace"))
    readiness = json.loads((out / "final-freeze.readiness.json").read_bytes())
    rows = json.loads((out / "final-freeze.readiness-rows.json").read_bytes())
    if readiness is not None or {row["evidence_id"] for row in rows} != {
        "post-merge-qualification", "custody-readback", "evaluation-clock", "authorization-window"}:
        raise AssertionError("unobserved facts acquired full Boolean readiness")
    custody = json.loads((out / "final-freeze.custody.json").read_bytes())
    if any(item["readback_verified"] or item["retention_expiry_utc"] or item["storage_locator"] for item in custody["items"]):
        raise AssertionError("local diagnostic bytes acquired provider custody")
    if custody["claim_boundary"] != ["local_diagnostic_bytes_only", "provider_retention_not_established",
                                     "independent_readback_not_verified", "release_authorization_not_granted"]:
        raise AssertionError("local diagnostic claims acquired provider custody or verified readback")
    return json.loads((out / "final-freeze.evidence-graph.json").read_bytes()), json.loads((out / "final-freeze.receipt.json").read_bytes())



def experience_originals(root, commit, tree, package_set):
    """Existing receipt fixtures only; opaque references prove no experience."""
    sha = BASE_FIXTURE.digest
    files, members = {}, []

    def put(logical_id, role, data):
        path = logical_id.replace(":", "-") + ".json"
        files[path] = data
        members.append({"logical_id":logical_id, "role":role, "path":path})
        return sha(data)

    candidate_rows, installed_rows, journey_rows = [], [], []
    topology = tomllib.loads((root / "policy/product-package-topology-v2.toml").read_text())
    selected = {row["cargo_package_name"]: row for row in topology["package"] if row.get("candidate_inclusion")}
    for row in sorted(package_set["package_set"]["crates"], key=lambda item: selected[item["name"]]["release_order"]):
        name, version = row["name"], row["version"]
        logical = selected[name]["logical_id"]
        upload = name in PRODUCTS
        archive = ("selected isolated archive " + name).encode()
        archive_sha = row["sha256"] if upload else sha(archive)
        candidate_rows.append({
            "logical_id":logical, "cargo_package_name":name, "cargo_package_version":version,
            "rust_library_name":name.replace("-", "_"), "workspace_source_path":"crates/" + name,
            "product_family":"cargo-allow-0.2" if upload else "shared-0.1",
            "publication_state":"selected", "publish":True, "support_tier":"fixture",
            "release_order":selected[name]["release_order"], "selected_features":[],
            "expected_manifest_identity":name + ":" + version, "expected_dependency_rows":[],
            "required_assets":[], "crate_digest":archive_sha,
            "crate_size_bytes":row["size_bytes"] if upload else len(archive),
        })
        installed_rows.append({"package_name":name, "package_version":version,
            "crate_digest":archive_sha, "index_checksum":archive_sha, "resolved_version":version})
        journey_rows.append({"logical_id":logical, "package_name":name, "package_version":version,
                             "crate_digest":archive_sha})
    candidate = {
        "schema_id":"cargo-allow.package-candidate.v2", "schema_version":2,
        "topology_id":"selected-fixture-topology", "topology_digest":sha(b"normalized topology"),
        "repository_commit":commit, "repository_tree":tree, "cargo_lock_digest":sha(b"normalized workspace lock"),
        "candidate_product_id":"cargo-allow", "root_logical_id":"cargo-allow",
        "root_package_name":"cargo-allow", "root_package_version":"0.2.0",
        "target_class":"linux-gnu", "feature_set_id":"default", "rows":candidate_rows,
        "known_exclusions":[], "limitations":["synthetic structural fixture"],
        "claim_boundary":"existing predecessor structure; no execution is claimed",
    }
    candidate_sha = put("experience:package-candidate", "ExperienceReference", BASE_FIXTURE.encode(candidate))
    executable_sha = sha(b"selected installed executable identity; original binary is not bundled")
    install = {
        "schema_id":"cargo-allow.isolated-install.v2", "schema_version":2,
        "candidate_artifact_digest":candidate_sha, "repository_commit":commit, "repository_tree":tree,
        "cargo_lock_digest":sha(b"packaged root lock"), "registry_index_digest":sha(b"isolated index"),
        "external_cache_identity":"selected-cache", "source_checkout_denied":True,
        "install_root_identity":sha(b"portable root identity"), "cargo_home_identity":sha(b"portable cargo home identity"),
        "installed_executable_digest":executable_sha, "installed_version_output":"cargo-allow 0.2.0",
        "platform":"x86_64-unknown-linux-gnu", "toolchain":"selected-toolchain",
        "package_rows":installed_rows,
        "graph_comparison":{"expected_packages":len(installed_rows), "matched_packages":len(installed_rows),
            "unexpected_packages":[], "missing_packages":[], "version_mismatches":[], "path_sources":[]},
        "limitations":["synthetic structural fixture"], "claim_boundary":"existing install structure only",
    }
    install_sha = put("experience:isolated-install", "ExperienceReference", BASE_FIXTURE.encode(install))
    journey = {
        "schema_id":"cargo-allow.exact-candidate.v2", "schema_version":2,
        "candidate_artifact_digest":candidate_sha, "isolated_install_receipt_digest":install_sha,
        "repository_commit":commit, "repository_tree":tree, "cargo_lock_digest":sha((root / "Cargo.lock").read_bytes()),
        "installed_executable_digest":executable_sha, "installed_version_output":"cargo-allow 0.2.0",
        "platform":"x86_64-unknown-linux-gnu", "toolchain":"selected-toolchain",
        "support_matrix_generation":"selected-support", "package_rows":journey_rows,
        "journey_steps":[{"id":"existing-synthetic-step", "exit_code":0}], "artifact_schema_results":[],
        "scanner_completeness":"complete", "diff_base_identity":"selected-base",
        "limitations":["not the missing #3149 executed case catalogue"], "not_included":[],
        "claim_boundary":"existing journey structure only",
    }
    journey_sha = put("experience:exact-candidate", "ExperienceReference", BASE_FIXTURE.encode(journey))
    denominator_sha = put("experience:migration-denominator", "ExperienceReference", b"opaque migration catalogue")
    docs = []
    for name in ("readme", "getting-started", "help", "completion", "manpage", "channel", "support-matrix", "command-registry"):
        docs.append({"name":name, "digest":put("experience:docs:" + name, "ExperienceReference",
                                              ("opaque selected documentation " + name).encode())})
    original_input = {
        "schema_id":"cargo-allow.release-experience.v1", "schema_version":1,
        "candidate_digest":candidate_sha, "install_digest":install_sha, "journey_digest":journey_sha,
        "binary_digest":executable_sha, "invocation_path":"installed/bin/cargo-allow",
        "support_matrix_generation":"selected-support", "command_registry_generation":"selected-registry",
        "migration_denominator_digest":denominator_sha, "migration_schema_id":"cargo-allow.core-command-summary.v1",
        "clean_pilot":None, "brownfield_posture":"not_included_pending_published_pilot",
        "brownfield_receipt_digest":None, "docs_identities":docs, "frictions":[],
        "claimed_result":"not_proven", "not_proven_reason":"No clean external pilot was executed",
        "narrowed_claims":["No low-friction external adoption claim"],
        "observed_at_unix_seconds":NOW - 20, "evaluated_at_unix_seconds":NOW - 10, "maximum_age_seconds":600,
    }
    # Exact expected output of the existing Rust model for this fixture.
    # The production admission must separately refuse absent semantic producers.
    original_result = {
        "schema_id":"cargo-allow.release-experience.v1", "schema_version":1, "result":"not_proven",
        "findings":[], "retained_evidence":["installed package candidate truth is retained",
            "isolated install truth is retained", "exact installed journey truth is retained",
            "no low-friction external adoption is claimed"], "evaluated_at_unix_seconds":NOW - 10,
    }
    put("evidence:experience-input", "Evidence:experience-input", json.dumps(original_input, indent=2).encode() + b"\n")
    put("evidence:release-experience", "Evidence:release-experience", json.dumps(original_result, indent=2).encode() + b"\n")
    return files, members



def reseal_experience_predecessors(originals, original_input, predecessors):
    """Fixture-only resealing keeps each negative at its intended admission row."""
    candidate, install, journey = predecessors
    candidate_path = "experience-package-candidate.json"
    install_path = "experience-isolated-install.json"
    journey_path = "experience-exact-candidate.json"
    originals[candidate_path] = json.dumps(candidate, indent=2).encode() + b"\n"
    original_input["candidate_digest"] = BASE_FIXTURE.digest(originals[candidate_path])
    install["candidate_artifact_digest"] = original_input["candidate_digest"]
    originals[install_path] = json.dumps(install, indent=2).encode() + b"\n"
    original_input["install_digest"] = BASE_FIXTURE.digest(originals[install_path])
    journey["candidate_artifact_digest"] = original_input["candidate_digest"]
    journey["isolated_install_receipt_digest"] = original_input["install_digest"]
    originals[journey_path] = json.dumps(journey, indent=2).encode() + b"\n"
    original_input["journey_digest"] = BASE_FIXTURE.digest(originals[journey_path])


def join_forged_command_case_projection(originals, members, original_input, commit):
    """Bind synthetic claims, not native bundle/executable/observation originals."""
    catalogue_bytes = (ROOT / "docs/release/core-command-migration-cases.v1.json").read_bytes()
    catalogue = json.loads(catalogue_bytes)
    if len(catalogue["cases"]) != 107:
        raise AssertionError("the forged full-denominator control must be reviewed with a changed catalogue")
    originals["experience-migration-denominator.json"] = catalogue_bytes
    original_input["migration_denominator_digest"] = BASE_FIXTURE.digest(catalogue_bytes)
    context = {
        "schema_id":"cargo-allow.command-case-context.v1", "schema_version":1,
        "collection_id":"forged-full-denominator", "catalogue_digest":original_input["migration_denominator_digest"],
        "binary":{"path":original_input["invocation_path"], "size_bytes":1,
            "digest":original_input["binary_digest"], "tool_version":"0.2.0",
            "provenance":"supplied_installed_candidate", "source_generation":commit,
            "candidate_identity":original_input["candidate_digest"], "install_identity":original_input["install_digest"]},
        # No native case observations were produced. A projection claiming all
        # cases valid must not substitute for the absent execution originals.
        "cases":[],
    }
    context_bytes = json.dumps(context, indent=2).encode() + b"\n"
    admission = {
        "schema_id":"cargo-allow.command-case-admission.v1", "schema_version":1,
        "catalogue_digest":original_input["migration_denominator_digest"],
        "context_digest":BASE_FIXTURE.digest(context_bytes),
        "bundle_digest":BASE_FIXTURE.digest(b"invented, unretained bundle"),
        "collection_id":context["collection_id"], "semantic_validity":"valid", "qualification":"complete",
        "cases":[{"case_id":case["id"], "semantic_validity":"valid", "process_observed":True,
            "detail_reconciled":True, "observed_result_class":"completed", "observed_completeness":"complete",
            "errors":[], "binding_gaps":[]} for case in catalogue["cases"]],
        "missing_cases":[], "dimensions":catalogue["dimensions"], "errors":[], "qualification_gaps":[],
        "claim_boundary":"deliberately forged projection; no native execution is claimed by this test",
    }
    for role, data in (("command-case-context", context_bytes),
                       ("command-case-admission", json.dumps(admission, indent=2).encode() + b"\n")):
        path = "evidence-" + role + ".json"
        originals[path] = data
        members.append({"logical_id":"evidence:" + role, "role":"Evidence:" + role, "path":path})


def installed_core_originals(originals, members, case):
    """Exercise the real narrow reader using a synthetic provider object."""
    retained = {"experience:package-candidate", "experience:isolated-install",
                "experience:exact-candidate", "evidence:experience-input", "evidence:release-experience"}
    members[:] = [row for row in members if row["logical_id"] in retained]
    for path in list(originals):
        if path not in {row["path"] for row in members}:
            del originals[path]
    guide = (ROOT / "docs/how-to/check-installed-candidate.md").read_bytes().replace(b"\r\n", b"\n")
    originals["check-installed-candidate.md"] = guide if case != "core_changed_guide" else guide + b"!"
    members.append({"logical_id": "experience:docs:installed-core", "role": "ExperienceReference",
                    "path": "check-installed-candidate.md"})
    oracle = json.loads((ROOT / "crates/cargo-allow/src/cli/installed_core_v2.json").read_bytes())
    install = json.loads(originals["experience-isolated-install.json"])
    install["toolchain"] = "1.95.0"
    originals["experience-isolated-install.json"] = BASE_FIXTURE.encode(install)
    journey = json.loads(originals["experience-exact-candidate.json"])
    journey.update(toolchain=install["toolchain"], support_matrix_generation="1",
                   isolated_install_receipt_digest=BASE_FIXTURE.digest(originals["experience-isolated-install.json"]),
                   journey_steps=oracle["journey_steps"], artifact_schema_results=oracle["artifact_schema_results"],
                   diff_base_identity="3" * 40)
    if case == "core_missing_step":
        journey["journey_steps"].pop()
    originals["experience-exact-candidate.json"] = BASE_FIXTURE.encode(journey)
    if case == "core_false_green":
        oracle["commands"][6]["exit_code"] = 0
    record = {"schema_id": "cargo-allow.release-experience-input.v2", "schema_version": 2,
              "candidate_digest": journey["candidate_artifact_digest"],
              "install_digest": journey["isolated_install_receipt_digest"],
              "journey_digest": BASE_FIXTURE.digest(originals["experience-exact-candidate.json"]),
              "binary_digest": journey["installed_executable_digest"],
              "documentation_digest": BASE_FIXTURE.digest(guide), "commands": oracle["commands"]}
    raw = json.dumps(record, indent=2).encode() + b"\n"
    receipt = {"schema_id": "cargo-allow.release-experience.v2", "schema_version": 2,
               "result": "complete", "scope": "installed_core_0_2",
               "repository_commit": journey["repository_commit"], "repository_tree": journey["repository_tree"],
               "input_digest": BASE_FIXTURE.digest(raw),
               "limitations": ["#2466: external adoption unproven", "#3151: exhaustive installed examples unproven"]}
    return record, receipt


def experience_native_controls(binary):
    """Run actual prepare/readback/qualify/replay; never substitute an evaluator."""
    cases = ("core_complete", "core_false_green", "core_changed_guide", "core_missing_step", "core_split",
             "not_proven", "forged_complete", "missing_input", "missing_result",
             "missing_reference", "changed_reference", "reference_role", "foreign_journey",
             "expired", "changed_result", "duplicate_json", "producer",
             "unknown_package_top", "unknown_package_nested", "unknown_install_top",
             "unknown_install_nested", "unknown_journey_top", "unknown_journey_nested",
             "optional_fields", "malformed_input", "command_cases_forged_full",
             "command_cases_missing_context", "command_cases_replaced_context")
    with tempfile.TemporaryDirectory(prefix="experience-native-") as directory:
        directory = Path(directory)
        root = directory / "repo"
        root.mkdir()
        git(root, "init", "-b", "main")
        git(root, "config", "user.email", "fixture@example.invalid")
        git(root, "config", "user.name", "experience admission fixture")
        (root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.2.0"\n')
        (root / "Cargo.lock").write_bytes(b"synthetic committed lock\n")
        (root / ".gitignore").write_text("target/\n")
        write_fixture_inputs(root)
        git(root, "add", "--all")
        git(root, "commit", "-m", "base")
        base = git(root, "rev-parse", "HEAD")
        git(root, "commit", "--allow-empty", "-m", "reviewed subject")
        reviewed = git(root, "rev-parse", "HEAD")
        tree = git(root, "rev-parse", "HEAD^{tree}")
        files, members = source_files(root, reviewed, tree)
        graph, receipt = compose_diagnostic(binary, root, files, members, root / "target/diagnostic")
        head = git(root, "commit-tree", tree, "-p", base, "-p", reviewed, input=b"synthetic experience merge\n")
        git(root, "update-ref", "refs/heads/main", head)
        bridge = DRIVER.native_bridge(binary, root)
        for case in cases:
            case_root = directory / case
            case_root.mkdir()
            world = World(case_root, head=head, tree=tree, base=base, reviewed=reviewed,
                          graph=graph, graph_digest=receipt["recorded_graph_digest"])
            files, members = source_files(root, head, tree)
            originals, original_members = experience_originals(root, head, tree, json.loads(files["package-set.json"]))
            original_input = json.loads(originals["evidence-experience-input.json"])
            original_result = json.loads(originals["evidence-release-experience.json"])
            if case.startswith("core_"):
                original_input, original_result = installed_core_originals(originals, original_members, case)
            elif case == "forged_complete":
                for name in ("clean-pilot", "clean-pilot-friction"):
                    path = "experience-" + name + ".json"
                    originals[path] = ("arbitrary " + name).encode()
                    original_members.append({"logical_id":"experience:" + name, "role":"ExperienceReference", "path":path})
                original_input.update({
                    "clean_pilot":{"receipt_digest":BASE_FIXTURE.digest(originals["experience-clean-pilot.json"]),
                        "result":"complete", "friction_digest":BASE_FIXTURE.digest(originals["experience-clean-pilot-friction.json"])},
                    "claimed_result":"complete", "not_proven_reason":"", "narrowed_claims":[],
                })
                original_result["result"] = "complete"
                original_result["retained_evidence"].pop()
            elif case == "foreign_journey":
                path = "experience-exact-candidate.json"
                journey = json.loads(originals[path])
                journey["repository_commit"] = "f" * 40
                originals[path] = BASE_FIXTURE.encode(journey)
                original_input["journey_digest"] = BASE_FIXTURE.digest(originals[path])
            elif case == "expired":
                original_input["observed_at_unix_seconds"] = NOW - 1_000
                original_input["evaluated_at_unix_seconds"] = NOW - 990
                original_result["evaluated_at_unix_seconds"] = NOW - 990
            elif case == "changed_result":
                original_result["retained_evidence"] = []
            elif case.startswith("unknown_") or case == "optional_fields":
                predecessors = [json.loads(originals[path]) for path in (
                    "experience-package-candidate.json", "experience-isolated-install.json",
                    "experience-exact-candidate.json")]
                if case == "optional_fields":
                    predecessors[0]["topology_digest"] = None
                    predecessors[1]["package_rows"][0]["resolved_version"] = None
                    predecessors[2]["journey_steps"][0]["artifact_schema_id"] = None
                    predecessors[2].pop("not_included")
                else:
                    predecessor, path = {
                        "unknown_package_top":(0, ()), "unknown_package_nested":(0, ("rows", 0)),
                        "unknown_install_top":(1, ()), "unknown_install_nested":(1, ("graph_comparison",)),
                        "unknown_journey_top":(2, ()), "unknown_journey_nested":(2, ("journey_steps", 0)),
                    }[case]
                    target = predecessors[predecessor]
                    for key in path:
                        target = target[key]
                    target["unrecognized_observation"] = True
                reseal_experience_predecessors(originals, original_input, predecessors)
            elif case == "malformed_input":
                original_input["maximum_age_seconds"] = "not an integer"
            elif case.startswith("command_cases_"):
                original_input["invocation_path"] = str(root / "target/installed/bin/cargo-allow")
                join_forged_command_case_projection(originals, original_members, original_input, head)
                context_path = "evidence-command-case-context.json"
                if case == "command_cases_missing_context":
                    del originals[context_path]
                    original_members = [member for member in original_members if member["path"] != context_path]
                elif case == "command_cases_replaced_context":
                    context = json.loads(originals[context_path])
                    context["binary"]["path"] = str(root / "target/replaced/bin/cargo-allow")
                    # The new original is authentic to its provider envelope,
                    # but the admission still binds the previous context bytes.
                    originals[context_path] = json.dumps(context, indent=2).encode() + b"\n"
            originals["evidence-experience-input.json"] = json.dumps(original_input, indent=2).encode() + b"\n"
            originals["evidence-release-experience.json"] = json.dumps(original_result, indent=2).encode() + b"\n"
            if case in ("missing_input", "missing_result", "missing_reference"):
                path = {"missing_input":"evidence-experience-input.json", "missing_result":"evidence-release-experience.json",
                        "missing_reference":"experience-docs-help.json"}[case]
                del originals[path]
                original_members = [member for member in original_members if member["path"] != path]
            elif case == "changed_reference":
                originals["experience-docs-help.json"] = b"changed selected help"
            elif case == "reference_role":
                for member in original_members:
                    if member["logical_id"] == "experience:docs:help": member["role"] = "EvidenceGraph"
            elif case == "duplicate_json":
                originals["evidence-experience-input.json"] = originals["evidence-experience-input.json"].replace(
                    b'"schema_version": 1,', b'"schema_version": 1, "schema_version": 1,', 1)
            world.selection["artifacts"] = [world.add_object(505, files, members)]
            if case.startswith("core_"):
                if case == "core_split":
                    guide = "check-installed-candidate.md"
                    split = [row for row in original_members if row["path"] == guide]
                    original_members = [row for row in original_members if row["path"] != guide]
                    world.selection["artifacts"].append(world.add_object(
                        508, {guide: originals.pop(guide)}, split, run=104, job=306, core=True))
                world.selection["artifacts"].append(world.add_object(
                    509, originals, original_members, run=105, job=307, core=True))
            else:
                # Each predecessor stays in a distinct original object/producer.
                for object_id, logical_id in ((506, "experience:package-candidate"),
                                              (507, "experience:isolated-install"),
                                              (508, "experience:exact-candidate")):
                    group = [member for member in original_members if member["logical_id"] == logical_id]
                    payload = {member["path"]:originals.pop(member["path"]) for member in group}
                    original_members = [member for member in original_members if member["logical_id"] != logical_id]
                    world.selection["artifacts"].append(world.add_object(object_id, payload, group,
                        run=object_id - 404, job=object_id - 202))
                world.selection["artifacts"].append(world.add_object(509, originals, original_members, run=105, job=307))
            bridge_calls = []
            def checked_bridge(phase, wire, evidence, out):
                bridge_calls.append(phase)
                if case.startswith("command_cases_"):
                    expected_roles = {"command-case-admission"}
                    if case != "command_cases_missing_context":
                        expected_roles.add("command-case-context")
                    selected_roles = {item.split("=", 1)[0] for item in evidence if item.startswith("command-case-")}
                    if selected_roles != expected_roles:
                        raise AssertionError("the actual CLI did not receive the selected command-case evidence roles")
                if case == "producer":
                    selected = next(item for item in wire["artifacts"] if item["transfer"]["stable_artifact_id"] == "508")
                    selected["expected_producer"]["run_attempt"] += 1
                return bridge(phase, wire, evidence, out)
            prepared = case_root / "prepared"
            if case in ("duplicate_json", "producer"):
                try:
                    world.qualifier().run("prepare", prepared, checked_bridge)
                except STORE.StoreError:
                    if bridge_calls != ["prepare"] or prepared.exists():
                        raise AssertionError("invalid original input did not fail in the actual staged consumer: " + case)
                else:
                    raise AssertionError("actual consumer admitted invalid original input: " + case)
            else:
                world.qualifier().run("prepare", prepared, checked_bridge)
                receipt_bytes = (prepared / "final-freeze.receipt.json").read_bytes()
                graph_bytes = (prepared / "final-freeze.evidence-graph.json").read_bytes()
                world.selection["artifacts"].append(world.add_object(510, {
                    "final-freeze.receipt.json":receipt_bytes, "final-freeze.evidence-graph.json":graph_bytes},
                    [{"logical_id":"final-freeze-receipt", "role":"FreezeReceipt", "path":"final-freeze.receipt.json"},
                     {"logical_id":"final-freeze-evidence-graph", "role":"EvidenceGraph", "path":"final-freeze.evidence-graph.json"}],
                    run=106, job=308, prepared=True))
                qualified = case_root / "qualified"
                result = world.qualifier().run("qualify", qualified, checked_bridge)
                replay = json.loads((qualified / "final-freeze.replay-inputs.json").read_bytes())
                expected = {"core_complete":"complete", "core_false_green":"mismatch", "core_changed_guide":"mismatch",
                    "core_missing_step":"mismatch", "core_split":"mismatch",
                    "not_proven":"not_proven", "forged_complete":"not_proven",
                    "missing_input":"incomplete", "missing_result":"incomplete", "missing_reference":"incomplete",
                    "changed_reference":"mismatch", "reference_role":"mismatch", "foreign_journey":"mismatch",
                    "expired":"stale", "changed_result":"mismatch",
                    "unknown_package_top":"malformed", "unknown_package_nested":"malformed",
                    "unknown_install_top":"malformed", "unknown_install_nested":"malformed",
                    "unknown_journey_top":"malformed", "unknown_journey_nested":"malformed",
                    "optional_fields":"not_proven", "malformed_input":"malformed",
                    "command_cases_forged_full":"not_proven", "command_cases_missing_context":"malformed",
                    "command_cases_replaced_context":"mismatch"}[case]
                readiness = result["readiness"]
                if (result["post_merge_qualification"] != "EquivalentTree"
                        or result["custody_disposition"] != "Complete"
                        or result.get("persisted_replay_verified") is not True
                        or result["freeze_state"] != "Incomplete"):
                    raise AssertionError("unrelated qualifier/custody boundary failed: " + case)
                for logical_id in ("release-experience-input", "release-experience"):
                    node = next(item for item in replay["evidence_graph"]["nodes"] if item["evidence_id"] == logical_id)
                    required = [row for row in readiness["required_evidence"] if row["evidence_id"] == logical_id]
                    blocked = any(row.get("evidence_id") == logical_id for row in readiness["rows"])
                    if (node["result"] != expected or not node["required"]
                            or node["authority_scope"] != "final_exact"
                            or logical_id not in replay["evidence_graph"]["required_node_ids"]
                            or len(required) != 1 or blocked != (expected != "complete")):
                        raise AssertionError(f"actual required experience row was masked or lost: {case}/{logical_id} {node}")
                    if case == "core_complete" and (required[0]["currentness"] != "current"
                            or required[0]["result"] != "complete"
                            or any(owner not in node["claim_boundary"] for owner in ("#2466", "#3151"))):
                        raise AssertionError("installed core lost its checked result or a required limitation")
                    if case in ("not_proven", "forged_complete", "optional_fields") and any(owner not in node["claim_boundary"] for owner in ("#2466", "#3149", "#3151")):
                        raise AssertionError("matching model output fabricated an absent semantic producer")
                    if case.startswith("command_cases_"):
                        diagnostic = {
                            "command_cases_forged_full":"all 107 selected case executions remain unproven",
                            "command_cases_missing_context":"must be retained together",
                            "command_cases_replaced_context":"does not bind the retained expected-context bytes",
                        }[case]
                        if diagnostic not in node["claim_boundary"] or "#3149" not in node["claim_boundary"]:
                            raise AssertionError("command-case control failed at a different boundary: " + case)
                        if case == "command_cases_forged_full" and (
                                "projection claims 107/107 valid selected cases" not in node["claim_boundary"]
                                or "#4705" not in node["claim_boundary"]):
                            raise AssertionError("forged coverage escaped its projection-only claim boundary")
                    if case.startswith("unknown_") and "unknown field unrecognized_observation" not in node["claim_boundary"]:
                        raise AssertionError("unknown-field control was masked by a different defect")
                    if case in ("missing_input", "missing_result", "malformed_input") or case.startswith("unknown_"):
                        if (node["currentness"] != "current"
                                or any(row.get("evidence_id") == logical_id and row["kind"] == "provider_unavailable"
                                       for row in readiness["rows"])):
                            raise AssertionError("valid readback acquired a false provider outage")
                if case in ("missing_input", "missing_result", "malformed_input") or case.startswith("unknown_"):
                    direct = next(row for row in readiness["rows"] if row.get("evidence_id") == "release-experience-input")
                    if (direct["kind"] != "missing_evidence"
                            or direct["next_action"] != "produce the exact evidence result on the selected subject"):
                        raise AssertionError("actual direct input row lost its precise evidence action")
                    # The dependent result may legitimately remain transitively stale.
                if case.startswith("command_cases_"):
                    expected_ids = {"command-case-admission"}
                    if case != "command_cases_missing_context":
                        expected_ids.add("command-case-context")
                    support = [node for node in replay["evidence_graph"]["nodes"]
                               if node["evidence_id"].startswith("command-case-")]
                    if {node["evidence_id"] for node in support} != expected_ids:
                        raise AssertionError("command-case supporting graph rows were lost or fabricated")
                    for node in support:
                        if (node["required"] or node["evidence_id"] in replay["evidence_graph"]["required_node_ids"]
                                or any(row["evidence_id"] == node["evidence_id"] for row in readiness["required_evidence"])
                                or node["producer_expectation"] is None or node["artifact_digest"] is None):
                            raise AssertionError("command-case support lost custody binding or became a required execution proof")
                        if (node["authority_scope"] != "support_only"
                                or node["evidence_id"] not in readiness["support_only_evidence_ids"]
                                or node["result"] != "not_proven"
                                or "declaration and custody only" not in node["claim_boundary"]):
                            raise AssertionError("command-case declaration acquired final execution authority")
                if replay["retained_transfers"] != [world.objects[selection["artifact_id"]]["transfer"]
                                                   for selection in world.selection["artifacts"]]:
                    raise AssertionError("original producer envelopes were relabeled")
                for selection in world.selection["artifacts"]:
                    object_id = selection["artifact_id"]
                    for member in selection["members"]:
                        raw = world.objects[object_id]["files"][member["path"]]
                        retained = next(item for item in replay["retained_artifacts"] if item["artifact_id"] == member["logical_id"])
                        custody = next(item for item in replay["custody"]["items"] if item["artifact_id"] == member["logical_id"])
                        if (bytes(retained["bytes"]["bytes"]) != raw
                                or retained["declared_sha256"].removeprefix("sha256:v1:") != BASE_FIXTURE.digest(raw).removeprefix("sha256:")
                                or custody["storage_locator"] != f"github-actions-artifact://{STORE.REPOSITORY}/{object_id}/{member['path']}"):
                            raise AssertionError("original small receipt/reference bytes or location changed")
                if ((qualified / "final-freeze.receipt.json").read_bytes() != receipt_bytes
                        or bridge_calls != ["prepare", "qualify"]):
                    raise AssertionError("prepared identity or actual consumer dispatch changed")
            if world.unexpected or any(call[0] != "GET" for call in world.calls):
                raise AssertionError("experience fixture used unexpected or mutating provider I/O")
        print(f"native experience: original receipts and references retained; {len(cases)} direct-row/compiled-consumer/replay controls; zero provider mutations")

def large_archive_control(world, directory, bridge):
    """Exercise both native reads at the manifest limit, including decimal JSON expansion."""
    name = "cargo-allow-v0.2.0-x86_64-unknown-linux-gnu.tar.gz"
    data = b"\xff" * (12 * 1024 * 1024)
    archive = world.add_object(509, {name:data},
                               [{"logical_id":"linux-archive", "role":"ReleaseAsset", "path":name}],
                               run=105, job=307)
    # Keep the original package and docs objects. Prepare again before
    # selecting the new pair, never borrowing the previous fixture's pair.
    world.selection["artifacts"] = [item for item in world.selection["artifacts"] if item["artifact_id"] != 507]
    world.selection["artifacts"].append(archive)
    prepared = directory / "prepared-large"
    world.qualifier().run("prepare", prepared, bridge)
    pair = {"final-freeze.receipt.json":(prepared / "final-freeze.receipt.json").read_bytes(),
            "final-freeze.evidence-graph.json":(prepared / "final-freeze.evidence-graph.json").read_bytes()}
    world.selection["artifacts"].append(world.add_object(510, pair,
        [{"logical_id":"final-freeze-receipt", "role":"FreezeReceipt", "path":"final-freeze.receipt.json"},
         {"logical_id":"final-freeze-evidence-graph", "role":"EvidenceGraph", "path":"final-freeze.evidence-graph.json"}],
        run=106, job=308, prepared=True))
    out = directory / "qualified-large"
    result = world.qualifier().run("qualify", out, bridge)
    replay = json.loads((out / "final-freeze.replay-inputs.json").read_bytes())
    retained = [item for item in replay["retained_artifacts"] if item["artifact_id"] == "linux-archive"]
    if (result["freeze_state"] != "Incomplete" or result["custody_disposition"] != "Complete"
            or result.get("persisted_replay_verified") is not True or len(retained) != 1
            or retained[0]["role"] != "ReleaseAsset" or bytes(retained[0]["bytes"]["bytes"]) != data
            or world.objects[509]["transfer"] not in replay["retained_transfers"]):
        raise AssertionError("large archive lost its bytes, envelope, custody or independent freeze holds")
    print("native qualifier: 12 MiB Linux archive retained byte-for-byte through preparation and replay")


def native_controls(binary):
    with tempfile.TemporaryDirectory(prefix="qualifier-native-") as directory:
        directory = Path(directory)
        root = directory / "repo"
        root.mkdir()
        git(root, "init", "-b", "main")
        git(root, "config", "user.email", "fixture@example.invalid")
        git(root, "config", "user.name", "qualifier fixture")
        (root / "Cargo.toml").write_text('[workspace.package]\nversion = "0.2.0"\n')
        (root / "Cargo.lock").write_bytes(b"synthetic committed lock\n")
        (root / ".gitignore").write_text("target/\n")
        write_fixture_inputs(root)
        git(root, "add", "--all")
        git(root, "commit", "-m", "base")
        base = git(root, "rev-parse", "HEAD")
        git(root, "commit", "--allow-empty", "-m", "reviewed subject")
        reviewed = git(root, "rev-parse", "HEAD")
        tree = git(root, "rev-parse", "HEAD^{tree}")
        files, members = source_files(root, reviewed, tree)
        graph, receipt = compose_diagnostic(binary, root, files, members, root / "target/diagnostic")
        head = git(root, "commit-tree", tree, "-p", base, "-p", reviewed, input=b"synthetic merge\n")
        git(root, "update-ref", "refs/heads/main", head)
        world = World(directory, head=head, tree=tree, base=base, reviewed=reviewed, graph=graph, graph_digest=receipt["recorded_graph_digest"])
        files, members = source_files(root, head, tree)
        # Two original objects with distinct producers; package/docs receipt
        # and archives keep their actual paths and jobs across retention.
        docs = {"package-docs.json":files.pop("package-docs.json")}
        docs_members = [member for member in members if member["logical_id"] == "evidence:package-docs"]
        members = [member for member in members if member["logical_id"] != "evidence:package-docs"]
        world.selection["artifacts"] = [world.add_object(505, files, members), world.add_object(506, docs, docs_members, run=102, job=304)]
        bridge = DRIVER.native_bridge(binary, root)
        prepared = directory / "prepared"
        world.qualifier().run("prepare", prepared, bridge)
        receipt_bytes = (prepared / "final-freeze.receipt.json").read_bytes()
        graph_bytes = (prepared / "final-freeze.evidence-graph.json").read_bytes()
        prepared_selection = world.add_object(507, {"final-freeze.receipt.json":receipt_bytes, "final-freeze.evidence-graph.json":graph_bytes},
            [{"logical_id":"final-freeze-receipt", "role":"FreezeReceipt", "path":"final-freeze.receipt.json"},
             {"logical_id":"final-freeze-evidence-graph", "role":"EvidenceGraph", "path":"final-freeze.evidence-graph.json"}], run=103, job=305, prepared=True)
        world.selection["artifacts"].append(prepared_selection)
        qualified = directory / "qualified"
        result = world.qualifier().run("qualify", qualified, bridge)
        readiness = json.loads((qualified / "final-freeze.readiness.json").read_bytes())
        replay_inputs = json.loads((qualified / "final-freeze.replay-inputs.json").read_bytes())
        if result["post_merge_qualification"] != "EquivalentTree" or result["custody_disposition"] != "Complete" \
                or result.get("persisted_replay_verified") is not True \
                or readiness["post_merge_qualification"] != "current" or not readiness["custody_replay_feasible"] \
                or readiness["custody_expires_before_authorization_window"]:
            raise AssertionError("the actual positive qualification/custody boundary did not pass independently of remaining holds")
        if result["freeze_state"] != "Incomplete" or not any(row.get("evidence_id") == "registry-observation" for row in readiness["rows"]):
            raise AssertionError("separate real registry/rehearsal holds were erased")
        if (qualified / "final-freeze.receipt.json").read_bytes() != receipt_bytes:
            raise AssertionError("prepared receipt bytes were rewritten")
        if replay_inputs["retained_transfers"] != [world.objects[number]["transfer"] for number in (505, 506, 507)]:
            raise AssertionError("numeric original envelopes were relabeled")
        control_count = 0
        for defect in ("window", "rerun", "missing_qualification_node", "producer", "second_member", "pretty_receipt", "missing_clock", "forged_flag"):
            selection_before = copy.deepcopy(world.selection)
            objects_before = copy.deepcopy(world.objects)
            record_before = copy.deepcopy(world.record)
            if defect == "window":
                world.objects[506]["metadata"]["expires_at"] = BASE_FIXTURE.date(NOW + 100)
            elif defect == "rerun": world.record["required_rerun_set"] = ["release-rehearsal"]
            elif defect == "missing_qualification_node": world.record["preserved_evidence_nodes"].pop()
            elif defect == "producer":
                for target in (world.objects[506]["transfer"]["producer"], world.selection["artifacts"][1]["expected_producer"]):
                    target["producer_generation"] = 2
                world.refresh_object(506)
            elif defect == "second_member":
                world.selection["artifacts"][0]["members"][1]["logical_id"] = "different-logical-package"
            elif defect == "pretty_receipt":
                world.objects[507]["files"]["final-freeze.receipt.json"] = json.dumps(json.loads(receipt_bytes), indent=2).encode()
                world.refresh_object(507)
            world.sync_source()
            def changed_bridge(phase, wire, evidence, out):
                if defect == "missing_clock": wire["observed_at_utc"] = ""
                if defect == "forged_flag": wire["readback_verified"] = True
                return bridge(phase, wire, evidence, out)
            try:
                output = world.qualifier().run("qualify", directory / ("negative-" + defect), changed_bridge)
            except STORE.StoreError:
                if defect == "window": raise AssertionError("expiry control did not reach its actual typed custody-expiring row")
            else:
                if defect != "window" or not output["readiness"]["custody_expires_before_authorization_window"] \
                        or not any(row["kind"] == "custody_expiring" for row in output["readiness"]["rows"]):
                    raise AssertionError("actual consumer admitted unproven control: " + defect)
            control_count += 1
            world.selection, world.objects, world.record = selection_before, objects_before, record_before
            for number in world.objects: world.refresh_object(number)
            world.sync_source()
        large_archive_control(world, directory, bridge)
        if world.unexpected or any(call[0] != "GET" for call in world.calls):
            raise AssertionError("native qualifier made an unexpected or mutating provider request")
        print(f"native qualifier: actual prepare/readback/typed-compose/serialized-replay positive; {control_count} discriminating controls; zero provider mutations")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(add_help=False)
    parser.add_argument("--cargo-allow", type=Path)
    options, remaining = parser.parse_known_args()
    if options.cargo_allow is not None:
        if remaining: raise SystemExit("native fixture accepts only --cargo-allow")
        native_controls(options.cargo_allow.resolve(strict=True))
        experience_native_controls(options.cargo_allow.resolve(strict=True))
    else:
        unittest.main(argv=[sys.argv[0], *remaining])
