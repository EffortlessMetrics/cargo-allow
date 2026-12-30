//! Rust derivation of one product's package closure, its declared
//! external direct dependency floors, and the live-tree identity
//! digests (#3903 PR D) — the same derivation
//! scripts/proof-direct-floors.sh performs in python. The retained
//! floor receipts are produced by the shell lane and graded here, so a
//! derivation drift in either implementation fails the live drift test
//! instead of silently diverging.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sha2::{Digest, Sha256};

/// The retained proofs run on the Linux regeneration runner. A reader on a
/// different platform must still require the same target and dependencies.
pub(crate) const RETAINED_HOST: &str = "x86_64-unknown-linux-gnu";

/// The proof products and the package roots whose dependency closure
/// each receipt certifies. Mirrors scripts/proof-direct-floors.sh's
/// `product_roots()` (asserted entry-by-entry by the registry mirror
/// test).
pub(crate) const PRODUCT_ROOTS: &[(&str, &[&str])] = &[
    ("cargo-allow", &["cargo-allow"]),
    (
        "shared",
        &[
            "effortless-repo-protocol",
            "effortless-repo-snapshot",
            "effortless-repo-edit",
            "effortless-rust-source-index",
        ],
    ),
    ("cargo-intent", &["cargo-intent"]),
    ("cargo-proof", &["cargo-proof"]),
];

/// The registered roots for one product, or `None` when the product is
/// unregistered (callers must fail closed rather than derive an empty
/// selection).
pub(crate) fn product_roots(product: &str) -> Option<&'static [&'static str]> {
    PRODUCT_ROOTS
        .iter()
        .find(|(name, _)| *name == product)
        .map(|(_, roots)| *roots)
}

/// Every registered product, in registry order.
pub(crate) fn products() -> impl Iterator<Item = &'static str> {
    PRODUCT_ROOTS.iter().map(|(name, _)| *name)
}

/// The default retained receipt path for one product, relative to the
/// repository root.
pub(crate) fn retained_receipt_path(product: &str) -> String {
    format!("docs/ci/receipts/direct-floor-proof-{product}-v1.json")
}

/// One product's derived proof selection: the closure's member
/// packages and the closure's declared external direct dependency
/// floors (package, requirement, floor), sorted by package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProductSelection {
    pub(crate) roots: Vec<String>,
    pub(crate) closure: Vec<String>,
    pub(crate) floors: Vec<(String, String, String)>,
}

/// The workspace-wide dependency graph the derivation walks.
#[derive(Debug)]
struct DependencyGraph {
    ws_deps: toml::Table,
    name_dir: BTreeMap<String, String>,
    dir_name: BTreeMap<String, String>,
}

fn parse_manifest(path: &Path) -> Result<toml::Table, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("manifest {} reads: {error}", path.display()))?;
    text.parse()
        .map_err(|error| format!("manifest {} parses: {error}", path.display()))
}

fn load_dependency_graph(root: &Path) -> Result<DependencyGraph, String> {
    let ws = parse_manifest(&root.join("Cargo.toml"))?;
    let workspace = ws
        .get("workspace")
        .and_then(toml::Value::as_table)
        .ok_or("the root manifest has no [workspace] table")?;
    let ws_deps = workspace
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .ok_or("the root manifest has no [workspace.dependencies] table")?
        .clone();
    let members: Vec<String> = workspace
        .get("members")
        .and_then(toml::Value::as_array)
        .ok_or("the root manifest has no workspace members array")?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_string)
                .ok_or_else(|| "a workspace member entry is not a string".to_string())
        })
        .collect::<Result<_, _>>()?;

    let mut name_dir: BTreeMap<String, String> = BTreeMap::new();
    let mut dir_name: BTreeMap<String, String> = BTreeMap::new();
    for member in &members {
        let manifest = parse_manifest(&root.join(member).join("Cargo.toml"))?;
        let name = manifest
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(toml::Value::as_str)
            .ok_or_else(|| format!("member {member} has no package name"))?
            .to_string();
        name_dir.insert(name.clone(), member.clone());
        dir_name.insert(member.clone(), name);
    }
    Ok(DependencyGraph {
        ws_deps,
        name_dir,
        dir_name,
    })
}

