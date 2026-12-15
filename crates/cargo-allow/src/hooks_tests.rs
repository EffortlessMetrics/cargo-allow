use crate::hooks::{HookStage, build_plan, render_managed_hook, write_created_hook_receipt};
use std::fs;

#[test]
fn receipt_race_after_hook_creation_names_the_partial_result()
-> Result<(), Box<dyn std::error::Error>> {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "cargo-allow-hook-receipt-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir(&root)?;
    let hook = root.join("pre-commit");
    let path = root.join("apply.json");
    let dest = crate::report_outputs::Destination::hook_receipt(&root, &path, &[&hook])?;
    let plan = build_plan(HookStage::PreCommit);
    fs::write(&hook, render_managed_hook(&plan))?;
    fs::write(&path, b"other writer")?;
    let result = write_created_hook_receipt(&root, &plan, &hook, &dest);
    if !result.is_err_and(|e| e.to_string().contains("created managed hook")) {
        return Err("receipt race must report the hook was already created".into());
    }
    if !hook.is_file() || fs::read(&path)? != b"other writer" {
        return Err("receipt race changed the hook or another writer's file".into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}
