//! Changie command projection tests (#3623): projection parity, exit
//! posture, discoverability, and the issue's falsifier list at the
//! command surface.

use crate::changie::{render_human, render_json, render_sarif, should_fail};
use crate::changie_source_view::ChangieConfigSelectionV1;
use crate::changie_source_view::analyze_source_view;
use effortless_repo_snapshot::RepositorySourceView;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Output;

struct FixtureRepo {
    root: PathBuf,
}

impl FixtureRepo {
    fn new(label: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "changie-command-{}-{}-{}",
            std::process::id(),
            label,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        fs::create_dir_all(&dir)
            .unwrap_or_else(|err| std::panic::panic_any(format!("mkdir: {err}")));
        Self { root: dir }
    }

    fn write(&self, relative: &str, contents: &str) {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().unwrap_or(&self.root))
            .unwrap_or_else(|err| std::panic::panic_any(format!("parent: {err}")));
        fs::write(&path, contents)
            .unwrap_or_else(|err| std::panic::panic_any(format!("write {relative}: {err}")));
    }

    fn git(&self, args: &[&str]) -> Output {
        crate::repository_environment::isolated("git")
            .arg("-C")
            .arg(&self.root)
            .args(args)
            .output()
            .unwrap_or_else(|err| std::panic::panic_any(format!("git {args:?}: {err}")))
    }
}

impl Drop for FixtureRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn repo_with(label: &str, config: &str, fragment: &str) -> FixtureRepo {
    let repo = FixtureRepo::new(label);
    repo.git(&["init"]);
    repo.git(&["config", "user.email", "changie-command@example.invalid"]);
    repo.git(&["config", "user.name", "changie-command test"]);
    repo.write(".changie.yaml", config);
    repo.write(".changes/Fixture.yaml", fragment);
    repo.git(&["add", "--all"]);
    repo.git(&["commit", "-m", "command fixture"]);
    repo
}

fn analyze(root: &Path) -> crate::changie_source_view::ChangieAnalysisResultV1 {
    let view = RepositorySourceView::filesystem(root)
        .unwrap_or_else(|err| std::panic::panic_any(format!("view: {err}")));
    analyze_source_view(&view, &ChangieConfigSelectionV1::DefaultNames)
        .unwrap_or_else(|err| std::panic::panic_any(format!("analyze: {err}")))
}

const CONFIG: &str = "changesDir: .changes\nunreleasedDir: .\nkinds:\n  - label: Fixed\n";
const VALID: &str = "kind: Fixed\nbody: text\n";
const INVALID: &str = "kind: Added\nbody: x\n";

// Exercise the actual projections with the CLI's independent validator.
// Keep the optional allow-files feature free of JSON dependencies.
fn editor_documents(config: &str) -> Result<(jsonschema::Validator, serde_json::Value), String> {
    use allow_files::changie::{ChangieRepoPath, ChangieSourceDocument, parse_config};
    use allow_files::changie_lint::sensor::ChangieSensor;

    let source = ChangieSourceDocument::from_bytes(
        ChangieRepoPath::from_repo_relative(".changie.yaml")?,
        config.as_bytes().to_vec(),
        None,
    )?;
    let config = parse_config(source);
    let compiled = ChangieSensor
        .compile_contract(&config)
        .map_err(|err| format!("{err:?}"))?;
    let doc = ChangieSensor.fragment_schema(&compiled);
    let schema = serde_json::from_str(&doc.schema_text).map_err(|err| format!("schema: {err}"))?;
    let validator = jsonschema::validator_for(&schema).map_err(|err| err.to_string())?;
    let association = super::render_association(
        &compiled,
        &doc,
        config.source.repo_path(),
        &crate::changie_source_view::population_root(&config).map_err(|err| err.to_string())?,
    );
    let metadata =
        serde_json::from_str(&association).map_err(|err| format!("association: {err}"))?;
    Ok((validator, metadata))
}

