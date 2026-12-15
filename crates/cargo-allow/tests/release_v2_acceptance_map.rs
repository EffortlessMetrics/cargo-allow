//! ReleaseV2AcceptanceMapV1 checker (#3735).
//!
//! Validates the checked V1-to-V2 release evidence acceptance map at
//! `docs/release/evidence/release-v2-acceptance-map.v1.json` against its
//! closed row contract, verifies its source-issue denominator and evidence
//! paths on the current tree, and regenerates the Markdown projection so the
//! machine source and human projection cannot disagree.
//!
//! The checker is repository-native reconciliation, not release authority: it
//! never authorizes publication, mutates a registry, creates a tag, or
//! changes GitHub Release state.

use std::collections::BTreeSet;
use std::error::Error;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

const EXPECTED_SCHEMA: &str = "cargo-allow.release-v2-acceptance-map.v1";
const EXPECTED_SCHEMA_VERSION: u64 = 1;
const LEDGER_ROW: &str = "R22";
const SOURCE_ISSUE: u64 = 3735;
const IMMUTABLE_DISPOSITIONS: [&str; 10] = [
    "SatisfiedByV2CurrentMain",
    "SatisfiedByCurrentOwner",
    "MissingTypedEvidenceAdapter",
    "MissingWorkflowCompleteGate",
    "MissingAttestationVerification",
    "MissingActualDraftReconciliation",
    "NeedsAuthorizedIntegrationProof",
    "SupersededV1Premise",
    "NotSelectedForRC",
    "BlockedByUpstreamEvidence",
];

#[derive(Debug)]
struct AcceptanceMap {
    root: PathBuf,
    doc: Value,
}

fn main_guarded() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        // Packaged or export checkouts do not carry the release evidence tree.
        return Ok(());
    }
    let map = AcceptanceMap::load(&root)?;
    map.check_binding()?;
    map.check_vocabularies()?;
    map.check_rows()?;
    map.check_markdown()?;
    Ok(())
}

#[test]
fn release_v2_acceptance_map_satisfies_row_contract() -> Result<(), Box<dyn Error>> {
    main_guarded()
}

impl AcceptanceMap {
    fn load(root: &Path) -> Result<Self, Box<dyn Error>> {
        let json_text = read(
            root,
            "docs/release/evidence/release-v2-acceptance-map.v1.json",
        )?;
        let doc: Value = serde_json::from_str(&json_text).map_err(|error| {
            io::Error::other(format!("acceptance map JSON is not valid: {error}"))
        })?;
        Ok(Self {
            root: root.to_path_buf(),
            doc,
        })
    }

    fn check_binding(&self) -> Result<(), Box<dyn Error>> {
        require(
            str_field(&self.doc, "schema")? == EXPECTED_SCHEMA,
            "schema must name cargo-allow.release-v2-acceptance-map.v1",
        )?;
        require(
            self.doc.get("schema_version").and_then(Value::as_u64) == Some(EXPECTED_SCHEMA_VERSION),
            "schema_version must be 1",
        )?;
        let binding = obj(&self.doc, "binding")?;
        for key in ["repository", "basis_commit", "basis_tree", "ledger_row"] {
            let value = str_field(binding, key)?;
            require(
                !value.trim().is_empty(),
                &format!("binding.{key} must be a non-empty string"),
            )?;
        }
        require(
            str_field(binding, "repository")? == "EffortlessMetrics/cargo-allow",
            "binding.repository must name this repository",
        )?;
        require(
            str_field(binding, "ledger_row")? == LEDGER_ROW,
            "binding.ledger_row must be R22",
        )?;
        for key in ["basis_commit", "basis_tree"] {
            let value = str_field(binding, key)?;
            require(
                value.len() == 40 && value.chars().all(|c| c.is_ascii_hexdigit()),
                &format!("binding.{key} must be a full 40-hex git object id, got {value}"),
            )?;
        }
        let issue = binding
            .get("issue")
            .and_then(Value::as_u64)
            .ok_or_else(|| io::Error::other("binding.issue must be an issue number"))?;
        require(issue == SOURCE_ISSUE, "binding.issue must be 3735")?;
        let snapshot = str_field(binding, "issue_snapshot_utc")?;
        let canonical = snapshot.len() == 20
            && snapshot.is_ascii()
            && snapshot.get(4..5) == Some("-")
            && snapshot.get(7..8) == Some("-")
            && snapshot.get(10..11) == Some("T")
            && snapshot.get(13..14) == Some(":")
            && snapshot.get(16..17) == Some(":")
            && snapshot.get(19..20) == Some("Z")
            && snapshot.get(..19).is_some_and(|body| {
                body.chars()
                    .all(|c| c.is_ascii_digit() || c == '-' || c == ':' || c == 'T')
            });
        require(
            canonical,
            &format!(
                "binding.issue_snapshot_utc must be canonical UTC (YYYY-MM-DDTHH:MM:SSZ), got {snapshot}"
            ),
        )?;
        let source_issues = self.source_issues()?;
        require(
            !source_issues.is_empty(),
            "binding.source_issues must not be empty",
        )?;
        Ok(())
    }

