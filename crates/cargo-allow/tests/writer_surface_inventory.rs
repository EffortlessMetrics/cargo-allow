//! #3719 writer-surface denominator drift checks.
//!
//! The checked machine authority is generated from current Rust source plus
//! `policy/writer-surface-dispositions.toml`; the generated Markdown projection
//! must match it. These tests fail closed on drift and on unclassified,
//! deleted, moved, or newly introduced production writers.

use std::error::Error;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Repository-only files the drift checks read. A packaged crate carries none of
/// them, so their absence must not be used to decide whether this is a checkout.
const REQUIRED_SURFACES: [&str; 4] = [
    "policy/writer-surface-dispositions.toml",
    "scripts/writer-surface-inventory.py",
    "docs/release/evidence/writer-surface-inventory.v1.json",
    "docs/release/writer-surface-inventory.generated.md",
];

/// Decide whether `root` is a repository checkout whose inventory must be
/// checked. Repository checkouts are identified by Git metadata alone; once a
/// checkout is recognized, a missing inventory surface fails closed instead of
/// silently skipping the drift checks.
fn inventory_workspace_root(root: &Path) -> Result<Option<PathBuf>, Box<dyn Error>> {
    if !root.join(".git").exists() {
        // Packaged crates do not carry repository-only inventory surfaces.
        return Ok(None);
    }
    let missing: Vec<&str> = REQUIRED_SURFACES
        .into_iter()
        .filter(|surface| !root.join(surface).is_file())
        .collect();
    if !missing.is_empty() {
        return Err(io::Error::other(format!(
            "repository checkout is missing required writer-surface inventory files: {}",
            missing.join(", ")
        ))
        .into());
    }
    Ok(Some(root.canonicalize()?))
}

fn workspace_root() -> Result<Option<PathBuf>, Box<dyn Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    inventory_workspace_root(&root)
}

fn python_command() -> Result<Command, Box<dyn Error>> {
    for candidate in ["python3", "python"] {
        let available = Command::new(candidate)
            .arg("--version")
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false);
        if available {
            return Ok(Command::new(candidate));
        }
    }
    Err(io::Error::other("python3/python interpreter is required").into())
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
    let Some(root) = workspace_root()? else {
        return Ok(());
    };
    let output = python_command()?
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

