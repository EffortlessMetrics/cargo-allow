use allow_core::{Finding, FindingKind, MatchOutcome, MatchStatus, normalize_path};
use std::collections::BTreeMap;

use crate::style::{Style, sanitize_terminal_text};
use crate::text::markdown_cell;

const HUMAN_FILE_ROW_LIMIT: usize = 20;
const MARKDOWN_FILE_ROW_LIMIT: usize = 30;

/// Names omitted by a legacy read. No policy values or mapping assumptions
/// cross this boundary. Empty disclosures are absent from the report.
#[derive(Debug, serde::Serialize)]
pub struct LegacyCompatibility {
    affected_entries: usize,
    unmapped_fields: Vec<UnmappedField>,
}

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
struct UnmappedField {
    entry_id: String,
    field: String,
}

impl LegacyCompatibility {
    /// Build a stable report with one row per source entry and field name.
    pub fn from_unmapped_fields(
        fields: impl IntoIterator<Item = (String, String)>,
    ) -> Option<Self> {
        let mut unmapped_fields = fields
            .into_iter()
            .map(|(entry_id, field)| UnmappedField { entry_id, field })
            .collect::<Vec<_>>();
        if unmapped_fields.is_empty() {
            return None;
        }
        unmapped_fields.sort_unstable();
        unmapped_fields.dedup();
        let affected_entries = unmapped_fields
            .chunk_by(|left, right| left.entry_id == right.entry_id)
            .count();
        Some(Self {
            affected_entries,
            unmapped_fields,
        })
    }

    fn heading(&self) -> String {
        let noun = if self.affected_entries == 1 {
            "entry"
        } else {
            "entries"
        };
        format!(
            "Unmapped legacy fields ({} affected {noun})",
            self.affected_entries
        )
    }

    pub(crate) fn push_human(&self, out: &mut String) {
        out.push_str(&format!("\n{}\n  Entry ID | Field\n", self.heading()));
        for row in &self.unmapped_fields {
            out.push_str(&format!(
                "  {} | {}\n",
                sanitize_terminal_text(&row.entry_id),
                sanitize_terminal_text(&row.field),
            ));
        }
    }

    pub(crate) fn push_markdown(&self, out: &mut String) {
        out.push_str(&format!(
            "\n## {}\n\n| Entry ID | Field |\n|---|---|\n",
            self.heading()
        ));
        for row in &self.unmapped_fields {
            out.push_str(&format!(
                "| {} | {} |\n",
                legacy_markdown_cell(&row.entry_id),
                legacy_markdown_cell(&row.field)
            ));
        }
    }

    pub(crate) fn push_html(&self, out: &mut String) {
        out.push_str(&format!("<h2>{}</h2>\n", self.heading()));
        out.push_str("<table><thead><tr><th>Entry ID</th><th>Field</th></tr></thead><tbody>\n");
        for row in &self.unmapped_fields {
            out.push_str(&format!(
                "<tr><td><code>{}</code></td><td><code>{}</code></td></tr>\n",
                crate::text::html_escape(&sanitize_terminal_text(&row.entry_id)),
                crate::text::html_escape(&sanitize_terminal_text(&row.field)),
            ));
        }
        out.push_str("</tbody></table>\n");
    }
}

/// A quoted TOML key can contain line breaks, pipes or backticks. A Markdown
/// code span ends at a matching backtick run even after a backslash.
fn legacy_markdown_cell(name: &str) -> String {
    let text = sanitize_terminal_text(name).replace('|', "\\|");
    if !text.contains('`') {
        return format!("`{text}`");
    }
    let longest = text
        .split(|ch| ch != '`')
        .map(str::len)
        .max()
        .unwrap_or_default();
    let fence = "`".repeat(longest + 1);
    format!("{fence} {text} {fence}")
}

#[derive(Debug, Default)]
pub(crate) struct FilePosture {
    pub(crate) total: usize,
    pub(crate) by_family: BTreeMap<String, usize>,
    pub(crate) matched: usize,
    pub(crate) new: usize,
    pub(crate) generated: usize,
}

