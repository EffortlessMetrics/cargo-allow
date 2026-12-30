#!/usr/bin/env python3
"""Lane applicability for #2569 and #4332.

This is the one source-controlled plan for which CI lanes execute.
``scripts/feature-config-routing.py`` stays the row selector inside
``feature-configuration-proof`` when that lane runs. Release-impact
classification stays in the release graph. This script does not replace
either of those.

A ``pull_request`` run is narrow only in two cases:

- the successor delta (``before``..head, when ``before`` is a real
  ancestor) is entirely under ``.allow/review-dispositions/`` AND, when
  the effective diff is source-bearing or shared impact, the predecessor
  has exact terminal policy-admissible proof for that same source and base
- there is no such successor, or the successor is not source-bearing, and
  the effective diff (merge-base of the PR base..head) is provably
  docs-only or ledger-only

A docs-only successor on a source-bearing pull request stays wide: docs
routing uses the effective diff, not the last commit. A ledger successor
does not narrow a source-bearing effective diff unless that predecessor
proof exists. Missing, stale, wrong-source, failed, pending, cancelled,
ambiguous, skipped, and base-moved proof stays wide. ``docs/schemas/``
and any ``*.schema.json`` are source, not docs. Markdown is the only
prose under ``docs/`` that may narrow. Markdown a guarded ``test`` step
reads is pinned in ``MACHINE_CONSUMED_MARKDOWN`` and stays source, so
that step still runs. ``docs/ci.md`` stays on that 77-path pin. Root
markdown embedded by ``include_str!`` is ``INDIRECT_CONSUMED_PATHS``.
``path_kind`` checks that companion before the docs prose rule and
before ``ROOT_DOCS``. The markdown pin scan does not see those reads.
Every ``docs/architecture/*.md`` path is source as well, including
prose no guarded test reads and a path that is not on disk yet. The
config scan of ``policy/product-move-ledger.toml`` and
``policy/extraction-parity.toml`` cannot see every reader form, so the
directory is the bound and a new architecture reader stays wide without
another pin edit. A docs-only pull request cannot narrow on an
architecture doc. A ``docs/*.md`` literal or same-file ``&str`` constant
passed to a function whose body reads ``root.join`` of that parameter
with ``fs::read_to_string`` or ``fs::read`` is ``HELPER_CONSUMED_MARKDOWN``
when the 77-path pin and the root companion do not already name it.
``docs/how-to/run-changie-sensor.md`` is in that set, so a docs-only edit
does not skip the test that reads it. The CLI maturity test follows the
primary guide links in SUPPORT_TIERS.md. ``CLI_GUIDE_MARKDOWN`` covers its
remaining inputs. ``.changes/`` stays source because
``.changie.yaml`` sets ``changesDir``
and the guarded Changie sensor self-dogfood step lints that tree.
JSON, TOML, and any other
non-markdown path under ``docs/`` are source, including the
feature-configuration matrix, the lane and support tables, and
direct-floor receipts. An unrecognized docs payload is source, not
prose.

A pull request whose paths are only ordinary crate tests
(``crates/<crate>/tests/`` except the compat delegation test), a
``scripts/test-*`` file with an explicit test-only decision, or a
``fixtures`` path segment other than ``tests/compat/fixtures/`` is
``test_only``. That class does not set ``narrow=true``. It records
package-smoke, product-candidates-interop, operator-latency,
integrated-dogfood, and compat-delegation NotApplicable, and it still
executes msrv, test-core-platforms, and coverage. Scripts those skipped
lanes run, including one callee hop, stay source, as do
``crates/cargo-allow/tests/intent_staged_precommit_delegate.rs`` and
``tests/compat/fixtures/``. Fixture paths those lanes read, again including
one callee hop, also stay source. An unreadable or unparsed job map keeps
every such fixture source. Every ``scripts/test-exact-candidate-*`` file
stays source. A ``scripts/test-*`` file with no job-map hit and no
explicit decision stays source, and the routing control fails until a
decision is recorded. There is no bare ``scripts/test-*`` prefix. A test
path mixed with any other kind stays wide. ``docs_only`` also records
package-smoke NotApplicable. Ledger narrow plans still execute
package-smoke.

Unknown, empty, rename/copy, malformed, and shared ledger impact stay
wide. ``push``, ``workflow_dispatch``, ``merge_group``, ``schedule``,
``release``, and every other event stay wide, including before the
merge-group trigger exists. Planner failure writes ``narrow=false`` and
exits non-zero so heavy lanes still run. Lookup failure stays wide and
exits zero: absence is not proof.

The ruleset contexts (pregate, test, review-readiness,
frozen-subject-lock) and cargo-deny are never path-filtered. Event
boundaries still apply. Only merge_group executes queue-qualification.
The release graph executes unless this plan succeeds as ``docs_only`` with ``narrow=true``
and every effective and successor path is provably unrelated under the
release-impact denominator. That denominator is the path rules in
``crates/allow-report/src/artifacts/release_impact_v1.rs`` plus the
semantic-owner inventory and the generation-2 package topology, read
from this checkout (not the git working directory). A parse failure, an
empty path list, a release-sensitive path, or an unknown path keeps
``release-impact``, ``release-rehearsal``, and
``release-rehearsal-required`` executing. The skip is not keyed off
``narrow`` alone, so a ledger narrow plan still runs them.
package-smoke executes unless the plan succeeds with class ``docs_only``
or ``test_only``. Heavy non-required lanes are NotApplicable when this
plan succeeds with ``narrow=true``. The test_only product lanes above are
NotApplicable when the plan succeeds with that class. GitHub skips a job
only from that decision. A skip is not a green execution.
"""

from __future__ import annotations

import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tomllib
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path

SCHEMA_ID = "cargo-allow.ci-proof-plan.v1"
PROOF_SCHEMA_ID = "cargo-allow.ci-predecessor-proof.v1"
OBSERVATION_SCHEMA_ID = "cargo-allow.ci-predecessor-observation.v1"
LEDGER_PREFIX = ".allow/review-dispositions/"
CI_WORKFLOW = ".github/workflows/ci.yml"
REVIEW_WORKFLOW = ".github/workflows/review-readiness.yml"
FROZEN_WORKFLOW = ".github/workflows/frozen-subject-lock.yml"
REVIEW_CHECK = "check:review-readiness"
SHA = re.compile(r"^[0-9a-f]{40}([0-9a-f]{24})?$")
MAX_PATHS = 2000
MAX_FOLLOW = 4
MAX_BODY = 2 * 1024 * 1024
API_VERSION = "2022-11-28"

NARROW_IF_WITH_PREGATE = (
    "${{ !cancelled() && needs.pregate.result == 'success' && "
    "(needs.proof-route.result != 'success' || needs.proof-route.outputs.narrow != 'true') }}"
)
NARROW_IF_STANDALONE = (
    "${{ !cancelled() && (needs.proof-route.result != 'success' || "
    "needs.proof-route.outputs.narrow != 'true') }}"
)
# Item 5 skips. These lanes also skip on narrow=true. msrv, coverage, and
# test-core-platforms stay on the docs/ledger guard only.
TEST_ONLY_SKIP = (
    "product-candidates-interop",
    "operator-latency",
    "integrated-dogfood",
    "compat-delegation",
)
TEST_ONLY_IF_WITH_PREGATE = (
    "${{ !cancelled() && needs.pregate.result == 'success' && "
    "(needs.proof-route.result != 'success' || (needs.proof-route.outputs.narrow != 'true' && "
    "needs.proof-route.outputs.class != 'test_only')) }}"
)
PACKAGE_SMOKE_SKIP_CLASSES = ("docs_only", "test_only")
PACKAGE_SMOKE_IF = (
    "${{ !cancelled() && needs.pregate.result == 'success' && "
    "(needs.proof-route.result != 'success' || (needs.proof-route.outputs.class != 'docs_only' && "
    "needs.proof-route.outputs.class != 'test_only')) }}"
)
# Skip the release graph only when proof-route succeeded and recorded that
# this docs_only plan has no release-affecting path. Any other result,
# including a failed plan, keeps the jobs. Not keyed off outputs.narrow.
RELEASE_LANE_JOBS = (
    "release-impact",
    "release-rehearsal",
    "release-rehearsal-required",
)
RELEASE_LANES_NOT_APPLICABLE_REASON = "docs_only has no release-affecting path"
RELEASE_LANES_IF = (
    "${{ !cancelled() && (needs.proof-route.result != 'success' || "
    "needs.proof-route.outputs.release_lanes != 'not_applicable') }}"
)
RELEASE_REHEARSAL_IF = (
    "${{ !cancelled() && needs.release-impact.result == 'success' && "
    "(needs.proof-route.result != 'success' || "
    "needs.proof-route.outputs.release_lanes != 'not_applicable') }}"
)
# Jobs whose test_only skip would hide a change to the scripts they run.
SKIPPED_TEST_ONLY_JOBS = frozenset({"package-smoke", *TEST_ONLY_SKIP})
# product-candidates-interop runs scripts/exact-candidate-interop-smoke.sh,
# not this characterization. The repair still requires every
# scripts/test-exact-candidate-* path to stay source.
PINNED_SOURCE_SCRIPTS = frozenset(
    {
        "scripts/test-exact-candidate-interop-smoke.sh",
        # queue-subject runs this on every merge_group, so a change to it must
        # stay source-bearing even though no test_only-skipped lane names it.
        "scripts/test-merge-group-lifecycle.py",
    }
)
DELEGATION_TEST = "crates/cargo-allow/tests/intent_staged_precommit_delegate.rs"
COMPAT_FIXTURE_PREFIX = "tests/compat/fixtures/"
# scripts/test-* files that no skipped lane runs. A file on disk that is
# neither here nor derived from the ci.yml job map has no decision.
TEST_ONLY_SCRIPT_DECISIONS = frozenset(
    {
        "scripts/test-agent-context-contract.py",
        "scripts/test-audit-default-sensor-burden.sh",
        "scripts/test-campaign-issue-closeout.py",
        "scripts/test-candidate-harness-lifecycle.py",
        "scripts/test-changie-0-2-0-union.py",
        "scripts/test-changie-fragment-schema-smoke.sh",
        "scripts/test-changie-history-roundtrip.sh",
        "scripts/test-changie-sensor-external-consumer.sh",
        "scripts/test-check-merge-group-checkout-refs.py",
        "scripts/test-check-msrv-consistency.sh",
        "scripts/test-check-msrv-resolved.sh",
        "scripts/test-check-toolchain-profile.sh",
        "scripts/test-ci-proof-route.py",
        "scripts/test-collect-ci-performance.sh",
        "scripts/test-command-case-evidence.py",
        "scripts/test-command-mutation-evidence.py",
        "scripts/test-dependency-delta-inputs.py",
        "scripts/test-doc-links.py",
        "scripts/test-extraction-cutover-status.sh",
        "scripts/test-feature-config-routing.py",
        "scripts/test-final-packaged-surface.py",
        "scripts/test-final-registry-observation.py",
        "scripts/test-generate-release-manifest.sh",
        "scripts/test-intent-candidate-smoke.sh",
        "scripts/test-package-candidate-smoke.sh",
        "scripts/test-pre-push-meta-gate.py",
        "scripts/test-project-review-readiness.sh",
        "scripts/test-proof-direct-floors-protocol.sh",
        "scripts/test-proof-direct-floors.sh",
        "scripts/test-qualify-release-freeze.py",
        "scripts/test-release-escaped-defect-corpus.py",
        "scripts/test-release-final-tag.py",
        "scripts/test-release-identity-projection-reader.py",
        "scripts/test-release-operation-store.py",
        "scripts/test-release-rehearsal.py",
        "scripts/test-release-source-candidate-smoke-gate.py",
        "scripts/test-release-version-preflight.sh",
        "scripts/test-review-readiness-digest-stability.sh",
        "scripts/test-schema-catalog.py",
        "scripts/test-shallow-diff-base-failure.sh",
        "scripts/test-shallow-diff-base-smoke.sh",
        "scripts/test-three-product-dogfood-smoke.sh",
        "scripts/test-verify-crate-registry-version.sh",
        "scripts/test-verify-evidence-surface-inventory.py",
    }
)
SCRIPT_FILE = re.compile(r"scripts/([A-Za-z0-9_.-]+\.(?:py|sh))")
_FIXTURE_TOKEN = re.compile(
    r"(?:tests/fixtures|fixtures)/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*"
)
_PATH_CHARS = frozenset(
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_./-"
)
_SURFACE_CACHE: dict[str, tuple[str, frozenset[str]]] = {}

