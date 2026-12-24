//! Drift guard for the published support matrix (#2478).
//!
//! `docs/support-matrix.toml` states what the repository proves about
//! versions, platforms, channels, and schemas. A support claim is only worth
//! publishing if it cannot quietly fall out of date, so every row is checked
//! against the thing it describes: the workspace manifest, the CI workflows,
//! and the artifact contracts the code actually emits.
//!
//! Claim boundary: this compares declared strings across repository files. It
//! does not execute a platform, install a release, or validate a schema
//! payload — it proves the published matrix still matches the repository.

const MATRIX: &str = include_str!("../../../docs/support-matrix.toml");
const CARGO_TOML: &str = include_str!("../../../Cargo.toml");
const CAPABILITIES_SOURCE: &str = include_str!("../src/capabilities.rs");
const CLI_SOURCE: &str = include_str!("../src/cli.rs");
const CI_WORKFLOW: &str = include_str!("../../../.github/workflows/ci.yml");
const RELEASE_WORKFLOW: &str = include_str!("../../../.github/workflows/release.yml");
const SUPPORT_DOC: &str = include_str!("../../../SUPPORT.md");
const GETTING_STARTED: &str = include_str!("../../../docs/getting-started.md");
const ADOPTION_GUIDE: &str = include_str!("../../../docs/how-to/adopt-cargo-allow.md");
const PUBLISHED_REGISTRY: &str =
    include_str!("../../../docs/dogfood/fixtures/getting-started/published-command-registry.toml");
const PRE_COMMIT_HOOK: &str = include_str!("../../../.pre-commit-hooks.yaml");

/// Read a `key = "value"` string from the matrix.
///
/// Uses `get` rather than range indexing: cargo-allow flags `string_slice` as
/// a panic-family finding, and its own tests should not need a receipt for a
/// panic they can simply avoid.
fn matrix_value(key: &str) -> String {
    let marker = format!("{key} = \"");
    let rest = MATRIX
        .find(&marker)
        .and_then(|start| MATRIX.get(start.saturating_add(marker.len())..))
        .unwrap_or_else(|| std::panic::panic_any(format!("support matrix missing `{key}`")));
    rest.find('"')
        .and_then(|end| rest.get(..end))
        .unwrap_or_else(|| std::panic::panic_any(format!("support matrix `{key}` unterminated")))
        .to_string()
}

fn matrix_table_value(table: &str, key: &str) -> String {
    let header = format!("[{table}]");
    let start = MATRIX
        .find(&header)
        .and_then(|index| MATRIX.get(index.saturating_add(header.len())..))
        .unwrap_or_else(|| std::panic::panic_any(format!("support matrix missing `{table}`")));
    let section = start
        .split_once("\n[")
        .map_or(start, |(section, _)| section);
    let marker = format!("{key} = \"");
    let rest = section
        .find(&marker)
        .and_then(|index| section.get(index.saturating_add(marker.len())..))
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("support matrix `{table}` missing `{key}`"))
        });
    rest.find('"')
        .and_then(|end| rest.get(..end))
        .unwrap_or_else(|| {
            std::panic::panic_any(format!("support matrix `{table}.{key}` is unterminated"))
        })
        .to_string()
}

fn matrix_table_contains(table: &str, text: &str) -> bool {
    let header = format!("[{table}]");
    let Some(start) = MATRIX
        .find(&header)
        .and_then(|index| MATRIX.get(index.saturating_add(header.len())..))
    else {
        return false;
    };
    let section = start
        .split_once("\n[")
        .map_or(start, |(section, _)| section);
    section.lines().any(|line| line.trim() == text)
}

fn source_string_constant(source: &str, name: &str) -> String {
    let marker = format!("{name}: &str = \"");
    let rest = source
        .find(&marker)
        .and_then(|start| source.get(start.saturating_add(marker.len())..))
        .unwrap_or_else(|| std::panic::panic_any(format!("source is missing `{name}`")));
    rest.find('"')
        .and_then(|end| rest.get(..end))
        .unwrap_or_else(|| std::panic::panic_any(format!("source `{name}` is unterminated")))
        .to_string()
}

/// The MSRV the matrix publishes must be the workspace MSRV. A support
/// document promising a Rust version the workspace does not declare is a
/// false claim, in the same family as the release-manifest drift #2896 closed.
#[test]
fn published_msrv_matches_the_workspace_manifest() {
    let declared = CARGO_TOML
        .lines()
        .find_map(|line| line.trim().strip_prefix("rust-version = "))
        .map(|value| value.trim().trim_matches('"').to_string())
        .unwrap_or_else(|| std::panic::panic_any("Cargo.toml has no rust-version"));

    assert_eq!(
        matrix_value("msrv"),
        declared,
        "support matrix MSRV must match Cargo.toml rust-version"
    );
    assert!(
        SUPPORT_DOC.contains(&declared),
        "SUPPORT.md must state the same MSRV"
    );
}

/// The published version must match the registry snapshot the first-hour docs
/// already pin, so the two cannot disagree about what is installable.
#[test]
fn published_version_matches_the_command_registry_snapshot() {
    let registry_version = PUBLISHED_REGISTRY
        .lines()
        .find_map(|line| line.trim().strip_prefix("version = "))
        .map(|value| value.trim().trim_matches('"').to_string())
        .unwrap_or_else(|| std::panic::panic_any("registry has no version"));

    assert_eq!(
        matrix_value("published_version"),
        registry_version,
        "support matrix published_version must match the published command registry"
    );
}