#[test]
fn editor_schema_projects_active_choices_and_kind_overrides() -> Result<(), String> {
    use serde_json::json;
    let (schema, _) = editor_documents(
        r#"changesDir: .changes
unreleasedDir: .
kinds:
  - label: Fixed
  - label: Internal
    skipBody: true
    skipGlobalChoices: true
    additionalChoices:
      - key: Ticket
        type: int
        minInt: 1
custom:
  - key: PR
    type: int
    minInt: 1
  - key: Slug
    type: string
    optional: true
  - key: Breaking
    type: enum
    enum: ['no', 'yes']
"#,
    )?;
    for input in [
        json!({"kind":"Fixed","body":"b","custom":{"PR":"13","Breaking":"no"}}),
        json!({"kind":"Fixed","body":"b","custom":{"PR":13,"Breaking":"no"}}),
        json!({"kind":"Internal","custom":{"Ticket":"42"}}),
        json!({"kind":"Internal","custom":{"Ticket":42}}),
        json!({"kind":"Internal","custom":{"Ticket":"+42"}}),
        json!({"kind":"Internal","custom":{"Ticket":"0042"}}),
    ] {
        schema
            .validate(&input)
            .map_err(|err| format!("{input}: {err}"))?;
    }
    for invalid in [
        json!({"kind":"Fixed","body":"b"}),
        json!({"kind":"Fixed","custom":{"PR":"13","Breaking":"yes"}}),
        json!({"kind":"Fixed","body":"b","custom":{"PR":"13","Breaking":"maybe"}}),
        json!({"kind":"Fixed","body":"b","custom":{"PR":"13","Breaking":"yes","Ticket":"1"}}),
        json!({"kind":"Internal"}),
        json!({"kind":"Internal","custom":{"Ticket":42.5}}),
        json!({"kind":"Internal","custom":{"Ticket":true}}),
        json!({"kind":"Internal","custom":{"Ticket":"42e3"}}),
        json!({"kind":"Internal","custom":{"Ticket":"42\n"}}),
        json!({"kind":"Internal","custom":{"Ticket":"+-42"}}),
        json!({"kind":"Internal","custom":{"Ticket":"42","PR":"10"}}),
    ] {
        if schema.is_valid(&invalid) {
            return Err(format!("schema accepted {invalid}"));
        }
    }
    Ok(())
}

#[test]
fn editor_keeps_utf8_byte_limits_and_optional_choices_compatible() -> Result<(), String> {
    use serde_json::json;
    let (schema, _) = editor_documents(
        r#"changesDir: notes
unreleasedDir: next
body:
  minLength: 4
  maxLength: 8
custom:
  - key: Summary
    type: string
    minLength: 4
    maxLength: 8
  - key: Detail
    type: block
    optional: true
    minLength: 4
  - key: Count
    type: int
    optional: true
  - key: Area
    type: enum
    enum: [cli, docs]
    optional: true
"#,
    )?;
    // A single Unicode scalar may occupy four UTF-8 bytes. The editor
    // must not reject valid text by counting scalars as bytes.
    for valid in [
        json!({"body":"🎉","custom":{"Summary":"éé","Detail":"好a"}}),
        json!({"body":"abcd","custom":{"Summary":"12345678","Detail":"","Count":null,"Area":""}}),
        json!({"body":"abcd","custom":{"Summary":"abcd","Detail":null,"Count":"","Area":null}}),
    ] {
        schema
            .validate(&valid)
            .map_err(|err| format!("{valid}: {err}"))?;
    }
    for invalid in [
        json!({"body":"   \t","custom":{"Summary":"abcd"}}),
        json!({"body":"abc","custom":{"Summary":"abcd"}}),
        json!({"body":"abcdefghi","custom":{"Summary":"abcd"}}),
        json!({"body":"abcd","custom":{"Summary":""}}),
        json!({"body":"abcd","custom":{"Summary":"abc"}}),
        json!({"body":"abcd","custom":{"Summary":"abcdefghi"}}),
        json!({"body":"abcd","custom":{"Summary":"abcd","Detail":"abc"}}),
        json!({"body":"abcd","custom":{"Summary":"abcd","Count":"bad"}}),
        json!({"body":"abcd","custom":{"Summary":"abcd","Area":"other"}}),
    ] {
        if schema.is_valid(&invalid) {
            return Err(format!("schema accepted {invalid}"));
        }
    }
    Ok(())
}

