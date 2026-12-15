use crate::report_outputs::{Destination, Leaf, check_parent_traversals, leaf, missing_leaf};
use effortless_repo_edit::SingleTargetApplyMode;
use std::fs;
use std::path::{Path, PathBuf};

fn fixture(label: &str) -> std::io::Result<PathBuf> {
    let root = std::env::temp_dir().join(format!("held-report-{label}-{}", std::process::id()));
    fs::create_dir(&root)?;
    root.canonicalize()
}

#[test]
fn parent_traversals_require_the_directory_that_would_be_removed()
-> Result<(), Box<dyn std::error::Error>> {
    let root = fixture("traversals")?;
    fs::create_dir(root.join("real"))?;
    fs::write(root.join("file"), b"keep")?;
    for path in ["real/../out", "./real/../out", "../out", "fresh/nested/out"] {
        check_parent_traversals(&root, Path::new(path), "--output")?;
    }
    for path in ["missing/../out", "file/../out", "real/missing/../../out"] {
        let result = check_parent_traversals(&root, Path::new(path), "--output");
        if result.is_ok() {
            return Err(format!("invalid traversal accepted: {path}").into());
        }
    }
    if root.join("missing").exists() || fs::read(root.join("file"))? != b"keep" {
        return Err("validating a parent traversal changed its ancestors".into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn missing_output_requires_directory_ancestors() -> Result<(), Box<dyn std::error::Error>> {
    let root = fixture("missing-parent")?;
    let blocker = root.join("blocked");
    fs::write(&blocker, b"keep")?;
    for name in ["report", "nested/missing/report"] {
        let path = blocker.join(name);
        // Exercise the Windows NotFound route even on hosts where the
        // original metadata lookup returns NotADirectory.
        if missing_leaf(&path)? != Leaf::BlockedParent
            || leaf(&path)? != Leaf::BlockedParent
            || leaf(&root.join("fresh").join(name))? != Leaf::Absent
        {
            return Err(format!("misclassified missing vs blocked parent for {name}").into());
        }
    }
    if fs::read(&blocker)? != b"keep" || root.join("fresh").exists() {
        return Err("inspection changed an ancestor".into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn changed_file_blocks_replacement_and_failure_cleanup() -> Result<(), Box<dyn std::error::Error>> {
    let root = fixture("changed")?;
    let path = root.join("report");
    let report = "# cargo-allow check\n\n**Result:** passed (enforcing)\n\nFindings scanned: `0`\n\nInventory: `source_tree` / `source_syntax` via `git_tracked`\n";
    let other = report.replace("passed", "failed");
    fs::write(&path, report)?;
    let dest = Destination::hold(&root, "--output", path.clone(), true, &[])?;
    fs::write(&path, &other)?;
    if dest
        .write("new", SingleTargetApplyMode::AtomicReplace)
        .is_ok()
    {
        return Err("replaced a changed destination".into());
    }
    dest.remove_stale();
    if fs::read(&path)? != other.as_bytes() {
        return Err("cleanup changed a concurrent writer's report".into());
    }
    let fresh = Destination::hold(&root, "--output", path.clone(), true, &[])?;
    fresh.write(report, SingleTargetApplyMode::AtomicReplace)?;
    fs::rename(&path, root.join("moved"))?;
    fs::write(&path, report)?;
    fresh.remove_stale();
    if fs::read(&path)? != report.as_bytes() {
        return Err("cleanup removed a replacement with identical contents".into());
    }
    let unchanged = Destination::hold(&root, "--output", path.clone(), true, &[])?;
    unchanged.remove_stale();
    if path.try_exists()? {
        return Err("cleanup failed to remove an unchanged check report".into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn newly_occupied_paths_are_never_replaced() -> Result<(), Box<dyn std::error::Error>> {
    let root = fixture("occupied")?;
    for name in ["file", "directory"] {
        let path = root.join(name);
        let dest = Destination::hold(&root, "--output", path.clone(), true, &[])?;
        if name == "directory" {
            fs::create_dir(&path)?;
        } else {
            fs::write(&path, b"late")?;
        }
        for mode in [
            SingleTargetApplyMode::CreateNewOnly,
            SingleTargetApplyMode::AtomicReplace,
        ] {
            if dest.write("new", mode).is_ok() {
                return Err(format!("replaced late {name} in {mode:?}").into());
            }
            dest.remove_stale();
        }
    }
    if !root.join("directory").is_dir() || fs::read(root.join("file"))? != b"late" {
        return Err("cleanup changed a late file or directory".into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn parent_or_leaf_redirection_cannot_change_the_destination()
-> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::fs::symlink;
    let root = fixture("link")?;
    let directory = root.join("out");
    let original = root.join("original");
    fs::create_dir(&directory)?;
    let path = directory.join("report");
    let dest = Destination::hold(&root, "--output", path.clone(), true, &[])?;
    fs::rename(&directory, &original)?;
    symlink(&original, &directory)?;
    if dest
        .write("new", SingleTargetApplyMode::CreateNewOnly)
        .is_ok()
        || original.join("report").exists()
    {
        return Err("created a report under a redirected parent".into());
    }
    fs::remove_file(&directory)?;
    fs::rename(&original, &directory)?;
    let ledger = root.join("policy");
    fs::write(&ledger, "keep")?;
    symlink(&ledger, &path)?;
    if dest
        .write("new", SingleTargetApplyMode::AtomicReplace)
        .is_ok()
    {
        return Err("replaced a symlink at a reserved filename".into());
    }
    dest.remove_stale();
    if fs::read(&ledger)? != b"keep" || !path.is_symlink() {
        return Err("cleanup changed the link or the ledger".into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}
