use clap::Parser;
use std::path::PathBuf;

use crate::{HumanJsonFormat, RootArgs};

#[derive(Debug, Clone, Parser)]
pub(crate) struct MigrateArgs {
    #[command(flatten)]
    pub(crate) root: RootArgs,
    /// Legacy, bespoke xtask/ripr (`dialect = "xtask-ripr"`), or canonical policy file to migrate.
    #[arg(long)]
    pub(crate) from: Option<PathBuf>,
    /// Directory containing compatible legacy policy files. With --root,
    /// relative directories start there. Otherwise a directory named policy
    /// selects its own parent as the migrated tree.
    #[arg(long)]
    pub(crate) repo_policy: Option<PathBuf>,
    /// Output canonical policy path. Relative paths resolve against the
    /// working directory; when omitted, the migrated tree's own
    /// `policy/allow.toml` is written. Use --root to select the destination
    /// tree explicitly when importing from a different repository.
    #[arg(long = "output", visible_alias = "out")]
    pub(crate) out: Option<PathBuf>,
    /// Replace the entire output after preserving it as a new .toml.bak file.
    #[arg(long)]
    pub(crate) force: bool,
    /// Append the validated entries to a compatible canonical policy.
    /// Existing entries and comments are preserved. Conflicting IDs or
    /// policy settings require reviewing a separate candidate first.
    /// Mutually exclusive with --force.
    #[arg(long)]
    pub(crate) update: bool,
    /// Summary output format. JSON requires --summary-output so it cannot be
    /// mixed with policy or warning text on stderr. Policy output remains TOML.
    #[arg(long, value_enum, default_value_t = HumanJsonFormat::Human)]
    pub(super) summary_format: HumanJsonFormat,
    /// Write migration summary to a file. Required with --summary-format json.
    #[arg(long)]
    pub(crate) summary_output: Option<PathBuf>,
}