#[test]
fn editor_body_and_local_time_match_the_sensor() -> Result<(), String> {
    use serde_json::json;
    let (schema, _) = editor_documents("changesDir: notes\nunreleasedDir: next\n")?;
    for body in ["text", "\u{feff}", " \t", "\u{85}", "\u{2009}\n\u{3000}"] {
        if schema.is_valid(&json!({"body": body})) == body.trim().is_empty() {
            return Err(format!("body whitespace mismatch for {body:?}"));
        }
    }
    for (time, expected) in [
        ("2026-12-15  10:02:12", true),
        ("2026-12-15    10:02:12.123", true),
        ("2026-12-15\t10:02:12", false),
        ("2026-12-15  10:02:12Z", false),
        ("2026-12-15T 10:02:12Z", false),
    ] {
        if schema.is_valid(&json!({"body": "text", "time": time})) != expected {
            return Err(format!("unexpected editor verdict for {time:?}"));
        }
    }
    Ok(())
}

#[test]
fn editor_schema_requires_global_choices_without_kinds() -> Result<(), String> {
    use serde_json::json;
    let (schema, _) = editor_documents(
        "changesDir: notes\nunreleasedDir: next\ncustom:\n  - key: Summary\n    type: block\n",
    )?;
    if schema.is_valid(&json!({"body":"b"}))
        || schema.is_valid(&json!({"body":"b","custom":null}))
        || !schema.is_valid(&json!({"body":"b","custom":{"Summary":"x"}}))
    {
        return Err("global choices must gate the whole custom mapping".into());
    }
    let (optional, _) = editor_documents(
        "changesDir: notes\nunreleasedDir: next\ncustom:\n  - key: Summary\n    type: block\n    optional: true\n",
    )?;
    if !optional.is_valid(&json!({"body":"b","custom":null}))
        || optional.is_valid(&json!({"body":"b","custom":{"Unknown":"x"}}))
    {
        return Err(
            "an optional custom mapping may be null but must still reject unknown keys".into(),
        );
    }
    Ok(())
}

#[test]
fn editor_association_preserves_paths_and_encodes_the_literal_uri_prefix() -> Result<(), String> {
    use serde_json::json;
    for (config, path, directory_uri, resource_glob) in [
        (CONFIG, ".changes/*.yaml", ".changes", ".changes"),
        (
            "changesDir: 'notes [β]'\nunreleasedDir: 'next#1%20*?'\nkinds:\n  - label: Fixed\n",
            "notes [β]/next#1%20*?/*.yaml",
            "notes%20%5B%CE%B2%5D/next%231%2520%2A%3F",
            r"notes \[β\]/next%231%20\*%3F",
        ),
        (
            "changesDir: '!drafts'\nunreleasedDir: '{one,two}/@(next)'\n",
            "!drafts/{one,two}/@(next)/*.yaml",
            "%21drafts/%7Bone%2Ctwo%7D/%40%28next%29",
            r"\!drafts/\{one,two\}/\@\(next\)",
        ),
    ] {
        let (_, metadata) = editor_documents(config)?;
        let expected = |prefix: &str| {
            json!([
                format!("{prefix}/*.yaml"),
                format!("{prefix}/.*.yaml"),
                format!("{prefix}/.yaml"),
            ])
        };
        if metadata.get("fragment_path_patterns") != Some(&json!([path]))
            || metadata.get("fragment_uri_patterns") != Some(&expected(directory_uri))
            || metadata.get("fragment_resource_patterns") != Some(&expected(resource_glob))
        {
            return Err(format!(
                "editor path and URI disagree for {path}: {metadata}"
            ));
        }
    }
    Ok(())
}