# Jobs in ci.yml outside the general narrow-plan filter. lane_rows
# records event, package and release exclusions separately.
ALWAYS_CI = [
    (
        "queue-subject",
        "queue identity; validates the actual merge-group checkout and stays on every event",
    ),
    ("pregate", "ruleset context; current assertions stay on every applicable run"),
    ("test", "ruleset context; no-new and the change-note guard stay unconditional"),
    (
        "package-smoke",
        "cutover receipts; not applicable for docs_only or test_only",
    ),
    ("cargo-deny", "supply-chain audit stays on every run"),
    ("release-impact", "release qualification stays on every event"),
    ("release-rehearsal", "release qualification stays on every event"),
    (
        "release-rehearsal-required",
        "a skipped release proof stays fail-closed, not a synthetic pass",
    ),
    ("proof-route", "this plan"),
    (
        "queue-qualification",
        "requires the complete actual-group proof; merge_group only, never a PR substitute",
    ),
]
RECORD_ONLY = [
    ("review-readiness", "ruleset context in its own workflow; this plan does not filter it"),
    ("frozen-subject-lock", "ruleset context in its own workflow; this plan does not filter it"),
]
NARROW_WITH_PREGATE = [
    "msrv",
    "product-candidates-interop",
    "operator-latency",
    "integrated-dogfood",
    "test-core-platforms",
    "compat-delegation",
    "test-intent-experimental",
    "test-proof-experimental",
    "test-shared-protocol",
    "coverage",
]
NARROW_STANDALONE = [
    "workflow-syntax",
    "workflow-security",
    "workflow-construction",
    "dependency-graph-delta",
    "collect-performance-fixtures",
    "shallow-diff-smoke",
    "feature-configuration-proof",
    "clippy-stable",
]
ROOT_DOCS = {
    "AGENTS.md",
    "CHANGELOG.md",
    "CODE_OF_CONDUCT.md",
    "CONTRIBUTING.md",
    "COPYING",
    "LICENSE",
    "NOTICE",
    "README.md",
    "SECURITY.md",
}

# Markdown a guarded test step reads through include_str!, a literal
# docs path, product-doc kinds, a rehearsal copy, or the doc-artifact
# ledger. scripts/test-ci-proof-route.py recomputes this set and fails
# when the pin drifts. Architecture markdown is source by directory, so
# this pin remains the 77-path recompute. docs/ci.md stays in it.
MACHINE_CONSUMED_MARKDOWN = frozenset({
    "docs/README.md",
    "docs/adr/CARGO-ALLOW-ADR-0001-multi-ledger-federation.md",
    "docs/adr/CARGO-ALLOW-ADR-0002-three-product-ownership.md",
    "docs/adr/CARGO-ALLOW-ADR-0003-package-identity-and-versioning.md",
    "docs/adr/CARGO-ALLOW-ADR-0004-source-syntax-only-scan.md",
    "docs/adr/CARGO-ALLOW-ADR-0005-baseline-debt-window.md",
    "docs/adr/CARGO-ALLOW-ADR-0006-structural-identity-v1.md",
    "docs/adr/CARGO-ALLOW-ADR-0007-crate-namespace-policy.md",
    "docs/ci.md",
    "docs/claim-boundaries.md",
    "docs/dogfood/fixtures/getting-started/expected-markers.md",
    "docs/getting-started.md",
    "docs/how-to/README.md",
    "docs/how-to/adopt-cargo-allow.md",
    "docs/how-to/check-installed-candidate.md",
    "docs/how-to/manage-an-exception.md",
    "docs/how-to/operate-source-exception-ledger.md",
    "docs/how-to/review-pr-posture.md",
    "docs/how-to/rollback-cargo-allow-adoption.md",
    "docs/how-to/run-in-ci.md",
    "docs/how-to/troubleshoot-cargo-allow.md",
    "docs/how-to/upgrade-and-rollback-0.1.11-to-0.2.0.md",
    "docs/onboarding.md",
    "docs/pilots/0.2.0-rc.1-pilot-selection.md",
    "docs/products/cargo-allow/command-reference.md",
    "docs/products/cargo-allow/compatibility.md",
    "docs/products/cargo-allow/getting-started.md",
    "docs/products/cargo-allow/limitations.md",
    "docs/products/cargo-allow/release-notes.md",
    "docs/products/cargo-allow/schemas.md",
    "docs/products/cargo-allow/support-and-security.md",
    "docs/products/cargo-intent/command-reference.md",
    "docs/products/cargo-intent/compatibility.md",
    "docs/products/cargo-intent/getting-started.md",
    "docs/products/cargo-intent/limitations.md",
    "docs/products/cargo-intent/release-notes.md",
    "docs/products/cargo-intent/schemas.md",
    "docs/products/cargo-intent/support-and-security.md",
    "docs/products/cargo-proof/command-reference.md",
    "docs/products/cargo-proof/compatibility.md",
    "docs/products/cargo-proof/getting-started.md",
    "docs/products/cargo-proof/limitations.md",
    "docs/products/cargo-proof/release-notes.md",
    "docs/products/cargo-proof/schemas.md",
    "docs/products/cargo-proof/support-and-security.md",
    "docs/proposals/CARGO-ALLOW-PROP-0001-spec-system-profile.md",
    "docs/proposals/CARGO-ALLOW-PROP-0002-migration-parity.md",
    "docs/proposals/CARGO-ALLOW-PROP-0003-readiness-policy.md",
    "docs/proposals/CARGO-ALLOW-PROP-0004-allow-import-profile.md",
    "docs/proposals/CARGO-ALLOW-PROP-0005-structural-identity-quality.md",
    "docs/proposals/CARGO-ALLOW-PROP-0006-adoption-trust-0.1.10.md",
    "docs/proposals/CARGO-ALLOW-PROP-0007-multi-ledger-federation.md",
    "docs/proposals/CARGO-ALLOW-PROP-0008-ledger-coherence-change-control.md",
    "docs/proposals/CARGO-ALLOW-PROP-0010-three-product-design.md",
    "docs/release/0.2.0-rc.1.md",
    "docs/release/0.2.0.md",
    "docs/release/README.md",
    "docs/release/evidence/next-release-qualification.md",
    "docs/release/evidence/release-v2-acceptance-map.v1.md",
    "docs/release/github/v0.2.0.md",
    "docs/release/incidents/2026-08-24-rc1-tag-movement.md",
    "docs/source-of-truth/agent-operating-model.md",
    "docs/specs/CARGO-ALLOW-SPEC-0001-spec-system-profile.md",
    "docs/specs/CARGO-ALLOW-SPEC-0002-migration-parity.md",
    "docs/specs/CARGO-ALLOW-SPEC-0003-readiness-policy.md",
    "docs/specs/CARGO-ALLOW-SPEC-0004-allow-import-profile.md",
    "docs/specs/CARGO-ALLOW-SPEC-0005-structural-identity-quality.md",
    "docs/specs/CARGO-ALLOW-SPEC-0006-adoption-trust-0.1.10.md",
    "docs/specs/CARGO-ALLOW-SPEC-0007-multi-ledger-federation.md",
    "docs/specs/CARGO-ALLOW-SPEC-0008-ledger-coherence-change-control.md",
    "docs/specs/CARGO-ALLOW-SPEC-0009-design-to-proof-walking-skeleton.md",
    "docs/specs/CARGO-ALLOW-SPEC-0010-three-product-boundaries.md",
    "docs/specs/CARGO-ALLOW-SPEC-0011-three-product-convergence.md",
    "docs/specs/CARGO-ALLOW-SPEC-0012-source-exception-ledger.md",
    "docs/specs/CARGO-ALLOW-SPEC-0013-diff-posture.md",
    "docs/specs/CARGO-ALLOW-SPEC-0014-policy-matching.md",
    "docs/status/SUPPORT_TIERS.md",
})

# Root include_str! markdown the 77-path pin does not see.
# scripts/test-ci-proof-route.py recomputes this set. Architecture
# markdown is not listed here: the config scan cannot see every reader
# form, and a hand list misses the next one. path_kind checks this set
# and is_architecture_markdown before the docs prose rule and before
# ROOT_DOCS.
INDIRECT_CONSUMED_PATHS = frozenset({
    "CHANGELOG.md",
    "README.md",
    "SECURITY.md",
    "SUPPORT.md",
})

# docs/*.md passed to a same-file helper whose body reads root.join of
# that parameter. The 77-path pin misses this shape because the literal
# is at the call and the join is inside the helper. Paths already in
# MACHINE_CONSUMED_MARKDOWN or INDIRECT_CONSUMED_PATHS stay there.
# scripts/test-ci-proof-route.py recomputes this set.
HELPER_CONSUMED_MARKDOWN = frozenset({
    "docs/how-to/run-changie-sensor.md",
    "docs/release/0.1.10.md",
    "docs/release/0.1.11.md",
})

