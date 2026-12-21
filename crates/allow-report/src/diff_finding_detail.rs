use std::collections::BTreeMap;
use std::path::{Component, Path};

use allow_core::{
    Finding, FindingKind, PresenceMovement, StructuralIdentity, finding_identity_key,
    normalize_path,
};

use crate::DiffFindingChange;

pub(crate) fn structural_identity_summary(identity: &StructuralIdentity) -> String {
    let mut fields = Vec::new();
    push_required(&mut fields, "ast_kind", &identity.ast_kind);
    push_optional(&mut fields, "module", identity.module.as_deref());
    push_optional(&mut fields, "container", identity.container.as_deref());
    push_optional(&mut fields, "callee", identity.callee.as_deref());
    push_optional(&mut fields, "macro_name", identity.macro_name.as_deref());
    push_optional(&mut fields, "lint", identity.lint.as_deref());
    push_optional(&mut fields, "symbol", identity.symbol.as_deref());
    push_optional(
        &mut fields,
        "receiver_fingerprint",
        identity.receiver_fingerprint.as_deref(),
    );
    push_optional(
        &mut fields,
        "target_fingerprint",
        identity.target_fingerprint.as_deref(),
    );
    push_optional(
        &mut fields,
        "normalized_snippet_hash",
        identity.normalized_snippet_hash.as_deref(),
    );
    fields.join(",")
}

fn push_required(fields: &mut Vec<String>, name: &str, value: &str) {
    let trimmed = value.trim();
    if !trimmed.is_empty() {
        fields.push(format!("{name}={trimmed}"));
    }
}

fn push_optional(fields: &mut Vec<String>, name: &str, value: Option<&str>) {
    if let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) {
        fields.push(format!("{name}={value}"));
    }
}

/// Where an operator can inspect a finding from a diff. The comparison
/// describes movement. Only a scan of the selected tree can confirm status.
/// Supply all head findings, including unchanged occurrences, so a line
/// shared by several calls cannot yield an ambiguous command.
#[derive(Debug, Clone, Copy)]
pub enum DiffInspectionScope<'a> {
    /// The caller did not supply the comparison context. The caller must
    /// supply original, unambiguous paths in the change rows.
    Unspecified,
    /// Inspect the same working tree, selected policy and inventory.
    /// Supply an absolute root to allow replay from another directory.
    WorkingTree {
        root: &'a Path,
        config: &'a Path,
        include_untracked: bool,
        findings: &'a [Finding],
    },
    /// Inspect a clean checkout of the compared commit. A policy that
    /// exists only at the base cannot be used to explain the head.
    Revision {
        config: Option<&'a Path>,
        findings: &'a [Finding],
    },
}

impl<'a> DiffInspectionScope<'a> {
    fn findings(self) -> Option<&'a [Finding]> {
        match self {
            Self::Unspecified => None,
            Self::WorkingTree { findings, .. } | Self::Revision { findings, .. } => Some(findings),
        }
    }

    /// The comparison key folds Unicode spellings and path separators.
    /// Use the actual observation for argv and require a unique target for
    /// `why`, which selects by kind, path and line without a column.
    fn source_path<'b>(
        self,
        change: &DiffFindingChange<'b>,
        kind: FindingKind,
        candidates: &[&'b Finding],
    ) -> Option<&'b str> {
        if matches!(self, Self::Unspecified) {
            return Some(change.path);
        }
        // Candidates already share a normalized path and line. A broad policy
        // can make why reselect across the whole tree, where two distinct
        // native filenames can tie even if the column or identity differs.
        let mut on_line = candidates
            .iter()
            .copied()
            .filter(|finding| finding.kind == kind);
        let target = on_line.next()?;
        if on_line.next().is_some()
            || target.span.as_ref().map(|s| s.column) != change.column
            || finding_identity_key(target) != change.key
        {
            return None;
        }
        target.path.to_str()
    }

    fn why_command(
        self,
        change: &DiffFindingChange<'_>,
        candidates: &[&Finding],
    ) -> Option<String> {
        // Preserve native path arguments. Normalizing for matching can
        // erase a root of "." or select a different file.
        fn argument(path: &Path) -> Option<&str> {
            path.to_str().filter(|s| !s.is_empty())
        }

        let line = change.line.filter(|line| *line > 0)?;
        let kind = change.kind.parse::<FindingKind>().ok()?;
        let invalid = |part: &str| matches!(part, "" | "." | "..");
        let path = self.source_path(change, kind, candidates)?;
        if path.contains(char::REPLACEMENT_CHARACTER)
            || path.split(std::path::is_separator).any(invalid)
            || !matches!(
                Path::new(path).components().next(),
                Some(Component::Normal(_))
            )
        {
            return None;
        }
        let mut args = vec!["why".to_string(), "--kind".to_string(), kind.to_string()];
        crate::push_option_value(&mut args, "--path", path);
        args.extend(["--line".to_string(), line.to_string()]);
        match self {
            Self::Unspecified => {}
            Self::WorkingTree {
                root,
                config,
                include_untracked,
                ..
            } => {
                crate::push_option_value(&mut args, "--root", argument(root)?);
                crate::push_option_value(&mut args, "--config", argument(config)?);
                if include_untracked {
                    args.push("--include-untracked".to_string());
                }
            }
            Self::Revision { config, .. } => {
                crate::push_option_value(&mut args, "--config", argument(config?)?);
            }
        }
        crate::try_render_argv_for_display("cargo-allow", &args).ok()
    }
}

