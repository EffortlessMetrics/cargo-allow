//! Opt-in Changie sensor projection (#3623 PR C3).
//!
//! `cargo allow changie lint` runs the exact Rust-native static analysis
//! over one deliberately selected source subject and projects the one
//! canonical `ChangieAnalysisResultV1` through human, JSON, and SARIF
//! surfaces. The command is thin over the #3622 adapter: it selects the
//! view and format, renders, and maps to an exit code. It re-evaluates
//! nothing, starts no process, touches no ledger, and never claims
//! Changie rendered, batched, or merged anything.
//!
//! Exit codes: 0 only for a complete analysis with zero findings;
//! 1 for any finding or any non-complete acquisition state (partial is
//! never equivalent to clean for scripts); 2 for acquisition errors.

use crate::cli_types::RootArgs;
use crate::{CargoAllowResult, current_dir, emit_text, resolve_source_tree_root};
use allow_files::changie_lint::ChangieDiagnostic;
use allow_files::changie_lint::ChangieResultClass;
use allow_files::changie_lint::fragment_schema::{
    ChangieFragmentSchemaV1, fragment_schema_association,
};
use allow_files::changie_lint::sensor::{ChangieSensor, Contract as ChangieContract};
use allow_report::sanitize_terminal_text;
use clap::{Args, Subcommand, ValueEnum};

use crate::changie_source_view::{
    ChangieAcquisitionCompleteness, ChangieAnalysisResultV1, ChangieConfigSelectionV1,
    ChangieSourceViewError, analyze_source_view,
};

/// Output format for the Changie sensor projections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum ChangieFormat {
    Human,
    Json,
    Sarif,
}

