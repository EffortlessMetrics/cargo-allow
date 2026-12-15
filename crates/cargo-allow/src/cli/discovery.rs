//! How the installed CLI presents its public commands. The parser owns the
//! grammar and visibility. Tests join these groups to the parser, the command
//! maturity table and the frozen published registry without shipping repo files.

use clap::Command;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum Maturity {
    Stabilizing,
    Experimental,
}

impl Maturity {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Stabilizing => "Stabilizing",
            Self::Experimental => "Experimental",
        }
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct CommandGroup {
    pub(crate) purpose: &'static str,
    pub(crate) commands: &'static [&'static str],
    pub(crate) maturity: Maturity,
}

use Maturity::{Experimental, Stabilizing};

pub(crate) const GROUPS: &[CommandGroup] = &[
    CommandGroup {
        purpose: "Start here",
        commands: &["adopt"],
        maturity: Experimental,
    },
    CommandGroup {
        purpose: "Check setup",
        commands: &["doctor", "audit"],
        maturity: Stabilizing,
    },
    CommandGroup {
        purpose: "Check changes",
        commands: &["check", "diff"],
        maturity: Stabilizing,
    },
    CommandGroup {
        purpose: "Investigate",
        commands: &["list", "explain", "why", "worklist"],
        maturity: Stabilizing,
    },
    CommandGroup {
        purpose: "Preview by default",
        commands: &["propose", "add", "refresh", "prune"],
        maturity: Stabilizing,
    },
    CommandGroup {
        purpose: "Write by default",
        commands: &["init", "migrate"],
        maturity: Stabilizing,
    },
    CommandGroup {
        purpose: "Advanced reports",
        commands: &["capabilities", "cadence", "vocabulary", "tool"],
        maturity: Experimental,
    },
    CommandGroup {
        purpose: "Integrations",
        commands: &["hooks", "changie"],
        maturity: Experimental,
    },
    CommandGroup {
        purpose: "CLI tools",
        commands: &["reference", "completions"],
        maturity: Experimental,
    },
];

pub(super) fn root_help_template() -> String {
    let mut help = String::from(
        "{about}\n\
         Scans source syntax without building or running your project.\n\n\
         {usage-heading} {usage}\n\n\
         Get one next step with `cargo-allow adopt` (read-only access to policy).\n\
         Scans may cache results under target/cargo-allow/.\n\n",
    );
    for group in GROUPS {
        let note = match group.maturity {
            Experimental => " (experimental)",
            Stabilizing => "",
        };
        help.push_str(&format!(
            "  {:<19} {}{note}\n",
            group.purpose,
            group.commands.join("  ")
        ));
    }
    help.push_str(
        "\nTry `init --dry-run`. Save a draft with `migrate --from <old> --output <new>`.\n\
         Review before `--write` or `--update`. Recheck with `check --mode no-new`.\n\
         `hooks apply` and `hooks remove` change local Git hooks with `--accept`.\n\n\
         See `cargo-allow <COMMAND> --help` or browse `cargo-allow reference`.\n\n\
         Options:\n{options}",
    );
    help
}

/// Annotate Clap's own descriptions so subcommand help, the generated
/// reference and shells that display descriptions all carry the same warning.
pub(super) fn describe_command(command: Command) -> Command {
    if GROUPS
        .iter()
        .any(|group| group.maturity == Experimental && group.commands.contains(&command.get_name()))
        && let Some(about) = command.get_about()
    {
        let text = format!("{about} (experimental)");
        return command.about(text);
    }
    command
}

/// Both generators must filter before walking the tree, including nested
/// commands. Keep the parser's order within each subgroup of a command.
pub(crate) fn visible_subcommands(command: &Command) -> impl Iterator<Item = &Command> {
    let mut commands: Vec<_> = command
        .get_subcommands()
        .filter(|child| !child.is_hide_set())
        .collect();
    if command.get_name() == "cargo-allow" {
        commands.sort_by_key(|child| {
            GROUPS
                .iter()
                .flat_map(|group| group.commands)
                .position(|name| *name == child.get_name())
                .unwrap_or(usize::MAX)
        });
    }
    commands.into_iter()
}

#[cfg(test)]
#[path = "discovery_tests.rs"]
mod tests;
