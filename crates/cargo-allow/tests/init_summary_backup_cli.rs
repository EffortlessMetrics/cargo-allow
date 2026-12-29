//! Real-process init backup and bootstrap collision regressions (#4714, #3721).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);
const POLICY: &[u8] = b"policy = \"cargo-allow\"\n# original-policy-canary\n";
const BACKUP: &[u8] = b"# original-backup-canary\n";

struct Root(PathBuf);

impl Root {
    fn new() -> Result<Self, String> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_nanos();
        let serial = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "cargo-allow-init-summary-backup-{}-{now}-{serial}",
            std::process::id()
        ));
        fs::create_dir(&path).map_err(|error| error.to_string())?;
        Ok(Self(path))
    }

    fn seed(&self, config: &str, backup_exists: bool) -> Result<(PathBuf, PathBuf), String> {
        let policy = self.0.join(config);
        let parent = policy.parent().ok_or("policy has no parent")?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        fs::write(&policy, POLICY).map_err(|error| error.to_string())?;
        // Pin the writer's existing replacement-extension contract, including
        // non-.toml configurations; this is not an appended ".bak" suffix.
        let backup = policy.with_extension("toml.bak");
        if backup_exists {
            fs::write(&backup, BACKUP).map_err(|error| error.to_string())?;
        }
        Ok((policy, backup))
    }

    fn run(&self, config: &str, summary: &Path, mode: &str) -> Result<Output, String> {
        let cwd = self.0.join("work");
        fs::create_dir_all(&cwd).map_err(|error| error.to_string())?;
        let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-allow"));
        command
            .current_dir(&cwd)
            .arg("--command-summary-output")
            .arg(summary)
            .args(["init", "--strict", "--root"])
            .arg(&self.0);
        if config != "policy/allow.toml" {
            command.args(["--config", config]);
        }
        match mode {
            "force" => {
                command.arg("--force");
            }
            "dry-run" => {
                command.arg("--dry-run");
            }
            "refusal" => {}
            _ => return Err(format!("unknown test mode: {mode}")),
        }
        command.output().map_err(|error| error.to_string())
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn bytes(path: &Path) -> Result<Option<Vec<u8>>, String> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("read {}: {error}", path.display())),
    }
}

fn require(condition: bool, message: impl Into<String>) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(message.into())
    }
}

#[test]
fn init_summary_collision_preserves_policy_and_backup_on_every_route() -> Result<(), String> {
    for config in ["policy/allow.toml", "custom/ledger.data"] {
        for backup_exists in [false, true] {
            for mode in ["force", "refusal", "dry-run"] {
                let root = Root::new()?;
                let (policy, backup) = root.seed(config, backup_exists)?;
                let before = bytes(&backup)?;
                // Summary is cwd-relative while --config is root-relative.
                // The dot component exercises canonical alias comparison.
                let summary = Path::new("../.").join(Path::new(config).with_extension("toml.bak"));
                let output = root.run(config, &summary, mode)?;
                require(
                    !output.status.success(),
                    format!("{config}/{mode}: colliding summary unexpectedly succeeded"),
                )?;
                require(
                    bytes(&policy)?.as_deref() == Some(POLICY) && bytes(&backup)? == before,
                    format!("{config}/{mode}: summary changed policy or backup bytes/absence"),
                )?;
            }
        }
    }
    Ok(())
}

#[test]
fn init_backup_collision_refuses_before_creating_a_new_policy() -> Result<(), String> {
    for mode in ["force", "refusal", "dry-run"] {
        let root = Root::new()?;
        let (policy, backup) = root.seed("policy/allow.toml", true)?;
        fs::remove_file(&policy).map_err(|error| error.to_string())?;
        let output = root.run(
            "policy/allow.toml",
            Path::new("../policy/allow.toml.bak"),
            mode,
        )?;
        require(
            !output.status.success(),
            "new-policy collision must be refused",
        )?;
        require(
            bytes(&policy)?.is_none() && bytes(&backup)?.as_deref() == Some(BACKUP),
            "refused new-policy init changed policy absence or the retained backup",
        )?;
    }
    Ok(())
}