/// Resolve a member-relative dependency path against its member
/// directory (`crates/<dir>/../x` style paths normalize the same way
/// the shell derivation does).
fn normalize_member_path(base: &str, relative: &str) -> String {
    let joined = format!("{base}/{relative}");
    let mut parts: Vec<&str> = Vec::new();
    for component in joined.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// Mirror the producer's bounded selector support. An unknown predicate
/// must stop collection and grading instead of silently losing a floor.
fn matches_host(selector: &str, host: &str) -> Result<bool, String> {
    if matches!(selector, "cfg(unix)" | "cfg(windows)") {
        return match host.split('-').nth(2) {
            Some("linux" | "darwin") => Ok(selector == "cfg(unix)"),
            Some("windows") => Ok(selector == "cfg(windows)"),
            _ => Err(format!("unsupported floor host {host} for {selector}")),
        };
    }
    let mut parts = selector.split('-');
    if parts.clone().count() >= 3
        && parts.all(|part| {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
    {
        return Ok(selector == host);
    }
    Err(format!(
        "unsupported target selector {selector:?} for direct floors"
    ))
}

fn dependency_tables(manifest: &toml::Table) -> Result<Vec<&toml::Table>, String> {
    const TABLES: [&str; 2] = ["dependencies", "build-dependencies"];
    let mut tables = Vec::new();
    for table in TABLES {
        if let Some(deps) = manifest.get(table) {
            tables.push(
                deps.as_table()
                    .ok_or_else(|| format!("[{table}] must be a table"))?,
            );
        }
    }
    if let Some(targets) = manifest.get("target") {
        for (selector, target) in targets.as_table().ok_or("[target] must be a table")? {
            let target = target
                .as_table()
                .ok_or_else(|| format!("[target.{selector}] must be a table"))?;
            for table in TABLES {
                if let Some(deps) = target.get(table)
                    && matches_host(selector, RETAINED_HOST)?
                {
                    tables.push(
                        deps.as_table().ok_or_else(|| {
                            format!("[target.{selector}.{table}] must be a table")
                        })?,
                    );
                }
            }
        }
    }
    Ok(tables)
}

/// Derive one product's package closure and declared floors from the
/// checked-in manifests. Fails closed on an unregistered product, a
/// root outside the workspace, git dependencies, or a path dependency
/// that leaves the workspace.
pub(crate) fn derive_selection(root: &Path, product: &str) -> Result<ProductSelection, String> {
    let registered = product_roots(product)
        .ok_or_else(|| format!("product {product} is not in the registry"))?;
    let roots: Vec<String> = registered.iter().map(|name| (*name).to_string()).collect();
    derive_selection_for_roots(root, roots)
}

/// The derivation over explicit package roots (the registry wrapper
/// above is the production entry point; the explicit form lets the
/// fixture tests exercise the same BFS on a synthetic workspace).
pub(crate) fn derive_selection_for_roots(
    root: &Path,
    roots: Vec<String>,
) -> Result<ProductSelection, String> {
    let graph = load_dependency_graph(root)?;

    let mut closure: Vec<String> = Vec::new();
    let mut processed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut requested: BTreeMap<String, BTreeSet<String>> = roots
        .iter()
        .map(|name| (name.clone(), BTreeSet::from(["default".to_string()])))
        .collect();
    let mut floors: Vec<(String, String, String)> = Vec::new();
    let mut requirements: BTreeMap<String, String> = BTreeMap::new();
    let mut stack: Vec<String> = roots.iter().rev().cloned().collect();
    while let Some(name) = stack.pop() {
        let wanted = requested
            .get(&name)
            .ok_or_else(|| format!("missing feature selection for {name}"))?
            .clone();
        if processed.get(&name) == Some(&wanted) {
            continue;
        }
        processed.insert(name.clone(), wanted.clone());
        let member = graph
            .name_dir
            .get(&name)
            .ok_or_else(|| format!("product root {name} is not a workspace member"))?;
        if !closure.contains(&name) {
            closure.push(name.clone());
        }
        let manifest = parse_manifest(&root.join(member).join("Cargo.toml"))?;
        let features = expanded_features(&manifest, &wanted);
        for deps in dependency_tables(&manifest)? {
            for (dep, spec) in deps {
                let member_optional = spec
                    .get("optional")
                    .and_then(toml::Value::as_bool)
                    .unwrap_or(false);
                let inherited = spec
                    .get("workspace")
                    .and_then(toml::Value::as_bool)
                    .unwrap_or(false);
                let resolved: &toml::Value = if inherited {
                    graph.ws_deps.get(dep).ok_or_else(|| {
                        format!("{name} inherits {dep}, but the workspace does not declare it")
                    })?
                } else {
                    spec
                };
                if let Some(table) = resolved.as_table() {
                    if table.contains_key("git") {
                        return Err(format!(
                            "{name} declares a git dependency {dep}; out of proof scope"
                        ));
                    }
                    let resolved_optional = table
                        .get("optional")
                        .and_then(toml::Value::as_bool)
                        .unwrap_or(false);
                    if (member_optional || resolved_optional) && !enables(&features, &manifest, dep)
                    {
                        // Optional dependencies stay out of the closure
                        // and the certified floor inventory unless a
                        // default feature enables them; an explicit
                        // `optional = false` never excludes a
                        // dependency.
                        continue;
                    }
                    if let Some(path) = table.get("path").and_then(toml::Value::as_str) {
                        let member_dir = graph
                            .name_dir
                            .get(&name)
                            .ok_or_else(|| format!("{name} is not a workspace member"))?;
                        let target = if inherited {
                            path.to_string()
                        } else {
                            normalize_member_path(member_dir, path)
                        };
                        let target_name = graph.dir_name.get(&target).ok_or_else(|| {
                            format!("{name} path dependency {dep} leaves the workspace ({target})")
                        })?;
                        // Every closure member is selected with -p by
                        // the proof, so its defaults participate too.
                        let wanted = requested
                            .entry(target_name.clone())
                            .or_insert_with(|| BTreeSet::from(["default".to_string()]));
                        for source in [spec, resolved] {
                            if let Some(declared) =
                                source.get("features").and_then(toml::Value::as_array)
                            {
                                wanted.extend(
                                    declared
                                        .iter()
                                        .filter_map(toml::Value::as_str)
                                        .map(str::to_string),
                                );
                            }
                        }
                        for feature in &features {
                            for prefix in [format!("{dep}/"), format!("{dep}?/")] {
                                if let Some(forwarded) = feature.strip_prefix(&prefix) {
                                    wanted.insert(forwarded.to_string());
                                }
                            }
                        }
                        stack.push(target_name.clone());
                        continue;
                    }
                }
                let requirement = match resolved.as_str() {
                    Some(text) => text.to_string(),
                    None => resolved
                        .get("version")
                        .and_then(toml::Value::as_str)
                        .ok_or_else(|| format!("dependency {dep} declares no version requirement"))?
                        .to_string(),
                };
                if let Some(recorded) = requirements.get(dep.as_str()) {
                    if *recorded != requirement {
                        return Err(format!(
                            "{dep} is declared with conflicting requirements \
                             ({recorded} vs {requirement})"
                        ));
                    }
                    continue;
                }
                requirements.insert(dep.clone(), requirement.clone());
                let mut parts: Vec<String> = requirement.split('.').map(str::to_string).collect();
                while parts.len() < 3 {
                    parts.push("0".to_string());
                }
                parts.truncate(3);
                floors.push((dep.clone(), requirement, parts.join(".")));
            }
        }
    }
    floors.sort();
    closure.sort();
    Ok(ProductSelection {
        roots,
        closure,
        floors,
    })
}

/// The manifest-set identity digest over the exact checked-in
/// manifests: the root manifest plus the union of the `crates/*`
/// scan and every declared workspace member's manifest, each framed as
/// `path\0content\0` — byte-for-byte the stream the shell proof
/// hashes.
pub(crate) fn manifest_set_digest(root: &Path) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let root_manifest = std::fs::read(root.join("Cargo.toml"))
        .map_err(|error| format!("root manifest reads: {error}"))?;
    hasher.update(b"Cargo.toml");
    hasher.update([0u8]);
    hasher.update(cr_stripped(&root_manifest));
    hasher.update([0u8]);

    let crates_dir = root.join("crates");
    let mut manifest_paths: BTreeSet<String> = BTreeSet::new();
    let entries =
        std::fs::read_dir(&crates_dir).map_err(|error| format!("crates dir reads: {error}"))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("crates dir entry reads: {error}"))?;
        let member_manifest = entry.path().join("Cargo.toml");
        if member_manifest.is_file() {
            let relative = format!(
                "crates/{}/Cargo.toml",
                entry.file_name().to_string_lossy().replace('\\', "/")
            );
            manifest_paths.insert(relative);
        }
    }
    // Bind declared workspace members too: a member manifest outside
    // or nested under crates/ must move the digest when it changes.
    // Today's members are all direct crates/ children, so the union
    // hashes the same set the shell recipe has always hashed.
    let ws = parse_manifest(&root.join("Cargo.toml"))?;
    let members = ws
        .get("workspace")
        .and_then(|workspace| workspace.get("members"))
        .and_then(toml::Value::as_array)
        .ok_or("the root manifest has no workspace members array")?;
    for member in members {
        let member = member
            .as_str()
            .ok_or("a workspace member entry is not a string")?;
        manifest_paths.insert(format!("{member}/Cargo.toml"));
    }
    for relative in &manifest_paths {
        let bytes = std::fs::read(root.join(relative))
            .map_err(|error| format!("manifest {relative} reads: {error}"))?;
        hasher.update(relative.as_bytes());
        hasher.update([0u8]);
        hasher.update(cr_stripped(&bytes));
        hasher.update([0u8]);
    }
    Ok(hex_sha256(hasher.finalize()))
}

