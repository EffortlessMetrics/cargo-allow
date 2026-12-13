use crate::error::{RepoEditError, RepoEditResult};
use std::path::{Component, Path, PathBuf};

/// Rejects paths that escape via `..` traversal, absolute paths outside the
/// root, or a symlinked ancestor or leaf that resolves outside the root
/// (#1791). The canonical check is authoritative whenever an existing
/// ancestor can be resolved; the lexical check is the fallback for paths
/// whose ancestors do not exist yet.
pub fn assert_path_within_root(root: &Path, path: &Path) -> RepoEditResult<()> {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    };
    if let (Ok(canonical_root), Some(canonical_joined)) =
        (root.canonicalize(), canonicalize_with_missing_leaf(&joined))
    {
        let canonical_root = lexical_normalize(&canonical_root);
        let canonical_joined = lexical_normalize(&canonical_joined);
        if canonical_joined.starts_with(&canonical_root) {
            return Ok(());
        }
        return Err(outside_root_error(root, path));
    }
    let normalized = lexical_normalize(&joined);
    let root_normalized = lexical_normalize(root);
    if normalized.starts_with(&root_normalized) {
        return Ok(());
    }
    Err(outside_root_error(root, path))
}

fn outside_root_error(root: &Path, path: &Path) -> RepoEditError {
    RepoEditError::new(format!(
        "output path {} is outside the source-tree root {}",
        path.display(),
        root.display()
    ))
}

fn lexical_normalize(path: &Path) -> PathBuf {
    let stripped = strip_verbatim_prefix(path);
    let mut out: Vec<Component> = Vec::new();
    for component in stripped.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match out.last() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::ParentDir) | None => out.push(Component::ParentDir),
                _ => {}
            },
            other => out.push(other),
        }
    }
    out.iter().collect()
}

/// Append the missing suffix to a resolved base, folding each preserved
/// `..` against the component before it instead of leaving it for a later
/// lexical pass. A `..` with nothing to fold against stays literal, so the
/// caller's normalization still sees the escape.
fn apply_missing_components(result: &mut PathBuf, missing: Vec<std::ffi::OsString>) {
    let mut pushed = 0usize;
    for component in missing.into_iter().rev() {
        if component.as_os_str() == ".." && pushed > 0 {
            result.pop();
            pushed -= 1;
        } else {
            result.push(component);
            pushed += 1;
        }
    }
}

fn canonicalize_with_missing_leaf(path: &Path) -> Option<PathBuf> {
    canonicalize_with_missing_leaf_depth(path, 0)
}

fn canonicalize_with_missing_leaf_depth(path: &Path, depth: u32) -> Option<PathBuf> {
    if let Ok(canonical) = path.canonicalize() {
        return Some(canonical);
    }
    if depth > 40 {
        return None;
    }
    let mut missing = Vec::new();
    let mut current = path.to_path_buf();
    while let Some(parent) = current.parent() {
        // A dangling symlink fails canonicalize, and resolving only its
        // parent would rebuild the path from the link's own name inside
        // the tree. Resolve the link target instead, relative to the
        // link's parent, so the comparison uses where writes would land.
        if let Ok(metadata) = std::fs::symlink_metadata(&current)
            && metadata.file_type().is_symlink()
            && let Ok(target) = std::fs::read_link(&current)
        {
            let target_path = if target.is_absolute() {
                target
            } else {
                parent.join(target)
            };
            let mut result = canonicalize_with_missing_leaf_depth(&target_path, depth + 1)
                .unwrap_or_else(|| lexical_normalize(&target_path));
            apply_missing_components(&mut result, missing);
            return Some(result);
        }
        // Preserve a trailing `..` as a component instead of dropping it:
        // the caller's lexical normalization folds it against the
        // reconstructed path, so a missing segment followed by `..` cannot
        // be rebuilt as a deeper in-root path.
        match current.file_name() {
            Some(leaf) => missing.push(leaf.to_os_string()),
            None if current
                .components()
                .next_back()
                .is_some_and(|component| component == Component::ParentDir) =>
            {
                missing.push(std::ffi::OsString::from(".."));
            }
            None => {}
        }
        if let Ok(canonical_parent) = parent.canonicalize() {
            let mut result = canonical_parent;
            apply_missing_components(&mut result, missing);
            // Folding a preserved `..` can bring a symlinked component
            // back into the path (missing/../escape/...). Resolve the
            // rebuilt path once more so that component is judged by its
            // target, not by its in-tree name.
            let resolved = canonicalize_with_missing_leaf_depth(&result, depth + 1)
                .unwrap_or_else(|| result.clone());
            return Some(resolved);
        }
        current = parent.to_path_buf();
    }
    None
}

/// Strip the Windows verbatim (`\\?\`) prefix from a path so it can be compared
/// lexically against a non-verbatim path.
pub fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.as_os_str();
    if let Some(rest) = s.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        if let Some(unc) = rest.strip_prefix("UNC\\") {
            PathBuf::from(format!(r"\\{unc}"))
        } else {
            PathBuf::from(rest)
        }
    } else {
        path.to_path_buf()
    }
}
