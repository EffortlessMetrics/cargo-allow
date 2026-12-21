use std::path::Path;

use allow_core::{FindingKind, PresenceMovement, StructuralIdentity};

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
#[derive(Debug, Clone, Copy)]
pub enum DiffInspectionScope<'a> {
    /// The caller did not supply the comparison context.
    Unspecified,
    /// Inspect the same working tree, selected policy and inventory.
    /// Supply an absolute root to allow replay from another directory.
    WorkingTree {
        root: &'a Path,
        config: &'a Path,
        include_untracked: bool,
    },
    /// Inspect a clean checkout of the compared commit. A policy that
    /// exists only at the base cannot be used to explain the head.
    Revision { config: Option<&'a Path> },
}

impl DiffInspectionScope<'_> {
    fn why_command(self, change: &DiffFindingChange<'_>) -> Option<String> {
        // Preserve native path arguments. Normalizing for matching can
        // erase a root of "." or select a different file.
        fn argument(path: &Path) -> Option<&str> {
            path.to_str().filter(|s| !s.is_empty())
        }

        let line = change.line.filter(|line| *line > 0)?;
        let kind = change.kind.parse::<FindingKind>().ok()?;
        let invalid = |part: &str| matches!(part, "" | "." | "..");
        let path = change.path;
        if path.contains(char::REPLACEMENT_CHARACTER) || path.split('/').any(invalid) {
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
            } => {
                crate::push_option_value(&mut args, "--root", argument(root)?);
                crate::push_option_value(&mut args, "--config", argument(config)?);
                if include_untracked {
                    args.push("--include-untracked".to_string());
                }
            }
            Self::Revision { config } => {
                crate::push_option_value(&mut args, "--config", argument(config?)?);
            }
        }
        crate::try_render_argv_for_display("cargo-allow", &args).ok()
    }
}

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
    let guidance = match scope {
        DiffInspectionScope::Unspecified => {
            "Run from the compared checkout root with the same policy and inventory."
        }
        DiffInspectionScope::WorkingTree { .. } => "Use the working tree from this comparison.",
        DiffInspectionScope::Revision { config: Some(_) } => {
            "Run from the root of a clean checkout of the compared head."
        }
        DiffInspectionScope::Revision { config: None } => {
            out.push_str(
                "The compared head has no selected policy. Review the policy change first.\n\n",
            );
            return;
        }
    };
    let shell = if cfg!(windows) { "cmd.exe" } else { "sh" };
    let indent = if markdown { "" } else { "    " };
    out.push_str(&format!("{indent}{guidance} ({shell})\n"));
    out.push_str(indent);
    out.push_str(
        "The policy may already cover these findings. Check the location and status first.\n\n",
    );
    let mut omitted = false;
    for change in introduced {
        if let Some(command) = scope.why_command(change) {
            out.push_str(&format!("    {command}\n"));
        } else {
            omitted = true;
        }
    }
    if omitted {
        out.push_str(&format!(
            "\n{indent}For rows without a command, check the paths and lines in the audit JSON.\n"
        ));
    }
    if markdown {
        out.push('\n');
    }
}
