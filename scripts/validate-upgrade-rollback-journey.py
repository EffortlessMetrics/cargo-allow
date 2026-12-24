#!/usr/bin/env python3
"""Validate the stateful exact installed upgrade/rollback receipt (#2485/#3853).

Uses only the Python standard library so hosted package-smoke lanes do not gain
an external validation dependency. Enforces the receipt JSON Schema plus exact
binary identity, typed per-surface compatibility dispositions, previewed write
and migration invariants, and owned-state rollback controls.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from pathlib import Path
from typing import Any


EXPECTED_FROM_VERSION = "cargo-allow 0.1.11"
EXPECTED_CANDIDATE_VERSION = "cargo-allow 0.2.0"

REQUIRED_FIXTURE_IDS = {
    "clean_strict",
    "stateful_brownfield_lifecycle",
}

# Reviewed lifecycle shape of the committed stateful fixture and journey.
# These are tied to the committed fixture digest verified below; changing the
# fixture requires updating them together with its digest.
EXPECTED_STATEFUL_LOCATION_DRIFT_IDS = ["allow-0003"]
EXPECTED_STATEFUL_STALE_IDS = ["allow-0004"]
EXPECTED_MUTATION_MODIFIED_FILES = ["policy/allow.toml"]
EXPECTED_CREATED_OWNED_FILES = [
    "target/cargo-allow/refresh-preview.json",
    "target/cargo-allow/refresh-write.json",
    "target/cargo-allow/prune-preview.json",
    "target/cargo-allow/prune-write.json",
    "target/cargo-allow/migrated-allow.toml",
    "target/cargo-allow/migrate-summary.json",
    "target/cargo-allow/stale-probe-plan.json",
]
# Candidate source-tree checks may persist their root-bound scan cache under
# the owned output root. Those two reviewed files are the only additional
# entries a real journey receipt can carry; anything else is unowned drift.
OPTIONAL_CREATED_OWNED_FILES = [
    "target/cargo-allow/cache/scan-cache.v2.bin",
    "target/cargo-allow/cache/scan-cache.v2.lock",
]

REQUIRED_SURFACE_DISPOSITIONS = {
    "policy/allow.toml",
    "doctor",
    "audit",
    "check",
    "list",
    "explain",
    "worklist",
    "diff",
    "refresh",
    "prune",
    "migrate",
    "why_add_from_plan_stale_input",
    "shallow_missing_base_diff",
}

REQUIRED_SURFACE_EVIDENCE = {
    "policy/allow.toml": {
        "old-0.1.11:check",
        "candidate-0.2.0:check",
        "rollback-0.1.11:check",
    },
    "doctor": {
        "old-0.1.11:doctor",
        "candidate-0.2.0:doctor",
        "rollback-0.1.11:doctor",
    },
    "audit": {
        "old-0.1.11:audit",
        "candidate-0.2.0:audit",
        "rollback-0.1.11:audit",
    },
    "check": {
        "old-0.1.11:check",
        "candidate-0.2.0:check",
        "candidate-0.2.0:post-mutation-check",
        "rollback-0.1.11:check",
    },
    "list": {
        "old-0.1.11:list",
        "candidate-0.2.0:list",
        "rollback-0.1.11:list",
    },
    "explain": {
        "old-0.1.11:explain",
        "candidate-0.2.0:explain",
        "rollback-0.1.11:explain",
    },
    "worklist": {
        "old-0.1.11:worklist",
        "candidate-0.2.0:worklist",
        "rollback-0.1.11:worklist",
    },
    "diff": {
        "old-0.1.11:diff",
        "candidate-0.2.0:diff",
        "rollback-0.1.11:diff",
    },
    "shallow_missing_base_diff": {"candidate-0.2.0:diff-missing-base"},
    "refresh": {"candidate-0.2.0:refresh-preview", "candidate-0.2.0:refresh-write"},
    "prune": {"candidate-0.2.0:prune-preview", "candidate-0.2.0:prune-write"},
    "migrate": {"candidate-0.2.0:migrate"},
    "why_add_from_plan_stale_input": {"candidate-0.2.0:why-plan-stale-reject"},
}

VALID_DISPOSITIONS = {
    "ReadUnchanged",
    "ReadWithCompatibleProjection",
    "ExplicitMigrationRequired",
    "TransactionInputRejectedAsStale",
    "UnsupportedGeneration",
    "RemovedWithGuidance",
}

REQUIRED_NEGATIVE_CONTROLS = {
    "old_binary_exact_version": "ExactVersion",
    "candidate_binary_exact_version": "ExactVersion",
    "checkout_binary_not_used": "CheckoutIsolated",
    "read_only_commands_no_mutation": "ReadOnlyPreserved",
    "preview_apply_subject_agreement": "PreviewApplyAgree",
    "stale_plan_rejected_as_write_authority": "TransactionInputRejectedAsStale",
    "missing_base_diff_fails_closed": "MissingBaseFailClosed",
    "unrelated_file_survives_rollback": "UnrelatedStatePreserved",
    "unrelated_output_root_file_survives_rollback": "UnrelatedStatePreserved",
    "owned_state_restore_matches_preimage": "OwnedStateRestored",
}

REQUIRED_FROM_STEPS = {
    "old-0.1.11:clean:doctor",
    "old-0.1.11:clean:check",
    "old-0.1.11:doctor",
    "old-0.1.11:audit",
    "old-0.1.11:check",
    "old-0.1.11:list",
    "old-0.1.11:explain",
    "old-0.1.11:worklist",
    "old-0.1.11:diff",
}

REQUIRED_CANDIDATE_STEPS = {
    "candidate-0.2.0:clean:doctor",
    "candidate-0.2.0:clean:check",
    "candidate-0.2.0:doctor",
    "candidate-0.2.0:audit",
    "candidate-0.2.0:check",
    "candidate-0.2.0:list",
    "candidate-0.2.0:explain",
    "candidate-0.2.0:worklist",
    "candidate-0.2.0:diff",
    "candidate-0.2.0:diff-missing-base",
    "candidate-0.2.0:refresh-preview",
    "candidate-0.2.0:refresh-write",
    "candidate-0.2.0:prune-preview",
    "candidate-0.2.0:prune-write",
    "candidate-0.2.0:migrate",
    "candidate-0.2.0:why-plan-stale-reject",
    "candidate-0.2.0:post-mutation-check",
}

REQUIRED_ROLLBACK_STEPS = {
    "rollback-0.1.11:clean:doctor",
    "rollback-0.1.11:clean:check",
    "rollback-0.1.11:doctor",
    "rollback-0.1.11:audit",
    "rollback-0.1.11:check",
    "rollback-0.1.11:list",
    "rollback-0.1.11:explain",
    "rollback-0.1.11:worklist",
    "rollback-0.1.11:diff",
}


def fail(message: str) -> None:
    raise SystemExit(f"exact-upgrade-rollback: {message}")


def load(path: Path) -> dict[str, Any]:
    def unique_object(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
        result: dict[str, Any] = {}
        for key, value in pairs:
            if key in result:
                fail(f"duplicate JSON property {key!r} in {path}")
            result[key] = value
        return result

    try:
        value = json.loads(
            path.read_text(encoding="utf-8"),
            object_pairs_hook=unique_object,
            parse_constant=lambda token: fail(f"invalid JSON constant {token} in {path}"),
        )
    except (OSError, json.JSONDecodeError) as error:
        fail(f"cannot read {path}: {error}")
    if not isinstance(value, dict):
        fail("receipt must be an object")
    return value


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def expected_clean_policy_digest(fixture_path: Path) -> str:
    # The fixture's header before the first [[allow]] is the clean-strict
    # policy. Derive its identity from the committed fixture bytes so a clean
    # row cannot borrow the stateful/brownfield digest or an arbitrary value.
    try:
        fixture_text = fixture_path.read_bytes().decode("utf-8").replace("\r\n", "\n")
    except (OSError, UnicodeDecodeError) as error:
        fail(f"cannot read fixture {fixture_path}: {error}")
    header_cutoff = fixture_text.find("\n[[allow]]")
    if header_cutoff < 0:
        fail("fixture missing [[allow]] section")
    clean_policy_text = fixture_text[:header_cutoff].rstrip() + "\n"
    return hashlib.sha256(clean_policy_text.encode("utf-8")).hexdigest()


def fixture_allow_shape(fixture_path: Path) -> tuple[list[str], list[str]]:
    # Derive the stateful fixture's allow IDs and baseline_debt classifications
    # from its committed [[allow]] blocks so a receipt cannot self-report a
    # reduced or reclassified fixture.
    try:
        fixture_text = fixture_path.read_bytes().decode("utf-8").replace("\r\n", "\n")
    except (OSError, UnicodeDecodeError) as error:
        fail(f"cannot read fixture {fixture_path}: {error}")
    entries: list[tuple[str, str]] = []
    current_id: str | None = None
    current_classification: str | None = None
    in_allow = False
    in_subtable = False

    def flush_entry() -> None:
        if not in_allow:
            return
        if not current_id:
            fail("fixture [[allow]] entry missing id")
        entries.append((current_id, current_classification or ""))

    for raw_line in fixture_text.splitlines():
        line = raw_line.strip()
        if line == "[[allow]]":
            flush_entry()
            in_allow = True
            in_subtable = False
            current_id = None
            current_classification = None
            continue
        if not in_allow:
            continue
        if line.startswith("["):
            in_subtable = True
            continue
        if in_subtable:
            continue
        match = re.fullmatch(r'id\s*=\s*"([^"]+)"', line)
        if match:
            current_id = match.group(1)
            continue
        match = re.fullmatch(r'classification\s*=\s*"([^"]+)"', line)
        if match:
            current_classification = match.group(1)
    flush_entry()
    ids = [entry_id for entry_id, _ in entries]
    if not ids:
        fail("fixture has no [[allow]] entries")
    if len(ids) != len(set(ids)):
        fail("fixture has duplicate [[allow]] ids")
    if any(not classification for _, classification in entries):
        fail("fixture allow entry missing classification")
    baseline = sorted(entry_id for entry_id, classification in entries if classification == "baseline_debt")
    return sorted(ids), baseline


def schema_type(value: Any, expected: str) -> bool:
    return {
        "object": isinstance(value, dict),
        "array": isinstance(value, list),
        "string": isinstance(value, str),
        "integer": isinstance(value, int) and not isinstance(value, bool),
        "number": isinstance(value, (int, float)) and not isinstance(value, bool),
        "boolean": isinstance(value, bool),
        "null": value is None,
    }.get(expected, True)


def validate_schema(value: Any, schema: dict[str, Any], path: str = "$") -> None:
    if "const" in schema and (
        value != schema["const"]
        or isinstance(value, bool) != isinstance(schema["const"], bool)
    ):
        fail(f"{path}: expected const {schema['const']!r}, got {value!r}")
    if "enum" in schema and value not in schema["enum"]:
        fail(f"{path}: value {value!r} is not in enum {schema['enum']!r}")

    expected_type = schema.get("type")
    if expected_type is not None:
        types = expected_type if isinstance(expected_type, list) else [expected_type]
        if not any(schema_type(value, item) for item in types):
            fail(f"{path}: expected type {expected_type!r}")

    if isinstance(value, dict):
        for key in schema.get("required", []):
            if key not in value:
                fail(f"{path}: missing required property {key!r}")
        properties = schema.get("properties", {})
        if schema.get("additionalProperties") is False:
            unknown = sorted(set(value) - set(properties))
            if unknown:
                fail(f"{path}: unexpected properties {unknown!r}")
        for key, child_schema in properties.items():
            if key in value:
                validate_schema(value[key], child_schema, f"{path}.{key}")

    if isinstance(value, list):
        if "minItems" in schema and len(value) < schema["minItems"]:
            fail(f"{path}: expected at least {schema['minItems']} items")
        if "maxItems" in schema and len(value) > schema["maxItems"]:
            fail(f"{path}: expected at most {schema['maxItems']} items")
        item_schema = schema.get("items")
        if isinstance(item_schema, dict):
            for index, item in enumerate(value):
                validate_schema(item, item_schema, f"{path}[{index}]")

    if isinstance(value, str):
        if "minLength" in schema and len(value) < schema["minLength"]:
            fail(f"{path}: string is too short")
        pattern = schema.get("pattern")
        if pattern is not None and re.fullmatch(pattern, value) is None:
            fail(f"{path}: string {value!r} does not match {pattern!r}")

    if isinstance(value, (int, float)) and not isinstance(value, bool):
        if "minimum" in schema and value < schema["minimum"]:
            fail(f"{path}: number is below minimum")


def validate_receipt(receipt: dict[str, Any], schema: dict[str, Any], fixture_path: Path) -> None:
    validate_schema(receipt, schema)

    if receipt["result"] != "Passed":
        fail(f"receipt result is {receipt['result']!r}, expected 'Passed'")
    if receipt["upgrade_verdict"] not in {"SupportedUpgrade", "MigrationRequired"}:
        fail(f"Passed receipt cannot carry upgrade_verdict={receipt['upgrade_verdict']!r}")
    if receipt["rollback_verdict"] not in {"RollbackSupported", "RollbackRequiresRestore"}:
        fail(f"Passed receipt cannot carry rollback_verdict={receipt['rollback_verdict']!r}")

    # Exact binary identity law: reject wildcard tails or non-final suffixes.
    if receipt["from"]["version"] != EXPECTED_FROM_VERSION:
        fail(f"from leg must be exact {EXPECTED_FROM_VERSION!r}, got {receipt['from']['version']!r}")
    if receipt["candidate"]["version"] != EXPECTED_CANDIDATE_VERSION:
        fail(
            f"candidate leg must be exact {EXPECTED_CANDIDATE_VERSION!r}, "
            f"got {receipt['candidate']['version']!r}"
        )
    if receipt["rollback"]["version"] != EXPECTED_FROM_VERSION:
        fail(
            f"rollback leg must be exact {EXPECTED_FROM_VERSION!r}, "
            f"got {receipt['rollback']['version']!r}"
        )
    if receipt["rollback"]["binary_sha256"] != receipt["from"]["binary_sha256"]:
        fail("rollback binary identity changed")
    if receipt["from"]["binary_sha256"] == receipt["candidate"]["binary_sha256"]:
        fail("from and candidate binary digests must be distinct")

    # Repository and fixture binding.
    repo = receipt["repository"]
    if repo["fixture_sha256"] != digest(fixture_path):
        fail("fixture digest mismatch")
    if repo["unrelated_file_preserved"] is not True:
        fail("unrelated-file control missing")
    if repo["unrelated_output_root_file_preserved"] is not True:
        fail("unrelated output-root file control missing")
    if repo["source_checkout_not_used_as_binary"] is not True:
        fail("source checkout binary isolation not confirmed")
    if repo["optional_profiles_absent"] is not True:
        fail("optional profiles absent posture not confirmed")

    # Steps completeness and uniqueness.
    seen_steps: set[tuple[str, str]] = set()
    step_ids_by_leg: dict[str, set[str]] = {"from": set(), "candidate": set(), "rollback": set()}
    all_step_ids: set[str] = set()
    for step in receipt["steps"]:
        key = (step["leg"], step["id"])
        if key in seen_steps:
            fail(f"duplicate step entry {key!r}")
        seen_steps.add(key)
        step_ids_by_leg[step["leg"]].add(step["id"])
        all_step_ids.add(step["id"])
        # Expected-failure negative probe steps may record non-zero exit codes;
        # all positive leg steps must exit 0.
        if step["id"] not in {
            "candidate-0.2.0:diff-missing-base",
            "candidate-0.2.0:why-plan-stale-reject",
        } and step["exit_code"] != 0:
            fail(f"step {step['id']!r} exited non-zero ({step['exit_code']})")
        if step["id"] in {
            "candidate-0.2.0:diff-missing-base",
            "candidate-0.2.0:why-plan-stale-reject",
        } and step["exit_code"] == 0:
            fail(f"negative probe step {step['id']!r} unexpectedly exited 0")

    for leg_name, required_steps in (
        ("from", REQUIRED_FROM_STEPS),
        ("candidate", REQUIRED_CANDIDATE_STEPS),
        ("rollback", REQUIRED_ROLLBACK_STEPS),
    ):
        missing = sorted(required_steps - step_ids_by_leg[leg_name])
        if missing:
            fail(f"{leg_name} leg missing required steps: {missing}")

    # Fixtures and unrelated-control preservation invariants.
    fixtures_by_id: dict[str, dict[str, Any]] = {}
    for row in receipt["fixtures"]:
        fid = row["id"]
        if fid in fixtures_by_id:
            fail(f"duplicate fixture id {fid!r}")
        fixtures_by_id[fid] = row
        if row["optional_profiles_absent"] is not True:
            fail(f"fixture {fid!r} did not confirm optional_profiles_absent")
        if row["pre_upgrade_allow_ids"] != row["post_rollback_allow_ids"]:
            fail(f"fixture {fid!r} allow IDs drifted after rollback")
        pre_ids = set(row["pre_upgrade_allow_ids"])
        for subset_key in ("baseline_debt_ids", "location_drift_ids", "stale_ids"):
            subset_ids = set(row[subset_key])
            if not subset_ids <= pre_ids:
                fail(
                    f"fixture {fid!r} {subset_key} {sorted(subset_ids)} is not a subset of "
                    f"pre_upgrade_allow_ids {sorted(pre_ids)}"
                )
        for control in row["unrelated_controls"]:
            if control["preserved"] is not True:
                fail(f"unrelated control {control['path']!r} was not preserved")
            if not (
                control["pre_sha256"]
                == control["post_candidate_sha256"]
                == control["post_rollback_sha256"]
            ):
                fail(f"unrelated control {control['path']!r} digest changed across journey")

    missing_fixtures = sorted(REQUIRED_FIXTURE_IDS - set(fixtures_by_id))
    if missing_fixtures:
        fail(f"missing required fixtures: {missing_fixtures}")

    clean = fixtures_by_id["clean_strict"]
    if clean["policy_sha256"] != expected_clean_policy_digest(fixture_path):
        fail("clean fixture policy_sha256 does not match the fixture's clean-strict header digest")
    for key in (
        "pre_upgrade_allow_ids",
        "post_rollback_allow_ids",
        "baseline_debt_ids",
        "location_drift_ids",
        "stale_ids",
    ):
        if clean[key]:
            fail(f"clean fixture must carry no {key}")
    clean_control_paths = [control["path"] for control in clean["unrelated_controls"]]
    if clean_control_paths != ["unrelated.txt"]:
        fail(f"clean fixture must carry exactly the unrelated.txt control, got {clean_control_paths!r}")

    stateful = fixtures_by_id["stateful_brownfield_lifecycle"]
    if stateful["policy_sha256"] != repo["fixture_sha256"]:
        fail("stateful fixture policy_sha256 does not match committed fixture digest")
    fixture_ids, fixture_baseline_ids = fixture_allow_shape(fixture_path)
    if stateful["pre_upgrade_allow_ids"] != fixture_ids:
        fail(
            f"stateful pre_upgrade_allow_ids must match fixture allow IDs {fixture_ids}, "
            f"got {stateful['pre_upgrade_allow_ids']!r}"
        )
    if stateful["post_rollback_allow_ids"] != fixture_ids:
        fail(
            f"stateful post_rollback_allow_ids must match fixture allow IDs {fixture_ids}, "
            f"got {stateful['post_rollback_allow_ids']!r}"
        )
    if stateful["baseline_debt_ids"] != fixture_baseline_ids:
        fail(
            f"stateful baseline_debt_ids must match fixture baseline_debt classifications "
            f"{fixture_baseline_ids}, got {stateful['baseline_debt_ids']!r}"
        )
    if stateful["location_drift_ids"] != EXPECTED_STATEFUL_LOCATION_DRIFT_IDS:
        fail(
            "stateful location_drift_ids must match the reviewed fixture drift entries "
            f"{EXPECTED_STATEFUL_LOCATION_DRIFT_IDS}"
        )
    if stateful["stale_ids"] != EXPECTED_STATEFUL_STALE_IDS:
        fail(
            "stateful stale_ids must match the reviewed fixture stale entries "
            f"{EXPECTED_STATEFUL_STALE_IDS}"
        )
    if not stateful["baseline_debt_ids"]:
        fail("stateful fixture must retain at least one baseline_debt entry")
    if not stateful["location_drift_ids"]:
        fail("stateful fixture must exercise at least one location_drift entry")
    if not stateful["stale_ids"]:
        fail("stateful fixture must exercise at least one stale entry")
    control_paths = {c["path"] for c in stateful["unrelated_controls"]}
    for required_control in ("unrelated.txt", "target/cargo-allow/unrelated-user.txt"):
        if required_control not in control_paths:
            fail(f"stateful fixture missing unrelated control {required_control!r}")

    # Per-surface compatibility dispositions.
    seen_surfaces: dict[str, dict[str, Any]] = {}
    for row in receipt["surface_dispositions"]:
        surface = row["surface"]
        if surface in seen_surfaces:
            fail(f"duplicate surface disposition {surface!r}")
        if row["disposition"] not in VALID_DISPOSITIONS:
            fail(f"invalid disposition {row['disposition']!r} for {surface!r}")
        if row["disposition"] == "UnsupportedGeneration":
            fail(f"Passed receipt cannot carry UnsupportedGeneration disposition for {surface!r}")
        if (
            receipt["upgrade_verdict"] == "SupportedUpgrade"
            and row["disposition"] == "ExplicitMigrationRequired"
        ):
            fail(
                f"SupportedUpgrade receipt cannot carry ExplicitMigrationRequired disposition "
                f"for {surface!r}"
            )
        for step_id in row["evidence_step_ids"]:
            if step_id not in all_step_ids:
                fail(f"surface {surface!r} cites unknown evidence step {step_id!r}")
        required_evidence = REQUIRED_SURFACE_EVIDENCE.get(surface, set())
        missing_evidence = sorted(required_evidence - set(row["evidence_step_ids"]))
        if missing_evidence:
            fail(
                f"surface {surface!r} must cite the steps that exercise it; missing "
                f"{missing_evidence}"
            )
        seen_surfaces[surface] = row

    missing_surfaces = sorted(REQUIRED_SURFACE_DISPOSITIONS - set(seen_surfaces))
    if missing_surfaces:
        fail(f"missing required surface dispositions: {missing_surfaces}")
    if (
        seen_surfaces["why_add_from_plan_stale_input"]["disposition"]
        != "TransactionInputRejectedAsStale"
    ):
        fail("why_add_from_plan_stale_input must carry disposition TransactionInputRejectedAsStale")

    # Previewed mutation and migration invariants.
    mutation = receipt["mutation_journey"]
    if mutation["pre_policy_sha256"] != repo["fixture_sha256"]:
        fail("mutation_journey.pre_policy_sha256 does not match committed fixture")
    if mutation["post_readonly_policy_sha256"] != mutation["pre_policy_sha256"]:
        fail("read-only candidate commands mutated policy/allow.toml")
    if mutation["post_mutation_policy_sha256"] == mutation["pre_policy_sha256"]:
        fail("previewed write journey did not mutate policy/allow.toml")

    refresh = mutation["refresh"]
    if refresh["preview_unchanged_policy"] is not True or refresh["preview_apply_agree"] is not True:
        fail("refresh preview/apply invariant failed")
    if refresh["target_allow_id"] not in stateful["location_drift_ids"]:
        fail("refresh target_allow_id is not a declared location_drift fixture entry")

    prune = mutation["prune"]
    if prune["preview_unchanged_policy"] is not True or prune["preview_apply_agree"] is not True:
        fail("prune preview/apply invariant failed")
    if sorted(prune["removed_allow_ids"]) != sorted(stateful["stale_ids"]):
        fail("prune removed_allow_ids must exactly match declared stale fixture entries")

    migrate = mutation["migrate"]
    if migrate["validated_with_check"] is not True:
        fail("migrated policy output was not validated with check")
    if not set(stateful["baseline_debt_ids"]) <= set(migrate["preserved_allow_ids"]):
        fail("migrate dropped baseline_debt entry")
    expected_preserved = sorted(set(fixture_ids) - set(stateful["stale_ids"]))
    if sorted(migrate["preserved_allow_ids"]) != expected_preserved:
        fail(
            "migrate preserved_allow_ids must exactly match pre-upgrade fixture allow IDs "
            f"minus pruned stale entries {expected_preserved}"
        )
    if not set(migrate["preserved_allow_ids"]).isdisjoint(set(prune["removed_allow_ids"])):
        fail("migrate preserved_allow_ids overlaps prune removed_allow_ids")

    stale_plan = mutation["stale_plan_rejection"]
    if stale_plan["rejected_nonzero"] is not True or stale_plan["policy_unchanged"] is not True:
        fail("stale plan rejection control failed")

    # Owned-state rollback and unrelated preservation invariants.
    rollback = receipt["rollback"]
    write_set = mutation["owned_write_set"]
    if write_set["modified_files"] != EXPECTED_MUTATION_MODIFIED_FILES:
        fail(
            "owned_write_set.modified_files must exactly match the reviewed mutation target "
            f"{EXPECTED_MUTATION_MODIFIED_FILES}"
        )
    created_owned = write_set["created_owned_files"]
    created_set = set(created_owned)
    required_owned = set(EXPECTED_CREATED_OWNED_FILES)
    allowed_owned = required_owned | set(OPTIONAL_CREATED_OWNED_FILES)
    if len(created_owned) != len(created_set) or not (
        required_owned <= created_set <= allowed_owned
    ):
        fail(
            "owned_write_set.created_owned_files must contain the reviewed journey outputs "
            f"{EXPECTED_CREATED_OWNED_FILES} and only reviewed cache files "
            f"{OPTIONAL_CREATED_OWNED_FILES}, got {created_owned!r}"
        )
    if migrate["output_path"] != "target/cargo-allow/migrated-allow.toml":
        fail("migrate.output_path is not the reviewed owned output path")
    if stale_plan["plan_path"] != "target/cargo-allow/stale-probe-plan.json":
        fail("stale_plan_rejection.plan_path is not the reviewed owned plan path")
    if len(rollback["restored_modified_files"]) != len(set(rollback["restored_modified_files"])):
        fail("rollback.restored_modified_files contains duplicates")
    if len(rollback["removed_owned_files"]) != len(set(rollback["removed_owned_files"])):
        fail("rollback.removed_owned_files contains duplicates")
    if rollback["restored_preimage"] is not True or rollback["owned_restore_only"] is not True:
        fail("rollback must use owned-state preimage restoration only")
    if rollback["semantic_parity_restored"] is not True:
        fail("rollback did not confirm post-rollback 0.1.11 semantic parity")
    if rollback["preimage_policy_sha256"] != mutation["pre_policy_sha256"]:
        fail("rollback preimage_policy_sha256 drifted from pre-upgrade fixture digest")
    if rollback["restored_policy_sha256"] != rollback["preimage_policy_sha256"]:
        fail("rollback restored_policy_sha256 does not match preimage")
    if set(rollback["restored_modified_files"]) != set(write_set["modified_files"]):
        fail("rollback restored_modified_files must exactly match owned_write_set.modified_files")
    if set(rollback["removed_owned_files"]) != set(write_set["created_owned_files"]):
        fail("rollback removed_owned_files must exactly match owned_write_set.created_owned_files")
    if set(rollback["removed_owned_files"]) & set(rollback["preserved_unrelated_files"]):
        fail("rollback removed_owned_files overlaps preserved_unrelated_files")
    if set(rollback["restored_modified_files"]) & set(rollback["preserved_unrelated_files"]):
        fail("rollback restored_modified_files overlaps preserved_unrelated_files")
    if not control_paths <= set(rollback["preserved_unrelated_files"]):
        fail("rollback preserved_unrelated_files missing fixture unrelated controls")

    # Negative controls: unique IDs, all required controls passed with exact class.
    seen_controls: dict[str, dict[str, Any]] = {}
    for row in receipt["negative_controls"]:
        cid = row["id"]
        if cid in seen_controls:
            fail(f"duplicate negative control id {cid!r}")
        seen_controls[cid] = row

    for control_id, expected_class in REQUIRED_NEGATIVE_CONTROLS.items():
        row = seen_controls.get(control_id)
        if row is None or row["passed"] is not True:
            fail(f"required negative control missing or failed: {control_id}")
        if row["result_class"] != expected_class:
            fail(
                f"negative control {control_id} has result_class {row['result_class']!r}, "
                f"expected {expected_class!r}"
            )

    # Honesty boundary: stateful slice must not still claim read-only disclaimer.
    if "migration_write_surfaces_are_not_claimed_by_this_read_only_slice" in receipt["limitations"]:
        fail("stale read-only limitation disclaimer retained in stateful receipt")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--receipt", type=Path, required=True)
    parser.add_argument("--schema", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    args = parser.parse_args()
    receipt = load(args.receipt)
    schema = load(args.schema)
    validate_receipt(receipt, schema, args.fixture)
    print(f"validated exact upgrade/rollback receipt: {args.receipt}")


if __name__ == "__main__":
    main()
