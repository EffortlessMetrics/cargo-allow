use allow_core::{
    AllowConfig, AllowEntry, Finding, FindingKind, Lifecycle, Selector, SimpleDate, Span,
    StructuralIdentity,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) fn config_with(entry: AllowEntry) -> AllowConfig {
    let mut cfg = AllowConfig::empty();
    cfg.allow.push(entry);
    cfg
}

/// Build a healthy (not-yet-due, not-expired) Lifecycle relative to today so
/// test fixtures never silently flip to "review due" or "expired" as calendar
/// time advances. Created ~60 days ago, review in ~90 days, expires in ~180.
fn healthy_lifecycle() -> Lifecycle {
    let today = SimpleDate::today_utc_approx();
    Lifecycle {
        created: Some(today.add_days(-60).to_string()),
        review_after: Some(today.add_days(90).to_string()),
        expires: None,
    }
}

/// Like [healthy_lifecycle] but also sets an expiry ~180 days out.
fn healthy_lifecycle_with_expiry() -> Lifecycle {
    let today = SimpleDate::today_utc_approx();
    Lifecycle {
        created: Some(today.add_days(-60).to_string()),
        review_after: Some(today.add_days(90).to_string()),
        expires: Some(today.add_days(180).to_string()),
    }
}

pub(super) fn entry(id: &str) -> AllowEntry {
    AllowEntry {
        id: id.to_string(),
        kind: FindingKind::Panic,
        family: Some("unwrap".to_string()),
        path: Some(PathBuf::from("src/lib.rs")),
        glob: None,
        owner: "core".to_string(),
        classification: "reviewed_exception".to_string(),
        reason: "Range is validated before use.".to_string(),
        evidence: vec!["test:range_is_validated".to_string()],
        links: Vec::new(),
        occurrence_limit: Some(1),
        lifecycle: healthy_lifecycle_with_expiry(),
        selector: Selector {
            ast_kind: Some("method_call".to_string()),
            container: Some("load".to_string()),
            callee: Some("unwrap".to_string()),
            normalized_snippet_hash: Some("fnv1a64:1234".to_string()),
            ..Selector::default()
        },
        last_seen: None,
    }
}

pub(super) fn dependency_surface_entry(path: &str) -> AllowEntry {
    AllowEntry {
        id: "dep-cargo-toml".to_string(),
        kind: FindingKind::PolicyException,
        family: Some("dependency_surface".to_string()),
        path: Some(PathBuf::from(path)),
        glob: None,
        owner: "release".to_string(),
        classification: "dependency_surface".to_string(),
        reason: "Dependency surface is governed by policy.".to_string(),
        evidence: vec!["legacy-policy:dependency-surface".to_string()],
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: healthy_lifecycle(),
        selector: Selector {
            ast_kind: Some("dependency_surface".to_string()),
            symbol: Some(path.to_string()),
            target_fingerprint: Some("workspace_manifest".to_string()),
            ..Selector::default()
        },
        last_seen: None,
    }
}

pub(super) fn generated_code_entry(path: &str) -> AllowEntry {
    AllowEntry {
        id: "generated-schema".to_string(),
        kind: FindingKind::GeneratedCode,
        family: Some("generated_code".to_string()),
        path: Some(PathBuf::from(path)),
        glob: None,
        owner: "codegen".to_string(),
        classification: "generated_code".to_string(),
        reason: "Generated schema is tracked for review.".to_string(),
        evidence: vec!["legacy-policy:generated".to_string()],
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: healthy_lifecycle(),
        selector: Selector {
            ast_kind: Some("tracked_file".to_string()),
            symbol: Some(path.to_string()),
            target_fingerprint: Some("json".to_string()),
            ..Selector::default()
        },
        last_seen: None,
    }
}

pub(super) fn workflow_entry(
    id: &str,
    family: &str,
    ast_kind: &str,
    path: &str,
    target_fingerprint: Option<&str>,
) -> AllowEntry {
    AllowEntry {
        id: id.to_string(),
        kind: FindingKind::PolicyException,
        family: Some(family.to_string()),
        path: Some(PathBuf::from(path)),
        glob: None,
        owner: "ci".to_string(),
        classification: family.to_string(),
        reason: "Workflow surface is governed by policy.".to_string(),
        evidence: vec!["legacy-policy:workflow".to_string()],
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: healthy_lifecycle(),
        selector: Selector {
            ast_kind: Some(ast_kind.to_string()),
            symbol: Some(path.to_string()),
            target_fingerprint: target_fingerprint.map(str::to_string),
            ..Selector::default()
        },
        last_seen: None,
    }
}