# discovery_tests.rs reads the primary guides through the command maturity
# table. A literal path scan cannot see these links. test-ci-proof-route.py
# derives the additional paths from the table and checks each guide's route.
CLI_GUIDE_MARKDOWN = frozenset({
    "docs/how-to/adopt-no-new-debt.md",
    "docs/how-to/explain-an-allow.md",
    "docs/how-to/explain-why-a-finding.md",
    "docs/how-to/feed-agent-worklists.md",
    "docs/how-to/install-shell-completions.md",
    "docs/how-to/migrate-from-bare-allow.md",
    "docs/how-to/migrate-from-xtask.md",
    "docs/how-to/prune-stale-allows.md",
})


def contract() -> dict[str, object]:
    return {
        "narrow_if_with_pregate": NARROW_IF_WITH_PREGATE,
        "narrow_if_standalone": NARROW_IF_STANDALONE,
        "test_only_if_with_pregate": TEST_ONLY_IF_WITH_PREGATE,
        "test_only_skip": list(TEST_ONLY_SKIP),
        "package_smoke_if": PACKAGE_SMOKE_IF,
        "package_smoke_skip_classes": list(PACKAGE_SMOKE_SKIP_CLASSES),
        "release_lanes_if": RELEASE_LANES_IF,
        "release_rehearsal_if": RELEASE_REHEARSAL_IF,
        "always_ci_jobs": [job for job, _reason in ALWAYS_CI],
        "record_only": [job for job, _reason in RECORD_ONLY],
        "narrow_with_pregate": list(NARROW_WITH_PREGATE),
        "narrow_standalone": list(NARROW_STANDALONE),
    }


def repo_root() -> Path:
    return Path(__file__).resolve().parent.parent


def workflow_job_bodies(text: str) -> dict[str, str] | None:
    """Return ci.yml job bodies keyed by job id, or None when the map is unreadable."""
    _on, separator, body = text.partition("\njobs:\n")
    if not separator:
        return None
    matches = list(re.finditer(r"(?m)^  ([a-z0-9-]+):\n", body))
    found: dict[str, str] = {}
    for index, match in enumerate(matches):
        start = match.end()
        end = matches[index + 1].start() if index + 1 < len(matches) else len(body)
        found[match.group(1)] = body[start:end]
    return found


def disk_test_scripts() -> frozenset[str]:
    """Return one-segment ``scripts/test-*`` files in this checkout."""
    root = repo_root() / "scripts"
    found: set[str] = set()
    try:
        entries = list(root.iterdir())
    except OSError:
        return frozenset()
    for file in entries:
        if file.is_file() and file.name.startswith("test-"):
            found.add(f"scripts/{file.name}")
    return frozenset(found)


def _script_tokens(text: str) -> set[str]:
    found: set[str] = set()
    for line in text.splitlines():
        if line.strip().startswith("#"):
            continue
        for name in SCRIPT_FILE.findall(line):
            found.add(f"scripts/{name}")
    return found


def derive_live_scripts() -> tuple[str, frozenset[str]]:
    """Return scripts/test-* paths that a test_only-skipped lane runs.

    The set is the ci.yml run steps of those jobs, plus one callee hop into
    the scripts those steps name. ``status`` is ``ok`` or a failure reason.
    An unreadable map fails closed in ``live_script_surfaces``.
    """
    cached = _SURFACE_CACHE.get("derived")
    if cached is not None:
        return cached
    workflow = repo_root() / CI_WORKFLOW
    try:
        text = workflow.read_text(encoding="utf-8")
    except OSError:
        result = ("unreadable-workflow", frozenset())
        _SURFACE_CACHE["derived"] = result
        return result
    jobs = workflow_job_bodies(text)
    if jobs is None:
        result = ("unparsed-workflow", frozenset())
        _SURFACE_CACHE["derived"] = result
        return result
    missing = sorted(SKIPPED_TEST_ONLY_JOBS - set(jobs))
    if missing:
        result = (f"missing-jobs:{','.join(missing)}", frozenset())
        _SURFACE_CACHE["derived"] = result
        return result
    named: set[str] = set()
    for job in SKIPPED_TEST_ONLY_JOBS:
        named.update(_script_tokens(jobs[job]))
    live = {path for path in named if Path(path).name.startswith("test-")}
    root = repo_root()
    for path in sorted(named):
        try:
            callee_text = (root / path).read_text(encoding="utf-8")
        except OSError:
            continue
        for callee in _script_tokens(callee_text):
            if Path(callee).name.startswith("test-"):
                live.add(callee)
    result = ("ok", frozenset(live))
    _SURFACE_CACHE["derived"] = result
    return result


def live_script_surfaces() -> frozenset[str]:
    """Return scripts/test-* paths that must stay source-bearing."""
    status, derived = derive_live_scripts()
    if status != "ok":
        return disk_test_scripts() | PINNED_SOURCE_SCRIPTS
    return derived | PINNED_SOURCE_SCRIPTS


def partition_test_scripts(
    disk: frozenset[str], live: frozenset[str], decided: frozenset[str]
) -> str | None:
    """Return an error when a scripts/test-* file lacks exactly one decision."""
    overlap = sorted(live & decided)
    undecided = sorted(disk - live - decided)
    stale = sorted((live | decided) - disk)
    if not overlap and not undecided and not stale:
        return None
    return f"overlap={overlap} undecided={undecided} stale={stale}"


def script_surface_decision(path: str) -> str:
    """Return ``source``, ``test_only``, or ``undecided`` for one script path."""
    if path in live_script_surfaces():
        return "source"
    if path in TEST_ONLY_SCRIPT_DECISIONS:
        return "test_only"
    return "undecided"


def _is_compat_fixture(path: str) -> bool:
    return path == COMPAT_FIXTURE_PREFIX.rstrip("/") or path.startswith(COMPAT_FIXTURE_PREFIX)


def _fixture_tokens(text: str) -> set[str]:
    """Return fixture paths named on non-comment lines.

    A ``docs/.../fixtures/`` path is left out. ``path_kind`` already treats
    that tree as docs or source before the test-surface check.
    """
    found: set[str] = set()
    for line in text.splitlines():
        if line.strip().startswith("#"):
            continue
        for match in _FIXTURE_TOKEN.finditer(line):
            start = match.start()
            while start > 0 and line[start - 1] in _PATH_CHARS:
                start -= 1
            full = line[start : match.end()].lstrip("./").rstrip(".")
            if full.startswith("docs/"):
                continue
            if full.startswith("tests/fixtures/") or full.startswith("fixtures/"):
                found.add(full)
    return found


def derive_skipped_lane_fixtures() -> tuple[str, frozenset[str]]:
    """Return fixture paths that a test_only-skipped lane reads.

    The set is path tokens in those ci.yml jobs, plus one callee hop into
    the scripts those jobs name. ``status`` is ``ok`` or a failure reason.
    An unreadable map fails closed in :func:`is_test_surface`.
    """
    cached = _SURFACE_CACHE.get("fixtures")
    if cached is not None:
        return cached
    workflow = repo_root() / CI_WORKFLOW
    try:
        text = workflow.read_text(encoding="utf-8")
    except OSError:
        result = ("unreadable-workflow", frozenset())
        _SURFACE_CACHE["fixtures"] = result
        return result
    jobs = workflow_job_bodies(text)
    if jobs is None:
        result = ("unparsed-workflow", frozenset())
        _SURFACE_CACHE["fixtures"] = result
        return result
    missing = sorted(SKIPPED_TEST_ONLY_JOBS - set(jobs))
    if missing:
        result = (f"missing-jobs:{','.join(missing)}", frozenset())
        _SURFACE_CACHE["fixtures"] = result
        return result
    texts: list[str] = []
    named: set[str] = set()
    root = repo_root()
    for job in SKIPPED_TEST_ONLY_JOBS:
        texts.append(jobs[job])
        named.update(_script_tokens(jobs[job]))
    hop: set[str] = set()
    for path in sorted(named):
        try:
            callee_text = (root / path).read_text(encoding="utf-8")
        except OSError:
            continue
        texts.append(callee_text)
        hop.update(_script_tokens(callee_text))
    for path in sorted(hop - named):
        try:
            texts.append((root / path).read_text(encoding="utf-8"))
        except OSError:
            continue
    result = ("ok", frozenset(token for blob in texts for token in _fixture_tokens(blob)))
    _SURFACE_CACHE["fixtures"] = result
    return result


def _consumed_by_skipped_lane(path: str) -> bool:
    """Return whether ``path`` must stay source because a skipped lane reads it.

    A map that is not ``ok`` treats every fixture path as consumed, so the
    plan stays source-bearing instead of test_only.
    """
    status, found = derive_skipped_lane_fixtures()
    if status != "ok":
        return True
    if path in found:
        return True
    return any(path.startswith(f"{token}/") for token in found)


def is_test_surface(path: str) -> bool:
    """Return whether ``path`` is a test-only surface (#4332 item 5).

    Crate tests live under ``crates/<crate>/tests/``, except the compat
    delegation test. A ``scripts/test-*`` file is test-only only when
    :func:`script_surface_decision` says so. A path segment named
    ``fixtures`` is a fixture tree, except ``tests/compat/fixtures/`` and
    fixtures a skipped lane reads. Docs paths are classified before this
    helper, so a fixture under ``docs/`` stays docs or source.
    """
    if path == DELEGATION_TEST or _is_compat_fixture(path):
        return False
    parts = path.split("/")
    if len(parts) >= 4 and parts[0] == "crates" and parts[2] == "tests":
        return True
    if len(parts) == 2 and parts[0] == "scripts" and parts[1].startswith("test-"):
        return script_surface_decision(path) == "test_only"
    if "fixtures" not in parts:
        return False
    return not _consumed_by_skipped_lane(path)


def normalize(path: str) -> str:
    return path.strip().replace("\\", "/").removeprefix("./")


def is_architecture_markdown(path: str) -> bool:
    """True for one markdown file directly under ``docs/architecture/``.

    Nested paths stay on the ordinary docs rule. A file that is not on
    disk still matches, so a newly added reader is source before anyone
    pins it.
    """
    parts = normalize(path).split("/")
    name = parts[2] if len(parts) == 3 else ""
    return (
        len(parts) == 3
        and parts[0] == "docs"
        and parts[1] == "architecture"
        and name.endswith(".md")
        and len(name) > 3
    )