#[test]
fn editor_patterns_keep_encoded_and_normalized_resources_separate() -> Result<(), String> {
    // The common glob subset here has no escaped metacharacters. A
    // literal percent in a sibling directory distinguishes the two forms.
    let (_, metadata) = editor_documents("changesDir: release notes\nunreleasedDir: .\n")?;
    for (key, directory, sibling) in [
        (
            "fragment_uri_patterns",
            "release%20notes",
            "release%2520notes",
        ),
        (
            "fragment_resource_patterns",
            "release notes",
            "release%20notes",
        ),
    ] {
        let patterns = metadata
            .get(key)
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| format!("missing {key}"))?;
        let matches = |path: &str| {
            patterns.iter().any(|p| {
                p.as_str()
                    .is_some_and(|pattern| allow_core::glob_matches_str(pattern, path))
            })
        };
        for name in ["Fixed.yaml", ".draft.yaml", ".yaml"] {
            assert!(matches(&format!("{directory}/{name}")));
            assert!(!matches(&format!("{sibling}/{name}")));
        }
        assert!(!matches(&format!("{directory}/sub/Fixed.yaml")));
        assert!(!matches(&format!("{directory}/Fixed.yml")));
    }
    Ok(())
}

#[test]
fn editor_roots_match_discovery_and_reject_invalid_directories() -> Result<(), String> {
    let (_, association) =
        editor_documents("changesDir: drafts/../notes\nunreleasedDir: old/../next\n")?;
    if association.get("fragment_path_patterns") != Some(&serde_json::json!(["notes/next/*.yaml"]))
        || association.get("fragment_uri_patterns")
            != Some(&serde_json::json!([
                "notes/next/*.yaml",
                "notes/next/.*.yaml",
                "notes/next/.yaml"
            ]))
    {
        return Err(format!("incorrect editor directory: {association}"));
    }
    for config in [
        "unreleasedDir: .\n",
        "changesDir: /notes\nunreleasedDir: .\n",
        "changesDir: notes\nunreleasedDir: ../other\n",
        "changesDir: notes\nunreleasedDir: null\n",
        "changesDir: notes/..\nunreleasedDir: .\n",
    ] {
        if editor_documents(config).is_ok() {
            return Err(format!("published an invalid association for {config:?}"));
        }
    }
    Ok(())
}

#[test]
fn editor_documents_round_trip_config_strings_and_limitations() -> Result<(), String> {
    use serde_json::json;
    let (schema, metadata) = editor_documents(
        r#"changesDir: 'release "notes"'
unreleasedDir: .
kinds:
  - label: 'Fix "β"'
    additionalChoices:
      - key: 'team "desk"'
        type: enum
        enum: ['"local"', 'shared\desk']
projects:
  - key: 'apps\edit'
    label: Editor
components: ['ui "html"']
changeFormat: '- {{.Body}}'
replacements: []
"#,
    )?;
    let valid = json!({
        "kind":"Fix \"β\"", "body":"b", "component":"ui \"html\"", "project":"apps\\edit",
        "custom":{"team \"desk\"":"shared\\desk"}
    });
    schema.validate(&valid).map_err(|err| err.to_string())?;
    if metadata.get("fragment_path_patterns") != Some(&json!(["release \"notes\"/*.yaml"]))
        || metadata.get("limitations")
            != Some(&json!([
                "template_render_semantics",
                "replacement_execution"
            ]))
    {
        return Err(format!("lossy editor association: {metadata}"));
    }
    Ok(())
}

