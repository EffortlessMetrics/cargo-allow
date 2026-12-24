use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[test]
fn topology_v2_binds_published_checksums_and_identifies_the_pending_patch()
-> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }

    let topology_content =
        fs::read_to_string(root.join("policy/product-package-topology-v2.toml"))?;
    let topology: toml::Value = toml::from_str(&topology_content)?;
    let topology_json = serde_json::to_value(&topology)?;

    let rows = topology_json
        .pointer("/package")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| io::Error::other("missing package table in topology v2"))?;

    let mut cargo_allow_count = 0;
    let mut shared_count = 0;
    let mut pending = Vec::new();

    for row in rows {
        let is_candidate = matches!(
            row.get("candidate_inclusion")
                .and_then(serde_json::Value::as_bool),
            Some(true)
        );
        if !is_candidate {
            continue;
        }

        let field = |key: &str| row.get(key).and_then(serde_json::Value::as_str);
        match field("product_family") {
            Some("cargo-allow") => cargo_allow_count += 1,
            Some("shared") => {
                shared_count += 1;
                if field("publication_state") == Some("UnpublishedInternal") {
                    if row.get("expected_registry_checksum").is_some() {
                        return Err(
                            io::Error::other("unpublished row has a registry checksum").into()
                        );
                    }
                    pending.push((field("cargo_package_name"), field("package_version")));
                } else if let Some(cs) = field("expected_registry_checksum") {
                    if field("publication_state") != Some("Published")
                        || !cs.strip_prefix("sha256:").is_some_and(|hex| {
                            hex.len() == 64
                                && hex
                                    .bytes()
                                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                        })
                    {
                        return Err(io::Error::other("malformed shared checksum").into());
                    }
                } else {
                    return Err(io::Error::other(
                        "shared prerequisite row missing expected_registry_checksum",
                    )
                    .into());
                }
            }
            _ => {}
        }
    }

    if cargo_allow_count != 10 || shared_count != 3 {
        return Err(io::Error::other("expected 10 final and 3 shared rows").into());
    }
    if pending != [(Some("effortless-repo-edit"), Some("0.1.1"))] {
        return Err(
            io::Error::other(format!("unexpected pending prerequisites: {pending:?}")).into(),
        );
    }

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
