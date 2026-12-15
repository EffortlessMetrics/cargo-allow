use clap::Parser;
use std::path::PathBuf;

use crate::{OutputFormat, RootArgs, parse_kind_filter_arg};

#[derive(Debug, Clone, Parser)]
pub(crate) struct DiffArgs {
    #[command(flatten)]
    pub(crate) root: RootArgs,
    /// Policy config path.
    #[arg(long)]
    pub(crate) config: Option<PathBuf>,
    /// Filter source findings and allow-entry policy changes by kind.
    #[arg(long, value_parser = parse_kind_filter_arg)]
    pub(super) kind: Option<String>,
    /// Include untracked files in addition to git-tracked files.
    #[arg(long)]
    pub(super) include_untracked: bool,
    /// Output format.
    #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
    pub(super) format: OutputFormat,
    /// Write report to a file instead of stdout.
    #[arg(long)]
    pub(crate) output: Option<PathBuf>,
    /// Write a machine-readable diff receipt to a file.
    #[arg(long)]
    pub(crate) receipt: Option<PathBuf>,
    /// Emit multi-format artifacts into this directory.
    /// Requires --emit; a lone --artifact-dir emits nothing (#4564).
    #[arg(long, value_name = "DIR", requires = "emit")]
    pub(crate) artifact_dir: Option<PathBuf>,
    /// Comma-separated renderer formats to emit (markdown,json,sarif,html,receipt; md aliases markdown).
    /// Requires --artifact-dir; the pairing is refused at argument parsing (#4548).
    #[arg(long, value_name = "FORMATS", requires = "artifact_dir")]
    pub(crate) emit: Option<String>,
    /// Base Git revision; resolves to an exact commit before comparison.
    /// When omitted, auto-detects the merge-base of HEAD and its upstream
    /// (@{u}). If no upstream is configured, the command fails with an
    /// actionable error.
    #[arg(
        long,
        value_parser = parse_revision_arg,
        allow_hyphen_values = true
    )]
    pub(super) base: Option<String>,
    /// Compare the selected commit's sources, policy and revision notes.
    /// Without --head, compare the working tree and local notes. The list
    /// of changed Git paths still uses committed HEAD.
    #[arg(
        long,
        value_parser = parse_revision_arg,
        allow_hyphen_values = true
    )]
    pub(super) head: Option<String>,
    /// Require a revision note for weakening policy edits. When set, the diff
    /// fails if any policy change with posture_delta `worsened` or
    /// `review_required` lacks a matching note in --revisions-dir (#1475/#2075).
    #[arg(long)]
    pub(super) require_change_note: bool,
    /// Directory of revision-note TOML files. With --head, use a directory
    /// inside that commit, without parent components. Otherwise read local
    /// files. Match each allow ID and change kind to its exact fingerprints.
    #[arg(long, default_value = ".allow/revisions")]
    pub(super) revisions_dir: PathBuf,
    /// Write a bounded starter revision-note template for missing weakening notes.
    /// The template is evidence, not approval, and is never written outside the repository root.
    #[arg(long)]
    pub(super) write_change_note_template: Option<PathBuf>,
}