#[test]
fn writer_inventory_packaged_checkout_detection_fails_closed() -> Result<(), Box<dyn Error>> {
    let base = std::env::temp_dir().join(format!(
        "cargo-allow-writer-surface-guard-{}",
        std::process::id()
    ));
    if base.exists() {
        std::fs::remove_dir_all(&base)?;
    }
    std::fs::create_dir_all(base.join(".git"))?;
    for surface in REQUIRED_SURFACES {
        let path = base.join(surface);
        std::fs::create_dir_all(
            path.parent().ok_or("surface path has no parent")?,
        )?;
        std::fs::write(&path, "")?;
    }

    let resolved = inventory_workspace_root(&base)?
        .ok_or("a repository checkout with every surface must be checked")?;
    assert_eq!(resolved, base.canonicalize()?);

    // Deleting any required surface from a repository checkout must fail, not
    // silently turn the tests into a no-op.
    for surface in REQUIRED_SURFACES {
        let path = base.join(surface);
        std::fs::remove_file(&path)?;
        match inventory_workspace_root(&base) {
            Ok(_) => {
                return Err(format!(
                    "missing required surface {surface} skipped the inventory checks"
                )
                .into());
            }
            Err(error) => assert!(
                error.to_string().contains(surface),
                "missing-surface error did not name {surface}: {error}"
            ),
        }
        std::fs::write(&path, "")?;
    }

    // Without Git metadata the tree is a packaged or exported checkout.
    std::fs::remove_dir_all(base.join(".git"))?;
    assert!(
        inventory_workspace_root(&base)?.is_none(),
        "packaged checkout should skip repository-only inventory checks"
    );

    std::fs::remove_dir_all(&base)?;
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

    # 7. Additional writer primitives, UFCS and import aliases are discovered.
    bypass_ledger, bypass_json, bypass_md, bypass_lib = make_root(base / "bypasses")
    bypass_lib.write_text(
        "use std::fs::write as wf;\n"
        "use std::io::Write;\n"
        "pub fn bypasses(p: &std::path::Path) {\n"
        "    let _ = std::fs::File::create_new(p);\n"
        "    let _ = std::os::unix::fs::symlink(p, p);\n"
        "    let _ = wf(p, b\"x\");\n"
        "    let mut f = std::fs::File::create(p).unwrap();\n"
        "    let _ = f.write_all(b\"x\");\n"
        "    let _ = f.write(b\"x\");\n"
        "    let _ = f.set_len(0);\n"
        "    let _ = Write::write_all(&mut f, b\"x\");\n"
        "}\n",
        encoding="utf-8",
    )
    bypass_rows, _ = inventory.discover_rows(base / "bypasses")
    bypass_families = {
        row["primitive_family"]
        for row in bypass_rows
        if row["target_class"] == "production"
    }
    required_bypass_families = {
        "file_create_new",
        "symlink",
        "fs_write",
        "file_write_all",
        "file_write",
        "file_set_len",
    }
    require(
        required_bypass_families <= bypass_families,
        f"bypass primitives were not discovered: {bypass_families}",
    )

    # 8. Ledger validation rejects production NotShipped and non-production ledger rows.
    rule_ledger, rule_json, rule_md, rule_lib = make_root(base / "ledger-rules")
    rule_lib.write_text(ADDED_WRITER, encoding="utf-8")
    rule_rows, _ = inventory.discover_rows(base / "ledger-rules")
    rule_id = next(
        row["id"]
        for row in rule_rows
        if row["target_class"] == "production"
    )
    rule_ledger.write_text(
        f'schema = "{inventory.DISPOSITIONS_SCHEMA}"\n\n'
        "[[disposition]]\n"
        f'id = "{rule_id}"\n'
        'disposition = "NotShippedOrTestOnly"\n'
        'semantic_owner = "core/test"\n'
        'reason = "invalid production NotShipped sentinel"\n',
        encoding="utf-8",
    )
    _, errors = inventory.generate_inventory(
        base / "ledger-rules", rule_ledger, rule_json, rule_md
    )
    require(
        any(
            "production writer cannot be classified NotShippedOrTestOnly" in error
            for error in errors
        ),
        f"production NotShipped ledger row was accepted: {errors}",
    )

    nonprod_ledger, nonprod_json, nonprod_md, nonprod_lib = make_root(
        base / "ledger-nonprod"
    )
    nonprod_lib.write_text(
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    fn fixture() { let _ = std::fs::write(\"x\", b\"y\"); }\n"
        "}\n",
        encoding="utf-8",
    )
    nonprod_rows, _ = inventory.discover_rows(base / "ledger-nonprod")
    nonprod_id = next(row["id"] for row in nonprod_rows if row["target_class"] != "production")
    nonprod_ledger.write_text(
        f'schema = "{inventory.DISPOSITIONS_SCHEMA}"\n\n'
        "[[disposition]]\n"
        f'id = "{nonprod_id}"\n'
        'disposition = "HeldMutationTarget"\n'
        'semantic_owner = "core/test"\n'
        'reason = "invalid non-production ledger sentinel"\n',
        encoding="utf-8",
    )
    _, errors = inventory.generate_inventory(
        base / "ledger-nonprod", nonprod_ledger, nonprod_json, nonprod_md
    )
    require(
        any("disposition ledger contains non-production row" in error for error in errors),
        f"non-production ledger row was accepted: {errors}",
    )

print("writer surface inventory: 8 sentinel controls passed")
"###;

#[test]
fn writer_inventory_drift_sentinels_fail_closed() -> Result<(), Box<dyn Error>> {
    let Some(root) = workspace_root()? else {
        return Ok(());
    };
    let output = python_command()?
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