#[derive(Debug, Clone, Args)]
pub(crate) struct ChangieArgs {
    #[command(flatten)]
    pub(crate) root: RootArgs,
    #[command(subcommand)]
    pub(crate) command: ChangieCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub(crate) enum ChangieCommand {
    /// Lint tracked working-tree fragments by default. Stage new notes and use
    /// --staged to check the exact index.
    Lint(ChangieLintArgs),
    /// Emit the repository's config-derived fragment JSON Schema (#3613).
    Schema(ChangieSchemaArgs),
}

#[derive(Debug, Clone, Args)]
pub(crate) struct ChangieSchemaArgs {
    /// Emit the repository's config-derived fragment JSON Schema.
    #[arg(long)]
    pub(crate) fragments: bool,
    /// Emit the schema-association descriptor for schema-aware editors
    /// (YAML Language Server, VS Code YAML, coc-yaml) instead of the
    /// schema itself. Config documents stay associated with Changie's
    /// official config schema. Use fragment_uri_patterns for VS Code YAML
    /// validation or fragment_resource_patterns for normalized schema
    /// lookups. Copy the whole matching array to include dotfiles.
    #[arg(long, requires = "fragments")]
    pub(crate) association: bool,
    /// Schemas and editor associations are JSON. Use 'changie lint' for reports.
    #[arg(long, value_parser = ["json"], default_value = "json")]
    pub(crate) format: String,
    /// Write JSON to a file. Keep YAML outputs outside the fragment directory.
    #[arg(long)]
    pub(crate) output: Option<PathBuf>,
    /// Select an explicit repository-relative Changie config path.
    #[arg(long)]
    pub(crate) config: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub(crate) struct ChangieLintArgs {
    /// Analyze the staged index instead of the saved worktree. Staged
    /// analysis never reads dirty worktree bytes.
    #[arg(long, conflicts_with_all = ["committed"])]
    pub(crate) staged: bool,
    /// Analyze an exact committed revision instead of the saved worktree.
    #[arg(long, conflicts_with = "staged")]
    pub(crate) committed: Option<String>,
    /// Select an explicit repository-relative Changie config path.
    /// Default: `.changie.yaml` before `.changie.yml`.
    #[arg(long)]
    pub(crate) config: Option<String>,
    #[arg(long, value_enum, default_value_t = ChangieFormat::Human)]
    pub(crate) format: ChangieFormat,
    /// Write a report to a file. Keep YAML outputs outside the fragment directory.
    #[arg(long)]
    pub(crate) output: Option<PathBuf>,
}

pub(crate) fn cmd_changie(args: &ChangieArgs) -> CargoAllowResult<()> {
    match &args.command {
        ChangieCommand::Lint(lint) => cmd_changie_lint(args, lint),
        ChangieCommand::Schema(schema) => cmd_changie_schema(args, schema),
    }
}

fn cmd_changie_schema(args: &ChangieArgs, schema: &ChangieSchemaArgs) -> CargoAllowResult<()> {
    let cwd = current_dir()?;
    let root = resolve_source_tree_root(args.root.root.as_deref(), cwd)?;
    let view = effortless_repo_snapshot::RepositorySourceView::filesystem(&root)
        .map_err(|error| usage_error(format!("saved worktree view: {error}")))?;
    let selection = match &schema.config {
        Some(path) => ChangieConfigSelectionV1::Explicit(path.clone()),
        None => ChangieConfigSelectionV1::DefaultNames,
    };
    let sensor = ChangieSensor;
    let config = crate::changie_source_view::selected_config(&view, &selection)
        .map_err(|error| usage_error(format!("changie schema: {error}")))?;
    let compiled = sensor
        .compile_contract(&config)
        .map_err(|error| usage_error(format!("changie schema: config not compiled: {error:?}")))?;
    let root_dir = crate::changie_source_view::population_root(&config)
        .map_err(|err| usage_error(format!("changie schema: {err}")))?;
    let projection = sensor.fragment_schema(&compiled);
    let text = if schema.association {
        render_association(&compiled, &projection, config.source.repo_path(), &root_dir)
    } else {
        projection.schema_text
    };
    emit_document(schema.output.as_deref(), &root, &root_dir, &text)
}

fn render_association(
    compiled: &ChangieContract,
    schema: &ChangieFragmentSchemaV1,
    config_path: &str,
    root: &str,
) -> String {
    use allow_core::json_escape;
    let association = fragment_schema_association(compiled, schema, config_path, root);
    let strings = |values: &[String]| {
        values
            .iter()
            .map(|value| format!("\"{}\"", json_escape(value)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"schema\": \"cargo-allow.changie-fragment-schema-association.v1\",\n");
    out.push_str(&format!(
        "  \"compatibility_generation\": \"{}\",\n",
        association.compatibility_generation
    ));
    out.push_str(&format!(
        "  \"config_path\": \"{}\",\n",
        json_escape(&association.config_path)
    ));
    out.push_str(&format!(
        "  \"config_content_identity\": \"{}\",\n",
        association.config_content_identity
    ));
    out.push_str(&format!(
        "  \"schema_id\": \"{}\",\n",
        association.schema_id
    ));
    out.push_str(&format!(
        "  \"schema_digest\": \"{}\",\n",
        association.schema_digest
    ));
    out.push_str(&format!(
        "  \"fragment_path_patterns\": [{}],\n",
        strings(&association.fragment_path_patterns)
    ));
    // YAML Language Server validates the incoming URI but normalizes it
    // for getAssociatedSchemas. Mixing both globs can match a sibling
    // whose name literally contains "%20". Keep the sets separate.
    for (key, directory) in [
        ("fragment_uri_patterns", artifact_uri(root)),
        ("fragment_resource_patterns", resource_pattern(root)),
    ] {
        // A leading wildcard skips dotfiles and ".*.yaml" misses ".yaml".
        let patterns = ["*.yaml", ".*.yaml", ".yaml"].map(|name| format!("{directory}/{name}"));
        out.push_str(&format!("  \"{key}\": [{}],\n", strings(&patterns)));
    }
    out.push_str(&format!(
        "  \"source_subject\": \"{}\",\n",
        association.source_subject
    ));
    out.push_str(&format!(
        "  \"completeness\": \"{}\",\n",
        association.completeness
    ));
    if let Some(last) = association.limitations.last() {
        // Preserve the old scalar for readers that took the last entry.
        out.push_str(&format!("  \"limitation\": \"{}\",\n", json_escape(last)));
        if association.limitations.len() > 1 {
            out.push_str(&format!(
                "  \"limitations\": [{}],\n",
                strings(&association.limitations)
            ));
        }
    }
    out.push_str("  \"config_schema_note\": \".changie.yaml and .changie.yml remain associated with Changie's official config schema, not this fragment schema\"\n");
    out.push_str("}\n");
    out
}

/// URI.toString(true) retains the escapes for path delimiters '#' and
/// '?'. Quote all literal glob operators exposed by the normalization.
fn resource_pattern(directory: &str) -> String {
    let mut pattern = String::with_capacity(directory.len());
    for ch in directory.chars() {
        match ch {
            '#' => pattern.push_str("%23"),
            '?' => pattern.push_str("%3F"),
            _ => {
                if r#"\!*+[]{}()|@$^""#.contains(ch) {
                    pattern.push('\\');
                }
                pattern.push(ch);
            }
        }
    }
    pattern
}

fn cmd_changie_lint(args: &ChangieArgs, lint: &ChangieLintArgs) -> CargoAllowResult<()> {
    let cwd = current_dir()?;
    let root = resolve_source_tree_root(args.root.root.as_deref(), cwd)?;
    let view = if lint.staged {
        effortless_repo_snapshot::RepositorySourceView::staged(&root)
            .map_err(|error| usage_error(format!("staged source view: {error}")))?
    } else if let Some(revision) = &lint.committed {
        effortless_repo_snapshot::RepositorySourceView::committed(&root, revision)
            .map_err(|error| usage_error(format!("committed source view {revision}: {error}")))?
    } else {
        effortless_repo_snapshot::RepositorySourceView::filesystem(&root)
            .map_err(|error| usage_error(format!("saved worktree view: {error}")))?
    };
    // The command supports exactly the three #3622 view kinds; any
    // other request is rejected before analysis rather than gaining a
    // filesystem/Git fallback (falsifier 6).
    if lint.staged && lint.committed.is_some() {
        return Err(usage_error(
            crate::changie_source_view::unsupported_view_kind("staged+committed").to_string(),
        ));
    }
    let selection = match &lint.config {
        Some(path) => ChangieConfigSelectionV1::Explicit(path.clone()),
        None => ChangieConfigSelectionV1::DefaultNames,
    };
    let mut result = analyze_source_view(&view, &selection).map_err(map_source_error)?;
    // Instrumentation honesty: any view limitation that names an
    // instrument failure degrades the acquisition to not-proven rather
    // than letting it render as clean (#3623 falsifier 3).
    if result
        .limitations
        .iter()
        .any(|limitation| limitation.contains("instrument failure"))
    {
        crate::changie_source_view::mark_not_proven(
            &mut result,
            "view-reported instrument failure",
        );
    }
    let failed = should_fail(&result);
    let text = match lint.format {
        ChangieFormat::Human => render_human(&result),
        ChangieFormat::Json => render_json(&result),
        ChangieFormat::Sarif => render_sarif(&result),
    };
    emit_document(
        lint.output.as_deref(),
        &root,
        &result.population.root,
        &text,
    )?;
    if failed {
        std::process::exit(1);
    }
    Ok(())
}

/// New, untracked and ignored notes need protection even when invisible
/// to Git. Compare against the destination held before dispatch, using
/// the fragment root from the selected view. Never reread a staged config.
fn emit_document(
    output: Option<&Path>,
    root: &Path,
    fragments: &str,
    text: &str,
) -> CargoAllowResult<()> {
    let Some(path) = output else {
        // Renderers include the final newline. Preserve the same bytes
        // on a pipe, including the schema digest used by editors.
        return crate::command_support::write_bytes_to_stream(
            &mut std::io::stdout().lock(),
            text.as_bytes(),
        );
    };
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    if name.ends_with(".yaml") || name.ends_with(".yml") {
        crate::report_outputs::protect_plan_input(path, &root.join(fragments)).map_err(|err| {
            if err.kind() == allow_core::CargoAllowErrorKind::Usage {
                usage_error(
                    "--output must keep YAML files outside the Changie fragment directory".into(),
                )
                .with_next_step("Choose a different destination or omit --output to use stdout.")
            } else {
                err
            }
        })?;
    }
    emit_text(Some(path), text)
}

/// Exit posture: only a complete, finding-free analysis exits 0. Partial
/// and not-proven acquisitions are never equivalent to clean for
/// scripts (#3623 falsifier 3).
fn should_fail(result: &ChangieAnalysisResultV1) -> bool {
    !result.report.diagnostics.is_empty()
        || result.completeness != ChangieAcquisitionCompleteness::Complete
}

fn usage_error(message: String) -> allow_core::CargoAllowError {
    allow_core::CargoAllowError::with_kind(
        allow_core::CargoAllowErrorKind::Usage,
        sanitize_terminal_text(&message),
    )
}

fn map_source_error(error: ChangieSourceViewError) -> allow_core::CargoAllowError {
    usage_error(format!("changie lint: {error}"))
}

fn render_human(result: &ChangieAnalysisResultV1) -> String {
    let mut out = String::new();
    out.push_str("Changie static sensor (Rust-native; no Go, Aqua, or Changie executed)\n");
    out.push_str(&format!(
        "  generation: {}  view: {}  completeness: {}\n",
        result.generation,
        result.view_kind.as_str(),
        result.completeness.as_str()
    ));
    out.push_str(&format!(
        "  config: {} ({} identity {})\n",
        sanitize_terminal_text(&result.config_selection.selected_path),
        match result.config_selection.mode {
            ChangieConfigSelectionV1::Explicit(_) => "explicit",
            ChangieConfigSelectionV1::DefaultNames => "default names",
        },
        result
            .config_content_identity
            .map(|identity| identity.to_string())
            .unwrap_or_else(|| "unknown".into())
    ));
    out.push_str(&format!(
        "  population root: {}  inspected: {}  omitted: {}\n",
        sanitize_terminal_text(&result.population.root),
        result.population.inspected.len(),
        result.population.omitted.len()
    ));
    out.push_str(&format!(
        "  analysis identity: {}\n",
        result.analysis_identity
    ));
    if result.config_selection.ambiguous {
        out.push_str(
            "  note: both .changie.yaml and .changie.yml exist; precedence selected the former\n",
        );
    }
    for limitation in &result.limitations {
        out.push_str(&format!(
            "  limitation: {}\n",
            sanitize_terminal_text(limitation)
        ));
    }
    for (path, reason) in &result.population.omitted {
        out.push_str(&format!(
            "  omitted: {} ({})\n",
            sanitize_terminal_text(path),
            sanitize_terminal_text(reason),
        ));
    }
    if result.report.diagnostics.is_empty() {
        out.push_str(match result.completeness {
            ChangieAcquisitionCompleteness::Complete => {
                "Result: clean (static authoring contract satisfied; rendering not claimed)\n"
            }
            ChangieAcquisitionCompleteness::Partial => {
                "Result: incomplete acquisition — no findings, but coverage is partial\n"
            }
            ChangieAcquisitionCompleteness::NotProven => {
                "Result: not proven — operation-affecting configuration is outside the static contract\n"
            }
        });
        return out;
    }
    out.push_str(&format!(
        "Result: {} finding(s)\n",
        result.report.diagnostics.len()
    ));
    for diagnostic in &result.report.diagnostics {
        out.push_str(&render_diagnostic_human(
            diagnostic,
            &result.config_selection.selected_path,
        ));
    }
    out
}

fn diagnostic_actions(diagnostic: &ChangieDiagnostic) -> Vec<&'static str> {
    diagnostic
        .actions
        .iter()
        .map(|action| action.as_str())
        .collect()
}

fn render_diagnostic_human(diagnostic: &ChangieDiagnostic, config: &str) -> String {
    let path = sanitize_terminal_text(&diagnostic.repo_path);
    let mut line = format!(
        "  {} [{}] {}",
        diagnostic.rule.as_str(),
        class_label(diagnostic.result_class),
        sanitize_terminal_text(&diagnostic.message)
    );
    if let Some(range) = diagnostic.range {
        line.push_str(&format!(
            " ({path}:{}:{})",
            range.start.line, range.start.column
        ));
    } else {
        line.push_str(&format!(" ({path})"));
    }
    line.push('\n');
    if let Some(expected_actual) = &diagnostic.expected_actual {
        line.push_str(&format!(
            "    expected: {}  actual: {}\n",
            sanitize_terminal_text(&expected_actual.expected),
            sanitize_terminal_text(&expected_actual.actual)
        ));
    }
    if let Some(range) = diagnostic.related_config_ranges.first() {
        line.push_str(&format!(
            "    related setting: {}:{}:{}\n",
            sanitize_terminal_text(config),
            range.start.line,
            range.start.column
        ));
    }
    if !diagnostic.actions.is_empty() {
        let actions = diagnostic_actions(diagnostic);
        line.push_str(&format!("    action: {}\n", actions.join("; ")));
    }
    line.push_str(&format!("    provenance: {}\n", diagnostic.provenance()));
    line
}

fn class_label(class: ChangieResultClass) -> &'static str {
    match class {
        ChangieResultClass::Finding => "finding",
        ChangieResultClass::Malformed => "malformed",
        ChangieResultClass::Unsupported => "unsupported",
        ChangieResultClass::Partial => "partial",
    }
}

/// Preserve the v1 keys and the zero line sentinel when a diagnostic has
/// no source range. Keep full strings in machine output, even for inputs
/// that require escaping on the terminal.
fn render_json(result: &ChangieAnalysisResultV1) -> String {
    use serde_json::json;

    let sensor = ChangieSensor;
    let config = &result.config_selection.selected_path;
    let diagnostics = result
        .report
        .diagnostics
        .iter()
        .map(|diagnostic| {
            let related = config_positions(diagnostic)
                .map(|(line, column)| json!({"path": config, "line": line, "column": column}))
                .collect::<Vec<_>>();
            json!({
                "rule": diagnostic.rule.as_str(),
                "class": class_label(diagnostic.result_class),
                "provenance": diagnostic.provenance(),
                "path": diagnostic.repo_path,
                "line": diagnostic.range.map_or(0, |range| range.start.line),
                "column": diagnostic.range.map_or(0, |range| range.start.column),
                "message": diagnostic.message,
                "actions": diagnostic_actions(diagnostic),
                "related_config": related,
            })
        })
        .collect::<Vec<_>>();
    let omitted = result
        .population
        .omitted
        .iter()
        .map(|(path, reason)| json!({"path": path, "reason": reason}))
        .collect::<Vec<_>>();
    let document = json!({
        "schema": "cargo-allow.changie-analysis.v1",
        "generation": result.generation,
        "diagnostic_schema_generation": sensor.diagnostic_schema_generation(),
        "effective_rule_schema_generation": sensor.effective_rule_schema_generation(),
        "view": {
            "kind": result.view_kind.as_str(),
            "identity": result.view_identity,
            "completeness": result.completeness.as_str(),
        },
        "config": {
            "selected_path": config,
            "ambiguous": result.config_selection.ambiguous,
        },
        "population": {
            "root": result.population.root,
            "inspected": result.population.inspected.len(),
            "omitted": result.population.omitted.len(),
            "omitted_entries": omitted,
        },
        "analysisIdentity": result.analysis_identity,
        "diagnostics": diagnostics,
        "limitations": result.limitations,
    });
    format!("{document:#}\n")
}

/// `relatedLocations` must be unique in SARIF. Both formats link to
/// declarations in source order and use the same one-based coordinates.
fn config_positions(diagnostic: &ChangieDiagnostic) -> impl Iterator<Item = (u32, u32)> {
    diagnostic
        .related_config_ranges
        .iter()
        .map(|range| (range.start.line, range.start.column))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
}

/// The scanner reports Unicode scalar columns. Mark incomplete acquisition
/// explicitly and never synthesize a passing finding from an empty list.
fn render_sarif(result: &ChangieAnalysisResultV1) -> String {
    let results: Vec<_> = result
        .report
        .diagnostics
        .iter()
        .map(|diagnostic| render_sarif_result(diagnostic, &result.config_selection.selected_path))
        .collect();
    let document = serde_json::json!({
        "$schema": "https://json.schemastore.org/sarif-2.1.0.json",
        "version": "2.1.0",
        "runs": [{
            "tool": {"driver": {
                "name": "cargo-allow",
                "informationUri": "https://github.com/EffortlessMetrics/cargo-allow",
                "semanticVersion": env!("CARGO_PKG_VERSION"),
            }},
            "columnKind": "unicodeCodePoints",
            "invocations": [{
                "executionSuccessful": result.completeness == ChangieAcquisitionCompleteness::Complete,
            }],
            "properties": {
                "analysisIdentity": result.analysis_identity,
                "compatibilityGeneration": result.generation,
                "completeness": result.completeness.as_str(),
                "limitations": result.limitations,
                "claimBoundary": "static authoring contract only; no render, batch, or merge proof",
            },
            "results": results,
        }]
    });
    format!("{document:#}\n")
}

/// Preserve repository separators and encode each other non-unreserved
/// UTF-8 byte, including literal percent signs and URI delimiters.
fn artifact_uri(path: &str) -> String {
    let mut uri = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

fn render_sarif_result(diagnostic: &ChangieDiagnostic, config: &str) -> serde_json::Value {
    use serde_json::json;

    let (kind, level) = match diagnostic.result_class {
        ChangieResultClass::Finding | ChangieResultClass::Malformed => ("fail", "error"),
        ChangieResultClass::Unsupported | ChangieResultClass::Partial => ("review", "note"),
    };
    let mut location = serde_json::Map::new();
    location.insert(
        "artifactLocation".into(),
        json!({"uri": artifact_uri(&diagnostic.repo_path)}),
    );
    if let Some(range) = diagnostic.range {
        location.insert(
            "region".into(),
            json!({
                "startLine": range.start.line,
                "startColumn": range.start.column,
            }),
        );
    }
    let related = config_positions(diagnostic)
        .map(|(line, column)| {
            json!({"physicalLocation": {
                "artifactLocation": {"uri": artifact_uri(config)},
                "region": {"startLine": line, "startColumn": column},
            }})
        })
        .collect::<Vec<_>>();
    json!({
        "ruleId": diagnostic.rule.as_str(),
        "kind": kind,
        "level": level,
        "message": {"text": diagnostic.message},
        "locations": [{"physicalLocation": location}],
        "relatedLocations": related,
        "properties": {
            "provenance": diagnostic.provenance(),
            "resultClass": class_label(diagnostic.result_class),
            "actions": diagnostic_actions(diagnostic),
        },
    })
}

use std::path::{Path, PathBuf};

#[cfg(test)]
#[path = "changie_command_tests.rs"]
mod changie_command_tests;
