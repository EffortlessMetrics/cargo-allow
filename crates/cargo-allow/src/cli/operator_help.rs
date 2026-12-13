//! One installed projection of the source-candidate command maturity table.
//! Clap remains the grammar. Tests compare both inventories with the docs.
//! Hidden engineering commands keep their explicit help and dispatch.

use serde::Serialize;

pub(crate) const BOUNDARY: &str =
    "Scans source syntax without building the project or proving runtime behavior.";

const READ: &str = "Reads the source tree without editing policy.";
const PREVIEW: &str = "Previews changes. Only --write edits the selected policy.";

struct Group {
    name: &'static str,
    maturity: &'static str,
    commands: &'static [(&'static str, &'static str)],
}

const GROUPS: &[Group] = &[
    Group {
        name: "Start",
        maturity: "Stabilizing",
        commands: &[("doctor", READ), ("audit", READ), ("adopt", READ)],
    },
    Group {
        name: "Operate",
        maturity: "Stabilizing",
        commands: &[
            ("check", READ),
            ("diff", READ),
            ("list", READ),
            ("explain", READ),
            ("why", READ),
            ("worklist", READ),
        ],
    },
    Group {
        name: "Change policy",
        maturity: "Stabilizing",
        commands: &[
            (
                "init",
                "Creates policy/allow.toml or profile files by default. Preview with --dry-run.",
            ),
            (
                "propose",
                "Previews baseline debt. --write writes the named policy file.",
            ),
            (
                "add",
                "Previews an entry. --write selects a file and --update edits the active ledger.",
            ),
            ("refresh", PREVIEW),
            ("prune", PREVIEW),
            (
                "migrate",
                "Writes policy/allow.toml by default. Use --out for a separate candidate.",
            ),
        ],
    },
    Group {
        name: "Advanced",
        maturity: "Experimental",
        commands: &[
            ("capabilities", READ),
            (
                "hooks",
                "Plan and status inspect hooks. Apply and remove change the managed Git hook.",
            ),
            (
                "reference",
                "Generates a reference on stdout or in the selected output file.",
            ),
            (
                "completions",
                "Generates a script on stdout or in the selected output file.",
            ),
            ("vocabulary", READ),
            ("tool", READ),
        ],
    },
    Group {
        name: "Experimental",
        maturity: "Experimental",
        commands: &[("cadence", READ), ("changie", READ)],
    },
];

#[derive(Debug, Serialize)]
pub(crate) struct OperatorInfo {
    pub(crate) group: &'static str,
    pub(crate) maturity: &'static str,
    pub(crate) write_posture: &'static str,
}

impl OperatorInfo {
    pub(crate) fn description(&self) -> String {
        format!("{} ({}). {}", self.group, self.maturity, self.write_posture)
    }
}

fn maturity(group: &Group, name: &str) -> &'static str {
    if name == "adopt" {
        "Experimental"
    } else {
        group.maturity
    }
}

pub(crate) fn info(name: &str) -> Option<OperatorInfo> {
    GROUPS.iter().find_map(|group| {
        let (_, write_posture) = group.commands.iter().find(|(cmd, _)| *cmd == name)?;
        Some(OperatorInfo {
            group: group.name,
            maturity: maturity(group, name),
            write_posture,
        })
    })
}

pub(super) fn root_help() -> String {
    let mut help = String::from(
        "Source-tree exception ledger and policy scanner for Rust repositories\n\
         Usage: cargo-allow [OPTIONS] [COMMAND]\n\n\
         Start with cargo-allow doctor, then cargo-allow audit. Both are read-only.\n\n",
    );
    for group in GROUPS {
        let commands = group
            .commands
            .iter()
            .map(|(name, _)| {
                if maturity(group, name) == group.maturity {
                    (*name).to_owned()
                } else {
                    format!("{name} ({})", maturity(group, name))
                }
            })
            .collect::<Vec<_>>()
            .join("  ");
        help.push_str(&format!("{:<15}{commands}\n", group.name));
    }
    help.push_str(
        "\nStart and Operate leave policy unchanged. Reports can write files.\n\
         init and migrate write by default. Others in Change policy preview first.\n\
         Advanced commands are experimental. Only hooks apply and remove edit hooks.\n",
    );
    help.push_str(BOUNDARY);
    help.push_str(
        "\n\nOptions: -h, --help    -V, --version    -q, --quiet    --color <COLOR>\n\
         \x20        --command-summary-output <PATH>  Save a supported command's JSON\n\n\
         Use cargo-allow <COMMAND> --help for options or cargo-allow reference\n\
         for the full command guide, support tiers and write behavior.\n",
    );
    help
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::CargoAllowCli;
    use clap::{CommandFactory, error::ErrorKind};
    use std::collections::BTreeSet;

    #[test]
    fn root_help_product_boundary() -> Result<(), String> {
        let mut cli = CargoAllowCli::command();
        let public = cli
            .get_subcommands()
            .filter(|sub| !sub.is_hide_set())
            .map(|sub| sub.get_name().to_owned())
            .collect::<BTreeSet<_>>();
        let mut grouped = BTreeSet::new();
        let help = cli.render_long_help().to_string();
        assert!(help.lines().count() <= 23, "{help}");
        assert!(help.lines().all(|line| line.len() <= 80), "{help}");
        for group in GROUPS {
            let line = help
                .lines()
                .find(|line| line.starts_with(&format!("{:<15}", group.name)))
                .ok_or_else(|| format!("missing group {}", group.name))?;
            for (name, _) in group.commands {
                assert!(grouped.insert((*name).to_owned()), "duplicate {name}");
                assert!(line.split_whitespace().any(|word| word == *name), "{line}");
            }
        }
        assert_eq!(public, grouped);
        for required in [
            "doctor",
            "audit",
            "read-only",
            "adopt (Experimental)",
            "init and migrate write by default",
            "hooks apply",
            "cargo-allow reference",
            BOUNDARY,
        ] {
            assert!(help.contains(required), "missing {required}");
        }
        for hidden in [
            "cargo-intent",
            "cargo-proof",
            "spec-system",
            "release-identity",
            "extraction-parity",
        ] {
            assert!(!help.contains(hidden), "{hidden}");
        }
        for sub in cli.get_subcommands().filter(|sub| sub.is_hide_set()) {
            let name = sub.get_name();
            assert!(!help.contains(name), "{name}");
            let error = CargoAllowCli::command()
                .try_get_matches_from(["cargo-allow", name, "--help"])
                .err()
                .ok_or_else(|| format!("{name} missing help"))?;
            assert_eq!(error.kind(), ErrorKind::DisplayHelp, "{name}");
            assert!(error.to_string().contains(name), "{name}");
        }
        Ok(())
    }

    #[test]
    fn packaged_help_teaches_the_same_first_run_and_write_boundary() {
        for guide in [
            include_str!("../../README.md"),
            include_str!("../main.rs"),
            include_str!("../../../../README.md"),
        ] {
            for expected in [
                "cargo-allow doctor",
                "cargo-allow audit",
                "cargo-allow reference",
                "`init` and `migrate` write by default",
            ] {
                assert!(guide.contains(expected), "missing {expected}");
            }
        }
    }
}