/// The support matrix must expose the installed capability contract without
/// treating the source-candidate catalog as a published artifact schema or a
/// semantic-analysis guarantee.
#[test]
fn capability_contract_matches_the_cli_and_first_hour_docs() {
    assert_eq!(
        matrix_table_value("capabilities", "schema"),
        source_string_constant(CAPABILITIES_SOURCE, "SENSOR_CAPABILITY_SCHEMA"),
        "support matrix capability schema must match the CLI catalog"
    );
    assert!(
        matrix_table_contains("capabilities", "generation = 1"),
        "support matrix capability generation must match the v1 CLI catalog"
    );
    assert_eq!(
        matrix_table_value("capabilities", "command"),
        "cargo-allow capabilities --format json",
        "support matrix must name the machine-readable installed command"
    );
    assert_eq!(
        matrix_table_value("capabilities", "support"),
        "source-candidate",
        "the capability command must remain explicitly source-candidate"
    );
    assert!(
        CLI_SOURCE.contains("Capabilities(capabilities::CapabilitiesArgs)"),
        "CLI command graph must still expose the capability command"
    );
    assert!(
        PUBLISHED_REGISTRY.contains("capabilities"),
        "published command registry must expose the capability command"
    );
    assert!(
        GETTING_STARTED.contains("cargo run -p cargo-allow -- capabilities --format json"),
        "first-hour docs must teach the machine-readable capability command"
    );
    assert!(
        GETTING_STARTED.contains(
            "cargo run -p cargo-allow -- capabilities --root . --config policy/allow.toml --format json"
        ),
        "first-hour docs must teach policy-backed configured capability discovery"
    );
    assert!(
        GETTING_STARTED.contains("configured_file_families"),
        "first-hour docs must describe the configured capability projection"
    );
}

/// Keep the first-hour evidence vocabulary aligned with the parser's canonical
/// prefixes. This is a text-level documentation contract; it does not prove
/// that an evidence target exists or that an external tool was executed.
#[test]
fn getting_started_documents_all_canonical_evidence_prefixes() {
    let guide = normalize_contract_text(GETTING_STARTED);
    for prefix in allow_policy::canonical_evidence_prefixes() {
        assert!(
            guide.contains(&format!("`{prefix}:`")),
            "getting-started is missing canonical evidence prefix `{prefix}:`"
        );
    }
}

/// The pre-commit manifest must expose two distinct subjects:
///
/// - `cargo-allow` evaluates the exact Git index candidate at pre-commit;
/// - `cargo-allow-worktree` retains the tracked-worktree advisory for local
///   pre-commit and pre-push feedback.
///
/// This is a text-level contract check; staged runtime behavior is proved by
/// the dedicated staged conformance suite.
#[test]
fn precommit_hook_contract_has_exact_staged_and_worktree_paths() -> Result<(), String> {
    validate_precommit_hook_contract(PRE_COMMIT_HOOK, ADOPTION_GUIDE)
}

fn hook_block(manifest: &str, id: &str) -> Result<String, String> {
    let mut block = Vec::new();
    let mut in_target = false;

    for line in manifest.lines() {
        if let Some(current_id) = line.strip_prefix("- id: ") {
            if in_target {
                break;
            }
            in_target = current_id.trim() == id;
        }
        if in_target {
            block.push(line.trim());
        }
    }

    if block.is_empty() {
        return Err(format!("pre-commit manifest is missing hook `{id}`"));
    }
    Ok(block.join(" "))
}

fn validate_hook_fields(
    block: &str,
    hook_name: &str,
    fields: &[(&str, &str)],
) -> Result<(), String> {
    for &(field, value) in fields {
        if !block.contains(value) {
            return Err(format!("{hook_name} hook is missing {field}: {value}"));
        }
    }
    Ok(())
}

fn validate_precommit_hook_contract(
    pre_commit_hook: &str,
    adoption_guide: &str,
) -> Result<(), String> {
    let staged = hook_block(pre_commit_hook, "cargo-allow")?;
    validate_hook_fields(
        &staged,
        "exact staged",
        &[
            (
                "name",
                "name: cargo-allow exact staged no-new source exception check",
            ),
            (
                "description",
                "exact Git index candidate; unsupported staged adapters fail closed",
            ),
            (
                "entry",
                "entry: cargo-allow check --staged --phase precommit --mode no-new",
            ),
            ("language", "language: system"),
            ("filename forwarding", "pass_filenames: false"),
            ("execution policy", "always_run: true"),
            ("stage scope", "stages: [pre-commit]"),
        ],
    )?;
    if staged.contains("pre-push") {
        return Err("exact staged hook must not claim pre-push commit/tree evidence".into());
    }

    let worktree = hook_block(pre_commit_hook, "cargo-allow-worktree")?;
    validate_hook_fields(
        &worktree,
        "worktree advisory",
        &[
            (
                "name",
                "name: cargo-allow worktree no-new source exception check",
            ),
            (
                "description",
                "tracked worktree; this is advisory for commit and push bytes",
            ),
            ("entry", "entry: cargo-allow check --mode no-new"),
            ("language", "language: system"),
            ("filename forwarding", "pass_filenames: false"),
            ("execution policy", "always_run: true"),
            ("stage scope", "stages: [pre-commit, pre-push]"),
        ],
    )?;
    if worktree.contains("--staged") || worktree.contains("--phase precommit") {
        return Err("worktree advisory hook must not claim exact staged-index evidence".into());
    }

    let guide = normalize_contract_text(adoption_guide);
    for required in [
        "default `cargo-allow` hook evaluates the exact Git index candidate",
        "including partially staged files",
        "registered only for the `pre-commit` stage",
        "`cargo-allow-worktree`",
        "may inspect unstaged bytes",
        "CI remains the authoritative merge backstop",
        "Use the worktree hook when exact staged evaluation fails closed",
    ] {
        if !guide.contains(required) {
            return Err(format!(
                "adoption guide is missing subject-boundary text: {required}"
            ));
        }
    }
    Ok(())
}

