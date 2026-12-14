//! #3719 writer-surface denominator drift checks.
//!
//! The checked machine authority is generated from current Rust source plus
//! `policy/writer-surface-dispositions.toml`; the generated Markdown projection
//! must match it. These tests fail closed on drift and on unclassified,
//! deleted, moved, or newly introduced production writers.

use std::error::Error;
use std::io;
use std::path::PathBuf;
use std::process::Command;

fn repo_root() -> Result<PathBuf, Box<dyn Error>> {
    Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()?)
}

fn require_python_success(
    output: &std::process::Output,
    label: &str,
) -> Result<(), Box<dyn Error>> {
    if output.status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "{label} failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    ))
    .into())
}

#[test]
fn writer_inventory_check_matches_current_source() -> Result<(), Box<dyn Error>> {
    let root = repo_root()?;
    let output = Command::new("python")
        .args(["-I", "-B", "-W", "error"])
        .arg(root.join("scripts/writer-surface-inventory.py"))
        .arg("--check")
        .current_dir(&root)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("CARGO_REGISTRY_TOKEN")
        .output()?;
    require_python_success(&output, "writer surface inventory check")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !stdout.contains("unclassified=0") || !stdout.contains("production=") {
        return Err(format!("unexpected writer inventory summary: {stdout}").into());
    }
    Ok(())
}

const SENTINEL_HARNESS: &str = r###"
from __future__ import annotations

import importlib.util
import sys
import tempfile
from pathlib import Path

script_path = Path(sys.argv[1])
spec = importlib.util.spec_from_file_location("writer_surface_inventory_sentinel", script_path)
if spec is None or spec.loader is None:
    raise RuntimeError("could not load writer surface inventory script")
inventory = importlib.util.module_from_spec(spec)
sys.modules["writer_surface_inventory_sentinel"] = inventory
spec.loader.exec_module(inventory)


def require(condition: bool, message: str) -> None:
    if not condition:
        raise RuntimeError(message)


def make_root(base: Path) -> tuple[Path, Path, Path, Path]:
    (base / "crates/cargo-allow/src").mkdir(parents=True)
    (base / "policy").mkdir()
    (base / "docs/release/evidence").mkdir(parents=True)
    lib = base / "crates/cargo-allow/src/lib.rs"
    lib.write_text("pub fn clean() {}\n", encoding="utf-8")
    ledger = base / "policy/writer-surface-dispositions.toml"
    ledger.write_text(
        f'schema = "{inventory.DISPOSITIONS_SCHEMA}"\n', encoding="utf-8"
    )
    json_path = base / "docs/release/evidence/writer-surface-inventory.v1.json"
    md_path = base / "docs/release/writer-surface-inventory.generated.md"
    artifact, errors = inventory.generate_inventory(base, ledger, json_path, md_path)
    require(not errors, f"baseline generation failed: {errors}")
    require(artifact["summary"]["total_rows"] == 0, "baseline should have no rows")
    artifact, errors = inventory.check_inventory(base, ledger, json_path, md_path)
    require(not errors, f"baseline check failed: {errors}")
    return ledger, json_path, md_path, lib


def append_ledger(ledger: Path, row_id: str) -> None:
    ledger.write_text(
        ledger.read_text(encoding="utf-8")
        + "\n[[disposition]]\n"
        + f'id = "{row_id}"\n'
        + 'disposition = "HeldMutationTarget"\n'
        + 'semantic_owner = "core/test"\n'
        + 'reason = "synthetic sentinel writer classified for drift controls"\n',
        encoding="utf-8",
    )


def production_ids(root: Path) -> set[str]:
    rows, _ = inventory.discover_rows(root)
    return {row["id"] for row in rows if row["target_class"] == "production"}


ADDED_WRITER = (
    "pub fn added_writer(path: &std::path::Path) {\n"
    "    let _ = std::fs::write(path, b\"sentinel\");\n"
    "}\n"
)