fn parse_revision_arg(value: &str) -> Result<String, String> {
    if value.is_empty() {
        return Err("revision must not be empty".to_string());
    }
    if value.trim() != value {
        return Err("revision must not have leading or trailing whitespace".to_string());
    }
    if value.starts_with('-') {
        return Err("revision must not start with `-`".to_string());
    }
    if value.chars().any(char::is_control) {
        return Err("revision must not contain control characters".to_string());
    }
    Ok(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_help_describes_base_and_head_as_posture_revisions() -> Result<(), String> {
        use clap::CommandFactory;
        let mut cli = crate::cli::CargoAllowCli::command();
        let diff = cli.find_subcommand_mut("diff").ok_or("missing diff")?;
        for help in [diff.render_help(), diff.render_long_help()] {
            let text = help.to_string();
            for phrase in [
                "Base Git revision; resolves to an exact commit before comparison",
                "Without --head, compare the working tree and local notes",
                "changed Git paths still uses committed HEAD",
            ] {
                if !text.contains(phrase) {
                    return Err(format!("diff help lost {phrase:?}: {text}"));
                }
            }
        }
        Ok(())
    }

    #[test]
    fn diff_args_accept_common_revision_forms() {
        for revision in [
            "HEAD",
            "HEAD~1",
            "origin/main",
            "refs/tags/v0.1.10",
            "0123456789abcdef0123456789abcdef01234567",
        ] {
            let args =
                DiffArgs::try_parse_from(["diff", "--base", revision]).unwrap_or_else(|err| {
                    std::panic::panic_any(format!("revision `{revision}` should parse: {err}"))
                });
            assert_eq!(args.base.as_deref(), Some(revision));
        }
    }

    #[test]
    fn diff_args_reject_option_like_and_malformed_revisions() {
        for revision in ["--output=owned", "-O", "", " HEAD", "HEAD ", "HEAD\nmain"] {
            let result = DiffArgs::try_parse_from(["diff", &format!("--base={revision}")]);
            assert!(result.is_err(), "revision `{revision}` should be rejected");
        }
    }

    #[test]
    fn diff_args_accept_change_note_template_path() {
        let args = DiffArgs::try_parse_from([
            "diff",
            "--base",
            "HEAD~1",
            "--write-change-note-template",
            ".allow/revisions/next.toml",
        ])
        .unwrap_or_else(|err| std::panic::panic_any(format!("template path should parse: {err}")));
        assert_eq!(
            args.write_change_note_template,
            Some(PathBuf::from(".allow/revisions/next.toml"))
        );
    }

    #[test]
    fn diff_args_accept_receipt_path() {
        let args = DiffArgs::try_parse_from([
            "diff",
            "--base",
            "HEAD~1",
            "--receipt",
            "target/cargo-allow/diff.receipt.json",
        ])
        .unwrap_or_else(|err| std::panic::panic_any(format!("receipt path should parse: {err}")));

        assert_eq!(
            args.receipt,
            Some(PathBuf::from("target/cargo-allow/diff.receipt.json"))
        );
    }

    #[test]
    fn diff_args_emit_requires_artifact_dir() {
        // #4548: a lone --emit used to be a silently dropped no-op; the
        // pairing must be refused at argument parsing instead.
        let missing = DiffArgs::try_parse_from(["diff", "--base", "HEAD", "--emit", "json"]);
        assert!(
            missing.is_err(),
            "--emit without --artifact-dir must not parse"
        );
        let paired = DiffArgs::try_parse_from([
            "diff",
            "--base",
            "HEAD",
            "--artifact-dir",
            "artifacts",
            "--emit",
            "json",
        ])
        .unwrap_or_else(|err| std::panic::panic_any(format!("paired flags must parse: {err}")));
        assert_eq!(paired.emit.as_deref(), Some("json"));
    }

    #[test]
    fn diff_args_artifact_dir_requires_emit() {
        // #4564: a lone --artifact-dir used to be a silently dropped no-op,
        // the exact inverse of the lone --emit rejection; the pairing must
        // be refused at argument parsing instead.
        let missing =
            DiffArgs::try_parse_from(["diff", "--base", "HEAD", "--artifact-dir", "artifacts"]);
        assert!(
            missing.is_err(),
            "--artifact-dir without --emit must not parse"
        );
        let paired = DiffArgs::try_parse_from([
            "diff",
            "--base",
            "HEAD",
            "--artifact-dir",
            "artifacts",
            "--emit",
            "json",
        ])
        .unwrap_or_else(|err| std::panic::panic_any(format!("paired flags must parse: {err}")));
        assert!(paired.artifact_dir.is_some());
    }
}