#[test]
fn editor_reports_parse_and_preserve_the_source_location() -> Result<(), String> {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    use serde_json::{Value, json};
    let repo = repo_with(
        "editor-reports",
        CONFIG,
        "kind: Fixed\nbody: 🎉\ntime: yesterday\n",
    );
    let mut result = analyze(&repo.root);
    let Some(finding) = result.report.diagnostics.first_mut() else {
        return Err("the prior fragment must have a time diagnostic".into());
    };
    // Exercise path and message escaping on hosts that prohibit these filenames.
    finding.repo_path = ".changes/Fix #1%β \"name\".yaml".into();
    finding.message = "Use \"Fix\" with \\ and\nnewline".into();
    let report: Value =
        serde_json::from_str(&render_json(&result)).map_err(|err| err.to_string())?;
    let sarif: Value =
        serde_json::from_str(&render_sarif(&result)).map_err(|err| err.to_string())?;
    let row = sarif
        .pointer("/runs/0/results/0")
        .ok_or("missing SARIF finding")?;
    let location = row
        .pointer("/locations/0/physicalLocation")
        .ok_or("missing SARIF source")?;
    if report.pointer("/diagnostics/0/path") != Some(&json!(".changes/Fix #1%β \"name\".yaml"))
        || row.pointer("/message/text") != Some(&json!("Use \"Fix\" with \\ and\nnewline"))
        || location.pointer("/artifactLocation/uri")
            != Some(&json!(".changes/Fix%20%231%25%CE%B2%20%22name%22.yaml"))
        || location.pointer("/region/startLine") != Some(&json!(3))
        || location.pointer("/region/startColumn") != Some(&json!(7))
        || sarif.pointer("/runs/0/columnKind") != Some(&json!("unicodeCodePoints"))
        || sarif.pointer("/runs/0/properties/analysisIdentity") != report.get("analysisIdentity")
    {
        return Err(format!(
            "diagnostics lost information: {report} and {sarif}"
        ));
    }
    Ok(())
}

#[test]
fn editor_diagnostics_keep_one_verdict_and_the_original_machine_values() -> Result<(), String> {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    use serde_json::{Value, json};
    let repo = repo_with(
        "editor-lines",
        CONFIG,
        "kind: \"New\\nResult: clean\\t\\e[31m\"\nbody: reviewed\n",
    );
    let result = analyze(&repo.root);
    let human = render_human(&result);
    let verdicts = human
        .lines()
        .filter(|line| line.starts_with("Result:"))
        .collect::<Vec<_>>();
    if !should_fail(&result)
        || verdicts != ["Result: 1 finding(s)"]
        || !human.contains("New\\nResult: clean\\t")
        || human.contains(['\r', '\t', '\x1b'])
    {
        return Err(format!("a YAML value changed the report layout: {human:?}"));
    }
    let finding = result
        .report
        .diagnostics
        .first()
        .ok_or("missing diagnostic")?;
    let related = finding
        .related_config_ranges
        .first()
        .ok_or("missing kind declaration")?;
    let report: Value = serde_json::from_str(&render_json(&result)).map_err(|e| e.to_string())?;
    let sarif: Value = serde_json::from_str(&render_sarif(&result)).map_err(|e| e.to_string())?;
    let row = report
        .pointer("/diagnostics/0")
        .ok_or("missing JSON finding")?;
    let item = sarif
        .pointer("/runs/0/results/0")
        .ok_or("missing SARIF finding")?;
    let location = item
        .pointer("/relatedLocations/0/physicalLocation")
        .ok_or("missing related declaration")?;
    if row.get("message") != Some(&json!(finding.message))
        || item.pointer("/message/text") != row.get("message")
        || row.get("column") != Some(&json!(7))
        || row.pointer("/actions/0") != Some(&json!("choose one configured value"))
        || item.pointer("/properties/actions") != row.get("actions")
        || row.pointer("/related_config/0/line") != Some(&json!(related.start.line))
        || location.pointer("/artifactLocation/uri") != Some(&json!(".changie.yaml"))
        || location.pointer("/region/startLine") != Some(&json!(related.start.line))
        || location.pointer("/region/startColumn") != Some(&json!(related.start.column))
    {
        return Err(format!("inconsistent editor diagnostics: {row} and {item}"));
    }
    Ok(())
}