pub(crate) const EVIDENCE_QUEUE_SCOPE: &str =
    "Run these examples from the compared checkout root with the same policy and inventory.";

pub(crate) fn append_finding_inspection(
    out: &mut String,
    changes: &[DiffFindingChange<'_>],
    scope: DiffInspectionScope<'_>,
    limit: usize,
    markdown: bool,
) {
    let label = PresenceMovement::Introduced.finding_change_label();
    let mut introduced = changes
        .iter()
        .filter(|row| row.change == label)
        .take(limit)
        .peekable();
    if introduced.peek().is_none() {
        return;
    }
    if markdown {
        out.push_str("### Inspect introduced findings\n\n");
    } else {
        out.push_str("  Inspect introduced findings:\n");
    }
    let indent = if markdown { "" } else { "    " };
    let guidance = match scope {
        DiffInspectionScope::Unspecified => {
            "Run from the compared checkout root with the same policy and inventory."
        }
        DiffInspectionScope::WorkingTree { .. } => "Use the working tree from this comparison.",
        DiffInspectionScope::Revision {
            config: Some(_), ..
        } => "Run from the root of a clean checkout of the compared head.",
        DiffInspectionScope::Revision { config: None, .. } => {
            out.push_str(indent);
            out.push_str(
                "The compared head has no selected policy. Review the policy change first.\n\n",
            );
            return;
        }
    };
    let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
    out.push_str(&format!("{indent}{guidance} ({shell})\n"));
    out.push_str(indent);
    out.push_str(
        "The policy may already cover these findings. Check the location and status first.\n\n",
    );
    // Index only visible locations. Many files can have findings at the
    // same line and column, but only a few need a full identity comparison.
    let mut locations = BTreeMap::<u32, BTreeMap<&str, Vec<&Finding>>>::new();
    if let Some(head) = scope.findings() {
        for change in introduced.clone() {
            if let Some(line) = change.line {
                locations
                    .entry(line)
                    .or_default()
                    .entry(change.path)
                    .or_default();
            }
        }
        for finding in head {
            if let Some(span) = &finding.span
                && let Some(paths) = locations.get_mut(&span.line)
                && let Some(rows) = paths.get_mut(normalize_path(&finding.path).as_str())
            {
                rows.push(finding);
            }
        }
    }
    let mut printed = false;
    let mut omitted = false;
    for change in introduced {
        let candidates = change
            .line
            .and_then(|line| locations.get(&line))
            .and_then(|paths| paths.get(change.path))
            .map(Vec::as_slice)
            .unwrap_or_default();
        if let Some(command) = scope.why_command(change, candidates) {
            printed = true;
            out.push_str(&format!("    {command}\n"));
        } else {
            omitted = true;
        }
    }
    if omitted {
        if printed {
            out.push('\n');
        }
        out.push_str(&format!(
            "{indent}For rows without a command, check the paths and lines in the audit JSON.\n"
        ));
    }
    if markdown {
        out.push('\n');
    }
}