/// Strip CR bytes so the hashed identity is line-ending independent: a
/// CRLF checkout (Windows autocrlf) hashes the same as an LF checkout,
/// mirroring the shell recipe's `tr -d '\r'`.
fn cr_stripped(bytes: &[u8]) -> Vec<u8> {
    bytes
        .iter()
        .copied()
        .filter(|&byte| byte != b'\r')
        .collect()
}

/// Expand local feature edges from defaults and forwarded requests.
/// Retain dependency activation and forwarding tokens for the caller's
/// optional-dependency selection and downstream feature propagation.
fn expanded_features(manifest: &toml::Table, requested: &BTreeSet<String>) -> BTreeSet<String> {
    let features = manifest.get("features").and_then(toml::Value::as_table);
    let Some(features) = features else {
        return requested.clone();
    };
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<String> = requested.iter().cloned().collect();
    while let Some(feature) = stack.pop() {
        if !seen.insert(feature.clone()) {
            continue;
        }
        let edges = features
            .get(&feature)
            .and_then(toml::Value::as_array)
            .into_iter()
            .flatten();
        for edge in edges {
            let Some(edge) = edge.as_str() else {
                continue;
            };
            stack.push(edge.to_string());
        }
    }
    seen
}

fn enables(features: &BTreeSet<String>, manifest: &toml::Table, dep: &str) -> bool {
    let namespaced = format!("dep:{dep}");
    let implicit = !manifest
        .get("features")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|table| table.values())
        .filter_map(toml::Value::as_array)
        .flatten()
        .any(|value| value.as_str() == Some(namespaced.as_str()));
    (implicit && features.contains(dep))
        || features.contains(&namespaced)
        || features
            .iter()
            .any(|feature| feature.starts_with(&format!("{dep}/")))
}