def path_kind(path: str) -> str:
    """Return ledger, docs, other, or unknown for one changed path."""
    normalized = normalize(path)
    if not normalized or normalized.startswith("/") or normalized.endswith("/"):
        return "unknown"
    parts = normalized.split("/")
    if any(part in {"", ".", ".."} for part in parts):
        return "unknown"
    if normalized.startswith(LEDGER_PREFIX) and len(parts) >= 3:
        return "ledger"
    if normalized.startswith(".allow/"):
        return "other"
    # Schemas are load-bearing for the consumers that read them, including
    # operator-latency. A docs/ prefix must not skip that assertion.
    # Markdown is the only prose under docs/ that may narrow. Markdown a
    # guarded test step reads is pinned and stays source. The
    # feature-configuration matrix, ci-lanes, the support matrix, and
    # direct-floor receipts are parsed by proof jobs. Any other
    # non-markdown docs path is source too: an unrecognized payload must
    # not be assumed prose.
    if normalized.startswith("docs/schemas/") or normalized.endswith(".schema.json"):
        return "other"
    # Before the docs/ prose rule and before ROOT_DOCS. Root README.md is
    # in ROOT_DOCS. Every docs/architecture/*.md path is source, including
    # an unread file and a path that is not on disk yet.
    if (
        normalized in MACHINE_CONSUMED_MARKDOWN
        or normalized in INDIRECT_CONSUMED_PATHS
        or normalized in HELPER_CONSUMED_MARKDOWN
        or normalized in CLI_GUIDE_MARKDOWN
    ):
        return "other"
    if is_architecture_markdown(normalized):
        return "other"
    if normalized.startswith("docs/"):
        if normalized.endswith(".md"):
            return "docs"
        return "other"
    # .changie.yaml sets changesDir: .changes. The guarded Changie sensor
    # self-dogfood step runs `cargo-allow changie lint` on that tree, so a
    # fragment-only diff stays source.
    if normalized.startswith(".changes/"):
        return "other"
    if len(parts) == 1 and (normalized in ROOT_DOCS or normalized.startswith("LICENSE")):
        return "docs"
    if len(parts) == 1 and normalized.endswith(".md"):
        return "docs"
    if is_test_surface(normalized):
        return "test"
    return "other"


def parse_name_status(text: str) -> list[tuple[str, str]] | None:
    """Parse ``git diff --name-status --no-renames`` output.

    Rename and copy statuses fail closed (``None``) so a moved source file
    cannot be classified as the destination path alone. ``None`` is unknown
    impact. An empty diff is an empty list, which classification also treats
    as unknown.
    """
    entries: list[tuple[str, str]] = []
    for raw in text.splitlines():
        line = raw.strip("\r")
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) != 2:
            return None
        status, path = parts
        # diff_entries disables renames and does not request rewrite scores.
        # Require the complete token so a malformed prefix cannot narrow CI.
        if status not in {"A", "M", "D", "T"}:
            return None
        if not path or path.startswith('"'):
            return None
        entries.append((status, path))
        if len(entries) > MAX_PATHS:
            return None
    return entries


def classify_entries(entries: list[tuple[str, str]] | None) -> str:
    if entries is None or not entries:
        return "unknown"
    kinds: set[str] = set()
    for status, path in entries:
        if status not in {"A", "M", "D", "T"}:
            return "unknown"
        kind = path_kind(path)
        if kind == "unknown":
            return "unknown"
        kinds.add(kind)
    if "ledger" in kinds and kinds != {"ledger"}:
        return "shared_impact"
    if kinds == {"ledger"}:
        return "review_ledger_only"
    if kinds == {"docs"}:
        return "docs_only"
    if kinds == {"test"}:
        return "test_only"
    return "source_bearing"


def decide(
    event: str,
    successor_class: str | None,
    effective_class: str,
    predecessor_admitted: bool = False,
) -> tuple[str, bool]:
    """Return ``(class, narrow)``.

    ``successor_class is None`` means the event has no predecessor (a pull
    request open, or a zero ``before``). A docs-only successor does not
    narrow a source-bearing effective diff. A ledger successor narrows a
    source-bearing or shared effective diff only when predecessor proof was
    admitted. A ledger-only effective diff still narrows on its own: it
    does not claim that missing source proof is reusable.
    """
    if event != "pull_request":
        return "full_boundary", False
    if successor_class == "review_ledger_only" and effective_class in {
        "source_bearing",
        "shared_impact",
    }:
        if predecessor_admitted:
            return "review_ledger_only", True
        return "unproven_predecessor", False
    if successor_class in {"unknown", "shared_impact", "source_bearing"}:
        return successor_class, False
    if effective_class == "docs_only":
        return "docs_only", True
    if effective_class == "review_ledger_only":
        return "review_ledger_only", True
    if effective_class == "test_only":
        return "test_only", False
    if effective_class in {"unknown", "shared_impact", "source_bearing"}:
        return effective_class, False
    return "unknown", False


class ReleaseDenominatorError(Exception):
    """The release-impact denominator could not be derived."""


class _ReleaseRule:
    def __init__(
        self,
        name: str,
        kind: str,
        *,
        exact: str = "",
        prefix: str = "",
        needle: str = "",
        directory: str = "",
    ) -> None:
        self.name = name
        self.kind = kind
        self.exact = exact
        self.prefix = prefix
        self.needle = needle
        self.directory = directory

    def matches(self, path: str) -> bool:
        if self.kind == "exact":
            return path == self.exact
        if self.kind == "prefix":
            return path.startswith(self.prefix)
        if self.kind == "prefix_and_contains":
            return path.startswith(self.prefix) and self.needle in path
        if self.kind == "directory_file_contains":
            if not path.startswith(self.directory):
                return False
            return self.needle in path.rsplit("/", 1)[-1]
        raise ReleaseDenominatorError(f"unrecognized strategy {self.kind}")


class _ReleaseDenominator:
    def __init__(
        self,
        sensitive: tuple[_ReleaseRule, ...],
        unrelated: tuple[_ReleaseRule, ...],
        governance: tuple[_ReleaseRule, ...],
        semantic_owner_paths: frozenset[str],
        package_roots: tuple[str, ...],
        asset_roots: tuple[str, ...],
    ) -> None:
        self.sensitive = sensitive
        self.unrelated = unrelated
        self.governance = governance
        self.semantic_owner_paths = semantic_owner_paths
        self.package_roots = package_roots
        self.asset_roots = asset_roots


_DENOMINATOR: _ReleaseDenominator | None = None
_DENOMINATOR_ERROR: ReleaseDenominatorError | None = None
_RULE_CONSTS = (
    "RELEASE_SENSITIVE_PATH_RULES_V1",
    "RELEASE_UNRELATED_PATH_RULES_V1",
    "RELEASE_UNRESOLVED_GOVERNANCE_RULES_V1",
)
_RUST_STRING = re.compile(r'"((?:\\.|[^"\\])*)"')


def _strip_rust_comments(text: str) -> str:
    out: list[str] = []
    index = 0
    length = len(text)
    while index < length:
        if text.startswith("//", index):
            newline = text.find("\n", index)
            if newline < 0:
                break
            out.append("\n")
            index = newline + 1
            continue
        if text.startswith("/*", index):
            end = text.find("*/", index + 2)
            if end < 0:
                raise ReleaseDenominatorError("unterminated rust block comment")
            out.append("\n" * text.count("\n", index, end))
            index = end + 2
            continue
        if text[index] == '"':
            out.append(text[index])
            index += 1
            while index < length:
                out.append(text[index])
                if text[index] == "\\" and index + 1 < length:
                    out.append(text[index + 1])
                    index += 2
                    continue
                if text[index] == '"':
                    index += 1
                    break
                index += 1
            else:
                raise ReleaseDenominatorError("unterminated rust string")
            continue
        out.append(text[index])
        index += 1
    return "".join(out)


def _balanced_end(text: str, open_at: int, opener: str, closer: str) -> int:
    if text[open_at] != opener:
        raise ReleaseDenominatorError(f"expected {opener}")
    depth = 0
    index = open_at
    while index < len(text):
        char = text[index]
        if char == '"':
            index += 1
            while index < len(text):
                if text[index] == "\\":
                    index += 2
                    continue
                if text[index] == '"':
                    index += 1
                    break
                index += 1
            else:
                raise ReleaseDenominatorError("unterminated rust string")
            continue
        if char == opener:
            depth += 1
        elif char == closer:
            depth -= 1
            if depth == 0:
                return index
        index += 1
    raise ReleaseDenominatorError(f"unbalanced {opener}")


def _unescape_rust(value: str) -> str:
    out: list[str] = []
    index = 0
    while index < len(value):
        if value[index] != "\\":
            out.append(value[index])
            index += 1
            continue
        if index + 1 >= len(value):
            raise ReleaseDenominatorError("truncated rust string escape")
        escaped = value[index + 1]
        mapped = {"n": "\n", "r": "\r", "t": "\t", "\\": "\\", '"': '"', "0": "\0"}
        if escaped not in mapped:
            raise ReleaseDenominatorError(f"unsupported rust string escape \\{escaped}")
        out.append(mapped[escaped])
        index += 2
    return "".join(out)


def _const_array_body(source: str, name: str) -> str:
    marker = f"pub const {name}: &[ReleaseImpactPathRuleV1] = &["
    start = source.find(marker)
    if start < 0 or source.find(marker, start + len(marker)) >= 0:
        raise ReleaseDenominatorError(f"{name} is missing or repeated")
    open_at = start + len(marker) - 1
    end = _balanced_end(source, open_at, "[", "]")
    return source[open_at + 1 : end]


def _parse_rule(block: str) -> _ReleaseRule:
    name_match = re.search(r"\bname:\s*" + _RUST_STRING.pattern, block)
    strategy_at = block.find("strategy:")
    if name_match is None or strategy_at < 0:
        raise ReleaseDenominatorError("release-impact rule is missing name or strategy")
    name = _unescape_rust(name_match.group(1))
    if not name:
        raise ReleaseDenominatorError("release-impact rule name is empty")
    variant = re.match(
        r"\s*ReleaseImpactPathMatchV1::([A-Za-z0-9]+)",
        block[strategy_at + len("strategy:") :],
    )
    if variant is None:
        raise ReleaseDenominatorError(f"{name} strategy is not a ReleaseImpactPathMatchV1")
    kind = variant.group(1)
    rest = block[strategy_at + len("strategy:") + variant.end() :]
    if kind in {"Exact", "Prefix"}:
        literal = re.match(r'\s*\(\s*"((?:\\.|[^"\\])*)"\s*\)', rest)
        if literal is None:
            raise ReleaseDenominatorError(f"{name} {kind} literal drifted")
        value = _unescape_rust(literal.group(1))
        if kind == "Exact":
            return _ReleaseRule(name, "exact", exact=value)
        return _ReleaseRule(name, "prefix", prefix=value)
    if kind not in {"PrefixAndContains", "DirectoryFileContains"}:
        raise ReleaseDenominatorError(f"{name} uses unrecognized strategy {kind}")
    brace = re.match(r"\s*\{", rest)
    if brace is None:
        raise ReleaseDenominatorError(f"{name} {kind} body drifted")
    open_at = brace.end() - 1
    body = rest[open_at + 1 : _balanced_end(rest, open_at, "{", "}")]
    fields = {
        key: _unescape_rust(value)
        for key, value in re.findall(r"(\w+)\s*:\s*" + _RUST_STRING.pattern, body)
    }
    expected = {"prefix", "needle"} if kind == "PrefixAndContains" else {"directory", "needle"}
    if set(fields) != expected:
        raise ReleaseDenominatorError(f"{name} {kind} fields drifted: {sorted(fields)}")
    if kind == "PrefixAndContains":
        return _ReleaseRule(
            name,
            "prefix_and_contains",
            prefix=fields["prefix"],
            needle=fields["needle"],
        )
    return _ReleaseRule(
        name,
        "directory_file_contains",
        directory=fields["directory"],
        needle=fields["needle"],
    )