impl FilePosture {
    pub(crate) fn from_report(findings: &[Finding], outcomes: &[MatchOutcome]) -> Self {
        let mut posture = Self::default();
        for finding in findings.iter().filter(|finding| is_file_finding(finding)) {
            posture.total += 1;
            if finding.kind == FindingKind::GeneratedCode {
                posture.generated += 1;
            }
            *posture
                .by_family
                .entry(
                    finding
                        .family
                        .clone()
                        .unwrap_or_else(|| "unknown".to_string()),
                )
                .or_insert(0) += 1;
        }
        for outcome in outcomes {
            let applies_to_file = outcome
                .finding_index
                .and_then(|idx| findings.get(idx))
                .map(is_file_finding)
                .unwrap_or(false);
            match outcome.status {
                MatchStatus::Matched if applies_to_file => posture.matched += 1,
                MatchStatus::New if applies_to_file => posture.new += 1,
                _ => {}
            }
        }
        posture
    }

    pub(crate) fn has_files(&self) -> bool {
        self.total > 0
    }
}

pub(crate) fn render_non_rust_human(
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    style: Style,
    out: &mut String,
) {
    let posture = FilePosture::from_report(findings, outcomes);
    if !posture.has_files() {
        return;
    }
    out.push('\n');
    out.push_str("Non-Rust file inventory:\n");
    out.push_str(&format!("  files scanned              {}\n", posture.total));
    // `files scanned` stays neutral; the posture words use the shared
    // vocabulary so an operator scanning for red sees every blocking count.
    //
    // A zero count is never styled. Rendering `new 0` in red would signal a
    // problem that does not exist — colour has to track the value, not just
    // the label it sits next to.
    let posture_row = |label: &str, count: usize, paint: fn(Style, &str) -> String| {
        let padded = format!("{label:26}");
        let word = if count > 0 {
            paint(style, &padded)
        } else {
            padded
        };
        format!("  {word} {count}\n")
    };
    out.push_str(&posture_row("matched", posture.matched, Style::ok));
    out.push_str(&posture_row("new", posture.new, Style::blocking));
    out.push_str(&posture_row(
        "generated",
        posture.generated,
        Style::advisory,
    ));
    if !posture.by_family.is_empty() {
        out.push_str("  by family:\n");
        for (family, count) in posture.by_family {
            out.push_str(&format!("    {:24} {}\n", family, count));
        }
    }
    // The per-file listing is the matched inventory `--quiet` exists to drop:
    // on this repository it is 20 rows plus an omission note, against 4 lines
    // of counts. The counts above stay either way (#2785).
    if crate::contracts::is_quiet() {
        return;
    }
    let rows = non_rust_file_rows(findings, outcomes);
    if !rows.is_empty() {
        out.push_str("  files:\n");
        let row_count = rows.len();
        for row in rows.into_iter().take(HUMAN_FILE_ROW_LIMIT) {
            // Same vocabulary as the summary counts, so `matched` does not
            // appear styled on one line and plain on the next. Padded before
            // styling so escapes do not disturb column alignment, and the
            // repository-derived family and path are sanitized, never styled.
            let status = format!("{:12}", row.status);
            // Shared classification, not a hand-rolled `== "new"`: `expired`,
            // `ambiguous`, `invalid_selector`, `missing_required_field`,
            // `evidence_missing`, and `baseline_debt` block a check too, and
            // must not render as merely advisory here while the summary
            // counts show them red.
            let status = if row.status == MatchStatus::Matched.as_str() {
                style.ok(&status)
            } else if crate::report_text::blocks_check_str(row.status) {
                style.blocking(&status)
            } else {
                style.advisory(&status)
            };
            out.push_str(&format!(
                "    {} {:24} {}\n",
                status,
                crate::style::sanitize_terminal_text(&row.family),
                crate::style::sanitize_terminal_text(&row.path)
            ));
        }
        append_human_omitted_file_note(out, row_count);
    }
}