fn normalize_contract_text(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Apply one negative-control mutation to the manifest text. The manifest is
/// embedded from the checkout working tree, so its line endings depend on the
/// platform checkout settings (LF blobs can become CRLF working-tree bytes);
/// normalize before matching, and require the mutation to land so a stale
/// pattern fails loudly instead of leaving the negative control inert.
fn mutated_hook(old: &str, new: &str) -> Result<String, String> {
    let normalized = PRE_COMMIT_HOOK.replace("\r\n", "\n");
    let mutated = normalized.replacen(old, new, 1);
    if mutated == normalized {
        return Err(format!("negative-control mutation did not apply: {old:?}"));
    }
    Ok(mutated)
}

#[test]
fn precommit_hook_contract_rejects_missing_staged_selector() -> Result<(), String> {
    let hook = mutated_hook(
        "entry: cargo-allow check --staged --phase precommit --mode no-new",
        "entry: cargo-allow check --mode no-new",
    )?;
    let error = validate_precommit_hook_contract(&hook, ADOPTION_GUIDE)
        .err()
        .ok_or_else(|| "staged hook without a staged selector was accepted".to_string())?;
    if !error.contains("exact staged hook is missing entry") {
        return Err(format!("unexpected staged-entry error: {error}"));
    }
    Ok(())
}

#[test]
fn precommit_hook_contract_rejects_pre_push_for_exact_subject() -> Result<(), String> {
    let hook = mutated_hook(
        "stages: [pre-commit]\n\n- id: cargo-allow-worktree",
        "stages: [pre-commit, pre-push]\n\n- id: cargo-allow-worktree",
    )?;
    let error = validate_precommit_hook_contract(&hook, ADOPTION_GUIDE)
        .err()
        .ok_or_else(|| "exact staged hook registered for pre-push was accepted".to_string())?;
    if !error.contains("missing stage scope") && !error.contains("must not claim pre-push") {
        return Err(format!("unexpected staged-scope error: {error}"));
    }
    Ok(())
}

#[test]
fn precommit_hook_contract_rejects_worktree_exact_index_claim() -> Result<(), String> {
    let hook = mutated_hook(
        "entry: cargo-allow check --mode no-new\n  language: system\n  pass_filenames: false\n  always_run: true\n  stages: [pre-commit, pre-push]",
        "entry: cargo-allow check --staged --phase precommit --mode no-new\n  language: system\n  pass_filenames: false\n  always_run: true\n  stages: [pre-commit, pre-push]",
    )?;
    let error = validate_precommit_hook_contract(&hook, ADOPTION_GUIDE)
        .err()
        .ok_or_else(|| "worktree hook claiming exact staged evidence was accepted".to_string())?;
    if !error.contains("worktree advisory hook is missing entry")
        && !error.contains("must not claim exact staged-index")
    {
        return Err(format!("unexpected worktree-claim error: {error}"));
    }
    Ok(())
}

#[test]
fn precommit_hook_contract_rejects_missing_subject_boundary() -> Result<(), String> {
    let error = validate_precommit_hook_contract(PRE_COMMIT_HOOK, "")
        .err()
        .ok_or_else(|| "missing adoption subject boundary was accepted".to_string())?;
    if !error.contains("subject-boundary") {
        return Err(format!("unexpected subject-boundary error: {error}"));
    }
    Ok(())
}

/// The candidate version must be the workspace version, and must still be
/// recorded as unpublished. If someone publishes 0.2.0 without updating this,
/// the matrix would keep telling users it is unavailable.
#[test]
fn candidate_version_matches_the_workspace_and_is_marked_unpublished() {
    let workspace_version = CARGO_TOML
        .lines()
        .find_map(|line| line.trim().strip_prefix("version = "))
        .map(|value| value.trim().trim_matches('"').to_string())
        .unwrap_or_else(|| std::panic::panic_any("Cargo.toml has no version"));

    assert_eq!(
        matrix_value("candidate_version"),
        workspace_version,
        "support matrix candidate_version must match the workspace version"
    );
    assert!(
        MATRIX.contains("candidate_published = false"),
        "0.2.0 is unpublished; see docs/release/0.2.0.md"
    );
}

/// Every platform the matrix claims as proven must name a runner that really
/// appears in a workflow. This is the anti-invention guard: it makes it
/// impossible to publish a platform claim no CI job backs.
#[test]
fn every_ci_proven_platform_names_a_runner_that_exists() {
    let workflows = format!("{CI_WORKFLOW}{RELEASE_WORKFLOW}");
    let mut proven = 0;

    for block in MATRIX.split("[[platform]]").skip(1) {
        let runner = block
            .lines()
            .find_map(|line| line.trim().strip_prefix("runner = "))
            .map(|value| value.trim().trim_matches('"').to_string())
            .unwrap_or_else(|| std::panic::panic_any("platform row has no runner"));
        let tier = block
            .lines()
            .find_map(|line| line.trim().strip_prefix("tier = "))
            .map(|value| value.trim().trim_matches('"').to_string())
            .unwrap_or_else(|| std::panic::panic_any("platform row has no tier"));

        match tier.as_str() {
            "ci_proven" | "ci_proven_bounded" | "install_proven" => {
                assert!(
                    workflows.contains(&format!("runs-on: {runner}"))
                        || workflows.contains(&runner),
                    "platform claims `{tier}` on `{runner}`, but no workflow uses that runner"
                );
                proven += 1;
            }
            "not_proven" => assert_eq!(
                runner, "none",
                "an unproven platform must not name a runner"
            ),
            other => std::panic::panic_any(format!("unknown platform tier `{other}`")),
        }
    }

    assert!(proven >= 2, "expected at least the linux and windows rows");
}

/// The schema list must be exactly what the code emits. A stale list would
/// publish a compatibility surface that does not exist, or omit one that does.
#[test]
fn schema_ids_match_the_artifact_contracts() {
    let mut declared: Vec<String> = MATRIX
        .split("ids = [")
        .nth(1)
        .unwrap_or_else(|| std::panic::panic_any("support matrix has no schema ids"))
        .split(']')
        .next()
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim().trim_end_matches(',').trim_matches('"');
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
        .collect();
    declared.sort();

    let mut actual: Vec<String> = allow_report::ARTIFACT_CONTRACTS
        .iter()
        .map(|contract| contract.schema_id.to_string())
        .collect();
    actual.sort();
    actual.dedup();

    assert_eq!(
        declared, actual,
        "support matrix schema ids must match allow_report::ARTIFACT_CONTRACTS"
    );
}

const SECURITY_DOC: &str = include_str!("../../../SECURITY.md");
const RELEASE_GUIDE: &str = include_str!("../../../docs/release/README.md");
const PACKAGE_README: &str = include_str!("../README.md");

use allow_report::{CargoAllowSupportPolicyDecisionV1 as Decision, SupportPolicyErrorV1};

#[test]
fn support_policy_decision_matches_the_maintainer_record() -> Result<(), Box<dyn std::error::Error>>
{
    let matrix = toml::from_str(MATRIX)?;
    let selection = final_selection();
    selection.verify()?;
    let policy = Decision::verify_matrix(&matrix, &selection)?;
    let msrv = matrix_value("msrv");
    for (field, actual, expected) in [
        ("product", &policy.product, "cargo-allow"),
        (
            "authority",
            &policy.authority,
            "https://github.com/EffortlessMetrics/cargo-allow/issues/3777#issuecomment-8037252531",
        ),
        (
            "window",
            &policy.supported_release_window,
            "latest_patch_of_current_stable_minor_until_next_stable_minor",
        ),
        ("rollback", &policy.rollback, "0.1.11"),
        (
            "rollback maintenance",
            &policy.rollback_maintenance,
            "rollback_only",
        ),
        ("prerelease", &policy.prerelease, "0.2.0-rc.1"),
        (
            "prerelease maintenance",
            &policy.prerelease_maintenance,
            "pilot_and_incident_history",
        ),
        ("older releases", &policy.older_releases, "end_of_life"),
        ("MSRV", &policy.msrv, msrv.as_str()),
        (
            "MSRV change",
            &policy.msrv_bump_policy,
            "minor_release_with_explicit_notice",
        ),
        (
            "security",
            &policy.security_response_target,
            "best_effort_without_deadlines",
        ),
        (
            "backports",
            &policy.backport_policy,
            "fix_forward_consider_security_or_severe_regressions_on_maintained_minor_when_feasible",
        ),
        (
            "platforms",
            &policy.platform_commitment,
            "conditional_on_current_ci_and_exact_install_evidence",
        ),
    ] {
        if actual != expected {
            return Err(format!("support policy {field} expected {expected}, got {actual}").into());
        }
    }
    if !policy.security_only_lines.is_empty() || policy.private_reporting.len() != 2 {
        return Err("expected no separate security-only line and two private routes".into());
    }
    for route in policy.private_reporting {
        assert!(
            SECURITY_DOC.contains(&route),
            "missing private route {route}"
        );
    }
    Ok(())
}

#[test]
fn support_policy_decision_rejects_missing_or_unapproved_promises()
-> Result<(), Box<dyn std::error::Error>> {
    let matrix: toml::Value = toml::from_str(MATRIX)?;
    let selection = final_selection();
    for field in [
        "authority",
        "supported_release_window",
        "security_response_target",
        "backport_policy",
        "platform_commitment",
        "msrv_bump_policy",
    ] {
        for value in [None, Some(""), Some("TODO")] {
            let mut changed = matrix.clone();
            let section = changed
                .get_mut("support_policy")
                .and_then(toml::Value::as_table_mut)
                .ok_or("missing decision")?;
            section.remove(field).ok_or("no such decision field")?;
            if let Some(value) = value {
                section.insert(field.to_owned(), value.into());
            }
            let observed = Decision::verify_matrix(&changed, &selection);
            if observed != Err(SupportPolicyErrorV1::NeedsDecision(field)) {
                return Err(format!(
                    "expected a missing decision for {field} = {value:?}, got {observed:?}"
                )
                .into());
            }
        }
    }

    for (field, value) in [
        ("authority", "recommendation"),
        ("product", "cargo-proof"),
        ("supported_release_window", "every_version"),
        ("security_response_target", "guaranteed"),
        ("rollback_maintenance", "maintained"),
        ("prerelease_maintenance", "maintained"),
        ("backport_policy", "all_previous_minors"),
        ("platform_commitment", "inferred_from_ci"),
        ("msrv", "1.85"),
        ("msrv_bump_policy", "any_patch"),
    ] {
        let mut changed = matrix.clone();
        *changed
            .get_mut("support_policy")
            .and_then(|p| p.get_mut(field))
            .ok_or("missing field")? = value.into();
        assert!(
            matches!(
                Decision::verify_matrix(&changed, &selection),
                Err(SupportPolicyErrorV1::Mismatch(_))
            ),
            "{field}"
        );
    }
    let mut next = selection.clone();
    next.release_version = "0.3.0".into();
    if Decision::verify_matrix(&matrix, &next) != Err(SupportPolicyErrorV1::Stale) {
        return Err("a new release still accepts the previous policy".into());
    }
    let mut old = matrix.clone();
    *old.get_mut("support_policy_digest")
        .ok_or("missing digest")? = "stale".into();
    if Decision::verify_matrix(&old, &selection) != Err(SupportPolicyErrorV1::Stale) {
        return Err("a stale policy digest was accepted".into());
    }
    let mut missing = selection.clone();
    missing.rows.retain(|row| row.subject != "cargo-binstall");
    missing.selection_digest = missing.canonical_selection_digest(&missing.identity_projection()?);
    if !matches!(
        Decision::verify_matrix(&matrix, &missing),
        Err(SupportPolicyErrorV1::Mismatch(_))
    ) {
        return Err("a missing support exclusion was accepted".into());
    }
    for subject in [
        "aarch64-apple-darwin",
        "x86_64-apple-darwin",
        "cargo-binstall",
        "prebuilt-binary-archive",
        "cargo-intent-and-cargo-proof",
    ] {
        let mut broadened = selection.clone();
        let row = broadened
            .rows
            .iter_mut()
            .find(|row| row.subject == subject)
            .ok_or("missing exclusion")?;
        row.disposition = FinalSelectionDispositionV1::Selected;
        broadened.selection_digest =
            broadened.canonical_selection_digest(&broadened.identity_projection()?);
        broadened.verify()?;
        assert!(
            matches!(
                Decision::verify_matrix(&matrix, &broadened),
                Err(SupportPolicyErrorV1::Mismatch(_))
            ),
            "{subject}"
        );
    }
    Ok(())
}

fn security_guidance_agrees(text: &str) -> bool {
    let normalized = normalize_contract_text(text);
    let Some((routes, rest)) = normalized.split_once("## How we respond") else {
        return false;
    };
    let Some((response, _)) = rest.split_once("## Scope") else {
        return false;
    };
    routes.contains("(mailto:security@effortlessmetrics.com)")
        && routes
            .contains("(https://github.com/EffortlessMetrics/cargo-allow/security/advisories/new)")
        && routes.contains("redacted")
        && routes.contains("Leave out credentials")
        && response.contains("acknowledge reports, assess impact and work on a fix or mitigation")
        && response.contains("best-effort basis")
        && response.contains("no time commitments")
        && response.contains("coordinate disclosure")
        && !has_security_deadline(&normalized)
}

fn has_security_deadline(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("response timeline")
        || lower.split(|c: char| !c.is_ascii_alphabetic()).any(|word| {
            matches!(
                word,
                "hours"
                    | "hour"
                    | "hrs"
                    | "hr"
                    | "days"
                    | "day"
                    | "week"
                    | "weeks"
                    | "minutes"
                    | "minute"
            )
        })
}

fn release_mechanism_agrees(workflow: &str) -> bool {
    let step = |name| {
        workflow
            .split("\n      - name: ")
            .find(|block| block.starts_with(name))
    };
    let published = step("Publish cargo-allow topology rows in dependency order");
    let attested = step("Attest tagged Linux executable archive");
    published.is_some_and(|block| {
        block.lines().any(|line| {
            line.trim_start().starts_with("CARGO_REGISTRY_TOKEN:")
                && line.contains("steps.shared_registry_preflight.outcome == 'success'")
                && line.contains("secrets.CARGO_REGISTRY_TOKEN")
        })
    }) && attested.is_some_and(|block| block.contains("uses: actions/attest-build-provenance@"))
}

#[test]
fn support_policy_decision_keeps_both_private_routes_and_no_deadlines() {
    assert!(security_guidance_agrees(SECURITY_DOC));
    for invalid in [
        SECURITY_DOC.replace("mailto:", ""),
        SECURITY_DOC.replace("/advisories/new", "/issues/new"),
        SECURITY_DOC.replace("best-effort basis", "agreed timetable"),
        SECURITY_DOC.replace("assess impact", "record names"),
        SECURITY_DOC.replace("## Scope", "We respond within two days.\n## Scope"),
        SECURITY_DOC.replace("## Scope", "We promise a 48-Hour response.\n## Scope"),
        SECURITY_DOC.replace("## Scope", "Assessment within 5 business Days.\n## Scope"),
        SECURITY_DOC.replace("## Scope", "We fix issues in 30–90 days.\n## Scope"),
    ] {
        assert!(!security_guidance_agrees(&invalid));
    }
    assert!(release_mechanism_agrees(RELEASE_WORKFLOW));
    assert!(!release_mechanism_agrees(&RELEASE_WORKFLOW.replace(
        "Publish cargo-allow topology rows in dependency order",
        "Unrelated verification"
    )));
    assert!(!release_mechanism_agrees(&RELEASE_WORKFLOW.replace(
        "Attest tagged Linux executable archive",
        "Unrelated provenance"
    )));
    for doc in [SECURITY_DOC, SUPPORT_DOC, RELEASE_GUIDE] {
        let text = normalize_contract_text(doc);
        assert!(text.contains("CARGO_REGISTRY_TOKEN"));
        assert!(!text.contains("published via Trusted Publishing"));
        assert!(!text.contains("OIDC Trusted Publishing"));
    }
    assert!(!has_security_deadline(SUPPORT_DOC));
    assert!(SECURITY_DOC.contains("Actions uses OIDC for provenance attestations"));
    assert!(normalize_contract_text(SUPPORT_DOC).contains("OIDC for provenance attestations"));
    assert!(
        normalize_contract_text(RELEASE_GUIDE)
            .contains("uses a crates.io API token exposed only as `CARGO_REGISTRY_TOKEN`")
    );
}

#[test]
fn support_policy_decision_preserves_conditional_platform_claims()
-> Result<(), Box<dyn std::error::Error>> {
    let matrix = toml::from_str::<toml::Value>(MATRIX)?;
    let policy = Decision::verify_matrix(&matrix, &final_selection())?;
    let table = matrix
        .get("platform")
        .and_then(toml::Value::as_array)
        .ok_or("missing platform rows")?;
    let (_, job) = CI_WORKFLOW
        .split_once("\n  test-core-platforms:")
        .ok_or("platform job")?;
    let (strategy, _) = job.split_once("runs-on:").ok_or("platform matrix")?;
    let strategy = normalize_contract_text(strategy);
    for (targets, expected_tier, commitment) in [
        (
            policy.supported_targets,
            "ci_proven",
            "Conditional on verified installation",
        ),
        (policy.ci_only_targets, "ci_proven_bounded", "CI only"),
    ] {
        for target in targets {
            let row = table
                .iter()
                .find(|row| {
                    row.get("target").and_then(toml::Value::as_str) == Some(target.as_str())
                })
                .ok_or("target missing from platform evidence")?;
            let runner = row
                .get("runner")
                .and_then(toml::Value::as_str)
                .ok_or("runner")?;
            if row.get("tier").and_then(toml::Value::as_str) != Some(expected_tier)
                || !strategy.contains(&format!("- os: {runner} target: {target}"))
                || !SUPPORT_DOC.lines().any(|line| {
                    line.starts_with(&format!("| `{target}` |"))
                        && line.ends_with(&format!("| {commitment} |"))
                })
            {
                return Err(format!(
                    "expected {target} on {runner} with {expected_tier} and {commitment}"
                )
                .into());
            }
        }
    }
    Ok(())
}

fn platform_guidance_agrees(doc: &str) -> bool {
    let text = normalize_contract_text(doc);
    text.contains("latest patch of the current stable minor")
        && text.contains("Linux GNU and Windows MSVC")
        && text.contains("x86-64")
        && text.contains("macOS is CI only")
        && (text.contains("current CI and installation evidence")
            || text.contains("while CI and exact installation evidence are current"))
        && text.contains("minor release and explicit notice")
        && text.contains("Rust 1.95")
        && text.contains("SUPPORT.md")
}

#[test]
fn support_policy_decision_follows_the_same_window_and_targets_in_package_docs() {
    for doc in [
        include_str!("../../../README.md"),
        PACKAGE_README,
        include_str!("../../../docs/release/0.2.0.md"),
        include_str!("../../../docs/status/SUPPORT_TIERS.md"),
    ] {
        assert!(platform_guidance_agrees(doc));
    }
    for (from, to) in [
        ("Rust 1.95", "Rust 1.85"),
        ("macOS is CI only", "macOS is supported"),
        ("current stable minor", "any prior minor"),
        ("installation evidence", "any passing check"),
        ("explicit notice", "no notice"),
    ] {
        assert!(
            !platform_guidance_agrees(&PACKAGE_README.replace(from, to)),
            "{from}"
        );
    }
}

#[test]
fn support_policy_decision_reaches_the_user_and_release_guides() {
    for (name, text) in [
        ("support", SUPPORT_DOC),
        ("readme", include_str!("../../../README.md")),
        ("package", PACKAGE_README),
        (
            "GitHub notes",
            include_str!("../../../docs/release/github/v0.2.0.md"),
        ),
        ("rustdoc", include_str!("../src/main.rs")),
        (
            "tiers",
            include_str!("../../../docs/status/SUPPORT_TIERS.md"),
        ),
        ("release", RELEASE_GUIDE),
        ("notes", include_str!("../../../docs/release/0.2.0.md")),
        (
            "rollback",
            include_str!("../../../docs/how-to/upgrade-and-rollback-0.1.11-to-0.2.0.md"),
        ),
    ] {
        let normalized = normalize_contract_text(&text.replace("//!", ""));
        assert!(normalized.contains("Rust 1.95"), "{name}");
        assert!(
            normalized.contains("minor release and explicit notice"),
            "{name}"
        );
        assert!(!normalized.contains("Not yet decided"), "{name}");
    }
    for (doc, history) in [
        (include_str!("../../../.changes/header.md"), false),
        (include_str!("../../../.changes/0.2.0.md"), true),
        (include_str!("../../../CHANGELOG.md"), true),
    ] {
        let text = normalize_contract_text(doc);
        assert!(
            text.contains("minor release and explicit notice")
                && (!history
                    || (text.contains("best-effort without time commitments")
                        && text.contains("macOS is CI only")
                        && text.contains("Rust 1.88.0 or newer")
                        && !text.contains("support-policy-stays-undecided")
                        && !text.contains("recorded as explicitly undecided"))),
            "the candidate changelog lost the current policy or rollback distinction"
        );
    }
    assert!(SUPPORT_DOC.contains("1.88.0 or newer"));
    let support = normalize_contract_text(SUPPORT_DOC);
    for phrase in [
        "After promotion it becomes a rollback reference only",
        "The RC has no maintenance line",
        "There is no separate security-only line",
        "We fix forward. We consider backporting security fixes and severe regressions to the maintained minor when feasible",
        "Prebuilt archive installation and `cargo-binstall` are outside the 0.2 support commitment",
        "cargo-proof products have separate policies",
    ] {
        assert!(support.contains(phrase), "{phrase}");
    }
    assert!(!SUPPORT_DOC.contains("persistent scan-cache fixture is excluded"));
    assert!(!SUPPORT_DOC.contains("executes nothing that proves it"));
}

// ---------------------------------------------------------------------------
// Final selection (#3737): the 0.2.0 release proof denominator.
//
// The [final_selection] section records which claims the prospective final
// release makes and declines. Every check here is fail-closed: the section
// must bind to the typed model, its digests must recompute, the denominator
// must be complete, and a narrowed claim must stay narrowed.
// ---------------------------------------------------------------------------

use allow_report::{FinalSelectionDispositionV1, FinalSupportSelectionV1};

/// Parse and bind the section to the typed contract in allow-report — the
/// single implementation of the row model and both digests.
fn final_selection() -> FinalSupportSelectionV1 {
    let parsed: toml::Value = toml::from_str(MATRIX).unwrap_or_else(|error| {
        std::panic::panic_any(format!("support matrix is not valid TOML: {error}"))
    });
    let section = parsed.get("final_selection").unwrap_or_else(|| {
        std::panic::panic_any("support matrix lost its [final_selection] section")
    });
    let json = serde_json::to_value(section).unwrap_or_else(|error| {
        std::panic::panic_any(format!("final_selection is not serializable: {error}"))
    });
    serde_json::from_value::<FinalSupportSelectionV1>(json).unwrap_or_else(|error| {
        std::panic::panic_any(format!(
            "[final_selection] does not match the typed contract: {error}"
        ))
    })
}

fn disposition_label(disposition: FinalSelectionDispositionV1) -> &'static str {
    disposition.label()
}

