use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const EXPECTED_CARGO_ALLOW_CRATES: &[&str] = &[
    "allow-core",
    "allow-policy",
    "allow-policy-legacy",
    "allow-inventory",
    "allow-files",
    "allow-rust",
    "allow-match",
    "allow-report",
    "allow-diff",
    "cargo-allow",
];

const EXPECTED_SHARED_PREREQUISITES: &[(&str, &str)] = &[
    ("effortless-repo-protocol", "0.1.0"),
    ("effortless-repo-snapshot", "0.1.0"),
    ("effortless-repo-edit", "0.1.1"),
];

fn require(cond: bool, msg: &str) -> Result<(), io::Error> {
    if !cond {
        Err(io::Error::other(msg))
    } else {
        Ok(())
    }
}

#[test]
fn release_package_metadata_and_topology_alignment() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }

    let root_toml_content = fs::read_to_string(root.join("Cargo.toml"))?;
    let root_toml: toml::Value = toml::from_str(&root_toml_content)?;
    let root_json = serde_json::to_value(&root_toml)?;

    let workspace_version = root_json
        .pointer("/workspace/package/version")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| io::Error::other("missing workspace package version"))?;

    for crate_name in EXPECTED_CARGO_ALLOW_CRATES {
        let manifest_path = root.join("crates").join(crate_name).join("Cargo.toml");
        require(
            manifest_path.exists(),
            &format!(
                "manifest must exist for {crate_name}: {}",
                manifest_path.display()
            ),
        )?;
        let crate_content = fs::read_to_string(&manifest_path)?;
        let crate_toml: toml::Value = toml::from_str(&crate_content)?;
        let crate_json = serde_json::to_value(&crate_toml)?;

        let pkg_version = crate_json
            .pointer("/package/version")
            .and_then(serde_json::Value::as_str);
        let pkg_version_workspace = crate_json
            .pointer("/package/version/workspace")
            .and_then(serde_json::Value::as_bool);

        if let Some(v) = pkg_version {
            require(
                v == workspace_version,
                &format!(
                    "crate {crate_name} explicit version must equal workspace version {workspace_version}"
                ),
            )?;
        } else {
            require(
                pkg_version_workspace == Some(true),
                &format!("crate {crate_name} must inherit workspace version"),
            )?;
        }
    }

    for &(shared_name, expected) in EXPECTED_SHARED_PREREQUISITES {
        let manifest_path = root.join("crates").join(shared_name).join("Cargo.toml");
        require(
            manifest_path.exists(),
            &format!(
                "manifest must exist for {shared_name}: {}",
                manifest_path.display()
            ),
        )?;
        let crate_content = fs::read_to_string(&manifest_path)?;
        let crate_toml: toml::Value = toml::from_str(&crate_content)?;
        let crate_json = serde_json::to_value(&crate_toml)?;
        let pkg_version = crate_json
            .pointer("/package/version")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| io::Error::other(format!("missing version for {shared_name}")))?;
        require(
            pkg_version == expected,
            &format!("expected {shared_name} {expected}, found {pkg_version}"),
        )?;
        let pin = format!("={expected}");
        require(
            root_json
                .pointer(&format!("/workspace/dependencies/{shared_name}/version"))
                .and_then(serde_json::Value::as_str)
                == Some(pin.as_str()),
            &format!("workspace must select {shared_name} {pin}"),
        )?;
    }

    Ok(())
}

#[test]
fn exact_internal_dependency_pinning_in_workspace() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }

    let root_toml_content = fs::read_to_string(root.join("Cargo.toml"))?;
    let root_toml: toml::Value = toml::from_str(&root_toml_content)?;
    let root_json = serde_json::to_value(&root_toml)?;

    let deps = root_json
        .pointer("/workspace/dependencies")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| io::Error::other("missing [workspace.dependencies]"))?;

    for crate_name in EXPECTED_CARGO_ALLOW_CRATES {
        if *crate_name == "cargo-allow" {
            continue;
        }
        let dep = deps.get(*crate_name).ok_or_else(|| {
            io::Error::other(format!("missing {crate_name} in [workspace.dependencies]"))
        })?;
        let version_str = dep
            .get("version")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| io::Error::other(format!("missing version for {crate_name}")))?;

        require(
            version_str.starts_with('='),
            &format!(
                "internal dependency {crate_name} version must be exact '=' pinned, got: {version_str}"
            ),
        )?;
    }

    Ok(())
}

#[test]
fn receipt_schemas_accept_the_writer_patch_and_historical_receipts() -> Result<(), Box<dyn Error>> {
    use serde_json::{Value, json};

    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    let schema = |name: &str| -> Result<jsonschema::Validator, Box<dyn Error>> {
        let path = root.join(format!("docs/schemas/{name}.v1.schema.json"));
        let document: Value = serde_json::from_slice(&fs::read(path)?)?;
        Ok(jsonschema::validator_for(&document)?)
    };
    let docs = schema("final-package-docs")?;
    let mut receipt: Value = serde_json::from_slice(&fs::read(
        root.join("docs/dogfood/receipts/final-package-docs.receipt.json"),
    )?)?;
    require(
        docs.is_valid(&receipt),
        "the retained receipt must remain readable",
    )?;
    *receipt
        .pointer_mut("/shared_prerequisites/2/version")
        .ok_or("missing writer")? = json!("0.1.1");
    require(docs.is_valid(&receipt), "docs rejected the writer patch")?;
    *receipt
        .pointer_mut("/shared_prerequisites/0/version")
        .ok_or("missing protocol")? = json!("0.1.1");
    require(
        !docs.is_valid(&receipt),
        "docs accepted an unselected protocol patch",
    )?;

    // Exercise the publisher's real nested rows, including checksum prefixes.
    let python = if cfg!(windows) { "python" } else { "python3" };
    let output = std::process::Command::new(python)
        .args([
            "-B",
            "scripts/test-release-topology-publisher.py",
            "--shared-receipt-fixture",
        ])
        .current_dir(&root)
        .output()?;
    require(
        output.status.success(),
        &String::from_utf8_lossy(&output.stderr),
    )?;
    let mut candidate: Value = serde_json::from_slice(&output.stdout)?;
    let shared = schema("shared-package-candidate")?;
    require(
        shared.is_valid(&candidate),
        "schema rejected the publisher's candidate",
    )?;
    *candidate
        .pointer_mut("/rows/0/version")
        .ok_or("missing protocol")? = json!("0.1.1");
    require(
        !shared.is_valid(&candidate),
        "schema allowed an unselected protocol patch",
    )?;
    *candidate
        .pointer_mut("/rows/0/version")
        .ok_or("missing protocol")? = json!("0.1.0");
    *candidate
        .pointer_mut("/rows/0/local_checksum")
        .ok_or("missing checksum")? = json!("a".repeat(64));
    require(
        !shared.is_valid(&candidate),
        "a new candidate needs canonical checksums",
    )?;
    *candidate
        .pointer_mut("/rows/2/version")
        .ok_or("missing writer")? = json!("0.1.0");
    require(
        shared.is_valid(&candidate),
        "bare historical digests must remain readable",
    )?;
    Ok(())
}

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates_dir = manifest_dir
        .parent()
        .ok_or_else(|| io::Error::other("cargo-allow manifest has no crates parent"))?;
    let root = crates_dir
        .parent()
        .ok_or_else(|| io::Error::other("cargo-allow crates directory has no repository parent"))?;
    Ok(root.to_path_buf())
}