pub(super) fn executable_entry(path: &str) -> AllowEntry {
    AllowEntry {
        id: "exec-package-proof".to_string(),
        kind: FindingKind::PolicyException,
        family: Some("executable_file".to_string()),
        path: Some(PathBuf::from(path)),
        glob: None,
        owner: "release".to_string(),
        classification: "executable_file".to_string(),
        reason: "Release helper intentionally retains an executable bit.".to_string(),
        evidence: vec!["legacy-policy:executable".to_string()],
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: healthy_lifecycle(),
        selector: Selector {
            ast_kind: Some("git_executable_file".to_string()),
            symbol: Some(path.to_string()),
            target_fingerprint: Some("git-mode:100755".to_string()),
            ..Selector::default()
        },
        last_seen: None,
    }
}

pub(super) fn config_policy_entry(
    id: &str,
    family: &str,
    path: &str,
    symbol: &str,
    target_fingerprint: &str,
) -> AllowEntry {
    AllowEntry {
        id: id.to_string(),
        kind: FindingKind::PolicyException,
        family: Some(family.to_string()),
        path: Some(PathBuf::from(path)),
        glob: None,
        owner: "infra".to_string(),
        classification: family.to_string(),
        reason: "Policy surface is retained for review.".to_string(),
        evidence: vec!["legacy-policy:policy".to_string()],
        links: Vec::new(),
        occurrence_limit: None,
        lifecycle: healthy_lifecycle(),
        selector: Selector {
            ast_kind: Some(family.to_string()),
            symbol: Some(symbol.to_string()),
            target_fingerprint: Some(target_fingerprint.to_string()),
            ..Selector::default()
        },
        last_seen: None,
    }
}

pub(super) fn finding(path: &str, line: u32, container: &str) -> Finding {
    let mut identity = StructuralIdentity::new("rust", "unsafe_fn");
    identity.container = Some(container.to_string());
    identity.normalized_snippet_hash = Some(format!("fnv1a64:{container}"));
    Finding {
        kind: FindingKind::Unsafe,
        family: Some("unsafe_fn".to_string()),
        path: PathBuf::from(path),
        span: Some(Span { line, column: 1 }),
        identity,
        message: "test finding".to_string(),
        ledger: None,
    }
}

pub(super) fn temp_root(label: &str) -> PathBuf {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_else(|err| std::panic::panic_any(format!("system clock: {err}")))
        .as_nanos();
    let root = std::env::temp_dir().join(format!(
        "cargo-allow-diff-{label}-{}-{unique}",
        std::process::id()
    ));
    fs::create_dir_all(&root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("temp root: {err}")));
    root
}

pub(super) fn isolate_fixture_repository(command: &mut Command) {
    // Keep git config, add and commit in the fixture. A hook can export
    // any of Git's repository-local settings (git rev-parse --local-env-vars).
    for name in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_CONFIG",
        "GIT_CONFIG_PARAMETERS",
        "GIT_CONFIG_COUNT",
        "GIT_IMPLICIT_WORK_TREE",
        "GIT_GRAFT_FILE",
        "GIT_NO_REPLACE_OBJECTS",
        "GIT_REPLACE_REF_BASE",
        "GIT_PREFIX",
        "GIT_SHALLOW_FILE",
    ] {
        command.env_remove(name);
    }
}

pub(super) fn fixture_git_command(root: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(root);
    isolate_fixture_repository(&mut command);
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "nul" } else { "/dev/null" },
        )
        .env_remove("GIT_TEMPLATE_DIR");
    command
}

pub(super) fn git(root: &Path, args: &[&str]) {
    let output = fixture_git_command(root)
        .args(args)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("git {args:?}: {err}")));
    if !output.status.success() {
        std::panic::panic_any(format!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
}
