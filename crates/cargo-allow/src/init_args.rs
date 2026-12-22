use clap::Parser;
use std::path::PathBuf;

use crate::{ProfileArg, RootArgs};

#[derive(Debug, Clone, Parser)]
pub(crate) struct InitArgs {
    #[command(flatten)]
    pub(crate) root: RootArgs,
    /// Write strict-mode defaults.
    #[arg(long)]
    pub(crate) strict: bool,
    /// Optional governance profile to bootstrap instead of the source-exception policy.
    #[arg(long, value_enum)]
    pub(crate) profile: Option<ProfileArg>,
    /// Show files that would be created without writing them.
    #[arg(long)]
    pub(crate) dry_run: bool,
    /// Replace the policy and rotate its .toml.bak file. Save any earlier
    /// backup first. The spec-system profile requires a fresh backup path.
    #[arg(long)]
    pub(crate) force: bool,
    /// Policy or profile path. Choose a trackable file for the starter ledger.
    ///
    /// The source-exception policy records its own filename. Use a UTF-8 path
    /// inside the repository, such as policy/team.toml. Preview with --dry-run.
    #[arg(long, default_value = "policy/allow.toml")]
    pub(crate) config: PathBuf,
}