def _parse_rules(body: str, const_name: str) -> tuple[_ReleaseRule, ...]:
    rules: list[_ReleaseRule] = []
    cursor = 0
    while True:
        at = body.find("ReleaseImpactPathRuleV1", cursor)
        if at < 0:
            break
        brace = re.match(r"\s*\{", body[at + len("ReleaseImpactPathRuleV1") :])
        if brace is None:
            raise ReleaseDenominatorError(f"{const_name} rule opener drifted")
        open_at = at + len("ReleaseImpactPathRuleV1") + brace.end() - 1
        end = _balanced_end(body, open_at, "{", "}")
        rules.append(_parse_rule(body[open_at + 1 : end]))
        cursor = end + 1
    declared = len(re.findall(r"ReleaseImpactPathRuleV1\s*\{", body))
    if not rules or declared != len(rules):
        raise ReleaseDenominatorError(f"{const_name} parsed {len(rules)} of {declared} rules")
    return tuple(rules)


def _load_release_denominator(root: Path) -> _ReleaseDenominator:
    rules_path = root / "crates" / "allow-report" / "src" / "artifacts" / "release_impact_v1.rs"
    try:
        source = _strip_rust_comments(rules_path.read_text(encoding="utf-8"))
    except OSError as error:
        raise ReleaseDenominatorError(f"release-impact rules are unreadable: {error}") from error
    found = re.findall(
        r"pub const (RELEASE_[A-Z0-9_]+): &\[ReleaseImpactPathRuleV1\]",
        source,
    )
    if found != list(_RULE_CONSTS):
        raise ReleaseDenominatorError(f"release-impact path-rule consts drifted: {found}")
    sensitive = _parse_rules(_const_array_body(source, _RULE_CONSTS[0]), _RULE_CONSTS[0])
    unrelated = _parse_rules(_const_array_body(source, _RULE_CONSTS[1]), _RULE_CONSTS[1])
    governance = _parse_rules(_const_array_body(source, _RULE_CONSTS[2]), _RULE_CONSTS[2])
    identity_path = root / "policy" / "release-identity-consumers.toml"
    topology_path = root / "policy" / "product-package-topology-v2.toml"
    try:
        with identity_path.open("rb") as handle:
            identity = tomllib.load(handle)
        with topology_path.open("rb") as handle:
            topology = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise ReleaseDenominatorError(f"release-impact policy is unreadable: {error}") from error
    if identity.get("schema") != "cargo-allow.release-identity-consumers.v1":
        raise ReleaseDenominatorError("release-identity consumers schema drifted")
    consumers = identity.get("consumers", [])
    if not isinstance(consumers, list):
        raise ReleaseDenominatorError("release-identity consumers are not a list")
    semantic: set[str] = set()
    for row in consumers:
        if not isinstance(row, dict) or not isinstance(row.get("path"), str) or row["path"] == "":
            raise ReleaseDenominatorError("release-identity consumer path drifted")
        semantic.add(row["path"])
    if (
        topology.get("schema_version") != "2.0"
        or topology.get("authority_generation") != 2
        or not isinstance(topology.get("package"), list)
    ):
        raise ReleaseDenominatorError("package topology generation drifted")
    package_roots: set[str] = set()
    asset_roots: set[str] = set()
    for row in topology["package"]:
        if not isinstance(row, dict) or not isinstance(row.get("publish"), bool):
            raise ReleaseDenominatorError("package topology publish flag drifted")
        if not row["publish"]:
            continue
        name = row.get("cargo_package_name")
        if not isinstance(name, str) or name == "" or "/" in name or "\\" in name or name in {".", ".."}:
            raise ReleaseDenominatorError("published package name drifted")
        package_roots.add(f"crates/{name}/")
        assets = row.get("asset_roots", [])
        if not isinstance(assets, list):
            raise ReleaseDenominatorError("package asset_roots drifted")
        for asset_root in assets:
            if not isinstance(asset_root, str) or asset_root == "":
                raise ReleaseDenominatorError("package asset root drifted")
            package_roots_prefix = asset_root.rstrip("/")
            asset_roots.add(f"{package_roots_prefix}/")
    return _ReleaseDenominator(
        sensitive,
        unrelated,
        governance,
        frozenset(semantic),
        tuple(sorted(package_roots)),
        tuple(sorted(asset_roots)),
    )


def release_denominator() -> _ReleaseDenominator:
    """Return the checked release-impact denominator from this checkout."""
    global _DENOMINATOR, _DENOMINATOR_ERROR
    if _DENOMINATOR is not None:
        return _DENOMINATOR
    if _DENOMINATOR_ERROR is not None:
        raise _DENOMINATOR_ERROR
    try:
        _DENOMINATOR = _load_release_denominator(repo_root())
    except ReleaseDenominatorError as error:
        _DENOMINATOR_ERROR = error
        raise
    return _DENOMINATOR


def release_path_decision(path: str) -> str:
    """Return release_sensitive, unrelated, or unknown for one path.

    Order matches ``decide_path`` in release_impact_v1.rs. Rehearsal is
    required unless the result is unrelated.
    """
    denominator = release_denominator()
    for rule in denominator.sensitive:
        if rule.matches(path):
            return "release_sensitive"
    if path in denominator.semantic_owner_paths:
        return "release_sensitive"
    for root in denominator.package_roots:
        if path.startswith(root):
            return "release_sensitive"
    for root in denominator.asset_roots:
        if path.startswith(root):
            return "release_sensitive"
    for rule in denominator.governance:
        if rule.matches(path):
            return "unknown"
    for rule in denominator.unrelated:
        if rule.matches(path):
            return "unrelated"
    return "unknown"


def release_lane_decision(
    class_name: str,
    narrow: bool,
    effective_paths: object,
    successor_paths: object,
) -> str:
    """Return not_applicable only for an unrelated docs_only narrow plan."""
    if class_name != "docs_only" or not narrow:
        return "execute"
    paths: list[str] = []
    for group in (effective_paths, successor_paths):
        if not isinstance(group, list):
            return "execute"
        for path in group:
            if not isinstance(path, str) or path == "":
                return "execute"
            paths.append(path)
    if not paths:
        return "execute"
    try:
        decisions = [release_path_decision(path) for path in paths]
    except ReleaseDenominatorError:
        return "execute"
    if all(decision == "unrelated" for decision in decisions):
        return "not_applicable"
    return "execute"


def release_lanes_output(plan: dict[str, object]) -> str:
    lanes = plan.get("lanes")
    if not isinstance(lanes, list):
        return "execute"
    decisions: dict[object, object] = {}
    for row in lanes:
        if isinstance(row, dict):
            decisions[row.get("id")] = row.get("decision")
    values = [decisions.get(job) for job in RELEASE_LANE_JOBS]
    if values and all(value == "not_applicable" for value in values):
        return "not_applicable"
    return "execute"


def lane_rows(
    event: str,
    class_name: str,
    narrow: bool,
    release_lanes: str = "execute",
) -> list[dict[str, str]]:
    rows: list[dict[str, str]] = []
    ordered = [
        ALWAYS_CI[0],
        ALWAYS_CI[1],
        *RECORD_ONLY,
        *ALWAYS_CI[2:],
    ]
    for job, reason in ordered:
        # Event boundaries precede path routing. Unknown events stay wide.
        if (
            (job == "queue-qualification" and event in {"pull_request", "push", "workflow_dispatch"})
            or (job == "frozen-subject-lock" and event in {"push", "workflow_dispatch"})
            or (job == "review-readiness" and event == "workflow_dispatch")
        ):
            rows.append(
                {
                    "id": job,
                    "decision": "not_applicable",
                    "reason": f"{job} does not run on {event}",
                }
            )
            continue
        if job in RELEASE_LANE_JOBS and release_lanes == "not_applicable":
            rows.append(
                {
                    "id": job,
                    "decision": "not_applicable",
                    "reason": RELEASE_LANES_NOT_APPLICABLE_REASON,
                }
            )
            continue
        if job == "package-smoke" and class_name in PACKAGE_SMOKE_SKIP_CLASSES:
            rows.append(
                {
                    "id": job,
                    "decision": "not_applicable",
                    "reason": f"{class_name} does not build package receipts",
                }
            )
            continue
        rows.append({"id": job, "decision": "execute", "reason": reason})
    for job in NARROW_WITH_PREGATE + NARROW_STANDALONE:
        if narrow:
            rows.append(
                {
                    "id": job,
                    "decision": "not_applicable",
                    "reason": f"narrow {class_name}",
                }
            )
        elif class_name == "test_only" and job in TEST_ONLY_SKIP:
            rows.append(
                {
                    "id": job,
                    "decision": "not_applicable",
                    "reason": "test_only product lane",
                }
            )
        else:
            rows.append(
                {
                    "id": job,
                    "decision": "execute",
                    "reason": f"wide {class_name}",
                }
            )
    return rows


def build_plan(
    event: str,
    class_name: str,
    narrow: bool,
    head: str,
    base: str,
    successor_before: str,
    successor_paths: list[str],
    effective_paths: list[str],
    proof_identity: dict[str, object] | None = None,
    predecessor_proof: dict[str, str] | None = None,
) -> dict[str, object]:
    plan: dict[str, object] = {
        "schema_id": SCHEMA_ID,
        "schema_version": 1,
        "event": event,
        "class": class_name,
        "narrow": narrow,
        "head": head,
        "base": base,
        "successor_before": successor_before,
        "successor_paths": successor_paths,
        "effective_paths": effective_paths,
        "lanes": lane_rows(
            event,
            class_name,
            narrow,
            release_lane_decision(class_name, narrow, effective_paths, successor_paths),
        ),
    }
    if narrow and proof_identity is not None:
        plan["proof_identity"] = proof_identity
    if predecessor_proof is not None:
        plan["predecessor_proof"] = predecessor_proof
    return plan


def paths_of(entries: list[tuple[str, str]] | None) -> list[str]:
    if not entries:
        return []
    return [path for _status, path in entries]


def source_paths_from(paths: object) -> list[str]:
    if not isinstance(paths, list) or not all(isinstance(path, str) for path in paths):
        return []
    return [path for path in paths if path_kind(path) != "ledger"]


def git(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", *args],
        check=False,
        capture_output=True,
        text=True,
    )


def commit_exists(sha: str) -> bool:
    if not SHA.fullmatch(sha):
        return False
    completed = git("cat-file", "-e", f"{sha}^{{commit}}")
    return completed.returncode == 0