with tempfile.TemporaryDirectory(prefix="writer-surface-sentinel-") as raw:
    base = Path(raw)

    # 1. A new production writer is discovered and fails closed as unclassified.
    ledger, json_path, md_path, lib = make_root(base / "add")
    original = lib.read_text(encoding="utf-8")
    committed_json = json_path.read_bytes()
    committed_md = md_path.read_bytes()
    lib.write_text(original + ADDED_WRITER, encoding="utf-8")
    artifact, errors = inventory.generate_inventory(base / "add", ledger, json_path, md_path)
    require(
        any("unclassified production writer" in error for error in errors),
        f"new production writer was not rejected as unclassified: {errors}",
    )
    require(
        artifact["summary"]["unclassified_production_rows"] == 1,
        "unclassified production count did not match the new writer",
    )
    require(
        json_path.read_bytes() == committed_json and md_path.read_bytes() == committed_md,
        "failed generation must not rewrite the committed artifacts",
    )
    require(
        len(production_ids(base / "add")) == 1,
        "new direct writer was not discovered",
    )
    new_row = next(
        row
        for row in inventory.discover_rows(base / "add")[0]
        if row["target_class"] == "production"
    )
    append_ledger(ledger, new_row["id"])
    artifact, errors = inventory.generate_inventory(base / "add", ledger, json_path, md_path)
    require(not errors, f"classified sentinel generation failed: {errors}")
    artifact, errors = inventory.check_inventory(base / "add", ledger, json_path, md_path)
    require(not errors, f"classified sentinel check failed: {errors}")

    # 2. Line movement keeps the stable row ID but fails drift until regenerated.
    ids_before = production_ids(base / "add")
    moved = "// moved down without changing call identity\n\n\n" + original + ADDED_WRITER
    lib.write_text(moved, encoding="utf-8")
    ids_after = production_ids(base / "add")
    require(
        ids_before == ids_after,
        f"line movement changed stable row identity: {ids_before} -> {ids_after}",
    )
    artifact, errors = inventory.check_inventory(base / "add", ledger, json_path, md_path)
    require(
        any("generated JSON artifact drift" in error for error in errors),
        f"line movement drift did not fail closed: {errors}",
    )
    artifact, errors = inventory.generate_inventory(base / "add", ledger, json_path, md_path)
    require(not errors, f"line movement regeneration failed: {errors}")
    artifact, errors = inventory.check_inventory(base / "add", ledger, json_path, md_path)
    require(not errors, f"line movement check after regeneration failed: {errors}")

    # 3. Hand-editing generated Markdown fails closed.
    md_path.write_text(
        md_path.read_text(encoding="utf-8") + "\nHand-edited clean claim.\n",
        encoding="utf-8",
    )
    artifact, errors = inventory.check_inventory(base / "add", ledger, json_path, md_path)
    require(
        any("generated Markdown artifact drift" in error for error in errors),
        f"hand-edited Markdown did not fail closed: {errors}",
    )
    artifact, errors = inventory.generate_inventory(base / "add", ledger, json_path, md_path)
    require(not errors, "Markdown repair generation failed")

    # 4. Deleting a classified row leaves a stale ledger row and fails closed.
    lib.write_text(original, encoding="utf-8")
    artifact, errors = inventory.generate_inventory(base / "add", ledger, json_path, md_path)
    require(
        any("stale disposition row" in error for error in errors),
        f"deleted writer did not fail as stale: {errors}",
    )

    # 5. Inline #[cfg(test)] and #[test] writers are classified non-production.
    cfg_ledger, cfg_json, cfg_md, cfg_lib = make_root(base / "cfg-test")
    cfg_lib.write_text(
        "pub fn clean() {}\n"
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    use std::fs;\n"
        "    #[test]\n"
        "    fn fixture_writer() {\n"
        "        let _ = fs::write(\"fixture.txt\", b\"x\");\n"
        "    }\n"
        "}\n",
        encoding="utf-8",
    )
    artifact, errors = inventory.generate_inventory(
        base / "cfg-test", cfg_ledger, cfg_json, cfg_md
    )
    require(not errors, f"cfg(test) fixture writer should not be unclassified: {errors}")
    require(
        artifact["summary"]["production_rows"] == 0,
        "cfg(test) writer was misclassified as production",
    )
    require(
        artifact["rows"][0]["disposition"] == "NotShippedOrTestOnly",
        "cfg(test) writer did not receive NotShippedOrTestOnly",
    )

    # 6. A production canonical-wrapper call is discovered and must be classified.
    wrapper_ledger, wrapper_json, wrapper_md, wrapper_lib = make_root(base / "wrapper")
    wrapper_lib.write_text(
        "pub fn wrapped(path: &std::path::Path) -> Result<(), ()> {\n"
        "    effortless_repo_edit::write_file(path, \"x\").map_err(|_| ())\n"
        "}\n",
        encoding="utf-8",
    )
    artifact, errors = inventory.generate_inventory(
        base / "wrapper", wrapper_ledger, wrapper_json, wrapper_md
    )
    require(
        any("unclassified production writer" in error for error in errors),
        f"production wrapper call was not guarded: {errors}",
    )
    require(
        any(
            row["primitive_family"] == "wrapper_write_file"
            and row["target_class"] == "production"
            for row in artifact["rows"]
        ),
        "production wrapper row was not discovered",
    )

print("writer surface inventory: 6 sentinel controls passed")
"###;

#[test]
fn writer_inventory_drift_sentinels_fail_closed() -> Result<(), Box<dyn Error>> {
    let root = repo_root()?;
    let output = Command::new("python")
        .args(["-I", "-B", "-W", "error"])
        .arg("-c")
        .arg(SENTINEL_HARNESS)
        .arg(root.join("scripts/writer-surface-inventory.py"))
        .current_dir(&root)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("CARGO_REGISTRY_TOKEN")
        .output()?;
    require_python_success(&output, "writer surface inventory sentinel controls")
}
