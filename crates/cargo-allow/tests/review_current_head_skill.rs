use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const SKILL_PATH: &str = ".agents/skills/review-current-head/SKILL.md";

#[test]
fn current_head_review_skill_contract_is_wired() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;

    // Packaged cargo-allow tests run without the repository guidance tree. The
    // source checkout is the authority for this repository-local contract.
    if !root.join(".git").exists() {
        return Ok(());
    }

    let skill = read(&root, SKILL_PATH)?;
    require(
        skill.starts_with("---\nname: review-current-head\n"),
        "review-current-head skill must retain its canonical front matter",
    )?;
    for marker in [
        "description: Review or re-review an open pull request's exact current base/head pair",
        "## Trigger",
        "## Independence and Correlated Failure",
        "## Inputs",
        "## Review Procedure",
        "## Review Passes",
        "## CI and External Evidence",
        "## Finding Contract",
        "## Posting Discipline",
        "## Re-review After Repairs",
        "## Merge Readiness",
        "## Failure Conditions",
        "## Output",
        "## Claim Boundary",
        "Reviewer identity alone does not create independence.",
        "Independence is designed into fresh evidence and controls",
        "If the live head changes during the review, stop.",
        "If the base SHA or merge-base changes",
        "When a provider evaluates a synthetic merge or queue commit",
        "Re-fetch those identities immediately before submitting the review.",
        "DuplicateOrSuperseded",
        "StaleAfterHeadChange",
        "StaleAfterBaseChange",
        "Green CI alone is not merge readiness.",
        "## Draft-State Law and Blocking Disposition",
        "convert the PR to draft immediately in the same review pass",
        "only a fresh exact-head review confirming zero unresolved blocking findings may restore the PR to `Ready for review`",
    ] {
        require_contains(&skill, marker, "canonical review skill")?;
    }

    let agents = read(&root, "AGENTS.md")?;
    require_contains(&agents, SKILL_PATH, "AGENTS.md")?;
    require_contains(
        &agents,
        "If the reviewer pushes a repair, the prior review is stale",
        "AGENTS.md",
    )?;
    require_contains(
        &agents,
        "Green CI alone is not merge readiness.",
        "AGENTS.md",
    )?;
    require_contains(
        &agents,
        "When a review identifies a merge-blocking defect, the PR must be converted to draft",
        "AGENTS.md",
    )?;

    let contributing = read(&root, "CONTRIBUTING.md")?;
    require_contains(
        &contributing,
        "## Current-Head Review and Merge Readiness",
        "CONTRIBUTING.md",
    )?;
    require_contains(&contributing, SKILL_PATH, "CONTRIBUTING.md")?;
    require_contains(
        &contributing,
        "Any author or repair commit makes the affected review evidence stale.",
        "CONTRIBUTING.md",
    )?;

    let template = read(&root, ".github/PULL_REQUEST_TEMPLATE.md")?;
    for marker in [
        "## Controlling authority and reviewer focus",
        "Exact head intended for review",
        "Highest-risk invariants or failure modes",
        "## Review readiness",
        "Final reviewed base and merge-base:",
        "Final reviewed head:",
        "Directed review questions, decisive observations and remaining gaps:",
        "Final review source and independence posture:",
        "Required-check and unresolved-thread disposition:",
    ] {
        require_contains(&template, marker, "pull request template")?;
    }

    let operating_model = read(&root, "docs/source-of-truth/agent-operating-model.md")?;
    require_contains(
        &operating_model,
        "## Current-Head Review",
        "agent operating model",
    )?;
    require_contains(&operating_model, SKILL_PATH, "agent operating model")?;

    let posture = read(&root, "docs/how-to/review-pr-posture.md")?;
    require_contains(
        &posture,
        "This guide supplies the source-exception posture dimension only.",
        "PR posture guide",
    )?;

    Ok(())
}

#[test]
fn directed_review_routes_resolve_to_one_question_sequence() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    let skill = read(&root, SKILL_PATH)?;
    let canonical = root.join(SKILL_PATH).canonicalize()?;
    let (_, after_heading) = skill
        .split_once("\n## Directed review\n")
        .ok_or_else(|| io::Error::other("missing directed review section"))?;
    let section = after_heading.split("\n## ").next().unwrap_or_default();
    require_contains(section, "same active thread", "directed review")?;
    require_contains(section, "one question at a time", "directed review")?;
    let mut remaining = section;
    for dimension in [
        "Intent",
        "Counterexample",
        "Consumers",
        "Risk",
        "Scope",
        "Decision",
    ] {
        let label = format!("**{dimension}.**");
        let (_, rest) = remaining.split_once(&label).ok_or_else(|| {
            io::Error::other(format!("missing or misplaced review step for {dimension}"))
        })?;
        let question = rest.split("**").next().unwrap_or_default();
        require(
            question.contains('?'),
            &format!("missing directed question for {dimension}"),
        )?;
        remaining = rest;
    }
    for entry in [
        "AGENTS.md",
        "CLAUDE.md",
        "GEMINI.md",
        "CONTRIBUTING.md",
        ".agents/skills/cargo-allow-0.2-campaign/SKILL.md",
        "docs/source-of-truth/agent-operating-model.md",
    ] {
        let text = read(&root, entry)?;
        let link = text
            .split("](")
            .skip(1)
            .filter_map(|tail| tail.split_once(')').map(|(target, _)| target))
            .find_map(|target| target.strip_suffix("#directed-review"))
            .ok_or_else(|| io::Error::other(format!("missing directed review link in {entry}")))?;
        let source = root.join(entry);
        let parent = source
            .parent()
            .ok_or_else(|| io::Error::other("missing link parent"))?;
        require(
            parent.join(link).canonicalize().map_err(|error| {
                io::Error::other(format!("broken review link in {entry}: {error}"))
            })? == canonical,
            &format!("{entry} points to a different review procedure"),
        )?;
    }
    Ok(())
}

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates_dir = manifest_dir
        .parent()
        .ok_or_else(|| io::Error::other("cargo-allow manifest has no crates parent"))?;
    let root = crates_dir
        .parent()
        .ok_or_else(|| io::Error::other("cargo-allow crates directory has no repository parent"))?;
    Ok(root.to_path_buf())
}

fn read(root: &Path, relative: &str) -> Result<String, Box<dyn Error>> {
    let path = root.join(relative);
    // Normalize line endings at the read boundary. The repository has no
    // `.gitattributes`, so a Windows checkout with `core.autocrlf=true` yields
    // CRLF and every literal `\n` assertion below would fail on content that is
    // actually correct.
    fs::read_to_string(&path)
        .map(|text| text.replace("\r\n", "\n"))
        .map_err(|error| {
            io::Error::other(format!("failed to read {}: {error}", path.display())).into()
        })
}

fn require_contains(haystack: &str, needle: &str, owner: &str) -> Result<(), Box<dyn Error>> {
    let normalized_haystack = normalize_whitespace(haystack);
    let normalized_needle = normalize_whitespace(needle);
    require(
        normalized_haystack.contains(&normalized_needle),
        &format!("{owner} is missing required review-contract marker: {needle}"),
    )
}

fn normalize_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn require(condition: bool, message: &str) -> Result<(), Box<dyn Error>> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(message.to_string()).into())
    }
}