def is_ancestor(before: str, head: str) -> bool:
    if not SHA.fullmatch(before) or not SHA.fullmatch(head):
        return False
    completed = git("merge-base", "--is-ancestor", before, head)
    return completed.returncode == 0


def diff_entries(left: str, right: str) -> list[tuple[str, str]] | None:
    completed = git("diff", "--name-status", "--no-renames", left, right)
    if completed.returncode != 0:
        return None
    return parse_name_status(completed.stdout)


def predecessor_state(before: str) -> str:
    value = before.strip().lower()
    if value == "" or (len(value) >= 40 and set(value) <= {"0"}):
        return "absent"
    if SHA.fullmatch(value):
        return "sha"
    return "malformed"


def proof_job_rules() -> dict[str, frozenset[str]]:
    """Required observations on a wide pull request predecessor.

    The publisher and its review check must both succeed. A neutral
    review or a skipped applicable job keeps the next run wide.
    The queue-only job cannot certify any part of the PR.
    """
    rules = {job: frozenset({"success"}) for job, _reason in ALWAYS_CI}
    # A PR cannot produce queue proof. Require the explicit event skip
    # and verify its scope in the plan before testing these conclusions.
    rules["queue-qualification"] = frozenset({"skipped"})
    for job in NARROW_WITH_PREGATE + NARROW_STANDALONE:
        rules[job] = frozenset({"success"})
    rules["review-readiness-publisher"] = frozenset({"success"})
    rules["review-readiness"] = frozenset({"success"})
    rules["frozen-subject-lock"] = frozenset({"success"})
    return rules


def rejection(reason: str) -> dict[str, object]:
    return {"admitted": False, "reason": reason, "evidence": None}


def terminal_reason(conclusion: object) -> str:
    text = str(conclusion or "").strip().lower()
    if text in {"cancelled", "canceled"}:
        return "cancelled"
    if text == "skipped":
        return "skipped"
    if text in {"pending", "queued", "in_progress", "waiting", "requested"}:
        return "pending"
    return "failed"


def aggregate(reasons: list[str]) -> str:
    for kind in ("pending", "cancelled", "skipped", "failed", "ambiguous", "absent", "malformed"):
        if kind in reasons:
            return kind
    return "failed" if reasons else "success"


def runs_for(runs: list[object], workflow: str, sha: str) -> list[dict[str, object]]:
    matched: list[dict[str, object]] = []
    for run in runs:
        if not isinstance(run, dict):
            continue
        if run.get("workflow") != workflow:
            continue
        if str(run.get("head_sha", "")).lower() != sha:
            continue
        matched.append(run)
    return matched


def classify_group(matched: list[dict[str, object]]) -> tuple[str, dict[str, object] | None]:
    if not matched:
        return "absent", None
    if any(run.get("status") != "completed" for run in matched):
        return "pending", None
    successes = [run for run in matched if run.get("conclusion") == "success"]
    if len(successes) > 1 or (len(successes) == 1 and len(matched) != 1):
        return "ambiguous", None
    if not successes:
        chosen = max(matched, key=lambda run: str(run.get("run_id", "")))
        return terminal_reason(chosen.get("conclusion")), None
    return "candidate", successes[0]


def job_problem(conclusion: object, allowed: frozenset[str]) -> str | None:
    if conclusion is None:
        return "absent"
    text = str(conclusion).strip().lower()
    if text in allowed:
        return None
    if text == "":
        return "absent"
    return terminal_reason(text)


def proof_conclusions(
    runs: list[object], sha: str, ci_run: dict[str, object]
) -> str:
    reasons: list[str] = []
    jobs = ci_run.get("jobs")
    if not isinstance(jobs, dict):
        return "malformed"
    review_kind, review = classify_group(runs_for(runs, REVIEW_WORKFLOW, sha))
    if review_kind != "candidate" or review is None:
        reasons.append(review_kind)
    elif review.get("event") != "pull_request":
        reasons.append("malformed")
    else:
        publisher = review.get("jobs") if isinstance(review.get("jobs"), dict) else {}
        problem = job_problem(publisher.get("review-readiness-publisher"), frozenset({"success"}))
        if problem:
            reasons.append(problem)
    frozen_kind, frozen = classify_group(runs_for(runs, FROZEN_WORKFLOW, sha))
    if frozen_kind != "candidate" or frozen is None:
        reasons.append(frozen_kind)
    elif frozen.get("event") != "pull_request":
        reasons.append("malformed")
    else:
        frozen_jobs = frozen.get("jobs") if isinstance(frozen.get("jobs"), dict) else {}
        problem = job_problem(frozen_jobs.get("frozen-subject-lock"), frozenset({"success"}))
        if problem:
            reasons.append(problem)
    check_kind, _ = classify_group(runs_for(runs, REVIEW_CHECK, sha))
    if check_kind != "candidate":
        reasons.append(check_kind)
    ci_rules = {
        name: allowed
        for name, allowed in proof_job_rules().items()
        if name not in {"review-readiness-publisher", "review-readiness", "frozen-subject-lock"}
    }
    for name, allowed in ci_rules.items():
        problem = job_problem(jobs.get(name), allowed)
        if problem:
            reasons.append(problem)
    return aggregate(reasons)


def complete_pr_plan(plan: dict[str, object]) -> bool:
    """Match each wide PR decision once, including the queue-only exclusion."""
    if plan.get("class") not in ("source_bearing", "shared_impact", "unproven_predecessor"):
        return False
    lanes = plan.get("lanes")
    if not isinstance(lanes, list):
        return False
    expected = {
        row["id"]: row["decision"]
        for row in lane_rows("pull_request", "source_bearing", False)
    }
    for row in lanes:
        if not isinstance(row, dict):
            return False
        name = row.get("id")
        if not isinstance(name, str) or name not in expected:
            return False
        if row.get("decision") != expected.pop(name):
            return False
    return not expected


def reduce_observation(observation: object) -> dict[str, object]:
    """Admit one wide predecessor run, or reject. No network and no git."""
    if not isinstance(observation, dict):
        return rejection("malformed")
    if observation.get("schema_id") != OBSERVATION_SCHEMA_ID:
        return rejection("malformed")
    before = str(observation.get("before", "")).lower()
    base = str(observation.get("base", "")).lower()
    source_paths = observation.get("source_paths")
    runs = observation.get("runs")
    if not isinstance(runs, list) or not all(isinstance(run, dict) for run in runs):
        return rejection("malformed")
    if not isinstance(source_paths, list) or not all(isinstance(path, str) for path in source_paths):
        return rejection("malformed")
    if not source_paths:
        return rejection("wrong_source")
    if not SHA.fullmatch(before) or not SHA.fullmatch(base):
        return rejection("malformed")

    sha = before
    seen: set[str] = set()
    for _hop in range(MAX_FOLLOW):
        if sha in seen:
            return rejection("ambiguous")
        seen.add(sha)
        kind, run = classify_group(runs_for(runs, CI_WORKFLOW, sha))
        if kind != "candidate" or run is None:
            return rejection(kind)
        plan = run.get("plan")
        if not isinstance(plan, dict):
            return rejection("absent")
        if (
            run.get("event") != "pull_request"
            or plan.get("event") != "pull_request"
            or plan.get("schema_id") != SCHEMA_ID
            or type(plan.get("schema_version")) is not int
            or plan["schema_version"] != 1
        ):
            return rejection("malformed")
        if str(plan.get("head", "")).lower() != sha:
            return rejection("stale")
        if str(plan.get("base", "")).lower() != base:
            return rejection("base_moved")
        if source_paths_from(plan.get("effective_paths")) != source_paths:
            return rejection("wrong_source")
        if plan.get("narrow") is True:
            if plan.get("class") != "review_ledger_only":
                return rejection("malformed")
            identity = plan.get("proof_identity")
            if not isinstance(identity, dict):
                return rejection("absent")
            if identity.get("schema_id") != PROOF_SCHEMA_ID:
                return rejection("malformed")
            if identity.get("status") != "success":
                return rejection(terminal_reason(identity.get("status")))
            predecessor = str(identity.get("predecessor", "")).lower()
            previous = str(plan.get("successor_before", "")).lower()
            if predecessor_state(predecessor) != "sha" or predecessor != previous:
                return rejection("stale")
            if str(identity.get("base", "")).lower() != base:
                return rejection("base_moved")
            if identity.get("source_paths") != source_paths:
                return rejection("wrong_source")
            proven = str(identity.get("proven_head", "")).lower()
            if not SHA.fullmatch(proven):
                return rejection("malformed")
            sha = proven
            continue
        if plan.get("narrow") is not False:
            return rejection("malformed")
        if not complete_pr_plan(plan):
            return rejection("malformed")
        job_reason = proof_conclusions(runs, sha, run)
        if job_reason != "success":
            return rejection(job_reason)
        return {
            "admitted": True,
            "reason": "success",
            "evidence": {
                "schema_id": PROOF_SCHEMA_ID,
                "predecessor": before,
                "proven_head": sha,
                "base": base,
                "source_paths": list(source_paths),
                "status": "success",
                "run_id": str(run.get("run_id", "")),
                "run_url": str(run.get("run_url", "")),
            },
        }
    return rejection("ambiguous")


def admit_recorded_proof(
    evidence: object,
    *,
    before: str,
    base: str,
    source_paths: list[str],
    delta_entries: list[tuple[str, str]] | None,
) -> tuple[dict[str, object] | None, str]:
    """Accept recorded proof only when identity and ledger movement match."""
    if not isinstance(evidence, dict) or evidence.get("schema_id") != PROOF_SCHEMA_ID:
        return None, "malformed"
    if evidence.get("status") != "success":
        mapped = terminal_reason(evidence.get("status"))
        if str(evidence.get("status") or "").strip().lower() in {
            "absent",
            "pending",
            "ambiguous",
            "stale",
            "wrong_source",
            "base_moved",
            "malformed",
            "skipped",
            "cancelled",
            "canceled",
            "failed",
            "failure",
        }:
            text = str(evidence.get("status")).strip().lower()
            aliases = {"failure": "failed", "canceled": "cancelled"}
            return None, aliases.get(text, text if text != "failure" else "failed")
        return None, mapped
    predecessor = str(evidence.get("predecessor", "")).lower()
    proven = str(evidence.get("proven_head", "")).lower()
    evidence_base = str(evidence.get("base", "")).lower()
    if not SHA.fullmatch(before) or predecessor != before:
        return None, "stale"
    if not SHA.fullmatch(base) or evidence_base != base:
        return None, "base_moved"
    if not SHA.fullmatch(proven):
        return None, "malformed"
    if evidence.get("source_paths") != source_paths or not source_paths:
        return None, "wrong_source"
    if not isinstance(delta_entries, list):
        return None, "absent"
    if classify_entries(delta_entries) != "review_ledger_only":
        return None, "wrong_source"
    return (
        {
            "schema_id": PROOF_SCHEMA_ID,
            "predecessor": predecessor,
            "proven_head": proven,
            "base": evidence_base,
            "source_paths": list(source_paths),
            "status": "success",
            "run_id": str(evidence.get("run_id", "")),
            "run_url": str(evidence.get("run_url", "")),
        },
        "success",
    )