    fn source_issues(&self) -> Result<Vec<u64>, Box<dyn Error>> {
        let binding = obj(&self.doc, "binding")?;
        let issues = binding
            .get("source_issues")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("binding.source_issues must be a list"))?;
        let mut values = Vec::new();
        for issue in issues {
            let number = issue.as_u64().ok_or_else(|| {
                io::Error::other("binding.source_issues entries must be issue numbers")
            })?;
            require(number > 0, "binding.source_issues entries must be positive")?;
            require(
                !values.contains(&number),
                "binding.source_issues must not contain duplicates",
            )?;
            values.push(number);
        }
        Ok(values)
    }

    fn check_vocabularies(&self) -> Result<(), Box<dyn Error>> {
        let vocab = obj(&self.doc, "vocabularies")?;
        for key in ["disposition", "rc_blocker_class"] {
            let values = vocab
                .get(key)
                .and_then(Value::as_array)
                .ok_or_else(|| io::Error::other(format!("vocabularies.{key} must be a list")))?;
            require(
                !values.is_empty(),
                &format!("vocabularies.{key} must not be empty"),
            )?;
            let mut seen = BTreeSet::new();
            for value in values {
                let text = value.as_str().ok_or_else(|| {
                    io::Error::other(format!("vocabularies.{key} entries must be strings"))
                })?;
                require(
                    !text.trim().is_empty(),
                    &format!("vocabularies.{key} entries must be non-empty"),
                )?;
                require(
                    seen.insert(text.to_string()),
                    &format!("vocabularies.{key} contains duplicate value {text}"),
                )?;
            }
        }
        let dispositions = vocab
            .get("disposition")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("vocabularies.disposition missing"))?;
        for expected in IMMUTABLE_DISPOSITIONS {
            require(
                dispositions
                    .iter()
                    .any(|value| value.as_str() == Some(expected)),
                &format!("vocabularies.disposition is missing {expected}"),
            )?;
        }
        let claim = str_field(&self.doc, "claim_boundary")?;
        require(
            claim.contains("does not authorize")
                && claim.contains(
                    "no publication, registry mutation, tag creation, or GitHub Release mutation",
                )
                && claim.contains("#3726"),
            "claim_boundary must state the non-authorization boundary and #3726 ownership",
        )?;
        let staleness = str_field(&self.doc, "staleness_law")?;
        require(
            staleness.contains("stale") && staleness.contains("basis_commit"),
            "staleness_law must bind staleness to basis_commit",
        )?;
        Ok(())
    }

    fn rows(&self) -> Result<Vec<Value>, Box<dyn Error>> {
        let rows = self
            .doc
            .get("rows")
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other("rows must be a list"))?;
        require(!rows.is_empty(), "rows must not be empty")?;
        Ok(rows.clone())
    }

    fn check_rows(&self) -> Result<(), Box<dyn Error>> {
        let rows = self.rows()?;
        let source_issues = self.source_issues()?;
        let mut seen_ids = BTreeSet::new();
        let mut covered_issues = BTreeSet::new();
        for row in rows.iter() {
            let id = str_field(row, "id")?;
            let owner = format!("row {id}");
            require(
                !id.trim().is_empty(),
                &format!("{owner}: id must be non-empty"),
            )?;
            require(
                seen_ids.insert(id.clone()),
                &format!("duplicate row id {id}"),
            )?;
            let issue = row
                .get("source_issue")
                .and_then(Value::as_u64)
                .ok_or_else(|| {
                    io::Error::other(format!("{owner}: source_issue must be an issue number"))
                })?;
            require(
                issue > 0,
                &format!("{owner}: source_issue must be positive"),
            )?;
            require(
                source_issues.contains(&issue),
                &format!("{owner}: source_issue #{issue} is outside binding.source_issues"),
            )?;
            covered_issues.insert(issue);
            for key in [
                "source_locator",
                "requirement_summary",
                "historical_premise",
                "current_requirement",
                "current_authority",
                "current_workflow_consumer",
                "claim_boundary",
            ] {
                let value = str_field(row, key)?;
                require(
                    !value.trim().is_empty(),
                    &format!("{owner}: {key} required"),
                )?;
            }
            let authority = str_field(row, "current_authority")?;
            require(
                [".rs", ".py", ".sh", ".yml", ".toml", ".md", ".json"]
                    .iter()
                    .any(|extension| authority.contains(extension)),
                &format!("{owner}: current_authority must name a repository path or symbol"),
            )?;
            let disposition = str_field(row, "disposition")?;
            self.require_vocab("disposition", &disposition)?;
            let rc_class = str_field(row, "rc_blocker_class")?;
            self.require_vocab("rc_blocker_class", &rc_class)?;
            let evidence = row
                .get("evidence_paths")
                .and_then(Value::as_array)
                .ok_or_else(|| {
                    io::Error::other(format!("{owner}: evidence_paths must be a list"))
                })?;
            require(
                !evidence.is_empty(),
                &format!("{owner}: evidence_paths must not be empty"),
            )?;
            for entry in evidence {
                let entry = entry.as_str().ok_or_else(|| {
                    io::Error::other(format!("{owner}: evidence entries must be paths"))
                })?;
                require(
                    !entry.is_empty() && !entry.starts_with('/') && !entry.contains(".."),
                    &format!("{owner}: evidence path {entry} must be repository-relative"),
                )?;
                require(
                    self.root.join(entry).is_file(),
                    &format!("{owner}: evidence path {entry} does not exist on this tree"),
                )?;
            }
            let missing_owner = optional_str_field(row, "missing_implementation_owner")?;
            let integration_owner = optional_str_field(row, "integration_proof_owner")?;
            let supersession = optional_str_field(row, "supersession_reason")?;
            if let Some(text) = missing_owner.as_deref() {
                require(
                    !text.trim().is_empty(),
                    &format!("{owner}: missing_implementation_owner must be null or non-empty"),
                )?;
            }
            if let Some(text) = integration_owner.as_deref() {
                require(
                    !text.trim().is_empty(),
                    &format!("{owner}: integration_proof_owner must be null or non-empty"),
                )?;
            }
            if let Some(text) = supersession.as_deref() {
                require(
                    !text.trim().is_empty(),
                    &format!("{owner}: supersession_reason must be null or non-empty"),
                )?;
            }
            if disposition.starts_with("Missing") || disposition == "BlockedByUpstreamEvidence" {
                require(
                    missing_owner.is_some(),
                    &format!("{owner}: {disposition} requires missing_implementation_owner"),
                )?;
            }
            if disposition == "NeedsAuthorizedIntegrationProof"
                || rc_class == "RequiresAuthorizedIntegrationProof"
            {
                require(
                    integration_owner.is_some(),
                    &format!(
                        "{owner}: authorized integration proof requires integration_proof_owner"
                    ),
                )?;
            }
            if disposition == "SupersededV1Premise" {
                require(
                    supersession.is_some(),
                    &format!("{owner}: SupersededV1Premise requires supersession_reason"),
                )?;
            }
            if disposition == "SatisfiedByV2CurrentMain"
                || disposition == "SatisfiedByCurrentOwner"
                || disposition == "NotSelectedForRC"
            {
                require(
                    missing_owner.is_none(),
                    &format!(
                        "{owner}: {disposition} must not claim a missing implementation owner"
                    ),
                )?;
            }
        }
        for issue in source_issues {
            require(
                covered_issues.contains(&issue),
                &format!("source issue #{issue} has no mapped row"),
            )?;
        }
        Ok(())
    }

    fn check_markdown(&self) -> Result<(), Box<dyn Error>> {
        let committed = match fs::read_to_string(
            self.root
                .join("docs/release/evidence/release-v2-acceptance-map.v1.md"),
        ) {
            Ok(text) => Some(text.replace("\r\n", "\n")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => {
                return Err(io::Error::other(format!(
                    "failed to read the committed projection: {error}"
                ))
                .into());
            }
        };
        let rendered = self.render_markdown();
        if committed.as_deref() != Some(rendered.as_str()) {
            let fallback = std::env::temp_dir().join("release-v2-acceptance-map.v1.rendered.md");
            fs::write(&fallback, rendered.as_bytes()).map_err(|error| {
                io::Error::other(format!(
                    "failed to write the rendered projection to {}: {error}",
                    fallback.display()
                ))
            })?;
            return Err(io::Error::other(format!(
                "committed markdown {} match the JSON projection; rendered bytes written to {} for reconciliation",
                if committed.is_some() {
                    "does not"
                } else {
                    "file does not exist, so it cannot"
                },
                fallback.display()
            ))
            .into());
        }
        Ok(())
    }

    fn render_markdown(&self) -> String {
        let binding = self.doc.get("binding").cloned().unwrap_or(Value::Null);
        let rows = self
            .doc
            .get("rows")
            .cloned()
            .unwrap_or(Value::Array(Vec::new()));
        let empty_rows = Vec::new();
        let all_rows: Vec<&Value> = rows.as_array().unwrap_or(&empty_rows).iter().collect();
        let field = |name: &str| {
            binding
                .get(name)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let mut out = String::new();
        out.push_str("# ReleaseV2AcceptanceMapV1 - V1-to-V2 release evidence mapping\n\n");
        out.push_str(&wrap_paragraph(
            "Checked mapping of historical V1-era release evidence and provenance \
             requirements (#2495/#2496/#2497/#2472/#2499) onto the current \
             ReleaseManifestV2 authority and bounded owners. This projection is generated \
             from docs/release/evidence/release-v2-acceptance-map.v1.json; the \
             release_v2_acceptance_map checker regenerates it and fails on divergence. It \
             is audit and spec reconciliation, not release authorization.",
        ));
        out.push_str("## Binding\n\n");
        out.push_str("| Field | Value |\n| --- | --- |\n");
        out.push_str(&format!("| repository | {} |\n", field("repository")));
        out.push_str(&format!("| basis commit | `{}` |\n", field("basis_commit")));
        out.push_str(&format!("| basis tree | `{}` |\n", field("basis_tree")));
        out.push_str(&format!(
            "| issue | #{} |\n",
            binding
                .get("issue")
                .and_then(Value::as_u64)
                .unwrap_or_default()
        ));
        out.push_str(&format!("| ledger row | {} |\n", field("ledger_row")));
        out.push_str(&format!(
            "| issue snapshot (UTC) | {} |\n",
            field("issue_snapshot_utc")
        ));
        out.push_str(&format!(
            "| source issues | {} |\n",
            render_issue_list(binding.get("source_issues"))
        ));
        out.push_str(&format!(
            "| schema | {} generation {} |\n\n",
            self.doc
                .get("schema")
                .and_then(Value::as_str)
                .unwrap_or_default(),
            self.doc
                .get("schema_version")
                .and_then(Value::as_u64)
                .unwrap_or_default()
        ));
        out.push_str("## Closed vocabularies\n\n");
        if let Some(vocab) = self.doc.get("vocabularies") {
            for key in ["disposition", "rc_blocker_class"] {
                let values = vocab
                    .get(key)
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .map(|value| format!("`{value}`"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                out.push_str(&format!("- {key}: {values}\n"));
            }
        }
        out.push('\n');
        out.push_str("## Staleness law\n\n");
        out.push_str(&wrap_paragraph(
            self.doc
                .get("staleness_law")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        ));
        out.push_str("## Claim boundary\n\n");
        out.push_str(&wrap_paragraph(
            self.doc
                .get("claim_boundary")
                .and_then(Value::as_str)
                .unwrap_or_default(),
        ));
        out.push_str("## Disposition counts\n\n");
        if let Some(dispositions) = self
            .doc
            .get("vocabularies")
            .and_then(|vocab| vocab.get("disposition"))
            .and_then(Value::as_array)
        {
            for disposition in dispositions.iter().filter_map(Value::as_str) {
                let count = all_rows
                    .iter()
                    .filter(|row| {
                        str_field(row, "disposition").ok().as_deref() == Some(disposition)
                    })
                    .count();
                out.push_str(&format!("- `{disposition}`: {count}\n"));
            }
        }
        out.push_str("\n## RC blocker class counts\n\n");
        if let Some(classes) = self
            .doc
            .get("vocabularies")
            .and_then(|vocab| vocab.get("rc_blocker_class"))
            .and_then(Value::as_array)
        {
            for class in classes.iter().filter_map(Value::as_str) {
                let count = all_rows
                    .iter()
                    .filter(|row| str_field(row, "rc_blocker_class").ok().as_deref() == Some(class))
                    .count();
                out.push_str(&format!("- `{class}`: {count}\n"));
            }
        }
        out.push_str("\n## Source issue counts\n\n");
        if let Some(issues) = binding.get("source_issues").and_then(Value::as_array) {
            for issue in issues.iter().filter_map(Value::as_u64) {
                let count = all_rows
                    .iter()
                    .filter(|row| row.get("source_issue").and_then(Value::as_u64) == Some(issue))
                    .count();
                out.push_str(&format!("- #{issue}: {count}\n"));
            }
        }
        out.push_str(&format!("\n## Rows ({})\n\n", all_rows.len()));
        for (index, row) in all_rows.iter().enumerate() {
            if index > 0 {
                out.push('\n');
            }
            out.push_str(&format!(
                "### {} - #{} - {}\n\n",
                str_field(row, "id").unwrap_or_default(),
                row.get("source_issue")
                    .and_then(Value::as_u64)
                    .unwrap_or_default(),
                str_field(row, "disposition").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- source locator: {}\n",
                str_field(row, "source_locator").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- requirement summary: {}\n",
                str_field(row, "requirement_summary").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- historical premise: {}\n",
                str_field(row, "historical_premise").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- current requirement: {}\n",
                str_field(row, "current_requirement").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- current authority/producer: {}\n",
                str_field(row, "current_authority").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- current workflow consumer: {}\n",
                str_field(row, "current_workflow_consumer").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- disposition: `{}`\n",
                str_field(row, "disposition").unwrap_or_default()
            ));
            out.push_str(&format!(
                "- rc blocker class: `{}`\n",
                str_field(row, "rc_blocker_class").unwrap_or_default()
            ));
            out.push_str(&format!("- evidence paths: {}\n", render_paths(row)));
            out.push_str(&format!(
                "- missing implementation owner: {}\n",
                optional_str_field(row, "missing_implementation_owner")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "-".to_string())
            ));
            out.push_str(&format!(
                "- integration proof owner: {}\n",
                optional_str_field(row, "integration_proof_owner")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "-".to_string())
            ));
            out.push_str(&format!(
                "- supersession reason: {}\n",
                optional_str_field(row, "supersession_reason")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "-".to_string())
            ));
            out.push_str(&format!(
                "- claim boundary: {}\n",
                str_field(row, "claim_boundary").unwrap_or_default()
            ));
        }
        out
    }

    fn require_vocab(&self, vocabulary: &str, value: &str) -> Result<(), Box<dyn Error>> {
        let vocab = obj(&self.doc, "vocabularies")?;
        let allowed = vocab
            .get(vocabulary)
            .and_then(Value::as_array)
            .ok_or_else(|| io::Error::other(format!("vocabularies.{vocabulary} missing")))?;
        require(
            allowed.iter().any(|v| v.as_str() == Some(value)),
            &format!("{vocabulary} value {value} is outside the closed vocabulary"),
        )
    }
}

