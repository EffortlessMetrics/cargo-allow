#!/usr/bin/env bash
# Independent-validation smoke for the config-derived fragment JSON
# Schema (#3613). Validates the emitted schema with an independent JSON
# Schema validator (python jsonschema when available) and checks the
# association descriptor shape for YAML Language Server compatibility.
# No Go, Aqua, Changie, network, or process beyond cargo itself.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${ROOT}"

work="${ROOT}/target/changie-fragment-schema-smoke"
rm -rf "${work}"
mkdir -p "${work}"

cargo run -q -p cargo-allow --locked -- changie schema --fragments \
  --output "${work}/fragment.schema.json"
cargo run -q -p cargo-allow --locked -- changie schema --fragments --association \
  --output "${work}/association.json"

# A redirected schema must have the same bytes as the file whose digest
# the association advertises. Both renderers already supply their newline.
cargo run -q -p cargo-allow --locked -- changie schema --fragments \
  | cmp - "${work}/fragment.schema.json"
cargo run -q -p cargo-allow --locked -- changie schema --fragments --association \
  | cmp - "${work}/association.json"

python3 - "${work}/fragment.schema.json" "${work}/association.json" <<'PY'
import json
import re
import sys
from pathlib import Path
from urllib.parse import quote

schema_bytes = Path(sys.argv[1]).read_bytes()
schema = json.loads(schema_bytes)
association = json.loads(Path(sys.argv[2]).read_text(encoding="utf-8"))

# The schema must be structurally valid JSON Schema (meta-shape check that
# does not require the jsonschema package).
assert schema["$schema"].endswith("draft/2020-12/schema"), schema["$schema"]
assert schema["type"] == "object"
assert "properties" in schema
assert "kind" in schema["properties"]
assert set(schema["properties"]["time"]["type"]) == {"string", "null"}
assert "time" not in schema["required"]
time_shape = re.compile(schema["properties"]["time"]["pattern"])
assert time_shape.fullmatch("2026-12-15T17:18:45.558435324-05:00")
assert time_shape.fullmatch("2026-12-15  10:02:12")
assert not time_shape.fullmatch("2026-12-15\t10:02:12")
assert not time_shape.fullmatch("yesterday")
body_shape = re.compile(schema["properties"]["body"]["pattern"])
assert body_shape.search("ordinary text")
assert body_shape.search("\ufeff")
assert not body_shape.search(" \t\u0085\u2009\u3000")
# Independent validation when jsonschema is present.
try:
    import jsonschema
    jsonschema.Draft202012Validator.check_schema(schema)
    validator = jsonschema.Draft202012Validator(schema)
    valid = {"kind": "Fixed", "body": "text"}
    assert not list(validator.iter_errors(valid)), list(validator.iter_errors(valid))
    # Changie 1.25.2 adds a timestamp even with this checkout's default
    # configuration. Editors should accept both persisted and manual forms.
    generated = dict(valid, time="2026-12-15T17:18:45.558435324-05:00")
    assert validator.is_valid(generated), list(validator.iter_errors(generated))
    assert validator.is_valid(dict(valid, time=None))
    assert validator.is_valid(dict(valid, time="2026-12-15"))
    assert not validator.is_valid(dict(valid, time="yesterday"))
    assert not validator.is_valid(dict(valid, time={}))
    assert not validator.is_valid(dict(valid, tiem=generated["time"]))
except ImportError:
    print("jsonschema unavailable; structural checks only")

# Association shape for yaml-language-server style binding.
for field in (
    "schema",
    "compatibility_generation",
    "config_path",
    "schema_digest",
    "fragment_path_patterns",
    "fragment_uri_patterns",
    "fragment_resource_patterns",
    "source_subject",
    "completeness",
):
    assert field in association, f"association missing {field}"
assert association["fragment_path_patterns"], "no fragment patterns"
assert association["fragment_uri_patterns"] == [
    quote(pattern.removesuffix("*.yaml")) + suffix
    for pattern in association["fragment_path_patterns"]
    for suffix in ("*.yaml", ".*.yaml", ".yaml")
]
# The checked-in directory contains no URI escapes or glob operators.
# Both interfaces should accept the mapping users copy from the guide.
if association["fragment_path_patterns"] == [".changes/*.yaml"]:
    guide = Path("docs/how-to/run-changie-sensor.md").read_text(encoding="utf-8")
    example = json.loads(guide.split("```json\n", 1)[1].split("```", 1)[0])
    patterns = example["yaml.schemas"]["./target/changie/fragment.schema.json"]
    assert patterns == association["fragment_uri_patterns"] == association["fragment_resource_patterns"]
assert association["config_path"].startswith(".changie"), association["config_path"]
assert association["schema_id"] == schema["$id"]
# Recompute ChangieContentIdentity independently on the raw editor file.
digest = 0xCBF29CE484222325
for byte in schema_bytes:
    digest = ((digest ^ byte) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
assert association["schema_digest"] == f"fnv1a64:{digest:016x}+{len(schema_bytes)}"
print("fragment schema smoke passed")
PY