def movement_entries(proven: str, head: str) -> list[tuple[str, str]] | None:
    if not SHA.fullmatch(proven) or not SHA.fullmatch(head):
        return None
    if proven != head and not is_ancestor(proven, head):
        return None
    if proven == head:
        return []
    return diff_entries(proven, head)


def read_evidence_file(path: str) -> dict[str, object] | None:
    try:
        payload = json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, UnicodeError, json.JSONDecodeError):
        return None
    return payload if isinstance(payload, dict) else None


class _LookupStop(Exception):
    def __init__(self, reason: str) -> None:
        super().__init__(reason)
        self.reason = reason


class _StripAuthRedirect(urllib.request.HTTPRedirectHandler):
    """Drop Authorization before a redirect leaves the API host."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):  # noqa: ANN001
        redirected = super().redirect_request(req, fp, code, msg, headers, newurl)
        if redirected is not None:
            redirected.remove_header("Authorization")
        return redirected


def api_request_url(path: str, query: dict[str, str] | None) -> str:
    base = os.environ.get("GITHUB_API_URL", "https://api.github.com").strip().rstrip("/")
    parsed = urllib.parse.urlparse(base)
    if parsed.scheme != "https" or not parsed.netloc or parsed.username or parsed.password:
        raise _LookupStop("absent")
    if not path.startswith("/") or path.startswith("//"):
        raise _LookupStop("malformed")
    url = f"{parsed.scheme}://{parsed.netloc}{path}"
    if query:
        url = f"{url}?{urllib.parse.urlencode(query)}"
    return url


def github_bytes(path: str, query: dict[str, str] | None) -> bytes:
    token = os.environ.get("GITHUB_TOKEN", "").strip()
    if not token:
        raise _LookupStop("absent")
    request = urllib.request.Request(
        api_request_url(path, query),
        headers={
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {token}",
            "User-Agent": "cargo-allow-ci-proof-route",
            "X-GitHub-Api-Version": API_VERSION,
        },
        method="GET",
    )
    opener = urllib.request.build_opener(_StripAuthRedirect)
    try:
        with opener.open(request, timeout=15) as response:
            data = response.read(MAX_BODY + 1)
    except urllib.error.HTTPError as error:
        raise _LookupStop("absent") from error
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        raise _LookupStop("absent") from error
    if len(data) > MAX_BODY:
        raise _LookupStop("malformed")
    return data


def github_json(path: str, query: dict[str, str] | None) -> dict[str, object]:
    try:
        payload = json.loads(github_bytes(path, query))
    except json.JSONDecodeError as error:
        raise _LookupStop("malformed") from error
    if not isinstance(payload, dict):
        raise _LookupStop("malformed")
    return payload


def paged_items(path: str, query: dict[str, str], key: str) -> list[object]:
    items: list[object] = []
    for page in range(1, 4):
        payload = github_json(path, {**query, "per_page": "100", "page": str(page)})
        batch = payload.get(key)
        if not isinstance(batch, list):
            raise _LookupStop("malformed")
        items.extend(batch)
        if len(batch) < 100:
            return items
    raise _LookupStop("ambiguous")


def display_job_key(name: str, keys: frozenset[str]) -> str | None:
    """Map one Actions job ``name`` onto an expected workflow job key.

    The jobs API reports the display name. A plain job uses its key. A
    matrix cell is ``<key> (<matrix values>)``. An exact key wins. Otherwise
    the longest key that is a ``"<key> ("`` prefix of a closed display name
    wins, so ``release-rehearsal`` does not absorb
    ``release-rehearsal-required``. Two equal-length matches are ambiguous.
    A name that matches nothing is not a proof row.
    """
    if name in keys:
        return name
    matches = [
        key
        for key in keys
        if name.startswith(key + " (") and name.endswith(")") and len(name) > len(key) + 3
    ]
    if not matches:
        return None
    longest = max(len(key) for key in matches)
    best = [key for key in matches if len(key) == longest]
    if len(best) != 1:
        raise _LookupStop("ambiguous")
    return best[0]


def _cell_kind(conclusion: str) -> str:
    text = conclusion.strip().lower()
    if text == "success":
        return "success"
    if text in {"cancelled", "canceled"}:
        return "cancelled"
    if text == "skipped":
        return "skipped"
    if text in {"pending", "queued", "in_progress", "waiting", "requested"}:
        return "pending"
    return "failure"


def combine_cell_conclusions(values: list[str]) -> str:
    """One job key succeeds only when every associated row succeeded."""
    kinds = [_cell_kind(value) for value in values]
    for kind in ("pending", "cancelled", "skipped", "failure"):
        if kind in kinds:
            return kind
    return "success" if kinds else "failure"


# Expected Actions display names for the current CI matrices. Partial or
# renamed matrices cannot establish complete predecessor proof.
PROOF_MATRIX = {
    "test-core-platforms": (
        "ubuntu-latest, x86_64-unknown-linux-gnu",
        "windows-latest, x86_64-pc-windows-msvc",
        "macos-26, aarch64-apple-darwin",
        "macos-15-intel, x86_64-apple-darwin",
    ),
    "compat-delegation": ("ubuntu-latest", "windows-latest"),
    "test-proof-experimental": ("ubuntu-latest", "windows-latest"),
}


def conclusions_from_job_rows(rows: list[object], keys: frozenset[str]) -> dict[str, str]:
    """Index Actions job rows by expected key.

    Duplicate display names are ambiguous. Missing, extra or renamed
    cells omit the key so the caller rejects it as incomplete. Only a
    complete set of successful rows yields success. Rows whose names
    match no expected key are ignored.
    """
    grouped: dict[str, list[str]] = {}
    seen: set[str] = set()
    for job in rows:
        if not isinstance(job, dict):
            raise _LookupStop("malformed")
        name = job.get("name")
        if not isinstance(name, str) or not name:
            raise _LookupStop("malformed")
        if name in seen:
            raise _LookupStop("ambiguous")
        seen.add(name)
        key = display_job_key(name, keys)
        if key is None:
            continue
        if str(job.get("status") or "") != "completed":
            conclusion = "pending"
        else:
            conclusion = str(job.get("conclusion") or "")
        grouped.setdefault(key, []).append(conclusion)
    conclusions = {}
    for key, values in grouped.items():
        cells = PROOF_MATRIX.get(key)
        expected = {f"{key} ({cell})" for cell in cells} if cells else {key}
        if expected <= seen and len(values) == len(expected):
            conclusions[key] = combine_cell_conclusions(values)
    return conclusions


def positive_int(value: object) -> int:
    if type(value) is not int or value < 1:
        raise _LookupStop("malformed")
    return value


def list_job_conclusions(
    repo: str, run_id: int, attempt: int, sha: str
) -> dict[str, str]:
    rows = paged_items(f"/repos/{repo}/actions/runs/{run_id}/jobs", {}, "jobs")
    # A partial rerun can mix jobs from different attempts. The names
    # alone cannot establish that one attempt supplied the whole matrix.
    for row in rows:
        if (
            not isinstance(row, dict)
            or positive_int(row.get("run_id")) != run_id
            or positive_int(row.get("run_attempt")) != attempt
            or row.get("head_sha") != sha
        ):
            raise _LookupStop("malformed")
    return conclusions_from_job_rows(rows, frozenset(proof_job_rules()))


def download_plan(repo: str, run_id: int, sha: str) -> dict[str, object] | None:
    rows = paged_items(f"/repos/{repo}/actions/runs/{run_id}/artifacts", {}, "artifacts")
    matches = [
        item
        for item in rows
        if isinstance(item, dict)
        and item.get("name") == "ci-proof-plan"
        and item.get("expired") is False
    ]
    if len(matches) != 1:
        return None
    artifact = matches[0]
    owner = artifact.get("workflow_run")
    if (
        not isinstance(owner, dict)
        or type(owner.get("id")) is not int
        or owner["id"] != run_id
        or owner.get("head_sha") != sha
    ):
        return None
    artifact_id = positive_int(artifact.get("id"))
    blob = github_bytes(f"/repos/{repo}/actions/artifacts/{artifact_id}/zip", None)
    if artifact.get("digest") != "sha256:" + hashlib.sha256(blob).hexdigest():
        return None
    try:
        with zipfile.ZipFile(io.BytesIO(blob)) as archive:
            if archive.namelist() != ["proof-plan.json"]:
                return None
            info = archive.getinfo("proof-plan.json")
            if info.file_size > MAX_BODY:
                return None
            plan = json.loads(archive.read(info))
    except (zipfile.BadZipFile, json.JSONDecodeError, KeyError, OSError):
        return None
    return plan if isinstance(plan, dict) else None


def summarize_action_run(repo: str, run: dict[str, object]) -> dict[str, object]:
    path = str(run.get("path") or "")
    status = str(run.get("status") or "")
    conclusion = run.get("conclusion")
    record: dict[str, object] = {
        "workflow": path,
        "event": run.get("event"),
        "head_sha": str(run.get("head_sha", "")).lower(),
        "status": status,
        "conclusion": conclusion if isinstance(conclusion, str) else "",
        "run_id": str(run.get("id", "")),
        "run_url": str(run.get("html_url", "")),
        "jobs": {},
        "plan": None,
    }
    if status != "completed" or conclusion != "success":
        return record
    if path not in {CI_WORKFLOW, REVIEW_WORKFLOW, FROZEN_WORKFLOW}:
        return record
    run_id = positive_int(run.get("id"))
    attempt = positive_int(run.get("run_attempt"))
    sha = str(record["head_sha"])
    record["jobs"] = list_job_conclusions(repo, run_id, attempt, sha)
    if path == CI_WORKFLOW:
        record["plan"] = download_plan(repo, run_id, sha)
    return record


def lookup_predecessor(
    before: str, base: str, source_paths: list[str], head: str
) -> tuple[dict[str, object] | None, str]:
    """Read predecessor proof from GitHub. Any failure stays unproven."""
    try:
        return _lookup_predecessor(before, base, source_paths, head)
    except _LookupStop as stop:
        print("ci-proof-route: predecessor lookup was not admissible", file=sys.stderr)
        return None, stop.reason
    except Exception:  # noqa: BLE001 - a lookup crash must not skip lanes
        print("ci-proof-route: predecessor lookup was not admissible", file=sys.stderr)
        return None, "absent"


def _lookup_predecessor(
    before: str, base: str, source_paths: list[str], head: str
) -> tuple[dict[str, object] | None, str]:
    repo = os.environ.get("GITHUB_REPOSITORY", "").strip()
    if repo.count("/") != 1 or repo.startswith("/") or ".." in repo.split("/"):
        raise _LookupStop("absent")
    if not SHA.fullmatch(before):
        raise _LookupStop("absent")
    collected: list[object] = []
    queue = [before]
    seen: set[str] = set()
    while queue:
        sha = queue.pop(0)
        if sha in seen:
            continue
        if len(seen) >= MAX_FOLLOW:
            raise _LookupStop("ambiguous")
        seen.add(sha)
        action_runs = paged_items(
            f"/repos/{repo}/actions/runs",
            {"head_sha": sha},
            "workflow_runs",
        )
        checks = paged_items(
            f"/repos/{repo}/commits/{sha}/check-runs",
            {"check_name": "review-readiness", "filter": "all"},
            "check_runs",
        )
        for check in checks:
            if not isinstance(check, dict) or check.get("name") != "review-readiness":
                continue
            if str(check.get("head_sha") or "").lower() != sha:
                continue
            app = check.get("app")
            if not isinstance(app, dict) or app.get("slug") != "github-actions":
                raise _LookupStop("malformed")
            collected.append(
                {
                    "workflow": REVIEW_CHECK,
                    "head_sha": sha,
                    "status": str(check.get("status") or ""),
                    "conclusion": str(check.get("conclusion") or ""),
                    "run_id": str(positive_int(check.get("id"))),
                    "run_url": str(check.get("html_url") or ""),
                }
            )
        for run in action_runs:
            if not isinstance(run, dict) or run.get("path") not in {
                CI_WORKFLOW,
                REVIEW_WORKFLOW,
                FROZEN_WORKFLOW,
            }:
                continue
            record = summarize_action_run(repo, run)
            collected.append(record)
            plan = record.get("plan")
            if not isinstance(plan, dict):
                continue
            identity = plan.get("proof_identity")
            if not isinstance(identity, dict):
                continue
            nxt = str(identity.get("proven_head", "")).lower()
            if SHA.fullmatch(nxt) and nxt not in seen:
                queue.append(nxt)
    reduced = reduce_observation(
        {
            "schema_id": OBSERVATION_SCHEMA_ID,
            "before": before,
            "base": base,
            "head": head,
            "source_paths": source_paths,
            "runs": collected,
        }
    )
    evidence = reduced.get("evidence")
    if not reduced.get("admitted") or not isinstance(evidence, dict):
        return None, str(reduced.get("reason") or "absent")
    return evidence, "success"


def ledger_gate(
    *,
    before: str,
    base: str,
    head: str,
    source_paths: list[str],
    successor_class: str | None,
    effective_class: str,
    evidence_path: str | None,
    delta_entries: list[tuple[str, str]] | None,
    allow_lookup: bool,
) -> tuple[bool, dict[str, object] | None, dict[str, str] | None]:
    if successor_class != "review_ledger_only" or effective_class not in {
        "source_bearing",
        "shared_impact",
    }:
        return False, None, None
    if not source_paths:
        return False, None, {"status": "rejected", "reason": "wrong_source"}
    preliminary: dict[str, object] | None = None
    reason = "absent"
    if evidence_path:
        preliminary = read_evidence_file(evidence_path)
        if preliminary is None:
            reason = "malformed"
    elif allow_lookup and os.environ.get("PROOF_LOOKUP_PREDECESSOR") == "1":
        preliminary, reason = lookup_predecessor(before, base, source_paths, head)
        if preliminary is not None and delta_entries is None:
            proven = str(preliminary.get("proven_head", "")).lower()
            delta_entries = movement_entries(proven, head)
    elif evidence_path is None and delta_entries is None and not allow_lookup:
        reason = "absent"
    if evidence_path and preliminary is not None and delta_entries is None and allow_lookup:
        proven = str(preliminary.get("proven_head", "")).lower()
        delta_entries = movement_entries(proven, head)
    if preliminary is None:
        return False, None, {"status": "rejected", "reason": reason}
    admitted, admit_reason = admit_recorded_proof(
        preliminary,
        before=before,
        base=base,
        source_paths=source_paths,
        delta_entries=delta_entries,
    )
    if admitted is None:
        return False, None, {"status": "rejected", "reason": admit_reason}
    return True, admitted, {"status": "admitted", "reason": "success"}


def plan_from_git() -> dict[str, object]:
    event = os.environ.get("PROOF_EVENT", os.environ.get("GITHUB_EVENT_NAME", "")).strip()
    head_completed = git("rev-parse", "HEAD")
    head = head_completed.stdout.strip() if head_completed.returncode == 0 else ""
    if event != "pull_request":
        return build_plan(event, "full_boundary", False, head, "", "", [], [])

    before_raw = os.environ.get("PROOF_BEFORE", "")
    before_state = predecessor_state(before_raw)
    before = before_raw.strip().lower()
    base_env = os.environ.get("PROOF_BASE_SHA", "").strip().lower()
    parents_completed = git("rev-list", "--parents", "-n", "1", "HEAD")
    if parents_completed.returncode != 0:
        return build_plan(event, "unknown", False, head, "", "", [], [])
    parents = parents_completed.stdout.strip().split()
    if not parents or any(not SHA.fullmatch(part) for part in parents):
        return build_plan(event, "unknown", False, head, "", "", [], [])
    if len(parents) >= 3:
        pr_head = parents[2]
        fallback_base = parents[1]
    else:
        pr_head = parents[0]
        fallback_base = ""
    if base_env and commit_exists(base_env):
        if fallback_base and base_env != fallback_base:
            return build_plan(event, "unknown", False, pr_head, base_env, "", [], [])
        base = base_env
    elif fallback_base and commit_exists(fallback_base):
        base = fallback_base
    else:
        return build_plan(event, "unknown", False, pr_head, "", "", [], [])

    successor_entries: list[tuple[str, str]] | None
    if before_state == "absent":
        successor_class = None
        successor_entries = None
        successor_before = ""
    elif before_state == "malformed" or not is_ancestor(before, pr_head):
        successor_class = "unknown"
        successor_entries = None
        successor_before = before if before_state == "sha" else ""
    else:
        successor_entries = diff_entries(before, pr_head)
        successor_class = classify_entries(successor_entries)
        successor_before = before

    merge_base = git("merge-base", base, pr_head)
    if merge_base.returncode != 0 or not SHA.fullmatch(merge_base.stdout.strip()):
        effective_entries = None
        effective_class = "unknown"
    else:
        effective_entries = diff_entries(merge_base.stdout.strip(), pr_head)
        effective_class = classify_entries(effective_entries)
    effective_paths = paths_of(effective_entries)
    admitted, identity, predecessor_proof = ledger_gate(
        before=successor_before,
        base=base,
        head=pr_head,
        source_paths=source_paths_from(effective_paths),
        successor_class=successor_class,
        effective_class=effective_class,
        evidence_path=os.environ.get("PROOF_PREDECESSOR_EVIDENCE"),
        delta_entries=None,
        allow_lookup=True,
    )
    class_name, narrow = decide(event, successor_class, effective_class, admitted)
    return build_plan(
        event,
        class_name,
        narrow,
        pr_head,
        base,
        successor_before,
        paths_of(successor_entries),
        effective_paths,
        identity,
        predecessor_proof,
    )


def flag(argv: list[str], name: str) -> str | None:
    if name not in argv:
        return None
    index = argv.index(name)
    if index + 1 >= len(argv):
        raise SystemExit(f"ci-proof-route: missing value for {name}")
    return argv[index + 1]


def class_from_file(path: str | None) -> tuple[str, list[str]]:
    if path is None:
        return "unknown", []
    text = Path(path).read_text(encoding="utf-8")
    parsed = parse_name_status(text)
    return classify_entries(parsed), paths_of(parsed)


def plan_from_fixture(argv: list[str]) -> dict[str, object]:
    event = flag(argv, "--event") or ""
    before = (flag(argv, "--before") or "").strip().lower()
    base = (flag(argv, "--base") or "").strip().lower()
    if event != "pull_request":
        return build_plan(event, "full_boundary", False, "fixture", base, before, [], [])
    if "--no-successor" in argv:
        successor_class: str | None = None
        successor_paths: list[str] = []
    else:
        successor_class, successor_paths = class_from_file(flag(argv, "--successor-file"))
    effective_class, effective_paths = class_from_file(flag(argv, "--effective-file"))
    delta_path = flag(argv, "--delta-file")
    if delta_path is None:
        delta_entries = None
    else:
        try:
            delta_entries = parse_name_status(Path(delta_path).read_text(encoding="utf-8"))
        except OSError:
            delta_entries = None
    admitted, identity, predecessor_proof = ledger_gate(
        before=before,
        base=base,
        head="fixture",
        source_paths=source_paths_from(effective_paths),
        successor_class=successor_class,
        effective_class=effective_class,
        evidence_path=flag(argv, "--predecessor-file"),
        delta_entries=delta_entries,
        allow_lookup=False,
    )
    class_name, narrow = decide(event, successor_class, effective_class, admitted)
    return build_plan(
        event,
        class_name,
        narrow,
        "fixture",
        base,
        before,
        successor_paths,
        effective_paths,
        identity,
        predecessor_proof,
    )


def emit(plan: dict[str, object]) -> None:
    text = json.dumps(plan, indent=2) + "\n"
    destination = os.environ.get("PROOF_PLAN_OUT", "proof-plan.json")
    Path(destination).write_text(text, encoding="utf-8", newline="\n")
    output = os.environ.get("GITHUB_OUTPUT")
    if output:
        narrow = "true" if plan["narrow"] else "false"
        with open(output, "a", encoding="utf-8", newline="\n") as handle:
            handle.write(f"narrow={narrow}\n")
            handle.write(f"class={plan['class']}\n")
            handle.write(f"release_lanes={release_lanes_output(plan)}\n")


def main(argv: list[str]) -> int:
    if "--print-contract" in argv:
        json.dump(contract(), sys.stdout)
        sys.stdout.write("\n")
        return 0
    if "--reduce-observation" in argv:
        path = flag(argv, "--reduce-observation") or ""
        try:
            payload = json.loads(Path(path).read_text(encoding="utf-8"))
            result = reduce_observation(payload)
        except (OSError, UnicodeError, json.JSONDecodeError):
            result = rejection("malformed")
        json.dump(result, sys.stdout)
        sys.stdout.write("\n")
        return 0
    try:
        plan = plan_from_fixture(argv) if "--fixture" in argv else plan_from_git()
    except Exception as error:  # noqa: BLE001 - fail wide, do not skip heavy lanes
        print(f"ci-proof-route: {error}", file=sys.stderr)
        event = os.environ.get("PROOF_EVENT", os.environ.get("GITHUB_EVENT_NAME", "")).strip()
        emit(build_plan(event, "unknown", False, "", "", "", [], []))
        return 1
    emit(plan)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