fn render_issue_list(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_array)
        .map(|issues| {
            issues
                .iter()
                .filter_map(Value::as_u64)
                .map(|issue| format!("#{issue}"))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

fn render_paths(row: &Value) -> String {
    row.get("evidence_paths")
        .and_then(Value::as_array)
        .map(|paths| {
            paths
                .iter()
                .filter_map(Value::as_str)
                .map(|path| format!("`{path}`"))
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

fn wrap_paragraph(text: &str) -> String {
    let mut out = String::new();
    let mut line_len = 0usize;
    for word in text.split_whitespace() {
        if line_len == 0 {
            out.push_str(word);
            line_len = word.len();
        } else if line_len + 1 + word.len() <= 76 {
            out.push(' ');
            out.push_str(word);
            line_len += 1 + word.len();
        } else {
            out.push('\n');
            out.push_str(word);
            line_len = word.len();
        }
    }
    out.push_str("\n\n");
    out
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
    fs::read_to_string(&path)
        .map(|text| text.replace("\r\n", "\n"))
        .map_err(|error| {
            io::Error::other(format!("failed to read {}: {error}", path.display())).into()
        })
}

fn require(condition: bool, message: &str) -> Result<(), Box<dyn Error>> {
    if condition {
        Ok(())
    } else {
        Err(io::Error::other(message.to_string()).into())
    }
}

fn obj<'a>(value: &'a Value, name: &str) -> Result<&'a Value, Box<dyn Error>> {
    value
        .get(name)
        .filter(|v| v.is_object())
        .ok_or_else(|| io::Error::other(format!("section {name} must be an object")).into())
}

fn str_field(value: &Value, key: &str) -> Result<String, Box<dyn Error>> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| io::Error::other(format!("field {key} must be a string")).into())
}

fn optional_str_field(value: &Value, key: &str) -> Result<Option<String>, Box<dyn Error>> {
    match value.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(io::Error::other(format!("field {key} must be null or a string")).into()),
    }
}
