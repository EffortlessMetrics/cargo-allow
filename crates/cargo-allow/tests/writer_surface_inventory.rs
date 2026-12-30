//! #3719 writer-surface denominator drift checks.
//!
//! The checked machine authority is generated from current Rust source plus
//! `policy/writer-surface-dispositions.toml`; the generated Markdown projection
//! must match it. These tests fail closed on drift and on unclassified,
//! deleted, moved, or newly introduced production writers.

use std::error::Error;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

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

/// Only a successful exclusive create gives the test cleanup ownership.
struct CheckoutDir(PathBuf);

impl CheckoutDir {
    fn reserve(path: PathBuf) -> io::Result<Self> {
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for CheckoutDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn checkout_reservation_preserves_occupied_paths() -> io::Result<()> {
    let parent = CheckoutDir::reserve(std::env::temp_dir().join(format!(
        "cargo-allow-writer-surface-ownership-{}",
        std::process::id()
    )))?;
    let occupied = parent.0.join("occupied");
    std::fs::create_dir(&occupied)?;
    let marker = occupied.join("keep");
    std::fs::write(&marker, b"original")?;
    match CheckoutDir::reserve(occupied) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
        Ok(_) => return Err(io::Error::other("reserved an occupied checkout")),
    }
    let owned = parent.0.join("new");
    {
        let checkout = CheckoutDir::reserve(owned.clone())?;
        std::fs::write(checkout.0.join("temporary"), b"owned")?;
    }
    if owned.try_exists()? || std::fs::read(marker)? != b"original" {
        return Err(io::Error::other("checkout cleanup crossed its reservation"));
    }
    Ok(())
}

#[test]
fn writer_inventory_packaged_checkout_detection_fails_closed() -> Result<(), Box<dyn Error>> {
    let checkout = CheckoutDir::reserve(std::env::temp_dir().join(format!(
        "cargo-allow-writer-surface-guard-{}",
        std::process::id()
    )))?;
    let base = &checkout.0;
    std::fs::create_dir(base.join(".git"))?;
    for surface in REQUIRED_SURFACES {
        let path = base.join(surface);
        std::fs::create_dir_all(path.parent().ok_or("surface path has no parent")?)?;
        std::fs::write(&path, "")?;
    }

    let resolved = inventory_workspace_root(base)?
        .ok_or("a repository checkout with every surface must be checked")?;
    assert_eq!(resolved, base.canonicalize()?);

    // Deleting any required surface from a repository checkout must fail, not
    // silently turn the tests into a no-op.
    for surface in REQUIRED_SURFACES {
        let path = base.join(surface);
        std::fs::remove_file(&path)?;
        match inventory_workspace_root(base) {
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
    std::fs::remove_dir(base.join(".git"))?;
    assert!(
        inventory_workspace_root(base)?.is_none(),
        "packaged checkout should skip repository-only inventory checks"
    );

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

    # 9. The backup wrappers are distinct writers, including imported aliases.
    backup = base / "backup"
    ledger, machine, markdown, lib = make_root(backup)
    lib.write_text("""
use effortless_repo_edit::{apply_single_target_preserving_backups, write_file_with_fresh_backup as save};
use effortless_repo_edit::apply_single_target_preserving_backups as apply;
fn cmd_add() { apply_single_target_preserving_backups(req, held, digest); }
fn cmd_propose() { apply_single_target_preserving_backups(req, held, digest); }
impl BootstrapFile {
    fn apply(&self) { apply_single_target_preserving_backups(req, held, digest); }
}
fn cmd_migrate() { apply_single_target_preserving_backups(req, held, digest); }
fn write_external_migrate_output_with_hook() { effortless_repo_edit::write_file_with_fresh_backup(path, bytes); }
fn aliases() { apply(req, held, digest); save(path, bytes); }
mod renamed {
    use effortless_repo_edit::{self as edit, write_file_with_fresh_backup as write_file};
    fn import() { edit::apply_single_target_preserving_backups(req, held, digest); write_file(p, b); }
}
mod memory {
    fn save() {}
    fn unrelated() { save(); }
}
#[cfg(test)]
fn fixture() { save(path, bytes); }
""", encoding="utf-8")
    lookalikes = lib.with_name("lookalikes.rs")
    lookalikes.write_text("""
use memory::{write_file_with_fresh_backup, write_file_with_fresh_backup as remember};
fn apply_single_target_preserving_backups() {}
fn unrelated() {
    // apply_single_target_preserving_backups(req, held, digest);
    let _ = "write_file_with_fresh_backup(path, bytes)";
    let _ = "use effortless_repo_edit::write_file_with_fresh_backup as pretend;";
    pretend(path, bytes);
    apply_single_target_preserving_backups();
    write_file_with_fresh_backup(path, bytes);
    object.write_file_with_fresh_backup(path, bytes);
    write_file_with_fresh_backup_copy(path, bytes);
    memory::apply_single_target_preserving_backups(req, held, digest);
    memory::effortless_repo_edit::write_file_with_fresh_backup(path, bytes);
    remember(path, bytes);
}
""", encoding="utf-8")
    held = "wrapper_apply_single_target_preserving_backups"
    fresh = "wrapper_write_file_with_fresh_backup"
    rows, artifact, errors = inventory.classify_for_root(backup, ledger)
    expected = {
        ("cmd_add", held), ("cmd_propose", held), ("impl BootstrapFile::apply", held),
        ("cmd_migrate", held), ("write_external_migrate_output_with_hook", fresh),
        ("aliases", held), ("aliases", fresh), ("import", held), ("import", fresh),
    }
    writers = [r for r in rows if r["production"]]
    actual = {(r["containing_item"], r["primitive_family"]) for r in writers}
    require(actual == expected and len(writers) == len(expected), f"backup writers: {actual}")
    for row in writers:
        kind = "aliased_canonical_wrapper_call" if row["containing_item"] == "aliases" or (
            row["containing_item"] == "import" and row["primitive_family"] == fresh
        ) else "canonical_wrapper_call"
        require(row["call_kind"] == kind and row["source_path"].endswith("/lib.rs"), f"wrong site: {row}")
    require(
        len(errors) == len(expected) == artifact["summary"]["unclassified_production_rows"],
        f"missing backup classifications must fail: {errors}",
    )
    require([(r["containing_item"], r["disposition"]) for r in rows if not r["production"]]
            == [("fixture", "NotShippedOrTestOnly")], "test backup escaped its gate")
    for row in writers:
        append_ledger(ledger, row["id"])
    _, errors = inventory.generate_inventory(backup, ledger, machine, markdown)
    require(not errors, f"classified backup writers failed: {errors}")

    # Moving the same call to a different item or file must leave its old ID stale.
    before = next(r["id"] for r in writers if r["containing_item"] == "cmd_add")
    ids = {r["id"] for r in writers}
    text = lib.read_text(encoding="utf-8")
    lib.write_text("\n" + text, encoding="utf-8")
    require(production_ids(backup) == ids, "line shift changed backup IDs")
    line = next(s for s in text.splitlines() if s.startswith("fn cmd_add("))
    for move_file in (False, True):
        if move_file:
            lib.write_text(text.replace(line, ""), encoding="utf-8")
            lib.with_name("moved.rs").write_text(
                "use effortless_repo_edit::apply_single_target_preserving_backups;\n" + line, encoding="utf-8"
            )
        else:
            lib.write_text(text.replace("fn cmd_add()", "fn moved()"), encoding="utf-8")
        artifact, errors = inventory.check_inventory(backup, ledger, machine, markdown)
        current = {r["id"] for r in artifact["rows"] if r["production"]}
        require(ids - current == {before} and len(current - ids) == 1, f"wrong IDs after move: {errors}")
        after, = current - ids
        require(
            artifact["summary"]["unclassified_production_rows"] == 1
            and any("stale disposition" in e and before in e for e in errors)
            and any("unclassified production writer" in e and after in e for e in errors),
            f"moved backup inherited another writer's disposition: {errors}",
        )

    # 10. The operator in the migration force branch survives use trees,
    # chained imports (including forward references), and expression keywords.
    scoped = base / "scoped"
    ledger, machine, markdown, lib = make_root(scoped)
    writer = "write_file_with_fresh_backup"
    direct = "effortless_repo_edit::" + writer
    for imports, expression in [
        (f"use effortless_repo_edit as edit; use edit::{writer} as save;", "save(p, b)"),
        (f"use edit::{{{writer} as save}}; use effortless_repo_edit as edit;", "save(p, b)"),
        ("use {" + direct + " as save};", "save(p, b)"),
        ("use ::{effortless_repo_edit::{self as edit, " + writer + " as save,}};", "save(p, b)"),
        ("", "match ::" + direct + "(p, b) { result => result }"),
        ("", "if ::" + direct + "(p, b).is_ok() { Ok(()) } else { unreachable!() }"),
        ("", "(::" + direct + ")(p, b)"),
    ]:
        lib.write_text(imports + "\nfn write_external_migrate_output_with_hook() { "
                       + expression + " }", encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(scoped, ledger)
        require(
            [(r["containing_item"], r["primitive_family"]) for r in rows]
            == [("write_external_migrate_output_with_hook", fresh)]
            and len(errors) == 1 and "unclassified production writer" in errors[0],
            f"lost migration writer: {imports} {expression}: {rows} {errors}",
        )

    # 11. Only the visible binding can earn the disposition. Keep the call
    # tokens, item, source path and occurrence identical while changing it.
    backup_import = f"use {direct} as save;"
    fs_import = "use std::fs::write as save;"
    call = "save(p, b);"
    run = "fn run() { " + call + " }"
    lib.write_text(backup_import + "\n" + run, encoding="utf-8")
    old_id, = production_ids(scoped)
    append_ledger(ledger, old_id)
    baseline, errors = inventory.generate_inventory(scoped, ledger, machine, markdown)
    require(not errors, f"scoped baseline failed: {errors}")
    committed = machine.read_bytes(), markdown.read_bytes()
    for text in [
        fs_import + " fn run() { { " + backup_import + " } " + call + " }",
        "#[cfg(test)] " + backup_import + "\n#[cfg(not(test))] " + fs_import + "\n" + run,
        "#[cfg(not(test))] " + fs_import + "\n#[cfg(test)] " + backup_import + "\n" + run,
        fs_import + " fn run() { #[cfg(test)] " + backup_import + " " + call + " }",
        backup_import + " fn run() { let save = std::fs::write; " + call + " }",
        backup_import + " fn run() { use std::{fs::{write as save}}; " + call + " }",
    ]:
        lib.write_text(text, encoding="utf-8")
        artifact, errors = inventory.generate_inventory(scoped, ledger, machine, markdown)
        row, = artifact["rows"]
        require(
            row["primitive_family"] == "fs_write" and row["id"] != old_id
            and row["normalized_call_sha256"] == baseline["rows"][0]["normalized_call_sha256"]
            and row["disposition"] is None
            and any("stale disposition" in e and old_id in e for e in errors)
            and any("unclassified production writer" in e and row["id"] in e for e in errors),
            f"wrong operator inherited a disposition: {text} {row} {errors}",
        )
        require(committed == (machine.read_bytes(), markdown.read_bytes()), "rewrote scoped artifacts")

    lib.write_text(f"""
{fs_import}
fn run() {{
    {call}
    {{ {call} {backup_import} }}
    {call}
    {{ let save = {direct}; {call} }}
    {{ fn save() {{}} save(); }}
    {{ use memory::write as save; {call} }}
}}
#[cfg(test)]
fn test_only() {{ {backup_import} {call} }}
""", encoding="utf-8")
    rows, _ = inventory.discover_rows(scoped)
    require(
        [(r["target_class"], r["primitive_family"]) for r in rows]
        == [("production", "fs_write"), ("production", fresh), ("production", "fs_write"),
            ("production", fresh), ("test", fresh)],
        f"lexical scopes leaked: {rows}",
    )

    lib.write_text(f"""
#[cfg(test)] {backup_import}
#[cfg(not(test))] {fs_import}
fn path() -> &'static std::path::Path {{ unreachable!() }}
fn run() {{
    #[cfg(test)] {{ {call} }}
    #[cfg(test)] let _ = {call}
    {call}
    let cleanup = || std::fs::remove_file(path());
    cleanup();
}}
#[cfg(unix)] use {direct} as platform_save;
#[cfg(unix)] #[test] fn platform_fixture() {{ platform_save(p, b); }}
""", encoding="utf-8")
    rows, _ = inventory.discover_rows(scoped)
    require(
        [(r["target_class"], r["primitive_family"]) for r in rows]
        == [("test", fresh), ("test", fresh), ("production", "fs_write"),
            ("production", "remove_file"), ("test", fresh)],
        f"cfg statement leaked, lifetime shadowed std, or closure counted twice: {rows}",
    )

    # 12. A conditional import or unknown callable may shadow the writer.
    # Neither discovery nor the retained reader may silently report success.
    for text in [
        '#[cfg(feature = "a")] ' + fs_import + '\n#[cfg(not(feature = "a"))] ' + backup_import + run,
        backup_import + " fn run(save: fn(P, B)) { " + call + " }",
        backup_import + " fn run() { let save = choose(); " + call + " }",
        "fn run() { let save = std::fs::write; let save = choose(); " + call + " }",
        "#[cfg(test)] " + backup_import + "\n" + run,
        backup_import + " fn run() { let f = |save: F| { " + call + " }; }",
        backup_import + " fn run() { if let Some(save) = option { " + call + " } }",
        backup_import + " fn run() { if let Some(save) = option && save(p, b) {} }",
        backup_import + " fn run() { match value { Some(save) => { " + call + " }, _ => {} } }",
    ]:
        lib.write_text(text, encoding="utf-8")
        for reader in (inventory.generate_inventory, inventory.check_inventory):
            artifact, errors = reader(scoped, ledger, machine, markdown)
            require(
                not artifact["rows"]
                and any("unresolved writer scope: crates/cargo-allow/src/lib.rs:" in e and "save" in e for e in errors)
                and any("stale disposition" in e and old_id in e for e in errors),
                f"unresolved writer was credited: {text} {errors}",
            )
        require(committed == (machine.read_bytes(), markdown.read_bytes()), "rewrote unresolved artifacts")
        try:
            inventory.discover_rows(scoped)
        except ValueError as error:
            require("unresolved writer scope" in str(error), f"unexpected discovery error: {error}")
        else:
            raise RuntimeError(f"ambiguous discovery succeeded: {text}")

    lib.write_text(backup_import + """
fn run() {
    match value {
        Some(save) => { save(p, b); }
        None => { save(other, bytes); }
    }
}
""", encoding="utf-8")
    rows, _, errors = inventory.classify_for_root(scoped, ledger)
    require(
        len(rows) == 1 and "other" in rows[0]["normalized_call_excerpt"]
        and rows[0]["primitive_family"] == fresh
        and sum("unresolved writer scope" in error for error in errors) == 1,
        f"pattern shadow escaped its arm: {rows} {errors}",
    )

    # 13. The shadowed name need not be called directly. An intermediate
    # alias must not carry an old disposition across a change of operator.
    imports = f"use {direct} as source; use effortless_repo_edit::write_file as ordinary;"
    forward = "let save = source; " + call
    for local, family in [("", fresh), ("let source = ordinary;", "wrapper_write_file")]:
        lib.write_text(imports + " fn run() { " + local + forward + " }", encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(scoped, ledger)
        row, = rows
        require(
            row["primitive_family"] == family
            and row["normalized_call_sha256"] == baseline["rows"][0]["normalized_call_sha256"]
            and (row["id"] == old_id) == (family == fresh)
            and bool(row["disposition"]) == (family == fresh)
            and (not errors if family == fresh else len(errors) == 2),
            f"forwarded writer changed identity: {row} {errors}",
        )
    for shadow in [
        "fn run() { let source = { let _ = source; ordinary }; ",
        "fn run() { let (source, _) = (ordinary, ()); ",
        "fn run() { let source; source = ordinary; ",
        "fn run(source: F) { ",
        "fn run(input: F) { let source = input; ",
    ]:
        lib.write_text(imports + shadow + forward + " }", encoding="utf-8")
        for reader in (inventory.generate_inventory, inventory.check_inventory):
            artifact, errors = reader(scoped, ledger, machine, markdown)
            require(
                not artifact["rows"] and any("unresolved writer scope" in e for e in errors)
                and any("stale disposition" in e and old_id in e for e in errors),
                f"indirect shadow inherited credit: {shadow} {artifact['rows']} {errors}",
            )
        require(committed == (machine.read_bytes(), markdown.read_bytes()), "rewrote shadow artifacts")

    # 14. An element attribute ends at its own comma, not the end of the
    # enclosing tuple or array. Commas in nested calls remain inside it.
    for left, right in [("(", ")"), ("[", "]")]:
        elements = "#[cfg(test)] save(p, nested(a, b)),\nsave(p, b),\n#[cfg(test)] save(q, b),"
        lib.write_text(backup_import + " fn run() { let _ = " + left + elements + right + "; }", encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(scoped, ledger)
        require(
            [r["target_class"] for r in rows] == ["test", "production", "test"]
            and rows[1]["id"] == old_id and not errors,
            f"cfg element escaped its boundary: {rows} {errors}",
        )
    lib.write_text(backup_import + """
fn run() {
    let _ = (#[cfg(test)] helper::<A, B>(save(x, y)),
             #[cfg(test)] |a, b| save(a, b),
             save(p, b));
}
""", encoding="utf-8")
    rows, _ = inventory.discover_rows(scoped)
    require([r["target_class"] for r in rows] == ["test", "test", "production"],
            f"inner commas ended a cfg gate: {rows}")

    # 15. A crate-relative import in a child sees the file's root binding.
    child = "mod child { use PREFIX; fn run() { fs::write(p, b); } }"
    for root, prefix in [
        ("use std::fs;", "super::fs"), ("use std::fs;", "crate::fs"),
        ("use std::fs as disk;", "crate::{disk as fs}"),
    ]:
        lib.write_text(root + child.replace("PREFIX", prefix), encoding="utf-8")
        rows, _ = inventory.discover_rows(scoped)
        require(
            [(r["primitive_family"], r["target_class"]) for r in rows] == [("fs_write", "production")],
            f"lost root import: {prefix} {rows}",
        )
    lib.write_text("mod fs { pub fn write() {} }" + child.replace("PREFIX", "crate::fs"), encoding="utf-8")
    require(not inventory.discover_rows(scoped)[0], "credited an unrelated crate::fs module")
    lib.write_text("use std::fs; mod child;", encoding="utf-8")
    lib.with_name("child.rs").write_text("use crate::fs; fn run() { fs::write(p, b); }", encoding="utf-8")
    rows, _, errors = inventory.classify_for_root(scoped, ledger)
    require(not rows and any("unresolved writer scope: crates/cargo-allow/src/child.rs" in e for e in errors),
            f"guessed a root binding from another file: {rows} {errors}")

    # 16. The first arm or field follows a brace, unlike later elements.
    gated = base / "elements"
    ledger, machine, markdown, lib = make_root(gated)
    write = 'std::fs::write("p", "x")'
    for body in [
        "match n { #[cfg(test)] 0 => W,\n_ => W, }",
        "match n { #[cfg(test)] 0 => { W }\n_ => W, }",
        "match n { #[cfg(test)] 0 => { Ok(()) }.and_then(|_| W),\n_ => W, }",
        "Record { #[cfg(test)] first: W,\nsecond: W }",
    ]:
        source = "fn run() { let _ = W;\nlet _ = " + body + ";\nlet _ = W; }"
        lib.write_text(source.replace("W", write), encoding="utf-8")
        rows, _ = inventory.discover_rows(gated)
        require([r["target_class"] for r in rows] == ["production", "test", "production", "production"],
                f"cfg escaped an arm or field: {body} {rows}")

    # 17. A crate glob can expose a root writer alias, but a nearer binding wins.
    root = "use std::fs::write as emit; "
    child = 'mod child { use IMPORT; fn run() { let _ = emit("p", "x"); } }'
    for path in ("super::*", "crate::*", "crate::emit"):
        lib.write_text(root + child.replace("IMPORT", path), encoding="utf-8")
        rows, _ = inventory.discover_rows(gated)
        require(len(rows) == 1 and rows[0]["primitive_family"] == "fs_write"
                and rows[0]["target_class"] == "production", f"lost glob writer: {path} {rows}")
    glob = child.replace("IMPORT", "crate::*")
    lib.write_text(root + glob.replace("fn run", "fn emit(_: &str, _: &str) {} fn run"), encoding="utf-8")
    require(not inventory.discover_rows(gated)[0], "glob overrode a local item")
    for source, hint in [
        (root + glob.replace("use crate", "#[cfg(selected)] use crate"), "emit"),
        ("fn run(n:u8) { match n { #[cfg(test)] 0 => if n == 0 {} "
         "1 if " + write + ".is_ok() => (), _ => () } }", "comma"),
    ]:
        lib.write_text(source, encoding="utf-8")
        _, errors = inventory.generate_inventory(gated, ledger, machine, markdown)
        require(any("unresolved writer scope" in e and hint in e for e in errors),
                f"ambiguous writer scope went unreported: {source} {errors}")

    # 18. A conditional shadow does not unconditionally hide a glob.
    # With disk enabled, emit writes the file. Without it the local item wins.
    disk = '#[cfg(feature = "disk")] '
    memory = '#[cfg(not(feature = "disk"))] '
    fallback = 'fn emit(_: &str, _: &str) {} '
    for path in ("crate::*", "super::*"):
        child = glob.replace("crate::*", path).replace("fn run", memory + fallback + "fn run")
        conditional = disk + root + child
        lib.write_text(conditional, encoding="utf-8")
        before = machine.read_bytes(), markdown.read_bytes()
        for reader in (inventory.generate_inventory, inventory.check_inventory):
            artifact, errors = reader(gated, ledger, machine, markdown)
            require(not artifact["rows"] and any("unresolved writer scope" in e and "emit" in e
                                                for e in errors), f"lost conditional writer: {errors}")
            require(before == (machine.read_bytes(), markdown.read_bytes()), "rewrote unresolved inventory")
        for guard, expected in [(disk, ["fs_write"]), (memory, [])]:
            lib.write_text(conditional.replace("fn run", guard + "fn run"), encoding="utf-8")
            rows, _, errors = inventory.classify_for_root(gated, ledger)
            require([r["primitive_family"] for r in rows] == expected
                    and all(r["production"] for r in rows)
                    and len(errors) == len(expected)
                    and all("unclassified production writer" in e for e in errors),
                    f"wrong feature branch: {guard} {rows} {errors}")

    # 19. An inline re-export or an opaque pattern must not silently
    # discard the feature-enabled operator either.
    bridge = "mod bridge { " + disk + "pub " + root + memory + "pub " + fallback + " } "
    run = 'fn run() { let _ = emit("p", "x"); }'
    for source in (
        bridge + "use bridge::*; " + run,
        bridge + "use bridge::emit; " + run,
        bridge + run.replace("emit", "bridge::emit"),
        'fn run() { if let Some(emit) = Some(std::fs::write) { let _ = emit("p", "x"); } }',
    ):
        lib.write_text(source, encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(gated, ledger)
        require(not rows and any("unresolved writer scope" in e and "emit" in e for e in errors),
                f"silently dropped possible writer: {source} {rows} {errors}")
    for source, expected in (
        (bridge + "use bridge::*; " + disk + run, ["fs_write"]),
        (bridge + "use bridge::emit; " + memory + run, []),
        (disk + root + 'fn run() { ' + disk + '{ let _ = emit("p", "x"); } }', ["fs_write"]),
        ("mod memory { pub fn write(_: &str, _: &str) {} } use memory::write as emit; " + run, []),
    ):
        lib.write_text(source, encoding="utf-8")
        rows, _ = inventory.discover_rows(gated)
        require([r["primitive_family"] for r in rows] == expected, f"wrong conditional alias: {source}")

    # 20. Use the actual backup operator behind a conditionally renamed import.
    # Counting the fallback would also let a non-writer inherit a disposition.
    switch = (
        "mod disk_ops { " + disk
        + "pub use effortless_repo_edit::write_file_with_fresh_backup as emit; "
        + memory + "pub " + fallback + "} use disk_ops::emit; "
    )
    for source, expected in (
        (switch + run, ["?"]),
        (switch + disk + run, [fresh]),
        (switch + memory + run, []),
        (switch + "fn run() { " + disk + "{ emit(p, b); } " + memory + "{ emit(p, b); } }", [fresh]),
        (switch + "fn run() { let save = emit; save(p, b); }", ["?"]),
        (switch + "fn run() { let mut save = emit; save(p, b); }", ["?"]),
        (switch + "fn run() { let (save, _) = (emit, ()); save(p, b); }", ["?"]),
        (switch + "fn run() { let save; save = emit; save(p, b); }", ["?"]),
        (switch + "fn run() { if let Some(save) = Some(emit) { save(p, b); } }", ["?"]),
        (switch + "fn run() { match Some(emit) { Some(save) => save(p,b), _ => () } }", ["?"]),
        (switch + "fn run() { for save in [emit] { save(p, b); } }", ["?"]),
    ):
        lib.write_text(source, encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(gated, ledger)
        actual = [r["primitive_family"] for r in rows]
        actual.extend("?" for e in errors if "unresolved writer scope" in e)
        require(actual == expected and len(errors) == len(expected)
                and all(r["production"] for r in rows), f"wrong backup scope: {source} {rows} {errors}")

    # 21. The same binding rules apply to associated functions, grouped
    # operators, explicit type arguments, and platform primitives.
    for source, expected in (
        (disk + root + disk + 'fn run(){ emit::<_,_>("p", b"x"); }', ["fs_write"]),
        ("use std::fs::File as Out; fn run(){ let mut f=Out::create(p)?; f.write_all(b); }",
         ["file_create", "file_write_all"]),
        ("type Out=std::fs::File; fn run(){ Out::create_new(p)?.set_len(0); }",
         ["file_create_new", "file_set_len"]),
        ("use std::fs::OpenOptions as O; fn run(){ O::new().write(true).open(p)?.set_len(0); }",
         ["open_options", "file_set_len"]),
        ("use std::io::Write as W; fn run(){ W::write_all(&mut f, b); }", ["file_write_all"]),
        ("use std::os::unix::fs::symlink; fn run(){ symlink(p,q); }", ["symlink"]),
        ("fn run(){ let _=(|| {let mut f=std::fs::File::create(p)?; f.write_all(b)})(); }",
         ["file_create", "file_write_all"]),
        ("fn run(){ let f=std::fs::File::create(p)?; { let f=memory(); f.write_all(b); } f.set_len(0); }",
         ["file_create", "file_set_len"]),
        ("struct File; fn run(){ File::create(p); }", []),
        ("mod mock { pub struct File; } use mock::File as Out; fn run(){ Out::create(p); }", []),
    ):
        lib.write_text(source, encoding="utf-8")
        rows, _ = inventory.discover_rows(gated)
        require(sorted(r["primitive_family"] for r in rows) == sorted(expected), f"wrong direct operator: {source} {rows}")

    # 22. An ordinary src module may ship under a test-like name.
    lib.write_text("mod output_tests;", encoding="utf-8")
    lib.with_name("output_tests.rs").write_text(root + run, encoding="utf-8")
    rows, _, errors = inventory.classify_for_root(gated, ledger)
    require(len(rows) == 1 and rows[0]["production"] and len(errors) == 1, "filename hid writer")
    append_ledger(ledger, rows[0]["id"])
    invalid = ledger.read_text(encoding="utf-8").replace(
        'disposition = "HeldMutationTarget"', 'disposition = ["HeldMutationTarget"]',
    )
    ledger.write_text(invalid, encoding="utf-8")
    _, errors = inventory.generate_inventory(gated, ledger, machine, markdown)
    require(any("invalid disposition" in e for e in errors), f"bad ledger accepted: {errors}")

    # 23. A factory's declaration cannot cover its separate read, create
    # and reopen callers. A staged handle is distinct from an I/O sink.
    downstream = base / "downstream"
    ledger, machine, markdown, lib = make_root(downstream)
    cache = downstream / "crates/allow-rust/src"
    cache.mkdir(parents=True)
    (cache / "scan_cache_store.rs").write_text("""
pub(super) fn cache_open_options() -> std::fs::OpenOptions { std::fs::OpenOptions::new() }
fn load() { cache_open_options().read(true).open(p); }
fn save() { cache_open_options().write(true).create_new(true).open(p); }
""", encoding="utf-8")
    (cache / "root_bound_scan_cache.rs").write_text("""
use crate::scan_cache_store::cache_open_options as options;
use rustix::fs::{mkdirat as make, openat};
fn bind() { options().write(true).open(p); make(d, n, mode); openat(d, n, flags, mode); }
""", encoding="utf-8")
    lib.write_text("""
struct Stage { file: std::fs::File }
fn save() {
    let mut stage = Stage { file };
    std::io::copy(&mut source, &mut stage.file)?;
    stage.file.set_permissions(perms)?;
    std::io::copy(&mut source, &mut std::io::sink())?;
}
fn cache_open_options() {}
fn other() { cache_open_options(); mock::mkdirat(p); }
""", encoding="utf-8")
    rows, _, errors = inventory.classify_for_root(downstream, ledger)
    require(sorted(r["primitive_family"] for r in rows) ==
            ["copy", "create_dir", "open_options", "open_options", "open_options", "open_options", "set_permissions"]
            and len(errors) == len(rows) == len({r["id"] for r in rows})
            and all("unclassified production writer" in e for e in errors),
            f"missing or misattributed downstream writer: {rows} {errors}")

    # 24. Moving a conditional writer to another file must not turn
    # an unresolved call into a successful zero-row inventory.
    separate = base / "separate"
    ledger, machine, markdown, lib = make_root(separate)
    child = lib.with_name("child.rs")
    exports = disk + "pub " + root + memory + "pub " + fallback
    before = machine.read_bytes(), markdown.read_bytes()
    for parent, source in (
        (exports + "mod child;", "use crate::*; " + run),
        (exports + "mod child;", "use super::emit as send; " + run.replace("emit", "send")),
        ("mod child; use child::emit; " + run, exports),
        ("mod child; " + run.replace("emit", "child::emit"), exports),
        ("mod bridge {" + exports + "} mod child;", "use crate::bridge::*; " + run),
    ):
        lib.write_text(parent, encoding="utf-8")
        child.write_text(source, encoding="utf-8")
        _, errors = inventory.generate_inventory(separate, ledger, machine, markdown)
        require(any("unresolved writer scope" in e for e in errors), f"lost cross-file alias: {parent}")
        require(before == (machine.read_bytes(), markdown.read_bytes()), "rewrote cross-file inventory")
    lib.write_text("pub " + fallback + "mod child;", encoding="utf-8")
    child.write_text("use crate::emit; " + run, encoding="utf-8")
    rows, _, errors = inventory.classify_for_root(separate, ledger)
    require(not rows and not errors, f"credited an unrelated function: {rows} {errors}")

    # 25. A caller can rename a writer that the other file exported under
    # its original name. Both CLI paths must preserve the old projections.
    cases = base / "review"
    ledger, machine, markdown, lib = make_root(cases)
    bridge = lib.with_name("bridge.rs")
    original = machine.read_bytes(), markdown.read_bytes()

    def refuses(reason):
        for reader in (inventory.generate_inventory, inventory.check_inventory):
            _, problems = reader(cases, ledger, machine, markdown)
            require(any("unresolved writer scope" in p for p in problems),
                    f"expected unresolved {reason}: {problems}")
            require(original == (machine.read_bytes(), markdown.read_bytes()),
                    f"rewrote evidence on unresolved {reason}")

    for target in ("std::fs::write", "effortless_repo_edit::write_file_with_fresh_backup"):
        leaf = target.split("::")[-1]
        bridge.write_text(disk + f"pub use {target}; " + memory +
                          f"pub fn {leaf}(_: &str, _: &str) {{}}", encoding="utf-8")
        lib.write_text(f"mod bridge; use crate::bridge::{leaf} as emit; " + run, encoding="utf-8")
        refuses("caller rename " + leaf)
        bridge.write_text(f"pub fn {leaf}(_: &str, _: &str) {{}}", encoding="utf-8")
        require(not inventory.discover_rows(cases)[0], f"credited a stub for {leaf}")
    bridge.write_text("pub use std::fs::*;", encoding="utf-8")
    lib.write_text("mod bridge; use bridge::write as emit; " + run, encoding="utf-8")
    refuses("cross-file filesystem glob")
    forward = lib.with_name("forward.rs")
    forward.write_text("pub use crate::bridge::*;", encoding="utf-8")
    lib.write_text("mod bridge; mod forward; use forward::write as emit; " + run, encoding="utf-8")
    refuses("forwarded filesystem glob")
    forward.unlink()
    bridge.write_text("pub use std::fs as backend;", encoding="utf-8")
    lib.write_text("mod bridge; use bridge::backend as disk; use disk::*; fn save(){write(p,b);}",
                   encoding="utf-8")
    refuses("renamed external filesystem glob")
    bridge.write_text("pub type Dest = std::fs::File;", encoding="utf-8")
    lib.write_text("mod bridge; use bridge::Dest; fn save(out:&mut Dest){out.write_all(b);}",
                   encoding="utf-8")
    refuses("external file type")
    bridge.unlink()

    # 26. The binding or declared field type identifies the receiver.
    methods = "out.write_all(b); out.set_len(1); std::io::copy(src, out);"
    for body in (
        "fn save(out: &mut std::fs::File) {" + methods + "}",
        "fn save(out: &mut (std::fs::File)) {" + methods + "}",
        "use std::fs::File as Disk; fn save(out: &mut Disk) {" + methods + "}",
        "type Disk = std::fs::File; fn save(mut out: Disk) {" + methods + "}",
        "use std::fs::File; struct Slot { dest: File } impl Slot { fn save(&mut self) {"
        + methods.replace("out", "self.dest") + "}}",
        "struct Slot { dest: std::fs::File } fn save(s: &mut Slot) {"
        + methods.replace("out", "s.dest") + "}",
        "struct Slot<'a>{dest: &'a mut std::fs::File} impl<'a> Slot<'a> {fn save(&mut self) {"
        + "let out = &mut self.dest;" + methods + "}}",
        "struct Slot(std::fs::File); impl Slot {fn save(&mut self) {"
        + methods.replace("out", "self.0") + "}}",
    ):
        lib.write_text(body, encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(cases, ledger)
        require(sorted(r["primitive_family"] for r in rows) == ["copy", "file_set_len", "file_write_all"]
                and all(r["production"] for r in rows) and len(errors) == 3
                and all("unclassified production writer" in e for e in errors), f"typed file: {body} {errors}")
    for body in (
        "struct File; fn save(out: &mut File) {" + methods + "}",
        "fn save(out: &mut Vec<u8>) {" + methods + "}",
        "fn save(out: &mut std::fs::File) {let mut out = Vec::new(); out.write_all(b);}",
        "struct Slot { dest: Vec<u8> } fn save(s: &mut Slot) {s.dest.write_all(b);}",
    ):
        lib.write_text(body, encoding="utf-8")
        require(not inventory.discover_rows(cases)[0], f"credited a non-file: {body}")
    lib.write_text(disk + "use std::fs::File as Dest; " + memory +
                   "type Dest = Vec<u8>; fn save(out:&mut Dest){out.write_all(b);}", encoding="utf-8")
    refuses("competing file types")
    lib.write_text("struct Sink { " + disk + "dest: std::fs::File, " + memory +
                   "dest: Vec<u8> } impl Sink {fn save(&mut self){self.dest.write_all(b);}}",
                   encoding="utf-8")
    refuses("competing field types")
    lib.write_text("fn save(slot:&mut remote::Slot){slot.dest.write_all(b);}", encoding="utf-8")
    refuses("opaque record field")

    # 27. A source module named build.rs can ship. Even a configured Cargo
    # build entry can also be included in the normal product module graph.
    manifest = lib.parent.parent / "Cargo.toml"
    entry = lib.with_name("build.rs")
    entry.write_text('pub fn save(){std::fs::write("p","x");}', encoding="utf-8")
    for cfg, declaration, expected in (
        ("", "mod build;", "production"),
        ("", "#[cfg(test)] mod build;", "test"),
        ('build = "src/build.rs"', "", "build"),
        ('build = "src/build.rs"', "mod build;", "production"),
        ('build = "src/build.rs"\n[lib]\npath = "src/build.rs"', "", "production"),
        ("build = false", "", "production"),
    ):
        manifest.write_text('[package]\nname = "cargo-allow"\n' + cfg, encoding="utf-8")
        lib.write_text(declaration, encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(cases, ledger)
        require([r["target_class"] for r in rows] == [expected]
                and len(errors) == int(expected == "production"), f"build route: {cfg} {rows}")
    custom = lib.with_name("entry.rs")
    custom.write_text("mod build;", encoding="utf-8")
    for target in ("[lib]", "[[bin]]"):
        manifest.write_text('[package]\nname="cargo-allow"\nbuild="src/build.rs"\n' +
                            target + '\nname="cli"\npath="src/entry.rs"', encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(cases, ledger)
        require([r["target_class"] for r in rows] == ["production"] and len(errors) == 1,
                f"lost a module of a custom Cargo target: {target}")
    custom.unlink()
    entry.rename(manifest.parent / "build.rs")
    manifest.write_text('[package]\nname="cargo-allow"', encoding="utf-8")
    require([r["target_class"] for r in inventory.discover_rows(cases)[0]] == ["build"],
            "package build script lost its class")
    manifest.write_text('[package', encoding="utf-8")
    refuses("invalid Cargo manifest")
    manifest.unlink()
    (manifest.parent / "build.rs").unlink()

    # 28. Filesystem globs are namespace-specific and can be shadowed.
    for source, expected in (
        ("use std::fs::*; fn save(){write(p,b);}", ["fs_write"]),
        ("use std::os::unix::fs::*; fn save(){symlink(a,b);}", ["symlink"]),
        ("use std::os::windows::fs as win; use win::*; fn save(){symlink_dir(a,b);symlink_file(a,b);}",
         ["symlink", "symlink"]),
        ("use rustix::fs::*; fn save(){mkdirat(fd,p,mode);}", ["create_dir"]),
        ("use std::fs::*; fn write(){} fn save(){write();}", []),
        ("mod memory {pub fn write(){}} use memory::*; fn save(){write();}", []),
    ):
        lib.write_text(source, encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(cases, ledger)
        require([r["primitive_family"] for r in rows] == expected and len(errors) == len(expected),
                f"glob resolution: {source} {rows} {errors}")
    lib.write_text(disk + "use std::os::unix::fs::*; " + memory +
                   "fn symlink(a:A,b:B){} fn save(){symlink(a,b);}", encoding="utf-8")
    refuses("conditional platform glob")

    # 29. Angle-qualified calls retain the type, trait and lexical bindings.
    qualified = """use std::{fs::File as Dest, io::prelude::Write as Put};
fn save(path: &str) -> std::io::Result<()> {
    let mut out = <std::fs::File>::create::<&str>(path)?;
    <std::fs::File as std::io::Write>::write_all(&mut out, b"x")?;
    (<Dest as Put>::write)(&mut out, b"x")?;
    <Dest as Put>::write_fmt(&mut out, format_args!("x"))?;
    <Dest>::set_len(&out, 0)?;
    <Dest>::set_permissions(&out, out.metadata()?.permissions())?;
    (<Dest>::create_new)(path)?.set_len(0)?;
    <Dest>::options().write(true).open(path)?;
    <std::fs::OpenOptions>::new().write(true).open(path)?;
    out.set_len(1)
}"""
    expected = ["file_create", "file_write_all", "file_write", "file_write_fmt", "file_set_len",
                "set_permissions", "file_create_new", "file_set_len", "file_options", "open_options",
                "file_set_len"]
    for prefix, role in (("", "production"), (disk, "production"), ("#[cfg(test)]", "test")):
        lib.write_text(prefix + " mod q {" + qualified + "}", encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(cases, ledger)
        require([r["primitive_family"] for r in rows] == expected
                and all(r["target_class"] == role for r in rows)
                and len(errors) == (len(expected) if role == "production" else 0)
                and all("unclassified production writer" in e for e in errors),
                f"qualified File/Write: {prefix} {rows} {errors}")
        require(rows[1]["normalized_call_excerpt"].startswith("< std :: fs :: File as "),
                "qualified call identity lost the type")
    lib.write_text("""struct File; impl File { fn create() {} }
trait Write { fn write_all(); }
impl Write for std::fs::File { fn write_all() {} }
fn memory() {
    <File>::create();
    <std::fs::File as Write>::write_all();
    let _ = <Vec<u8> as std::io::Write>::write_all(&mut Vec::new(), b"x");
}""", encoding="utf-8")
    require(not inventory.discover_rows(cases)[0], "credited a local type, trait or in-memory sink")
    lib.write_text("""trait Sink {fn put(&mut self);}
impl Sink for std::fs::File {
    fn put(&mut self) { let _ = <Self as std::io::Write>::write_all(self, b"x"); }
}""", encoding="utf-8")
    require([r["primitive_family"] for r in inventory.discover_rows(cases)[0]] == ["file_write_all"],
            "lost qualified File receiver inside an impl")
    for source in (
        disk + "use std::fs::File as Dest; " + memory + "struct Dest; fn f(){ <Dest>::create(p); }",
        disk + "use std::io::Write as Put; " + memory + "trait Put {} "
        "fn f(){ <std::fs::File as Put>::write_all(out,b); }",
        "fn f(out:&mut std::fs::File){ <_ as std::io::Write>::write_all(out,b); }",
    ):
        lib.write_text(source, encoding="utf-8")
        refuses("ambiguous qualified writer")

    # 30. An inline module owns a directory and passes its test gate down to
    # external children. A reachable product route wins over test/build routes.
    outer = lib.parent / "outer"
    outer.mkdir()
    child = outer / "child.rs"
    child.write_text('pub fn save(){let _=std::fs::write("p","x");} fn main(){}', encoding="utf-8")
    product = "pub mod outer { pub(crate) mod child; }"
    gated = '#[cfg(test)] #[path="outer/child.rs"] mod helper; '
    for declaration, build, role in (
        (product, True, "production"),
        (disk + product, True, "production"),
        (gated + product, False, "production"),
        (product + gated, False, "production"),
        ("#[cfg(test)] " + product, False, "test"),
        ("mod outer { #![cfg(test)] mod child; }", False, "test"),
        ("mod outer { #[cfg(test)] mod child; }", False, "test"),
        ('#[path="outer"] mod a { #[path="child.rs"] mod b; }', True, "production"),
        ("", True, "build"),
    ):
        manifest.write_text('[package]\nname="cargo-allow"\n' +
                            ('build="src/outer/child.rs"' if build else ''), encoding="utf-8")
        lib.write_text(declaration, encoding="utf-8")
        rows, _, errors = inventory.classify_for_root(cases, ledger)
        require([r["target_class"] for r in rows] == [role]
                and len(errors) == int(role == "production")
                and all("unclassified production writer" in e for e in errors),
                f"nested module: {declaration} {rows} {errors}")
    manifest.unlink()
    nested = outer / "nested" / "child"
    nested.mkdir(parents=True)
    child.rename(nested / "mod.rs")
    lib.write_text("#[cfg(test)] mod outer { mod nested { mod child; } }", encoding="utf-8")
    require([r["target_class"] for r in inventory.discover_rows(cases)[0]] == ["test"],
            "lost nested test gate on mod.rs")
    nested.with_suffix(".rs").write_text("", encoding="utf-8")
    refuses("two possible child paths")
    nested.with_suffix(".rs").unlink()
    lib.write_text('mod outer { mod nested { #[cfg_attr(test, path="other.rs")] mod child; } }',
                   encoding="utf-8")
    refuses("conditional module path")
    # 31. Both relative and rooted paths through an inline module retain
    # evidence of an external File alias. A memory sink has no such export.
    (nested / "mod.rs").unlink()
    for file, decl in (("child.rs", "pub mod child;"), ("route.rs", '#[path="route.rs"] pub mod child;')):
        for prefix, owner, inside in (
            ("", "outer::child::Dest", False),
            ("", "self::outer::child::Dest", False),
            ("use outer::child::Dest;", "Dest", False),
            ("use child::Dest;", "Dest", True),
            ("", "child::Dest", True),
        ):
            call = prefix + f'fn f(out:&mut {owner}) {{ let _=<{owner} as std::io::Write>::write_all(out,b"x"); }}'
            lib.write_text("mod outer {" + decl + (call + "}" if inside else "}" + call), encoding="utf-8")
            (outer / file).write_text("pub type Dest=std::fs::File;", encoding="utf-8")
            refuses("qualified type reached through an inline path")
            (outer / file).write_text("pub type Dest=Vec<u8>;", encoding="utf-8")
            require(not inventory.discover_rows(cases)[0], "credited a cross-file memory sink")
        (outer / file).unlink()

    # 32. Re-exporting an external type or trait must not re-root child
    # at the caller. The sibling child below deliberately has the same name.
    sibling = lib.with_name("child.rs")
    file_alias = "pub type Dest = std::fs::File;"
    vector_alias = "pub type Dest = Vec<u8>;"
    call = """use outer::Sink;
fn record(out: &mut Sink) { let _ = <Sink as std::io::Write>::write_all(out, &[]); }"""
    for declaration, source in (
        ("mod child; pub use self::child::Dest as Sink;", child),
        ("mod nested { mod child; pub use child::Dest as Out; } pub use nested::Out as Sink;",
         nested.with_suffix(".rs")),
    ):
        lib.write_text("mod child; mod outer {" + declaration + "}" + call, encoding="utf-8")
        sibling.write_text(vector_alias, encoding="utf-8")
        for alias in (file_alias, disk + file_alias + memory + vector_alias):
            source.write_text(alias, encoding="utf-8")
            refuses("re-exported external File")
        sibling.write_text(file_alias, encoding="utf-8")
        source.write_text(vector_alias, encoding="utf-8")
        require(not inventory.discover_rows(cases)[0], "looked up child in the caller")
        source.unlink()
    sibling.unlink()
    child.write_text(file_alias, encoding="utf-8")
    lib.write_text("""mod outer { pub mod child; pub use child as stream; }
use outer::stream::*;
fn record(out: &mut Dest) { let _ = <Dest as std::io::Write>::write_all(out, &[]); }""",
                   encoding="utf-8")
    refuses("external module alias in a caller glob")
    lib.write_text("mod outer { mod child; pub use child::*; } mod caller;", encoding="utf-8")
    caller = lib.with_name("caller.rs")
    caller.write_text("""use crate::outer::Dest as Sink;
use std::io::Write;
pub fn record(out: &mut Sink) { let _ = out.write_all(&[]); }""", encoding="utf-8")
    refuses("typed receiver imported from a re-exporting module")
    child.write_text(vector_alias, encoding="utf-8")
    require(not inventory.discover_rows(cases)[0], "credited a memory re-export")
    caller.unlink()
    child.write_text("pub use std::io::Write as Emit;", encoding="utf-8")
    lib.write_text("""mod outer { mod child; pub use child::Emit as Put; }
use outer::Put;
fn record(out: &mut std::fs::File) { let _ = <std::fs::File as Put>::write_all(out, &[]); }""",
                   encoding="utf-8")
    refuses("re-exported external Write")

print("writer surface inventory: 32 sentinel controls passed")
"###;

#[test]
fn writer_inventory_drift_sentinels_fail_closed() -> Result<(), Box<dyn Error>> {
    let Some(root) = workspace_root()? else {
        return Ok(());
    };
    // Pass the harness over stdin so it fits on Windows too.
    let mut child = python_command()?
        .args(["-I", "-B", "-W", "error", "-"])
        .arg(root.join("scripts/writer-surface-inventory.py"))
        .current_dir(&root)
        .env_remove("GH_TOKEN")
        .env_remove("GITHUB_TOKEN")
        .env_remove("CARGO_REGISTRY_TOKEN")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = child
        .stdin
        .take()
        .ok_or("missing inventory harness stdin")?;
    let sent = input.write_all(SENTINEL_HARNESS.as_bytes());
    drop(input);
    let output = child.wait_with_output()?;
    require_python_success(&output, "writer surface inventory sentinel controls")?;
    sent?;
    Ok(())
}
