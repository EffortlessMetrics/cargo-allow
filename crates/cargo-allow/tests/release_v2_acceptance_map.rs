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

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fs;
use std::io::{self, Write};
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

const SOURCE_ISSUES: [u64; 5] = [2495, 2496, 2497, 2472, 2499];
const BLOCKER_CLASSES: [&str; 5] = [
    "BlockerBeforeCandidate",
    "BlockerBeforeTag",
    "RequiresAuthorizedIntegrationProof",
    "PostPublicationObservation",
    "NotABlocker",
];

#[path = "support/release_v2_acceptance_contract.rs"]
mod contract;
use contract::{
    EXPERIENCE_SCHEMA, MANIFEST_SCHEMA, OBSERVER, PREFLIGHT_RECEIPT_SCHEMA, REQUIRED, RETIREMENT,
    REVIEWED_CATALOG, Scope,
};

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
        let doc: Value =
            allow_report::decode_release_evidence(json_text.as_bytes()).map_err(|error| {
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
        // Pin the reviewed pair even in shallow CI checkouts. Live file
        // fingerprints below check applicability independently of Git history.
        require(
            str_field(binding, "basis_commit")? == "ede5aa41d6fadebe66f521a0567fce8e72bdbef5"
                && str_field(binding, "basis_tree")? == "456af4a560350aefae1d99f1c7d0b2e01fdd6f45",
            "binding must identify the landed #4906 commit and tree",
        )?;
        let selection = allow_report::RELEASE_AUTHORIZATION_SELECTION;
        let shared: BTreeMap<_, _> = selection
            .iter()
            .filter(|entry| entry.3)
            .map(|entry| (entry.1, entry.2))
            .collect();
        let mut uploads = selection.iter().filter(|entry| !entry.3);
        let upload_count = uploads.clone().count();
        let assets = allow_report::RELEASE_OPERATION_ASSET_SELECTION;
        let linux = assets
            .iter()
            .filter(|entry| entry.0.starts_with("linux-"))
            .count();
        require(
            upload_count == 10
                && uploads.all(|entry| entry.2 == "0.2.0")
                && shared
                    == BTreeMap::from([
                        ("effortless-repo-protocol", "0.1.0"),
                        ("effortless-repo-snapshot", "0.1.0"),
                        ("effortless-repo-edit", "0.1.1"),
                    ])
                && allow_report::RELEASE_AUTHORIZATION_AUTH_CLASS == "crates_io_api_token"
                && linux == 5
                && assets.len() == 7,
            "reassess R22-02 and R22-07 for the changed release selection",
        )?;
        require(
            obj(binding, "selected_manifest")?
                == &serde_json::json!({
                    "schema_id": allow_report::RELEASE_MANIFEST_V2_SCHEMA_ID,
                    "schema_version": allow_report::RELEASE_MANIFEST_V2_SCHEMA_VERSION,
                    "publication_posture": allow_report::ReleaseManifestPublicationPostureV2::Unpublished,
                    "required_result": allow_report::ReleaseManifestResultV2::IncompletePrePublication,
                    "upload_rows": upload_count,
                    "shared_prerequisites": shared.len(),
                    "auth_class": allow_report::RELEASE_AUTHORIZATION_AUTH_CLASS,
                    "upload_version": allow_report::RELEASE_AUTHORIZATION_FINAL_VERSION,
                    "shared_versions": shared,
                    "preflight_inputs": 1,
                    "package_archives": upload_count,
                    "registry_input": {
                        "producer": OBSERVER,
                        "input_type": "FinalRegistryPreflightInputV1",
                        "schema_id": allow_report::FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID,
                        "schema_version": allow_report::FINAL_REGISTRY_PREFLIGHT_SCHEMA_VERSION,
                        "observations": selection.len(),
                        "missing_uploads": upload_count,
                        "exact_shared": shared.len(),
                        "public_owner": "permission_not_proven",
                        "public_authority": "not_proven"
                    },
                    "linux_inputs": linux,
                    "reviewed_assets": allow_report::RELEASE_OPERATION_ASSET_SELECTION.len()
                }),
            "selected manifest must bind the V2 prepublication subject",
        )?;
        let issue = binding
            .get("issue")
            .and_then(Value::as_u64)
            .ok_or_else(|| io::Error::other("binding.issue must be an issue number"))?;
        require(issue == SOURCE_ISSUE, "binding.issue must be 3735")?;
        let snapshot = str_field(binding, "issue_snapshot_utc")?;
        let canonical = snapshot.len() == 20
            && snapshot.bytes().enumerate().all(|(i, byte)| match i {
                4 | 7 => byte == b'-',
                10 => byte == b'T',
                13 | 16 => byte == b':',
                19 => byte == b'Z',
                _ => byte.is_ascii_digit(),
            });
        require(
            canonical,
            &format!(
                "binding.issue_snapshot_utc must be canonical UTC (YYYY-MM-DDTHH:MM:SSZ), got {snapshot}"
            ),
        )?;
        require(
            binding.get("source_issues") == Some(&serde_json::json!(SOURCE_ISSUES)),
            "binding.source_issues must retain all five historical issues in order",
        )?;
        Ok(())
    }

    fn check_vocabularies(&self) -> Result<(), Box<dyn Error>> {
        let vocab = obj(&self.doc, "vocabularies")?;
        let scopes: Vec<_> = REQUIRED
            .iter()
            .map(|rule| rule.scope.label())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        for (key, expected) in [
            ("proof_scope", scopes.as_slice()),
            ("disposition", IMMUTABLE_DISPOSITIONS.as_slice()),
            ("rc_blocker_class", BLOCKER_CLASSES.as_slice()),
        ] {
            let values = vocab
                .get(key)
                .and_then(Value::as_array)
                .ok_or_else(|| io::Error::other(format!("vocabularies.{key} must be a list")))?;
            require(
                values.len() == expected.len()
                    && expected.iter().all(|name| values.iter().any(|v| v == name)),
                &format!("vocabularies.{key} must contain exactly the closed set"),
            )?;
        }
        let claim = str_field(&self.doc, "claim_boundary")?;
        require(
            claim
                == "A checked translation from historical V1-era release evidence and provenance requirements (#2495/#2496/#2497/#2472/#2499) onto the current ReleaseManifestV2 architecture and bounded implementation owners. It is audit and spec reconciliation only: it performs no publication, registry mutation, tag creation, or GitHub Release mutation and does not authorize any release operation. It does not itself satisfy the mapped release gates, prove integration-only evidence, or certify any real release subject. #3726 is the sole final actual-draft and ReleaseCloseoutReceiptV1 implementation owner. The selected 0.2.0 snapshot remains Unpublished and IncompletePrePublication. Only the separate historical topology path expects a Complete published manifest. Replay the unchanged seven files with the original preflight and ten package archives. Record later observations separately.",
            "claim_boundary must state the non-authorization boundary and #3726 ownership",
        )?;
        let staleness = str_field(&self.doc, "staleness_law")?;
        require(
            staleness
                == "A changed role, declaration, producer, schema or consumer makes the reviewed mapping stale. Reassess the affected obligations and the LF-normalized authority digests against binding.basis_commit and binding.basis_tree. The source locator and historical premise are context only. They cannot change a requirement, grant credit or identify an owner.",
            "staleness_law must bind staleness to basis_commit",
        )?;
        Ok(())
    }

    fn check_rows(&self) -> Result<(), Box<dyn Error>> {
        let rows = self
            .doc
            .get("rows")
            .and_then(Value::as_array)
            .ok_or("rows must be a list")?;
        require(
            rows.len() == REQUIRED.len(),
            "expected all 26 R22 requirements",
        )?;
        let hashes = self
            .doc
            .pointer("/binding/authority_sha256")
            .and_then(Value::as_object)
            .ok_or("missing authority digests")?;
        let mut authorities = BTreeMap::<&str, BTreeSet<&str>>::new();
        for (index, (row, rule)) in rows.iter().zip(&REQUIRED).enumerate() {
            let id = format!("R22-{:02}", index + 1);
            require(
                str_field(row, "id")? == id
                    && row.get("source_issue").and_then(Value::as_u64) == Some(rule.issue),
                &format!("{id}: required issue or ordinal changed"),
            )?;
            require(
                str_field(row, "subject")? == rule.subject
                    && str_field(row, "disposition")? == rule.disposition,
                &format!("{id}: wrong subject or disposition"),
            )?;
            require(
                row.get("missing_implementation_owner")
                    == Some(&serde_json::json!(rule.implementation)),
                &format!("{id}: wrong or duplicate implementation owner"),
            )?;
            require(
                str_field(row, "rc_blocker_class")? == rule.blocker,
                &format!("{id}: wrong blocker milestone"),
            )?;
            require(
                row.get("integration_proof_owner") == Some(&serde_json::json!(rule.integration)),
                &format!("{id}: wrong integration proof owner"),
            )?;
            require(
                str_field(row, "current_workflow_consumer")? == rule.consumer,
                &format!("{id}: wrong workflow consumer"),
            )?;
            for key in ["source_locator", "historical_premise"] {
                let text = str_field(row, key)?;
                require(
                    !text.trim().is_empty() && !text.chars().any(char::is_control),
                    &format!("{id}: {key} must be a single line of context"),
                )?;
            }
            for (key, value) in [
                ("proof_scope", rule.scope.label()),
                ("requirement_summary", rule.summary),
                ("current_requirement", rule.requirement),
                ("claim_boundary", rule.boundary),
            ] {
                require(
                    str_field(row, key)? == value,
                    &format!("{id}: unreviewed {key}"),
                )?;
            }
            let reason = (rule.scope == Scope::Replacement).then_some(RETIREMENT);
            require(
                row.get("supersession_reason") == Some(&serde_json::json!(reason)),
                &format!("{id}: supersession must preserve the trust requirements"),
            )?;
            // The required declarations come from the reviewed row. A path
            // in another row or a sibling declaration cannot substitute.
            require(
                str_field(row, "current_authority")?
                    .split("; ")
                    .eq(rule.authorities.iter().copied()),
                &format!("{id}: missing or unreviewed authority or declaration"),
            )?;
            let mut expected: BTreeSet<_> = rule.context.iter().copied().collect();
            for &reference in rule.authorities {
                let (path, symbols) = reference.split_once("::").unwrap_or((reference, ""));
                expected.insert(path);
                let declarations = authorities.entry(path).or_default();
                if !symbols.is_empty() {
                    declarations.extend(symbols.split(", "));
                }
            }
            let evidence = row
                .get("evidence_paths")
                .and_then(Value::as_array)
                .ok_or("evidence_paths must be a list")?;
            require(
                evidence.len() == expected.len()
                    && expected.iter().all(|path| {
                        evidence.iter().any(|entry| entry == path) && self.root.join(path).is_file()
                    }),
                &format!("{id}: missing, duplicate or unexpected evidence paths"),
            )?;
        }
        let mut catalog = String::new();
        require(
            hashes.len() == authorities.len(),
            "missing or unused authority digest",
        )?;
        for (path, symbols) in authorities {
            let source = read(&self.root, path)?;
            let actual = allow_core::sha256_v1_bytes(source.as_bytes());
            let hex = actual.trim_start_matches("sha256:v1:");
            require(
                hashes.get(path).and_then(Value::as_str) == Some(hex),
                &format!("stale authority {path}: reassess its rows before binding {actual}"),
            )?;
            for symbol in symbols {
                require(
                    declares(&source, symbol),
                    &format!("missing declaration {path}::{symbol}"),
                )?;
            }
            catalog.push_str(&format!("{path}\0{hex}\n"));
        }
        let digest = allow_core::sha256_v1_bytes(catalog.as_bytes());
        require(
            digest == REVIEWED_CATALOG,
            &format!("missing or unreviewed authority change, reassess the catalog {digest}"),
        )?;
        for (path, pointer, id, version) in [
            (
                MANIFEST_SCHEMA,
                "/$defs/payload/properties",
                allow_report::RELEASE_MANIFEST_V2_SCHEMA_ID,
                allow_report::RELEASE_MANIFEST_V2_SCHEMA_VERSION,
            ),
            (
                EXPERIENCE_SCHEMA,
                "/properties",
                allow_report::RELEASE_EXPERIENCE_SCHEMA_ID,
                allow_report::RELEASE_EXPERIENCE_SCHEMA_VERSION,
            ),
            // This schema describes the evaluation receipt. The selected
            // manifest consumes the observer's merged input, tested below.
            (
                PREFLIGHT_RECEIPT_SCHEMA,
                "/properties",
                allow_report::FINAL_REGISTRY_PREFLIGHT_SCHEMA_ID,
                allow_report::FINAL_REGISTRY_PREFLIGHT_SCHEMA_VERSION,
            ),
        ] {
            let schema: Value = serde_json::from_str(&read(&self.root, path)?)?;
            require(
                schema
                    .pointer(&format!("{pointer}/schema_id/const"))
                    .and_then(Value::as_str)
                    == Some(id)
                    && schema.pointer(&format!("{pointer}/schema_version/const"))
                        == Some(&serde_json::json!(version)),
                &format!("{path} disagrees with the typed contract"),
            )?;
        }
        let workflow = read(&self.root, ".github/workflows/release.yml")?;
        require(
            workflow
                .split_once("\n  github-release:\n")
                .and_then(|(_, job)| job.split_once("\n      - name: Generate release manifest\n"))
                .and_then(|(_, body)| body.split_once("\n      - name: "))
                .is_some_and(|(step, _)| {
                    step.contains("cargo run -p cargo-allow --locked --quiet -- release-manifest")
                        && step.contains("--require-result complete")
                }),
            "R22-15: missing typed manifest consumer",
        )?;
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
            let fallback = self.root.join("target").join(format!(
                "release-v2-acceptance-map.{}.rendered.md",
                std::process::id()
            ));
            fs::create_dir_all(self.root.join("target"))?;
            fs::File::create_new(&fallback)?
                .write_all(rendered.as_bytes())
                .map_err(|error| {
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
        let selected = |key: &str| {
            binding
                .get("selected_manifest")
                .and_then(|v| v.get(key))
                .unwrap_or(&Value::Null)
        };
        out.push_str(&format!("Selected `{}` (generation {}) requires `{}` and `{}` for {} upload rows, {} shared prerequisites and {} reviewed assets.\n\n",
            selected("schema_id").as_str().unwrap_or_default(), selected("schema_version"),
            selected("publication_posture").as_str().unwrap_or_default(), selected("required_result").as_str().unwrap_or_default(),
            selected("upload_rows"), selected("shared_prerequisites"), selected("reviewed_assets")));
        out.push_str(&format!(
            "The clean final operation uses `{}` for {} uploads at `{}`. Existing shared versions are `{}`. Replay requires {} preflight input, {} package archives and {} Linux files.\n\n",
            selected("auth_class").as_str().unwrap_or_default(),
            selected("upload_rows"), selected("upload_version").as_str().unwrap_or_default(),
            selected("shared_versions"), selected("preflight_inputs"), selected("package_archives"), selected("linux_inputs")
        ));
        let registry = selected("registry_input");
        let input = |field: &str| {
            registry
                .get(field)
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        out.push_str(&format!(
            "`{}` must produce a merged `{}` for `{}` generation {}. Its {} observations must show {} missing upload versions and {} exact shared matches. Public reads leave owner permission `{}` and publication authority `{}`. The evaluation receipt cannot replace this input.\n\n",
            input("producer"), input("input_type"), input("schema_id"),
            registry.get("schema_version").unwrap_or(&Value::Null),
            registry.get("observations").unwrap_or(&Value::Null),
            registry.get("missing_uploads").unwrap_or(&Value::Null),
            registry.get("exact_shared").unwrap_or(&Value::Null),
            input("public_owner"), input("public_authority")
        ));
        out.push_str("## Closed vocabularies\n\n");
        if let Some(vocab) = self.doc.get("vocabularies") {
            for key in ["disposition", "rc_blocker_class", "proof_scope"] {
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
        for (index, (row, rule)) in all_rows.iter().zip(&REQUIRED).enumerate() {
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
                "- evidence subject: `{}`\n- proof scope: `{}`\n",
                rule.subject,
                rule.scope.label()
            ));
            out.push_str(&format!(
                "- source locator (context only): {}\n- historical premise (context only): {}\n",
                context(row, "source_locator"),
                context(row, "historical_premise")
            ));
            out.push_str(&format!(
                "- requirement summary: {}\n- current requirement: {}\n",
                rule.summary, rule.requirement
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
                if rule.scope == Scope::Replacement {
                    RETIREMENT
                } else {
                    "-"
                }
            ));
            out.push_str(&format!("- claim boundary: {}\n", rule.boundary));
        }
        out
    }
}

// Escape the two historical annotations as plain text. They carry no
// authority and cannot add rendered headings, links or list entries.
fn context(row: &Value, key: &str) -> String {
    let mut escaped = String::new();
    for ch in row
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .chars()
    {
        if matches!(ch, '\\' | '`' | '*' | '_' | '<' | '>' | '[' | ']' | '|') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

// References use declaration names, not arbitrary occurrences in comments
// or call sites. File digests bind the full implementation independently.
fn declares(source: &str, symbol: &str) -> bool {
    source.lines().any(|line| {
        let declaration = line.trim_start();
        let declaration = declaration
            .strip_prefix("pub ")
            .or_else(|| declaration.strip_prefix("pub(super) "))
            .or_else(|| declaration.strip_prefix("pub(crate) "))
            .unwrap_or(declaration);
        if declaration.strip_suffix("() {") == Some(symbol) {
            return true;
        }
        ["fn ", "struct ", "enum ", "const ", "def "]
            .iter()
            .any(|kind| {
                declaration.strip_prefix(kind).is_some_and(|rest| {
                    rest.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .next()
                        == Some(symbol)
                })
            })
    })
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

#[test]
fn release_v2_acceptance_map_rejects_drift_before_projection() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    let map = AcceptanceMap::load(&root)?;
    map.check_binding()?;
    map.check_vocabularies()?;
    map.check_rows()?;
    let mut changed = AcceptanceMap::load(&root)?;
    *changed
        .doc
        .pointer_mut("/rows/24/historical_premise")
        .ok_or("premise")? = "Earlier sources described a workflow run.".into();
    changed.check_rows()?;
    require(
        changed.render_markdown().contains(
            "historical premise (context only): Earlier sources described a workflow run.",
        ),
        "editorial context should remain visible without changing the proof scope",
    )?;
    for snapshot in [
        "--26-12-14T00:00:00Z",
        "2026-1T-14T00:00:00Z",
        "2026-12-14T00:00::0Z",
    ] {
        *changed
            .doc
            .pointer_mut("/binding/issue_snapshot_utc")
            .ok_or("snapshot")? = snapshot.into();
        require(
            changed.check_binding().is_err(),
            "accepted a separator in a snapshot digit position",
        )?;
    }
    changed.doc = map.doc.clone();
    *changed
        .doc
        .pointer_mut("/binding/source_issues")
        .ok_or("source issues")? = serde_json::json!([2495, 2496, 2497, 2472]);
    require(
        changed.check_binding().is_err(),
        "accepted a reduced issue set",
    )?;
    for (field, value) in [
        ("registry_input/producer", serde_json::json!("fictional.py")),
        (
            "registry_input/input_type",
            serde_json::json!("CargoAllowFinalRegistryPreflightV1"),
        ),
        ("registry_input/schema_version", serde_json::json!(2)),
        ("registry_input/observations", serde_json::json!(12)),
        (
            "registry_input/public_authority",
            serde_json::json!("proven"),
        ),
        ("schema_version", serde_json::json!(1)),
        ("required_result", serde_json::json!("complete")),
        ("shared_prerequisites", serde_json::json!(0)),
        ("reviewed_assets", serde_json::json!(6)),
        ("auth_class", serde_json::json!("oidc")),
        ("package_archives", serde_json::json!(0)),
        ("preflight_inputs", serde_json::json!(0)),
        (
            "shared_versions",
            serde_json::json!({"effortless-repo-edit":"0.2.0"}),
        ),
    ] {
        changed.doc = map.doc.clone();
        *changed
            .doc
            .pointer_mut(&format!("/binding/selected_manifest/{field}"))
            .ok_or("selected field")? = value;
        require(
            changed.check_binding().is_err(),
            &format!("accepted wrong selected {field}"),
        )?;
    }
    for key in ["disposition", "rc_blocker_class", "proof_scope"] {
        changed.doc = map.doc.clone();
        changed
            .doc
            .pointer_mut(&format!("/vocabularies/{key}"))
            .and_then(Value::as_array_mut)
            .ok_or("missing vocabulary")?
            .push("Unchecked".into());
        require(
            changed.check_vocabularies().is_err(),
            "accepted an extra vocabulary value",
        )?;
    }
    changed.doc = map.doc.clone();
    changed
        .doc
        .get_mut("rows")
        .and_then(Value::as_array_mut)
        .ok_or("missing rows")?
        .remove(3);
    require(
        changed.check_rows().is_err(),
        "accepted a missing prepublication law",
    )?;
    for (ordinal, field, replacement) in [
        (
            2,
            "current_requirement",
            "Use V1 OIDC and one version for all packages.",
        ),
        (
            4,
            "claim_boundary",
            "The validator has no path to IncompletePrePublication.",
        ),
        (
            7,
            "claim_boundary",
            "Retained-manifest validation only checks digest shape.",
        ),
        (
            5,
            "supersession_reason",
            "Retirement discards the V1 trust requirements.",
        ),
        (
            5,
            "claim_boundary",
            "Drop all identity and evidence checks.",
        ),
        (
            10,
            "claim_boundary",
            "Public registry reads prove authorization.",
        ),
        (22, "claim_boundary", "Checksums establish full provenance."),
        (25, "proof_scope", "Structural validation"),
        (
            25,
            "claim_boundary",
            "Local fixtures prove live integration.",
        ),
        (8, "integration_proof_owner", ""),
        (14, "integration_proof_owner", "#2502"),
        (
            15,
            "current_workflow_consumer",
            "fictional-release / Imaginary consumer",
        ),
        (19, "integration_proof_owner", "unknown"),
        (21, "integration_proof_owner", "#9999"),
        (
            23,
            "current_requirement",
            "Failed reconciliation emits Complete.",
        ),
        (23, "rc_blocker_class", "NotABlocker"),
        (25, "integration_proof_owner", "unassigned"),
        (4, "subject", "topology"),
        (
            4,
            "current_authority",
            "docs/schemas/release-manifest-v1.schema.json",
        ),
        (
            7,
            "current_authority",
            "crates/cargo-allow/src/cli/release_manifest_command.rs::replay_receipts, validate_manifest_bytes; crates/cargo-allow/src/cli/release_manifest_selected.rs::RemovedType",
        ),
        (8, "disposition", "SupersededV1Premise"),
        (
            19,
            "current_authority",
            "crates/cargo-allow/tests/release_manifest_golden.rs",
        ),
        (23, "missing_implementation_owner", "#3726 / #2499"),
        (24, "disposition", "SatisfiedByV2CurrentMain"),
        (25, "disposition", "SatisfiedByCurrentOwner"),
    ] {
        changed.doc = map.doc.clone();
        *changed
            .doc
            .pointer_mut(&format!("/rows/{}/{field}", ordinal - 1))
            .ok_or("row field")? = replacement.into();
        require(
            changed.check_rows().is_err(),
            &format!("accepted drift in R22-{ordinal:02} {field}"),
        )?;
    }
    changed.doc = map.doc.clone();
    *changed
        .doc
        .pointer_mut("/binding/authority_sha256")
        .and_then(|v| v.get_mut(".github/workflows/release.yml"))
        .ok_or("workflow digest")? = "0".repeat(64).into();
    require(
        changed.check_rows().is_err(),
        "accepted changed workflow bytes at a stable path",
    )?;
    Ok(())
}

#[test]
fn release_v2_acceptance_map_cannot_retire_secondary_contracts() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    let map = AcceptanceMap::load(&root)?;
    map.check_rows()?;
    let paths: BTreeSet<_> = REQUIRED
        .iter()
        .flat_map(|rule| rule.authorities)
        .filter_map(|reference| reference.split("::").next())
        .collect();
    for path in paths {
        let mut changed = AcceptanceMap::load(&root)?;
        for row in changed
            .doc
            .get_mut("rows")
            .and_then(Value::as_array_mut)
            .ok_or("rows")?
        {
            let remaining = str_field(row, "current_authority")?
                .split("; ")
                .filter(|reference| reference.split("::").next() != Some(path))
                .collect::<Vec<_>>()
                .join("; ");
            *row.get_mut("current_authority").ok_or("authority")? = remaining.into();
            row.get_mut("evidence_paths")
                .and_then(Value::as_array_mut)
                .ok_or("evidence paths")?
                .retain(|value| value != path);
        }
        changed
            .doc
            .pointer_mut("/binding/authority_sha256")
            .and_then(Value::as_object_mut)
            .ok_or("digests")?
            .remove(path)
            .ok_or("expected a reviewed digest")?;
        require(
            changed.check_rows().is_err(),
            &format!("retired required contract {path}"),
        )?;
    }
    Ok(())
}

#[test]
fn release_v2_acceptance_map_rejects_sibling_declarations() -> Result<(), Box<dyn Error>> {
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    for (ordinal, required, sibling) in [
        (7, "identity_mismatch", "selected"),
        (18, "identity_mismatch", "paths"),
        (19, "identity_mismatch", "project"),
        (10, "merge_candidate_input", "summarize"),
        (
            17,
            "validate_typed_release_identity",
            "read_workspace_version",
        ),
        (20, "require_uses_digest_pin", "uses_lines"),
        (22, "checksum, validate_paths", "digest, unpack"),
        (23, "ReleaseCloseoutReceiptV1", "CloseoutResult"),
        (24, "reconcile", "CloseoutResult"),
    ] {
        let mut changed = AcceptanceMap::load(&root)?;
        let reference = changed
            .doc
            .pointer_mut(&format!("/rows/{}/current_authority", ordinal - 1))
            .ok_or("missing authority")?;
        let original = reference.as_str().ok_or("missing reference")?;
        require(original.contains(required), &format!("missing {required}"))?;
        *reference = original.replace(required, sibling).into();
        require(
            changed.check_rows().is_err(),
            &format!("accepted {sibling} in R22-{ordinal:02}"),
        )?;
    }
    Ok(())
}

#[path = "support/frozen_candidate.rs"]
mod frozen_candidate;

// Reuse the synthetic freeze inputs without passing a pre-built manifest.
// The observer must produce the bytes consumed by the actual selected CLI.
#[test]
fn release_v2_acceptance_map_replays_observer_input() -> Result<(), Box<dyn Error>> {
    use std::process::{Command, Stdio};
    let root = repository_root()?;
    if !root.join(".git").exists() {
        return Ok(());
    }
    let input = frozen_candidate::preflight_fixture()?;
    let mut files = BTreeMap::new();
    frozen_candidate::build_snapshot(&input, &frozen_candidate::digest(30), &mut files, |_| {})?;
    files.retain(|path, _| {
        allow_report::RELEASE_OPERATION_ASSET_SELECTION
            .iter()
            .any(|(role, name)| role.starts_with("linux-") && path == name)
    });
    for (_, name, version, shared) in allow_report::RELEASE_AUTHORIZATION_SELECTION {
        if !shared {
            files.insert(
                format!("packages/{name}-{version}.crate"),
                frozen_candidate::archive_bytes(name),
            );
        }
    }
    require(
        files.len() == 15,
        "expected ten archives and five Linux files",
    )?;
    let mut observer = Command::new("python3")
        .args([
            "-B",
            "scripts/test-final-registry-observation.py",
            "--manifest-bridge",
            env!("CARGO_BIN_EXE_cargo-allow"),
        ])
        .current_dir(root)
        .env_remove("CARGO_ALLOW_ROOT")
        .env_remove("CARGO_ALLOW_CONFIG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    serde_json::to_writer(
        observer.stdin.take().ok_or("observer fixture pipe")?,
        &serde_json::json!({"input": input, "files": files}),
    )?;
    let output = observer.wait_with_output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    require(
        output.status.success()
            && stdout.contains("checked observer generation, denominator and retained replay"),
        &format!(
            "observer to manifest check failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}