pub(crate) fn render_non_rust_markdown(
    findings: &[Finding],
    outcomes: &[MatchOutcome],
    out: &mut String,
) {
    let posture = FilePosture::from_report(findings, outcomes);
    if !posture.has_files() {
        return;
    }
    out.push_str("\n## Non-Rust File Inventory\n\n");
    out.push_str("| Metric | Count |\n|---|---:|\n");
    out.push_str(&format!("| Files scanned | {} |\n", posture.total));
    out.push_str(&format!("| Matched | {} |\n", posture.matched));
    out.push_str(&format!("| New | {} |\n", posture.new));
    out.push_str(&format!("| Generated | {} |\n", posture.generated));
    if !posture.by_family.is_empty() {
        out.push_str("\n| Family | Count |\n|---|---:|\n");
        for (family, count) in posture.by_family {
            out.push_str(&format!("| `{}` | {} |\n", markdown_cell(&family), count));
        }
    }
    let rows = non_rust_file_rows(findings, outcomes);
    if !rows.is_empty() {
        out.push_str("\n| Status | Family | Path |\n|---|---|---|\n");
        let row_count = rows.len();
        for row in rows.into_iter().take(MARKDOWN_FILE_ROW_LIMIT) {
            out.push_str(&format!(
                "| `{}` | `{}` | `{}` |\n",
                markdown_cell(row.status),
                markdown_cell(&row.family),
                markdown_cell(&row.path)
            ));
        }
        append_markdown_omitted_file_note(out, row_count);
    }
}

fn append_human_omitted_file_note(out: &mut String, row_count: usize) {
    if row_count > HUMAN_FILE_ROW_LIMIT {
        let omitted = row_count - HUMAN_FILE_ROW_LIMIT;
        let plural = if omitted == 1 { "" } else { "s" };
        out.push_str(&format!(
            "    ... {omitted} additional non-Rust file{plural} omitted from this listing\n"
        ));
    }
}

fn append_markdown_omitted_file_note(out: &mut String, row_count: usize) {
    if row_count > MARKDOWN_FILE_ROW_LIMIT {
        let omitted = row_count - MARKDOWN_FILE_ROW_LIMIT;
        let plural = if omitted == 1 { "" } else { "s" };
        out.push_str(&format!(
            "\n{omitted} additional non-Rust file{plural} omitted from this listing.\n"
        ));
    }
}

fn is_file_finding(finding: &Finding) -> bool {
    matches!(
        finding.kind,
        FindingKind::NonRustFile | FindingKind::GeneratedCode
    )
}

#[derive(Debug)]
pub(crate) struct FileRow {
    pub(crate) status: &'static str,
    pub(crate) family: String,
    pub(crate) path: String,
}