/// The section must verify end to end against the typed model: schema
/// generation, row structure, claim boundary, identity binding, and both
/// recomputed digests. Any drift anywhere in the section fails here.
#[test]
fn final_selection_binds_the_typed_contract() {
    final_selection().verify().unwrap_or_else(|error| {
        std::panic::panic_any(format!("final selection does not verify: {error}"))
    });
}

/// The denominator must be exactly the packet's row set. A missing row
/// silently shrinks the denominator; an extra row silently broadens it —
/// both must fail and force a deliberate test update.
#[test]
fn final_selection_covers_the_exact_packet_denominator() {
    let selection = final_selection();
    let mut observed: Vec<(String, String, &'static str)> = selection
        .rows
        .iter()
        .map(|row| {
            (
                row.dimension.clone(),
                row.subject.clone(),
                disposition_label(row.disposition),
            )
        })
        .collect();
    observed.sort();

    let expected = [
        ("channel", "cargo-binstall", "not_included"),
        ("channel", "crates.io-exact-version-install", "selected"),
        ("channel", "ordinary-latest-install", "selected"),
        ("channel", "prebuilt-binary-archive", "not_included"),
        ("pilot", "brownfield-repository", "not_included"),
        ("pilot", "clean-repository", "not_proven"),
        ("platform", "aarch64-apple-darwin", "not_included"),
        ("platform", "x86_64-apple-darwin", "not_included"),
        ("platform", "x86_64-pc-windows-msvc", "selected"),
        ("platform", "x86_64-unknown-linux-gnu", "selected"),
        ("rust", "1.95", "selected"),
        (
            "sibling-product",
            "cargo-intent-and-cargo-proof",
            "not_included",
        ),
        ("upgrade-rollback", "0.1.11-to-final-to-0.1.11", "selected"),
    ];
    let expected: Vec<(String, String, &'static str)> = expected
        .iter()
        .map(|(dimension, subject, disposition)| {
            (
                (*dimension).to_string(),
                (*subject).to_string(),
                *disposition,
            )
        })
        .collect();

    assert_eq!(
        observed, expected,
        "the final-selection denominator drifted from the #3737 packet"
    );
}

/// A `needs_decision` row means the denominator is not yet selectable: the
/// freeze must consume a non-selection instead of a silent default.
#[test]
fn final_selection_has_no_needs_decision_rows() {
    let selection = final_selection();
    let undecided = selection.needs_decision_rows();
    assert!(
        undecided.is_empty(),
        "final-selection rows still need a maintainer decision: {:?}",
        undecided
            .iter()
            .map(|row| format!("{}/{}", row.dimension, row.subject))
            .collect::<Vec<_>>()
    );
}

/// A selected platform must be backed by the proven tiers in the
/// `[platform]` table; bounded (`ci_proven_bounded`) evidence may not be
/// selected. This is the anti-invention guard for the final denominator.
#[test]
fn final_selection_selected_platforms_are_ci_proven() {
    let selection = final_selection();
    let selected: Vec<String> = selection
        .rows
        .iter()
        .filter(|row| {
            row.dimension == "platform" && row.disposition == FinalSelectionDispositionV1::Selected
        })
        .map(|row| row.subject.clone())
        .collect();
    assert!(
        !selected.is_empty(),
        "the denominator must select at least one platform"
    );

    let mut tiers = std::collections::BTreeMap::new();
    for block in MATRIX.split("[[platform]]").skip(1) {
        let target = block
            .lines()
            .find_map(|line| line.trim().strip_prefix("target = "))
            .map(|value| value.trim().trim_matches('"').to_string());
        let tier = block
            .lines()
            .find_map(|line| line.trim().strip_prefix("tier = "))
            .map(|value| value.trim().trim_matches('"').to_string());
        if let (Some(target), Some(tier)) = (target, tier) {
            tiers.insert(target, tier);
        }
    }

    for subject in &selected {
        let tier = tiers.get(subject).unwrap_or_else(|| {
            std::panic::panic_any(format!(
                "selected platform {subject} has no [[platform]] row at all"
            ))
        });
        assert_eq!(
            tier, "ci_proven",
            "selected platform {subject} must be ci_proven, not {tier}"
        );
    }
}

/// Every evidence reference must name something that exists in the
/// repository. A selection pointing at invented evidence is not a selection.
#[test]
fn final_selection_evidence_references_exist() {
    let selection = final_selection();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for row in &selection.rows {
        let path = root.join(&row.evidence_reference);
        assert!(
            path.exists(),
            "row {}/{} cites missing evidence {}",
            row.dimension,
            row.subject,
            row.evidence_reference
        );
    }
}

/// A not-proven pilot must stay a recorded gap. The clean-repository row in
/// particular may never drift into an adoption claim.
#[test]
fn final_selection_not_proven_rows_stay_narrowed() {
    let selection = final_selection();
    let clean = selection
        .rows
        .iter()
        .find(|row| row.dimension == "pilot" && row.subject == "clean-repository")
        .unwrap_or_else(|| std::panic::panic_any("the clean-repository pilot row went missing"));
    assert_eq!(clean.disposition, FinalSelectionDispositionV1::NotProven);
    assert!(
        clean
            .claim_effect
            .contains("no low-friction adoption claim"),
        "a NotProven pilot must record the declining claim effect, found: {}",
        clean.claim_effect
    );
}

/// The sibling row and the per-product matrix must agree: installing
/// cargo-allow never implies cargo-intent or cargo-proof.
#[test]
fn final_selection_does_not_imply_sibling_installation() {
    const PRODUCT_MATRIX: &str = include_str!("../../../policy/product-support-matrix.toml");
    let selection = final_selection();
    let sibling = selection
        .rows
        .iter()
        .find(|row| row.dimension == "sibling-product")
        .unwrap_or_else(|| std::panic::panic_any("the sibling-product row went missing"));
    assert_eq!(
        sibling.disposition,
        FinalSelectionDispositionV1::NotIncluded
    );
    assert!(sibling.claim_effect.contains("never implies"));

    for product in ["cargo-intent", "cargo-proof"] {
        let entry = PRODUCT_MATRIX
            .split("[[product]]")
            .skip(1)
            .find(|block| block.contains(&format!("product_id = \"{product}\"")))
            .unwrap_or_else(|| std::panic::panic_any(format!("product matrix lost {product}")));
        assert!(
            entry.contains("installed_by_default = false"),
            "{product} must stay opt-in; installing cargo-allow does not install it"
        );
    }
}

/// The final selection chooses the release proof denominator. It must not
/// quietly answer the #3777/#2478 maintenance-tenure questions.
#[test]
fn final_selection_does_not_answer_support_policy() {
    let selection = final_selection();
    let serialized = format!("{selection:?}");
    for policy_phrase in [
        "backport_policy",
        "supported_release_window",
        "security_response_target",
    ] {
        assert!(
            !serialized.contains(policy_phrase),
            "the final selection must not answer support-policy question {policy_phrase}"
        );
    }
}
