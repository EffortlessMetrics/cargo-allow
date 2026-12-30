use super::*;
use std::path::Path;

#[cfg(unix)]
#[test]
fn native_absolute_root_preserves_literal_separators_and_unicode() -> Result<(), String> {
    for root in [r"/tmp/back\slash", "/tmp/cafe\u{301}", "/?/native"] {
        let rendered = source_tree_path_text(Path::new(root));
        if rendered != root {
            return Err(format!("changed native path {root:?} to {rendered:?}"));
        }
    }
    Ok(())
}

#[test]
fn source_tree_path_text_strips_windows_verbatim_prefix() {
    assert_eq!(
        source_tree_path_text(Path::new(r"\\?\H:\Code\Rust\cargo-allow")),
        "H:/Code/Rust/cargo-allow"
    );
    assert_eq!(
        source_tree_path_text(Path::new(r"\\?\UNC\server\share\repo")),
        "//server/share/repo"
    );
}