pub(crate) fn non_rust_file_rows(findings: &[Finding], outcomes: &[MatchOutcome]) -> Vec<FileRow> {
    let mut status_by_index = BTreeMap::new();
    for outcome in outcomes {
        if let Some(index) = outcome.finding_index {
            status_by_index.insert(index, outcome.status.as_str());
        }
    }
    let mut rows = findings
        .iter()
        .enumerate()
        .filter(|(_, finding)| is_file_finding(finding))
        .map(|(index, finding)| FileRow {
            status: status_by_index.get(&index).copied().unwrap_or("unmatched"),
            family: finding
                .family
                .clone()
                .unwrap_or_else(|| "unknown".to_string()),
            path: normalize_path(&finding.path),
        })
        .collect::<Vec<_>>();
    rows.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| left.family.cmp(&right.family))
            .then_with(|| left.status.cmp(right.status))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use allow_core::{Span, StructuralIdentity};
    use std::path::PathBuf;

    #[test]
    fn legacy_compatibility_is_absent_when_a_context_is_reused_for_diff() -> Result<(), &'static str>
    {
        let legacy =
            LegacyCompatibility::from_unmapped_fields([("entry".into(), "legacy_key".into())]);
        let context = crate::ReportContext {
            legacy_compatibility: legacy.as_ref(),
            ..Default::default()
        };
        for render in [
            crate::render_json_with_context,
            crate::render_sarif_with_context,
            crate::render_human_with_context,
            crate::render_html_with_context,
            crate::render_markdown_with_context,
        ] {
            if !render("audit", &[], &[], false, context).contains("legacy_key") {
                return Err("audit dropped an unmapped legacy key");
            }
            if render("diff", &[], &[], false, context).contains("legacy_key") {
                return Err("diff leaked an unmapped key from the audit context");
            }
        }
        Ok(())
    }

    #[test]
    fn legacy_compatibility_keeps_each_key_in_one_safe_row() -> Result<(), &'static str> {
        let key = "name|``\n<tag>\x1b";
        let legacy = LegacyCompatibility::from_unmapped_fields([
            ("entry".into(), key.into()),
            ("entry".into(), key.into()),
        ])
        .ok_or("missing disclosure")?;
        if legacy.affected_entries != 1 || legacy.unmapped_fields.len() != 1 {
            return Err("duplicate keys must have one disclosure");
        }
        let mut out = String::new();
        legacy.push_human(&mut out);
        if !out.contains("entry | name|``\\n<tag>") || out.contains('\x1b') {
            return Err("unsafe or incomplete human legacy disclosure");
        }
        out.clear();
        legacy.push_markdown(&mut out);
        if !out.contains("| `entry` | ``` name\\|``\\n<tag>") || out.contains('\x1b') {
            return Err("unescaped Markdown legacy disclosure");
        }
        out.clear();
        legacy.push_html(&mut out);
        if !out.contains("&lt;tag&gt;") || out.contains('\x1b') {
            return Err("unescaped HTML legacy disclosure");
        }
        Ok(())
    }

    #[test]
    fn render_non_rust_human_reports_file_inventory_and_rows() {
        let findings = vec![
            file_finding(FindingKind::NonRustFile, "policy", "policy/allow.toml"),
            file_finding(FindingKind::GeneratedCode, "generated", "src/generated.rs"),
            file_finding(FindingKind::Panic, "panic", "src/lib.rs"),
        ];
        let outcomes = vec![
            outcome(MatchStatus::Matched, Some(0)),
            outcome(MatchStatus::New, Some(1)),
            outcome(MatchStatus::Matched, Some(2)),
        ];
        let mut out = String::new();

        render_non_rust_human(&findings, &outcomes, Style::PLAIN, &mut out);

        assert!(out.contains("Non-Rust file inventory:"));
        assert!(out.contains("  files scanned              2"));
        assert!(out.contains("  matched                    1"));
        assert!(out.contains("  new                        1"));
        assert!(out.contains("  generated                  1"));
        assert!(out.contains("    generated                1"));
        assert!(out.contains("    policy                   1"));
        assert!(out.contains("    matched      policy                   policy/allow.toml"));
        assert!(out.contains("    new          generated                src/generated.rs"));
        assert!(!out.contains("src/lib.rs"));
    }

    #[test]
    fn render_non_rust_human_leaves_output_unchanged_without_file_findings() {
        let findings = vec![file_finding(FindingKind::Panic, "panic", "src/lib.rs")];
        let outcomes = vec![outcome(MatchStatus::New, Some(0))];
        let mut out = String::from("prefix");

        render_non_rust_human(&findings, &outcomes, Style::PLAIN, &mut out);

        assert_eq!(out, "prefix");
    }

    #[test]
    fn render_non_rust_markdown_call_presence_observer() {
        let findings = vec![
            file_finding(FindingKind::NonRustFile, "docs|guide", "docs/guide.md"),
            file_finding(FindingKind::GeneratedCode, "generated", "src/generated.rs"),
        ];
        let outcomes = vec![
            outcome(MatchStatus::Matched, Some(0)),
            outcome(MatchStatus::New, Some(1)),
        ];
        let mut out = String::new();

        render_non_rust_markdown(&findings, &outcomes, &mut out);

        assert!(out.contains("## Non-Rust File Inventory"));
        assert!(out.contains("| Files scanned | 2 |"));
        assert!(out.contains("| Matched | 1 |"));
        assert!(out.contains("| New | 1 |"));
        assert!(out.contains("| Generated | 1 |"));
        assert!(out.contains("| `docs\\|guide` | 1 |"));
        assert!(out.contains("| `generated` | 1 |"));
        assert!(out.contains("| `matched` | `docs\\|guide` | `docs/guide.md` |"));
        assert!(out.contains("| `new` | `generated` | `src/generated.rs` |"));
    }

    #[test]
    fn render_non_rust_markdown_return_value_discriminator() {
        let findings = Vec::new();
        let outcomes = Vec::new();
        let mut out = String::from("existing");

        render_non_rust_markdown(&findings, &outcomes, &mut out);

        assert_eq!(out, "existing");
    }

    #[test]
    fn append_human_omitted_file_note_boundary_discriminator() {
        let mut at_limit = String::new();
        append_human_omitted_file_note(&mut at_limit, HUMAN_FILE_ROW_LIMIT);
        assert_eq!(at_limit, "");

        let mut one_over = String::new();
        append_human_omitted_file_note(&mut one_over, HUMAN_FILE_ROW_LIMIT + 1);
        assert_eq!(
            one_over,
            "    ... 1 additional non-Rust file omitted from this listing\n"
        );

        let mut two_over = String::new();
        append_human_omitted_file_note(&mut two_over, HUMAN_FILE_ROW_LIMIT + 2);
        assert_eq!(
            two_over,
            "    ... 2 additional non-Rust files omitted from this listing\n"
        );
    }

    #[test]
    fn append_human_omitted_file_note_call_presence_observer() {
        let mut out = String::from("files:\n");

        append_human_omitted_file_note(&mut out, HUMAN_FILE_ROW_LIMIT + 1);

        assert!(out.ends_with("additional non-Rust file omitted from this listing\n"));
    }

    #[test]
    fn append_markdown_omitted_file_note_boundary_discriminator() {
        let mut at_limit = String::new();
        append_markdown_omitted_file_note(&mut at_limit, MARKDOWN_FILE_ROW_LIMIT);
        assert_eq!(at_limit, "");

        let mut one_over = String::new();
        append_markdown_omitted_file_note(&mut one_over, MARKDOWN_FILE_ROW_LIMIT + 1);
        assert_eq!(
            one_over,
            "\n1 additional non-Rust file omitted from this listing.\n"
        );

        let mut two_over = String::new();
        append_markdown_omitted_file_note(&mut two_over, MARKDOWN_FILE_ROW_LIMIT + 2);
        assert_eq!(
            two_over,
            "\n2 additional non-Rust files omitted from this listing.\n"
        );
    }

    #[test]
    fn append_markdown_omitted_file_note_call_presence_observer() {
        let mut out = String::from("| Status | Family | Path |\n");

        append_markdown_omitted_file_note(&mut out, MARKDOWN_FILE_ROW_LIMIT + 1);

        assert!(out.ends_with("additional non-Rust file omitted from this listing.\n"));
    }

    #[test]
    fn non_rust_file_rows_call_presence_observer() {
        let findings = vec![
            file_finding(FindingKind::Panic, "panic", "src/lib.rs"),
            file_finding(FindingKind::GeneratedCode, "generated", "src/generated.rs"),
            file_finding(FindingKind::NonRustFile, "docs", "docs/guide.md"),
            file_finding(FindingKind::NonRustFile, "docs", "docs/readme.md"),
        ];
        let outcomes = vec![
            outcome(MatchStatus::Matched, Some(2)),
            outcome(MatchStatus::New, Some(1)),
        ];

        let rows = non_rust_file_rows(&findings, &outcomes);

        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].path, "docs/guide.md");
        assert_eq!(rows[0].family, "docs");
        assert_eq!(rows[0].status, "matched");
        assert_eq!(rows[1].path, "docs/readme.md");
        assert_eq!(rows[1].family, "docs");
        assert_eq!(rows[1].status, "unmatched");
        assert_eq!(rows[2].path, "src/generated.rs");
        assert_eq!(rows[2].family, "generated");
        assert_eq!(rows[2].status, "new");
    }

    fn file_finding(kind: FindingKind, family: &str, path: &str) -> Finding {
        Finding {
            kind,
            family: Some(family.to_string()),
            path: PathBuf::from(path),
            span: Some(Span { line: 1, column: 1 }),
            identity: StructuralIdentity::new("file", "tracked_file"),
            message: "tracked file".to_string(),
            ledger: None,
        }
    }

    fn outcome(status: MatchStatus, finding_index: Option<usize>) -> MatchOutcome {
        MatchOutcome {
            status,
            allow_id: None,
            candidate_ids: Vec::new(),
            finding_index,
            message: String::new(),
            score: 0,
        }
    }
}