#[test]
fn init_separate_summary_keeps_success_preview_and_error_outputs() -> Result<(), String> {
    for config in ["policy/allow.toml", "custom/ledger.data"] {
        for mode in ["force", "refusal", "dry-run"] {
            let root = Root::new()?;
            let (policy, backup) = root.seed(config, true)?;
            let summary = root.0.join("summary.json");
            let output = root.run(config, Path::new("../summary.json"), mode)?;
            require(
                output.status.success() == (mode != "refusal"),
                format!("{config}/{mode}: wrong exit: {:?}", output.status),
            )?;
            let value: serde_json::Value =
                serde_json::from_slice(&fs::read(&summary).map_err(|error| error.to_string())?)
                    .map_err(|error| error.to_string())?;
            require(
                value.get("operation").and_then(serde_json::Value::as_str) == Some("init"),
                "noncolliding summary must still be emitted as an init summary",
            )?;
            let expected_backup = if mode == "force" { POLICY } else { BACKUP };
            require(
                bytes(&backup)?.as_deref() == Some(expected_backup),
                "valid summary corrupted the expected recovery copy",
            )?;
            if mode != "force" {
                require(
                    bytes(&policy)?.as_deref() == Some(POLICY),
                    "read-only route changed policy",
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn init_summary_through_parent_symlink_cannot_alias_backup() -> Result<(), String> {
    let root = Root::new()?;
    let (policy, backup) = root.seed("policy/allow.toml", true)?;
    std::os::unix::fs::symlink(root.0.join("policy"), root.0.join("alias"))
        .map_err(|error| error.to_string())?;
    let output = root.run(
        "policy/allow.toml",
        Path::new("../alias/allow.toml.bak"),
        "force",
    )?;
    require(
        !output.status.success(),
        "symlink backup collision must be refused",
    )?;
    require(
        bytes(&policy)?.as_deref() == Some(POLICY) && bytes(&backup)?.as_deref() == Some(BACKUP),
        "symlink collision changed the policy or its backup",
    )
}

#[test]
fn init_summary_file_ancestry_preserves_bytes_and_absence() -> Result<(), String> {
    for config in ["policy/allow.toml", "custom/ledger.data"] {
        for policy_exists in [false, true] {
            for mode in ["force", "refusal", "dry-run"] {
                for relationship in ["policy-child", "backup-child", "policy-parent"] {
                    let root = Root::new()?;
                    let policy = root.0.join(config);
                    let backup = policy.with_extension("toml.bak");
                    if policy_exists {
                        root.seed(config, false)?;
                    }
                    let before = bytes(&policy)?;
                    let parent = policy.parent().ok_or("policy has no parent")?;
                    let parent_existed = parent.exists();
                    let summary = match relationship {
                        "policy-child" => policy.join("nested/summary.json"),
                        "backup-child" => backup.join("nested/summary.json"),
                        "policy-parent" => parent.to_path_buf(),
                        _ => return Err("unexpected relationship".to_string()),
                    };
                    let output = root.run(config, &summary, mode)?;
                    require(
                        !output.status.success(),
                        format!("{config}/{mode}/{relationship}: file ancestry accepted"),
                    )?;
                    require(
                        bytes(&policy)? == before
                            && bytes(&backup)?.is_none()
                            && parent.exists() == parent_existed,
                        format!(
                            "{config}/{mode}/{relationship}: refusal changed policy, backup or parent"
                        ),
                    )?;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn init_summary_prefix_lookalike_directory_remains_supported() -> Result<(), String> {
    for mode in ["force", "refusal", "dry-run"] {
        let root = Root::new()?;
        let (policy, backup) = root.seed("policy/allow.toml", true)?;
        let summary = root.0.join("policy/allow.toml.bak-extra/summary.json");
        let output = root.run("policy/allow.toml", &summary, mode)?;
        require(
            output.status.success() == (mode != "refusal") && summary.is_file(),
            "component-distinct prefix sibling must still emit its summary",
        )?;
        let expected = if mode == "force" { POLICY } else { BACKUP };
        require(
            bytes(&backup)?.as_deref() == Some(expected),
            "sibling summary changed backup",
        )?;
        if mode != "force" {
            require(
                bytes(&policy)?.as_deref() == Some(POLICY),
                "read-only route changed policy",
            )?;
        }
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn init_config_symlink_reserves_canonical_backup_on_every_route() -> Result<(), String> {
    for backup_exists in [false, true] {
        for mode in ["force", "refusal", "dry-run"] {
            for child in [false, true] {
                let root = Root::new()?;
                let (policy, backup) = root.seed("policy/allow.toml", backup_exists)?;
                let before = bytes(&backup)?;
                std::os::unix::fs::symlink(&policy, root.0.join("alias.policy"))
                    .map_err(|error| error.to_string())?;
                let summary = if child {
                    backup.join("summary.json")
                } else {
                    backup.clone()
                };
                let output = root.run("alias.policy", &summary, mode)?;
                require(
                    !output.status.success(),
                    "canonical backup collision must be refused",
                )?;
                require(
                    bytes(&policy)?.as_deref() == Some(POLICY) && bytes(&backup)? == before,
                    "config symlink route changed canonical policy or backup",
                )?;
                require(
                    fs::symlink_metadata(root.0.join("alias.policy"))
                        .map_err(|error| error.to_string())?
                        .file_type()
                        .is_symlink(),
                    "config alias must remain unchanged",
                )?;
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn init_config_symlink_noncolliding_summaries_preserve_writer_refusal() -> Result<(), String> {
    for mode in ["force", "refusal", "dry-run"] {
        let root = Root::new()?;
        let (policy, backup) = root.seed("policy/allow.toml", true)?;
        std::os::unix::fs::symlink(&policy, root.0.join("alias.policy"))
            .map_err(|error| error.to_string())?;
        let summary = root.0.join("summary.json");
        let output = root.run("alias.policy", &summary, mode)?;
        require(
            output.status.success() == (mode == "dry-run") && summary.is_file(),
            "noncolliding summary must preserve preview and writer/error behavior",
        )?;
        require(
            bytes(&policy)?.as_deref() == Some(POLICY)
                && bytes(&backup)?.as_deref() == Some(BACKUP),
            "noncolliding config-link route changed protected bytes",
        )?;
    }
    Ok(())
}

// #3721: every selected spec-system file, including the final template, is
// preflighted before the first profile, backup, ledger or directory write.
const PROFILE: &str = ".allow/profiles/spec-system.toml";
const LAST_TEMPLATE: &str = "docs/templates/pr-body.md";

fn spec_init(root: &Root, args: &[&str]) -> Result<Output, std::io::Error> {
    Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
        .current_dir(&root.0)
        .args(["init", "--profile", "spec-system", "--root", "."])
        .args(args)
        .output()
}

#[test]
fn spec_system_init_preflights_complete_file_set() -> Result<(), Box<dyn std::error::Error>> {
    for config in [
        ".allow/artifacts/./doc-artifacts.toml",
        "docs/status/../templates/pr-body.md",
        "docs/templates/pr-body.md/child",
        "docs/templates",
        "policy/unused/../allow.toml",
        ".allow/config.toml",
        ".git/config",
        "nested/.git/config",
        ".allow/goals",
        ".allow/goals/active.toml",
        #[cfg(windows)]
        ".ALLOW/GOALS/another.toml",
        #[cfg(windows)]
        "profile:alternate",
        #[cfg(windows)]
        "profile.toml.",
        ".allow/compatibility/intent-delegation.toml",
    ] {
        let root = Root::new()?;
        for mode in ["--dry-run", "--force"] {
            let output = spec_init(&root, &["--config", config, mode])?;
            require(
                !output.status.success(),
                format!("accepted {config}/{mode}"),
            )?;
            require(
                fs::read_dir(&root.0)?.next().is_none(),
                format!("created files or directories for {config}/{mode}"),
            )?;
        }
    }
    Ok(())
}

#[test]
fn spec_system_init_preserves_kept_files_and_only_backs_up_primary()
-> Result<(), Box<dyn std::error::Error>> {
    let root = Root::new()?;
    let template = root.0.join(LAST_TEMPLATE);
    fs::create_dir_all(root.0.join("docs/templates"))?;
    fs::write(&template, b"keep this template")?;
    let preview = spec_init(&root, &["--dry-run"])?;
    require(
        preview.status.success()
            && String::from_utf8(preview.stdout)?.contains(&format!("would keep {LAST_TEMPLATE}"))
            && !root.0.join(".allow").exists(),
        "preview changed state or lost the keep action",
    )?;
    let first = spec_init(&root, &[])?;
    require(
        first.status.success()
            && String::from_utf8(first.stdout)?.contains(&format!("kept {LAST_TEMPLATE}"))
            && fs::read(&template)? == b"keep this template",
        "non-force init replaced a kept file",
    )?;
    let profile = root.0.join(PROFILE);
    let saved = fs::read(&profile)?;
    let force = spec_init(&root, &["--force"])?;
    require(
        force.status.success()
            && fs::read(profile.with_extension("toml.bak"))? == saved
            && fs::read(&template)? != b"keep this template"
            && !template.with_extension("toml.bak").exists(),
        "forced init lost the primary backup or changed the secondary backup contract",
    )?;
    Ok(())
}

#[test]
fn spec_system_repeated_force_preserves_the_original_backup_and_all_targets()
-> Result<(), Box<dyn std::error::Error>> {
    let root = Root::new()?;
    require(spec_init(&root, &[])?.status.success(), "initial bootstrap")?;
    let profile = root.0.join(PROFILE);
    let backup = profile.with_extension("toml.bak");
    let template = root.0.join(LAST_TEMPLATE);
    let original = format!("{}\n# original\n", fs::read_to_string(&profile)?);
    fs::write(&profile, &original)?;
    require(
        spec_init(&root, &["--force"])?.status.success(),
        "first force",
    )?;
    let current = format!("{}\n# customized\n", fs::read_to_string(&profile)?);
    fs::write(&profile, &current)?;
    fs::write(&template, b"last template")?;
    let preview = ["--force", "--dry-run"];
    for flags in [preview.as_slice(), &["--force"]] {
        let result = spec_init(&root, flags)?;
        require(
            !result.status.success()
                && String::from_utf8_lossy(&result.stderr).contains("backup")
                && fs::read_to_string(&profile)? == current
                && fs::read_to_string(&backup)? == original
                && fs::read(&template)? == b"last template",
            format!("{flags:?} did not protect the recovery path and bootstrap files: {result:?}"),
        )?;
    }
    Ok(())
}

#[test]
fn spec_system_init_refuses_invalid_last_target_before_writing()
-> Result<(), Box<dyn std::error::Error>> {
    for case in ["file-parent", "directory", "hard-link", "selected-policy"] {
        let root = Root::new()?;
        let template = root.0.join(LAST_TEMPLATE);
        let parent = root.0.join("docs/templates");
        fs::create_dir_all(root.0.join("docs"))?;
        let policy = root.0.join("allow.toml");
        fs::write(&policy, POLICY)?;
        match case {
            "file-parent" => fs::write(&parent, b"blocked")?,
            "directory" => fs::create_dir_all(&template)?,
            "hard-link" => {
                fs::create_dir(&parent)?;
                fs::hard_link(&policy, &template)?;
            }
            "selected-policy" => {
                fs::create_dir(&parent)?;
                fs::write(&template, POLICY)?;
                fs::write(
                    root.0.join("Cargo.toml"),
                    format!("[package.metadata.cargo-allow]\nconfig = \"{LAST_TEMPLATE}\"\n"),
                )?;
            }
            _ => return Err("unexpected fixture".into()),
        }
        let output = spec_init(&root, &["--force"])?;
        require(
            !output.status.success()
                && !root.0.join(".allow").exists()
                && !root.0.join("docs/proposals").exists()
                && fs::read(&policy)? == POLICY,
            format!("{case} left partial writes"),
        )?;
        if matches!(case, "hard-link" | "selected-policy") {
            require(
                fs::read(&template)? == POLICY,
                format!("changed {case} bytes"),
            )?;
        }
    }
    Ok(())
}

#[cfg(unix)]
#[test]
fn spec_system_init_rejects_redirected_parents_and_leaves() -> Result<(), Box<dyn std::error::Error>>
{
    use std::os::unix::fs::symlink;
    for case in [
        "parent",
        "dangling-parent",
        "leaf",
        "dangling-leaf",
        "backup",
    ] {
        let root = Root::new()?;
        let foreign = Root::new()?;
        let sentinel = foreign.0.join("untouched");
        fs::write(&sentinel, POLICY)?;
        let profile = root.0.join(PROFILE);
        let parent = root.0.join("docs/templates");
        let link = match case {
            "parent" | "dangling-parent" => parent,
            "backup" => {
                require(
                    spec_init(&root, &[])?.status.success(),
                    "fixture init failed",
                )?;
                fs::write(root.0.join(LAST_TEMPLATE), b"original template")?;
                profile.with_extension("toml.bak")
            }
            _ => root.0.join(LAST_TEMPLATE),
        };
        fs::create_dir_all(link.parent().ok_or("missing parent")?)?;
        let destination = match case {
            "parent" => foreign.0.clone(),
            "dangling-parent" | "dangling-leaf" => foreign.0.join("absent"),
            _ => sentinel.clone(),
        };
        symlink(&destination, &link)?;
        let before = bytes(&profile)?;
        let output = spec_init(&root, &["--force"])?;
        require(
            !output.status.success()
                && bytes(&profile)? == before
                && fs::read_link(&link)? == destination
                && fs::read(&sentinel)? == POLICY
                && fs::read_dir(&foreign.0)?.count() == 1,
            format!("{case} was followed, replaced or left partial writes"),
        )?;
        if case == "backup" {
            require(
                fs::read(root.0.join(LAST_TEMPLATE))? == b"original template",
                "backup refusal changed a secondary",
            )?;
        }
    }
    Ok(())
}

#[test]
fn spec_system_init_reserves_live_policy_backup() -> Result<(), Box<dyn std::error::Error>> {
    let root = Root::new()?;
    let config = "policy/allow.profile";
    require(
        spec_init(&root, &["--config", config])?.status.success(),
        "fixture init failed",
    )?;
    let (_, backup) = root.seed("policy/allow.toml", true)?;
    let profile = root.0.join(config);
    let before = fs::read(&profile)?;
    let template = root.0.join(LAST_TEMPLATE);
    fs::write(&template, b"unchanged")?;
    let output = spec_init(&root, &["--config", config, "--force"])?;
    require(
        !output.status.success()
            && fs::read(&backup)? == BACKUP
            && fs::read(&profile)? == before
            && fs::read(&template)? == b"unchanged",
        "primary replacement could alias a live policy backup",
    )?;
    Ok(())
}
