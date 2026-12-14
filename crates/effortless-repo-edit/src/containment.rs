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
    if let Ok(canonical_root) = root.canonicalize() {
        match canonicalize_with_missing_leaf(&joined) {
            MissingLeafResolution::Resolved(canonical_joined) => {
                let canonical_root = lexical_normalize(&canonical_root);
                let canonical_joined = lexical_normalize(&canonical_joined);
                if canonical_joined.starts_with(&canonical_root) {
                    return Ok(());
                }
                return Err(outside_root_error(root, path));
            }
            // An unresolvable depth exhaustion is not evidence of
            // containment; reject instead of judging the lexical spelling.
            MissingLeafResolution::DepthExceeded => {
                return Err(outside_root_error(root, path));
            }
            MissingLeafResolution::MissingAncestors => {}
        }
    }
    let normalized = lexical_normalize(&joined);
    let root_normalized = lexical_normalize(root);
    if normalized.starts_with(&root_normalized) {
        return Ok(());
    }
    Err(outside_root_error(root, path))
}

/// Outcome of resolving a path whose leaf may not exist yet.
enum MissingLeafResolution {
    /// An existing ancestor resolved; the value is the rebuilt path.
    Resolved(PathBuf),
    /// No ancestor resolves; the caller may fall back to lexical judgment.
    MissingAncestors,
    /// Resolution gave up on the depth bound (symlink loop or chain);
    /// the caller must fail closed, never fall back to lexical judgment.
    DepthExceeded,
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

/// Append the missing suffix to a resolved base, folding each `..`
/// against a component this function pushed. A `..` with nothing it pushed
/// to fold against stays literal, so the caller still sees the escape.
/// Counting pushed `..` segments as foldable would let a later `..` pop
/// one away (`PathBuf::pop` removes a trailing `..`), cancelling an escape
/// back inside the root.
fn apply_missing_components(result: &mut PathBuf, missing: Vec<std::ffi::OsString>) {
    // Number of trailing components pushed by this function that a later
    // `..` may fold against. Only `Normal` pushes count: a literal `..`
    // is never foldable, and the resolved base below is never popped.
    let mut foldable = 0usize;
    for component in missing.into_iter().rev() {
        if component.as_os_str() == ".." {
            if foldable > 0 {
                result.pop();
                foldable -= 1;
            } else {
                result.push(component);
            }
        } else {
            result.push(component);
            foldable += 1;
        }
    }
}

/// Resolve `result` once more so a folded `..` or a symlinked component
/// reintroduced by the suffix is judged by its target. Single level only:
/// the recursive call runs with re-resolution disabled, so a benign
/// missing-leaf path terminates after one extra walk instead of burning
/// the depth bound to prove the same answer forty times.
fn reresolve_once(result: PathBuf, depth: u32) -> MissingLeafResolution {
    match canonicalize_with_missing_leaf_depth(&result, depth + 1, false) {
        MissingLeafResolution::Resolved(reresolved) => MissingLeafResolution::Resolved(reresolved),
        MissingLeafResolution::MissingAncestors => MissingLeafResolution::Resolved(result),
        MissingLeafResolution::DepthExceeded => MissingLeafResolution::DepthExceeded,
    }
}

fn canonicalize_with_missing_leaf(path: &Path) -> MissingLeafResolution {
    canonicalize_with_missing_leaf_depth(path, 0, true)
}

fn canonicalize_with_missing_leaf_depth(
    path: &Path,
    depth: u32,
    reresolve: bool,
) -> MissingLeafResolution {
    if let Ok(canonical) = path.canonicalize() {
        return MissingLeafResolution::Resolved(canonical);
    }
    if depth > 40 {
        return MissingLeafResolution::DepthExceeded;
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
            let resolved_target = match canonicalize_with_missing_leaf_depth(
                &target_path,
                depth + 1,
                false,
            ) {
                MissingLeafResolution::Resolved(resolved) => resolved,
                MissingLeafResolution::MissingAncestors => lexical_normalize(&target_path),
                MissingLeafResolution::DepthExceeded => {
                    return MissingLeafResolution::DepthExceeded;
                }
            };
            let mut result = resolved_target;
            apply_missing_components(&mut result, missing);
            if reresolve {
                return reresolve_once(result, depth);
            }
            return MissingLeafResolution::Resolved(result);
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
            if reresolve {
                return reresolve_once(result, depth);
            }
            return MissingLeafResolution::Resolved(result);
        }
        current = parent.to_path_buf();
    }
    MissingLeafResolution::MissingAncestors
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