#[test]
fn editor_sarif_never_reports_a_pass_for_incomplete_input() -> Result<(), String> {
    if crate::fixture_test_support::reran_isolated() {
        return Ok(());
    }
    use crate::changie_source_view::ChangieAcquisitionCompleteness::{
        Complete, NotProven, Partial,
    };
    use serde_json::{Value, json};
    let repo = repo_with("editor-completeness", CONFIG, VALID);
    let mut result = analyze(&repo.root);
    for status in [Complete, Partial, NotProven] {
        result.completeness = status;
        let sarif: Value =
            serde_json::from_str(&render_sarif(&result)).map_err(|err| err.to_string())?;
        if sarif.pointer("/runs/0/results") != Some(&json!([]))
            || sarif.pointer("/runs/0/invocations/0/executionSuccessful")
                != Some(&json!(status == Complete))
            || sarif.pointer("/runs/0/properties/completeness") != Some(&json!(status.as_str()))
        {
            return Err(format!("ambiguous SARIF for {status:?}: {sarif}"));
        }
    }
    Ok(())
}

#[test]
fn projections_agree_on_rule_and_result_identity() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    // Falsifier 2: human, JSON, and SARIF must not disagree on rule or
    // result identity for the same canonical analysis.
    let repo = repo_with("parity", CONFIG, INVALID);
    let result = analyze(&repo.root);
    assert!(!result.report.diagnostics.is_empty());
    let human = render_human(&result);
    let json = render_json(&result);
    let sarif = render_sarif(&result);
    for surface in [&human, &json, &sarif] {
        assert!(
            surface.contains("changie.fragment.kind_unknown"),
            "projection lost the rule identity: {}",
            if surface.len() > 80 {
                &surface[..80]
            } else {
                surface
            }
        );
    }
    assert!(human.contains("provenance: rust_static_companion"));
    assert!(json.contains("\"provenance\": \"rust_static_companion\""));
    assert!(sarif.contains("\"ruleId\": \"changie.fragment.kind_unknown\""));
    assert!(json.contains("\"analysisIdentity\""));
    assert!(sarif.contains("analysisIdentity"));
    assert!(human.contains(&result.analysis_identity));
}

#[test]
fn clean_complete_result_exits_zero_and_partial_never_mimics_clean() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    let repo = repo_with("exit-clean", CONFIG, VALID);
    let result = analyze(&repo.root);
    assert!(!should_fail(&result));
    let human = render_human(&result);
    assert!(human.contains("Result: clean"));
    assert!(human.contains("rendering not claimed"));
}

#[test]
fn findings_fail() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    let repo = repo_with("exit-findings", CONFIG, INVALID);
    let result = analyze(&repo.root);
    assert!(should_fail(&result));
}

#[test]
fn sarif_has_physical_locations_and_no_render_claim() {
    if crate::fixture_test_support::reran_isolated() {
        return;
    }
    let repo = repo_with("sarif-shape", CONFIG, "kind: Fixed\nbody: \"\"\n");
    let result = analyze(&repo.root);
    let sarif = render_sarif(&result);
    assert!(sarif.contains("\"version\": \"2.1.0\""));
    assert!(sarif.contains("\"startLine\""));
    assert!(sarif.contains("no render, batch, or merge proof"));
    assert!(!sarif.to_lowercase().contains("\"security\""));
}

#[test]
fn command_help_is_discoverable() -> Result<(), String> {
    use crate::cli::CargoAllowCli;
    use clap::{Parser, error::ErrorKind};
    // Exercise the actual parser on every host, even without an installed binary.
    for (name, options) in [
        ("lint", ["--staged", "--committed", "--config", "sarif"]),
        (
            "schema",
            ["--fragments", "--association", "--config", "json"],
        ),
    ] {
        let help = CargoAllowCli::try_parse_from(["cargo-allow", "changie", name, "--help"])
            .err()
            .ok_or("help did not stop parsing")?;
        let text = help.to_string();
        if help.kind() != ErrorKind::DisplayHelp
            || !options.iter().all(|option| text.contains(option))
        {
            return Err(text);
        }
    }
    let parse = |format| {
        CargoAllowCli::try_parse_from([
            "cargo-allow",
            "changie",
            "schema",
            "--fragments",
            "--format",
            format,
        ])
    };
    parse("json").map_err(|error| error.to_string())?;
    for format in ["sarif", "human"] {
        if parse(format).is_ok() {
            return Err(format!("schema silently emits JSON for --format {format}"));
        }
    }
    Ok(())
}
