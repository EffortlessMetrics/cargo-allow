use allow_core::normalize_path;
use std::path::Path;

pub fn source_tree_path_text(path: &Path) -> String {
    // An absolute native root also serves as a replay argument. A literal
    // backslash or a distinct Unicode spelling may select another directory.
    // Leave repository-relative matching keys to normalize_path.
    #[cfg(unix)]
    if path.is_absolute() {
        return path.to_string_lossy().into_owned();
    }
    let text = path.to_string_lossy().replace('\\', "/");
    if let Some(stripped) = text.strip_prefix("//?/UNC/") {
        return format!("//{stripped}");
    }
    if let Some(stripped) = text.strip_prefix("//?/") {
        return stripped.to_string();
    }
    if let Some(stripped) = text.strip_prefix("/?/") {
        return stripped.to_string();
    }
    normalize_path(path)
}