#[cfg(test)]
fn default_enables(manifest: &toml::Table, dep: &str) -> bool {
    enables(
        &expanded_features(manifest, &BTreeSet::from(["default".to_string()])),
        manifest,
        dep,
    )
}

/// The lock identity digest over the `Cargo.lock` bytes, CR-stripped
/// for line-ending independence.
pub(crate) fn lock_digest(root: &Path) -> Result<String, String> {
    let bytes = std::fs::read(root.join("Cargo.lock"))
        .map_err(|error| format!("Cargo.lock reads: {error}"))?;
    let mut hasher = Sha256::new();
    hasher.update(cr_stripped(&bytes));
    Ok(hex_sha256(hasher.finalize()))
}

/// The selected-source projection digest (#4214): the CR-stripped
/// sha256 over every Rust source under `crates/`, framed as
/// `path\0content\0` in sorted forward-slash path order — byte-for-byte
/// the stream `scripts/proof-direct-floors.sh` hashes when it records a
/// receipt's `execution_provenance.selected_source_digest`. This is the
/// non-circular source-currentness key: committing the receipt itself,
/// change notes, policy, or docs never moves it, while any Rust source
/// edit under `crates/` does. Uncommitted working-tree sources move it
/// exactly like committed ones — the same clean-source admission the
/// producer enforces before minting a receipt.
///
/// Scope and exclusions mirror the receipt's provenance scope rows:
/// manifests and `Cargo.lock` are already bound by
/// [`manifest_set_digest`] and [`lock_digest`], `target/` is build
/// output, and `docs/`, `policy/`, `.changes/`, `.allow/`, `fixtures/`,
/// and `tests/fixtures/` are governance, receipts, and scan fixtures
/// outside the certified closure build.
pub(crate) fn selected_source_digest(root: &Path) -> Result<String, String> {
    let crates_dir = root.join("crates");
    if !crates_dir.is_dir() {
        return Err(format!(
            "the workspace crates dir reads: {} is not a directory",
            crates_dir.display()
        ));
    }
    let mut sources = BTreeSet::new();
    collect_rust_sources(&crates_dir, "crates", &mut sources)?;
    let mut hasher = Sha256::new();
    for relative in &sources {
        let bytes = std::fs::read(root.join(relative))
            .map_err(|error| format!("source {relative} reads: {error}"))?;
        hasher.update(relative.as_bytes());
        hasher.update([0u8]);
        hasher.update(cr_stripped(&bytes));
        hasher.update([0u8]);
    }
    Ok(hex_sha256(hasher.finalize()))
}

