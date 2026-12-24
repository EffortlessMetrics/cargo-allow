use clap::{Parser, ValueEnum};

#[cfg(test)]
use clap::CommandFactory;
use std::path::PathBuf;

use crate::{OutputFormat, ProfileArg, RootArgs, parse_kind_filter_arg};

#[derive(Debug, Clone, Parser)]
pub(crate) struct CheckArgs {
    /// Control the trusted-local persistent scan cache.
    #[arg(long, value_enum, default_value_t = PersistentCacheMode::On)]
    pub(crate) persistent_cache: PersistentCacheMode,
    #[command(flatten)]
    pub(crate) root: RootArgs,
    /// Policy config path. With --profile spec-system, profile config path.
    /// Can also be set via the CARGO_ALLOW_CONFIG environment variable (#3230).
    #[arg(long, env = "CARGO_ALLOW_CONFIG")]
    pub(crate) config: Option<PathBuf>,
    /// Opt-in profile to run instead of the default source-exception ledger.
    #[arg(long, value_enum)]
    pub(crate) profile: Option<ProfileArg>,
    /// Use a compatible legacy policy for the selected kind. Imports and
    /// validates legacy xtask/ripr policy formats (no-panic-allowlist,
    /// unsafe-allowlist, clippy-exceptions, non-rust-allowlist, executable,
    /// workflow, dependency-surface, process, network) alongside the canonical
    /// cargo-allow ledger. See `cargo-allow migrate --from <legacy-file>` to
    /// convert a legacy policy permanently.
    #[arg(long)]
    pub(crate) compat: bool,
    /// Limit the check to one kind, such as panic or non-rust.
    ///
    /// The default includes Rust test assertions and the presence of
    /// tracked files such as Cargo.toml and Markdown docs. A file finding
    /// records its path and family. It says nothing about content safety.
    /// Run without --kind to check the full selection before merging.
    #[arg(long, value_parser = parse_kind_filter_arg)]
    pub(crate) kind: Option<String>,
    /// Include untracked files in addition to git-tracked files.
    #[arg(long)]
    pub(crate) include_untracked: bool,
    /// Output format.
    #[arg(long, value_enum, default_value_t = OutputFormat::Human)]
    pub(crate) format: OutputFormat,
    /// Write report to a file instead of stdout.
    #[arg(long)]
    pub(crate) output: Option<PathBuf>,
    /// Write machine-readable receipt to a file.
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
    /// Choose which findings fail the check. Defaults to the policy mode.
    /// no-new   Fail on new, ambiguous, invalid_selector,
    ///          missing_required_field and evidence_missing.
    ///          By default, expired is annotation-only for exact,
    ///          structural and occurrence-bounded matches. Expired
    ///          broad matches count as new. Set
    ///          requirements.calendar_expiry_blocks_no_new = true
    ///          to also block expired matches.
    /// audit    Report match statuses by default. On blocking lanes,
    ///          stale_entries_fail and calendar_expiry_blocks_no_new
    ///          can still fail the check.
    ///          Advisory escalation is driven by --deny.
    /// strict   Fail on every non-match except location_drift.
    ///          This includes stale/review_due/baseline_debt/expired.
    /// release  Currently equivalent to strict.
    /// Use cargo-allow audit for an advisory inventory without a gate.
    #[arg(long, verbatim_doc_comment, value_parser = allow_match::ACCEPTED_MODE_STRINGS, env = "CARGO_ALLOW_MODE")]
    pub(crate) mode: Option<String>,
    /// Fail on a nonzero advisory count such as occurrence_headroom. Repeat for multiple fields.
    #[arg(long = "deny", value_name = "STATUS", long_help = format!(
        "Fail on a nonzero receipt advisory count. Repeat --deny for multiple fields.\n\n\
         Use a field present in this run's advisory object, such as review_due or stale. \
         Some fields appear only when nonzero. An absent field is a usage error.\n\n\
         Possible fields include {}.",
        allow_report::ADVISORY_DENY_FIELD_NAMES.join(", ")
    ))]
    pub(crate) deny: Vec<String>,
    /// Use --phase precommit --staged together to check the Git index.
    #[arg(long, value_enum)]
    pub(crate) phase: Option<CheckPhase>,
    /// Evaluate the exact Git index candidate. Requires --phase precommit.
    #[arg(long)]
    pub(crate) staged: bool,
    /// Inspect the Git index identity without evaluating it. Omit --phase.
    #[arg(long)]
    pub(crate) staged_identity_only: bool,
    /// Require this identity for --phase precommit --staged. Obtain it with
    /// check --staged-identity-only --format json after reviewing the index.
    #[arg(long)]
    pub(crate) expect_staged_identity: Option<String>,
    /// Tool selection mode for self-hosted staged evaluation.
    #[arg(long, value_enum)]
    pub(crate) tool_mode: Option<crate::precommit_tool::ToolSelectionMode>,
    /// Expected digest for the selected prebuilt cargo-allow executable.
    #[arg(long)]
    pub(crate) tool_digest: Option<String>,
    /// Authorize source-preview evidence for an explicit tool-under-test.
    #[arg(long)]
    pub(crate) preview_authorized: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub(crate) enum PersistentCacheMode {
    #[default]
    On,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum CheckPhase {
    Precommit,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_mode_value_parser_matches_the_shared_mode_list() -> Result<(), String> {
        // The clap value parser, the parse error text, and
        // `workspace.default_mode` validation must agree. Before this test the
        // CLI list was a third hardcoded copy, so adding a mode to one list
        // stayed green.
        let command = CheckArgs::command();
        let mode_arg = command
            .get_arguments()
            .find(|arg| arg.get_id() == "mode")
            .ok_or("check has a --mode argument")?;
        let possible: Vec<String> = mode_arg
            .get_possible_values()
            .into_iter()
            .map(|value| value.get_name().to_string())
            .collect();
        let shared: Vec<String> = allow_match::ACCEPTED_MODE_STRINGS
            .iter()
            .map(|mode| (*mode).to_string())
            .collect();
        if possible != shared {
            return Err(format!(
                "the CLI value parser {possible:?} drifted from ACCEPTED_MODE_STRINGS {shared:?}"
            ));
        }
        for mode in allow_match::ACCEPTED_MODE_STRINGS {
            if mode.parse::<allow_core::WorkspaceMode>().is_err() {
                return Err(format!(
                    "workspace.default_mode must accept the advertised mode `{mode}`"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn check_args_emit_requires_artifact_dir() {
        // #4548: a lone --emit used to be a silently dropped no-op; the
        // pairing must be refused at argument parsing instead.
        let missing = CheckArgs::try_parse_from(["check", "--mode", "no-new", "--emit", "json"]);
        assert!(
            missing.is_err(),
            "--emit without --artifact-dir must not parse"
        );
        let paired = CheckArgs::try_parse_from([
            "check",
            "--mode",
            "no-new",
            "--artifact-dir",
            "artifacts",
            "--emit",
            "json",
        ])
        .unwrap_or_else(|err| std::panic::panic_any(format!("paired flags must parse: {err}")));
        assert_eq!(paired.emit.as_deref(), Some("json"));
    }

    #[test]
    fn check_args_artifact_dir_requires_emit() {
        // #4564: a lone --artifact-dir used to be a silently dropped no-op,
        // the exact inverse of the lone --emit rejection; the pairing must
        // be refused at argument parsing instead.
        let missing =
            CheckArgs::try_parse_from(["check", "--mode", "no-new", "--artifact-dir", "artifacts"]);
        assert!(
            missing.is_err(),
            "--artifact-dir without --emit must not parse"
        );
        let paired = CheckArgs::try_parse_from([
            "check",
            "--mode",
            "no-new",
            "--artifact-dir",
            "artifacts",
            "--emit",
            "json",
        ])
        .unwrap_or_else(|err| std::panic::panic_any(format!("paired flags must parse: {err}")));
        assert!(paired.artifact_dir.is_some());
    }
}