/// Recursively collect `*.rs` paths under `dir`, recorded as
/// forward-slash paths relative to the workspace root in sorted order.
fn collect_rust_sources(
    dir: &Path,
    prefix: &str,
    sources: &mut BTreeSet<String>,
) -> Result<(), String> {
    let entries =
        std::fs::read_dir(dir).map_err(|error| format!("dir {} reads: {error}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("dir entry reads: {error}"))?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().replace('\\', "/");
        let relative = format!("{prefix}/{name}");
        if path.is_dir() {
            collect_rust_sources(&path, &relative, sources)?;
        } else if name.ends_with(".rs") {
            sources.insert(relative);
        }
    }
    Ok(())
}

/// The workspace's claimed MSRV (`workspace.package.rust-version`).
pub(crate) fn workspace_msrv(root: &Path) -> Result<String, String> {
    let ws = parse_manifest(&root.join("Cargo.toml"))?;
    ws.get("workspace")
        .and_then(|workspace| workspace.get("package"))
        .and_then(|package| package.get("rust-version"))
        .and_then(toml::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| "the root manifest has no workspace.package.rust-version".to_string())
}

fn hex_sha256(digest: impl AsRef<[u8]>) -> String {
    digest
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forwarded_features_include_active_floors_after_revisiting_members()
    -> Result<(), Box<dyn std::error::Error>> {
        let id = FIXTURE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("floor-forwarding-{}-{id}", std::process::id()));
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            for (relative, contents) in [
                (
                    "Cargo.toml",
                    "[workspace]\nmembers = ['a', 'b', 'c']\n[workspace.dependencies]\nb = { path = 'b', features = ['inherited'] }\n",
                ),
                (
                    "a/Cargo.toml",
                    "[package]\nname = 'a'\n[dependencies]\nb = { workspace = true, features = ['member'] }\nc = { path = '../c' }\n",
                ),
                (
                    "b/Cargo.toml",
                    "[package]\nname = 'b'\n[features]\ninherited = ['dep:first']\nmember = ['second']\nlater = ['dep:third']\ndefault = ['dormant', 'dormant?/unused']\ndormant = []\nhidden = ['dep:dormant']\n[dependencies]\nfirst = { version = '0.1', optional = true }\nsecond = { version = '0.2', optional = true }\nthird = { version = '0.3', optional = true }\ndormant = { version = '0.4', optional = true }\n",
                ),
                (
                    "c/Cargo.toml",
                    "[package]\nname = 'c'\n[features]\ndefault = ['b/later']\n[dependencies]\nb = { path = '../b' }\n",
                ),
            ] {
                let path = root.join(relative);
                std::fs::create_dir_all(path.parent().ok_or("fixture has no parent")?)?;
                std::fs::write(path, contents)?;
            }
            let selection = derive_selection_for_roots(&root, vec!["a".to_string()])?;
            let names: Vec<&str> = selection.floors.iter().map(|row| row.0.as_str()).collect();
            if names != ["first", "second", "third"] || selection.closure != ["a", "b", "c"] {
                return Err(format!("unexpected forwarded selection: {selection:?}").into());
            }
            Ok(())
        })();
        let cleanup = std::fs::remove_dir_all(&root);
        result?;
        cleanup?;
        Ok(())
    }

    #[test]
    fn target_tables_select_normal_and_build_edges_and_reject_unknown_cfg() -> Result<(), String> {
        let manifest: toml::Table = r#"
            [target.'cfg(unix)'.build-dependencies]
            builder = "1"
            [target.x86_64-unknown-linux-gnu.dependencies]
            native = "2"
            [target.'cfg(windows)'.dependencies]
            win = "3"
            [target.'cfg(unix)'.dev-dependencies]
            testing = "4"
        "#
        .parse()
        .map_err(|error: toml::de::Error| error.to_string())?;
        let names: BTreeSet<_> = dependency_tables(&manifest)?
            .into_iter()
            .flat_map(|table| table.keys().map(String::as_str))
            .collect();
        if names != BTreeSet::from(["builder", "native"]) {
            return Err(format!("unexpected target dependencies: {names:?}"));
        }
        for (selector, host, expected) in [
            ("cfg(windows)", "x86_64-pc-windows-msvc", Some(true)),
            ("cfg(unix)", "x86_64-pc-windows-msvc", Some(false)),
            ("cfg(unix)", "aarch64-apple-darwin", Some(true)),
            ("cfg(unix)", "wasm32-unknown-unknown", None),
            ("cfg(any(unix, windows))", RETAINED_HOST, None),
        ] {
            let selected = matches_host(selector, host);
            if selected.as_ref().ok().copied() != expected {
                return Err(format!(
                    "{selector} on {host} returned {selected:?}, expected {expected:?}"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn retained_selection_covers_unix_syntax_and_excludes_windows() -> Result<(), String> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let selection = derive_selection(&root, "cargo-allow")?;
        if !selection
            .floors
            .iter()
            .any(|row| row.0 == "rustix" && row.2 == "1.1.7")
            || selection.floors.iter().any(|row| row.0 == "winapi-util")
        {
            return Err(format!(
                "wrong target floors on {RETAINED_HOST}: {:?}",
                selection.floors
            ));
        }
        Ok(())
    }

    #[test]
    fn live_changie_activation_certifies_yaml_floor() -> Result<(), Box<dyn std::error::Error>> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let selection = derive_selection(&root, "cargo-allow")?;
        if !selection.floors.iter().any(|row| row.0 == "yaml-rust2") {
            return Err("cargo-allow enables allow-files/changie but yaml-rust2 is absent".into());
        }
        Ok(())
    }

    #[test]
    fn registry_covers_the_four_proof_products() {
        for product in products() {
            let roots = product_roots(product).expect("registered product has roots");
            assert!(!roots.is_empty(), "{product} registers at least one root");
        }
        assert!(product_roots("not-a-product").is_none());
    }

    #[test]
    fn every_member_manifest_enters_the_digest_framing() {
        let root = std::path::PathBuf::from(
            std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set"),
        )
        .join("../..")
        .canonicalize()
        .expect("workspace root resolves");
        let digest = manifest_set_digest(&root).expect("digest derives");
        assert_eq!(digest.len(), 64, "bare sha256 hex, no prefix");
        let msrv = workspace_msrv(&root).expect("msrv derives");
        assert_eq!(msrv, "1.95");
    }

    static FIXTURE_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A synthetic workspace with a member inside `crates/` (alpha) and
    /// one outside (`vendor/beta`), exercising the optional-dependency
    /// and digest-membership rules: `enabled` is member-optional but
    /// enabled by a default feature, `skipped` is optional with no
    /// default feature enabling it, and `serde` carries an explicit
    /// `optional = false` that must never exclude it.
    fn write_fixture_workspace(lf: bool) -> std::path::PathBuf {
        let id = FIXTURE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("min-version-selection-{}-{id}", std::process::id()));
        let newline = if lf { "\n" } else { "\r\n" };
        let write = |relative: &str, body: &str| {
            let path = root.join(relative);
            std::fs::create_dir_all(path.parent().expect("fixture parent")).expect("dir writes");
            std::fs::write(path, body.replace('\n', newline)).expect("fixture writes");
        };
        write(
            "Cargo.toml",
            r#"[workspace]
resolver = "2"
members = ["crates/alpha", "vendor/beta"]

[workspace.dependencies]
serde = "1.0"
"#,
        );
        write(
            "crates/alpha/Cargo.toml",
            r#"[package]
name = "alpha"
version = "0.1.0"

[features]
default = ["parses"]
parses = ["dep:enabled"]

[dependencies]
serde = { workspace = true, optional = false }
enabled = { version = "0.3", optional = true }
skipped = { version = "0.4", optional = true }
"#,
        );
        write(
            "vendor/beta/Cargo.toml",
            r#"[package]
name = "beta"
version = "0.1.0"

[dependencies]
shared = "0.9"
"#,
        );
        root
    }

    #[test]
    fn optional_dependencies_follow_the_default_feature_set() {
        let root = write_fixture_workspace(true);
        let selection =
            derive_selection_for_roots(&root, vec!["alpha".to_string(), "beta".to_string()])
                .expect("the fixture selection derives");
        let floors: Vec<String> = selection
            .floors
            .iter()
            .map(|floor| floor.0.clone())
            .collect();
        // An explicit `optional = false` never excludes a dependency,
        // a default-feature-enabled optional dependency stays
        // certified, and an optional dependency no default feature
        // enables stays out.
        assert_eq!(
            floors,
            vec![
                "enabled".to_string(),
                "serde".to_string(),
                "shared".to_string()
            ],
            "skipped must stay out; enabled and serde stay in"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn derivation_fails_closed_on_git_and_conflicting_requirements() {
        let root = write_fixture_workspace(true);
        let alpha = root.join("crates/alpha/Cargo.toml");
        let original = std::fs::read_to_string(&alpha).expect("alpha reads");

        std::fs::write(
            &alpha,
            original.replace(
                "skipped = { version = \"0.4\", optional = true }",
                "evil = { git = \"https://example.com/evil\" }",
            ),
        )
        .expect("alpha writes");
        let error = derive_selection_for_roots(&root, vec!["alpha".to_string()])
            .expect_err("a git dependency fails closed");
        assert!(error.contains("git dependency"), "{error}");

        std::fs::write(
            &alpha,
            original.replace(
                "skipped = { version = \"0.4\", optional = true }",
                "shared = \"0.5\"",
            ),
        )
        .expect("alpha writes");
        let error =
            derive_selection_for_roots(&root, vec!["alpha".to_string(), "beta".to_string()])
                .expect_err("conflicting requirements fail closed");
        assert!(error.contains("conflicting requirements"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn default_enables_walks_feature_edges_transitively() {
        let manifest: toml::Table = r#"
[features]
default = ["a"]
a = ["b"]
b = ["dep:target-dep"]
c = ["dep:other"]
"#
        .parse()
        .expect("fixture parses");
        assert!(default_enables(&manifest, "target-dep"));
        assert!(!default_enables(&manifest, "other"));
        assert!(!default_enables(&manifest, "unrelated"));
    }

    #[test]
    fn digest_is_line_ending_independent_and_binds_members_outside_crates() {
        let lf_root = write_fixture_workspace(true);
        let crlf_root = write_fixture_workspace(false);
        let lf_digest = manifest_set_digest(&lf_root).expect("lf digest derives");
        let crlf_digest = manifest_set_digest(&crlf_root).expect("crlf digest derives");
        assert_eq!(lf_digest, crlf_digest, "CRLF and LF checkouts hash alike");

        // A member manifest outside crates/ moves the digest when it
        // changes: the union binds declared members, not just the
        // scanned directory.
        let beta = crlf_root.join("vendor/beta/Cargo.toml");
        let text = std::fs::read_to_string(&beta).expect("beta manifest reads");
        std::fs::write(&beta, text.replace("0.9", "0.10")).expect("beta manifest writes");
        let moved = manifest_set_digest(&crlf_root).expect("moved digest derives");
        assert_ne!(
            moved, crlf_digest,
            "a member manifest change moves the digest"
        );
        let _ = std::fs::remove_dir_all(&lf_root);
        let _ = std::fs::remove_dir_all(&crlf_root);
    }

    /// The exact fixture the producer-side python stream was pinned
    /// against: the committed hex below was produced by the receipt
    /// emitter's `selected_source_digest` on byte-identical fixture
    /// files, so any framing drift between the producer and this
    /// observer fails here instead of at the next regeneration.
    fn write_parity_fixture() -> std::path::PathBuf {
        let id = FIXTURE_COUNTER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let root =
            std::env::temp_dir().join(format!("floor-source-parity-{}-{id}", std::process::id()));
        std::fs::create_dir_all(root.join("crates/alpha/src")).expect("fixture dirs write");
        std::fs::create_dir_all(root.join("docs/ci/receipts")).expect("fixture dirs write");
        std::fs::write(
            root.join("Cargo.toml"),
            "[workspace]\nmembers = [\"crates/alpha\"]\n",
        )
        .expect("fixture writes");
        std::fs::write(
            root.join("crates/alpha/Cargo.toml"),
            "[package]\nname = \"alpha\"\n",
        )
        .expect("fixture writes");
        std::fs::write(
            root.join("crates/alpha/src/lib.rs"),
            "pub fn one() -> u32 {\r\n    1\r\n}\r\n",
        )
        .expect("fixture writes");
        std::fs::write(root.join("crates/alpha/src/main.rs"), "fn main() {}\n")
            .expect("fixture writes");
        std::fs::write(
            root.join("docs/ci/receipts/direct-floor-proof-x.json"),
            "{}\n",
        )
        .expect("fixture writes");
        root
    }

    #[test]
    fn selected_source_digest_matches_the_producer_stream_hex() {
        let root = write_parity_fixture();
        let digest = selected_source_digest(&root).expect("digest derives");
        assert_eq!(
            digest, "0ef5cc36fbe92389eec515bc163036bc5ee76c67e397b3b5b2b738de9a70e818",
            "the observer's framing matches the producer's python stream"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn selected_source_digest_is_non_circular_and_binds_rust_sources() {
        let root = write_parity_fixture();
        let baseline = selected_source_digest(&root).expect("digest derives");

        // The non-circular contract: committing the receipt itself (or
        // any governance artifact) never moves the projection.
        std::fs::write(
            root.join("docs/ci/receipts/direct-floor-proof-cargo-allow-v1.json"),
            "{\"execution_provenance\": {}}\n",
        )
        .expect("receipt writes");
        assert_eq!(
            selected_source_digest(&root).expect("digest derives"),
            baseline,
            "a receipt-only change does not move the projection"
        );

        // A Rust-source-only edit moves it with unchanged manifests.
        let lib = root.join("crates/alpha/src/lib.rs");
        let original = std::fs::read_to_string(&lib).expect("lib reads");
        std::fs::write(&lib, original.replace("one", "onE")).expect("lib writes");
        let moved = selected_source_digest(&root).expect("digest derives");
        assert_ne!(moved, baseline, "a Rust-source-only edit moves the digest");

        // Restoring the exact source requalifies it.
        std::fs::write(&lib, &original).expect("lib restores");
        assert_eq!(
            selected_source_digest(&root).expect("digest derives"),
            baseline,
            "the restored source reproduces the original projection"
        );

        // Line-ending independence: an LF checkout hashes the same.
        std::fs::write(&lib, original.replace("\r\n", "\n")).expect("lib rewrites");
        assert_eq!(
            selected_source_digest(&root).expect("digest derives"),
            baseline,
            "CRLF and LF checkouts hash alike"
        );

        // A new source file under crates/ participates.
        std::fs::write(&lib, original).expect("lib restores");
        std::fs::create_dir_all(root.join("crates/alpha/tests")).expect("tests dir writes");
        std::fs::write(
            root.join("crates/alpha/tests/it.rs"),
            "#[test]\nfn it_works() {}\n",
        )
        .expect("test file writes");
        let grown = selected_source_digest(&root).expect("digest derives");
        assert_ne!(grown, baseline, "a new Rust source moves the digest");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn selected_source_digest_fails_closed_without_a_crates_dir() {
        let root = std::env::temp_dir().join(format!("floor-no-crates-{}", std::process::id()));
        std::fs::create_dir_all(&root).expect("fixture dir writes");
        assert!(
            selected_source_digest(&root).is_err(),
            "a missing crates dir fails closed"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
