use crate::cli::discovery::{GROUPS, Maturity};
use crate::cli::{CargoAllowCli, CargoAllowCommand, normalized_args};
use clap::{Command, CommandFactory, Parser, Subcommand, error::ErrorKind};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn root_help_product_boundary() -> TestResult {
    let mut cli = CargoAllowCli::command();
    let hidden: Vec<_> = cli
        .get_subcommands()
        .filter(|c| c.is_hide_set())
        .map(|c| c.get_name().to_owned())
        .collect();
    for help in [
        cli.render_help().to_string(),
        cli.render_long_help().to_string(),
    ] {
        let (intro, _) = help.split_once("Options:").ok_or("missing root options")?;
        if intro.lines().count() > 24 || intro.lines().any(|line| line.chars().count() > 80) {
            return Err(format!("command guide overflows the first screen:\n{intro}").into());
        }
        for text in [
            "without building or running your project",
            "cargo-allow adopt",
            "read-only access to policy",
            "cache results",
            "init --dry-run",
            "migrate --from <old> --output <new>",
            "--write",
            "--update",
            "check --mode no-new",
            "hooks apply",
            "hooks remove",
            "--accept",
            "cargo-allow <COMMAND> --help",
            "cargo-allow reference",
        ] {
            if !intro.contains(text) {
                return Err(format!("missing `{text}` on the first screen:\n{intro}").into());
            }
        }
        let mut remaining = intro;
        for group in GROUPS {
            let (_, rest) = remaining
                .split_once(group.purpose)
                .ok_or_else(|| format!("missing or misplaced group {}", group.purpose))?;
            let (row, next) = rest.split_once('\n').ok_or("incomplete command row")?;
            if !row.contains(&group.commands.join("  "))
                || row.contains("(experimental)") != (group.maturity == Maturity::Experimental)
            {
                return Err(format!("incorrect command group {group:?} in {intro}").into());
            }
            remaining = next;
        }
        for name in hidden.iter().map(String::as_str).chain([
            "spec-system",
            "cargo-intent",
            "cargo-proof",
            "extraction-parity",
        ]) {
            if help.contains(name) {
                return Err(format!("root help advertises {name}").into());
            }
        }
    }
    Ok(())
}

#[test]
fn every_public_command_is_grouped_once_and_remains_reachable() -> TestResult {
    let cli = CargoAllowCli::command();
    let mut grouped = BTreeSet::new();
    for group in GROUPS {
        for name in group.commands {
            if !grouped.insert(*name) {
                return Err(format!("duplicate command {name}").into());
            }
        }
    }
    let public = cli
        .get_subcommands()
        .filter(|c| !c.is_hide_set())
        .map(Command::get_name)
        .collect::<BTreeSet<_>>();
    if grouped != public {
        return Err(format!(
            "command groups disagree with Clap: {:?}",
            grouped.symmetric_difference(&public)
        )
        .into());
    }
    // Development tools still have an explicit invocation. Exercise the real
    // parser with both command forms, independently of the discovery list.
    for name in cli.get_subcommands().map(Command::get_name) {
        for args in [
            vec!["cargo-allow", name, "--help"],
            vec!["cargo-allow", "allow", name, "--help"],
        ] {
            let error = CargoAllowCli::try_parse_from(normalized_args(args))
                .err()
                .ok_or_else(|| format!("help for {name} unexpectedly dispatched"))?;
            if error.kind() != ErrorKind::DisplayHelp {
                return Err(error.into());
            }
        }
    }
    Ok(())
}

#[test]
fn introductory_ledger_examples_select_one_entry() -> TestResult {
    let readme = include_str!("../../../../README.md");
    let guide = include_str!("../../../../docs/getting-started.md");
    for (page, command, field, expected) in [
        (readme, "explain", "id", "allow-0042"),
        (guide, "explain", "id", "allow-0001"),
        (readme, "refresh", "allow_id", "allow-0042"),
    ] {
        let prefix = format!("cargo-allow {command} ");
        let example = page
            .lines()
            .find(|line| line.starts_with(&prefix))
            .ok_or_else(|| format!("missing example for {command}"))?;
        // These single-line examples use plain arguments and optional trailing comments.
        let words = example.split_ascii_whitespace();
        let argv = words.take_while(|word| *word != "#");
        let matches = CargoAllowCli::command().try_get_matches_from(argv)?;
        let args = matches
            .subcommand_matches(command)
            .ok_or_else(|| format!("expected {command} in {example}"))?;
        if args.get_one::<String>(field).map(String::as_str) != Some(expected) {
            return Err(format!("expected {expected} in {example}").into());
        }
        if command == "refresh" && (!args.get_flag("dry_run") || args.get_flag("write")) {
            return Err(format!("expected a preview in {example}").into());
        }
    }
    Ok(())
}

#[test]
fn command_maturity_and_primary_guides_match_the_parser() -> TestResult {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
    let support = std::fs::read_to_string(docs.join("status/SUPPORT_TIERS.md"))?;
    let table = support
        .split_once("## Command maturity")
        .ok_or("missing maturity table")?
        .1
        .split("\n## ")
        .next()
        .ok_or("empty maturity section")?;
    let registry: toml::Table = toml::from_str(include_str!(
        "../../../../docs/dogfood/fixtures/getting-started/published-command-registry.toml"
    ))?;
    let mut published = registry
        .get("subcommands")
        .and_then(toml::Value::as_array)
        .ok_or("missing published subcommands")?
        .iter()
        .filter_map(toml::Value::as_str)
        .collect::<BTreeSet<_>>();
    let mut expected = GROUPS
        .iter()
        .flat_map(|group| {
            group
                .commands
                .iter()
                .map(|name| (*name, group.maturity.label()))
        })
        .collect::<BTreeMap<_, _>>();
    // Retain a guide for this explicitly callable development command only.
    expected.insert("extraction-parity", "Experimental");
    for line in table.lines().filter(|line| line.starts_with("| `")) {
        let fields: Vec<_> = line.trim_matches('|').split('|').map(str::trim).collect();
        let [name, stable, current, link] = fields.as_slice() else {
            return Err(format!("malformed support row: {line}").into());
        };
        let name = name.trim_matches('`');
        let channel = if published.remove(name) {
            "Stable"
        } else {
            "Not included"
        };
        if expected.remove(name) != Some(*current) || channel != *stable {
            return Err(format!("unknown, repeated or wrong maturity: {line}").into());
        }
        let path = link
            .split_once("](../")
            .and_then(|(_, path)| path.strip_suffix(')'))
            .ok_or_else(|| format!("missing guide in {line}"))?;
        let guide = std::fs::read_to_string(docs.join(path))?;
        let invocation = regex::Regex::new(&format!(
            r"(?:^|[\s`])(?:cargo-allow|cargo allow|cargo run -p cargo-allow --) {}(?:[\s`]|$)",
            regex::escape(name)
        ))?;
        if !invocation.is_match(&guide) {
            return Err(format!("{path} has no invocation of {name}").into());
        }
    }
    if !expected.is_empty() || !published.is_empty() {
        return Err(format!("missing command rows for {expected:?} or {published:?}").into());
    }
    Ok(())
}

#[test]
fn cargo_shim_only_consumes_a_command_prefix() -> TestResult {
    if CargoAllowCommand::has_subcommand("allow") {
        return Err("the plugin shim must not shadow a real command".into());
    }
    for args in [
        vec!["cargo-allow", "--command-summary-output", "allow", "check"],
        vec!["cargo-allow", "--", "allow", "check"],
        vec!["cargo-allow", "check", "--root", "allow"],
        vec!["cargo-allow", "allow", "--color", "never", "unknown"],
    ] {
        if normalized_args(args.clone()) != args {
            return Err(format!("misinterpreted an operand or unknown command: {args:?}").into());
        }
    }
    let cli = CargoAllowCli::command();
    for flag in cli
        .get_arguments()
        .filter(|arg| arg.get_action().takes_values())
    {
        let option = format!("--{}", flag.get_long().ok_or("missing root flag name")?);
        for value in ["allow", "check", "value"] {
            let expected = ["cargo-allow", &option, value, "audit"];
            for args in [
                ["cargo-allow", "allow", &option, value, "audit"],
                ["cargo-allow", &option, value, "allow", "audit"],
            ] {
                if normalized_args(args) != expected {
                    return Err(format!("lost {option} value in {args:?}").into());
                }
            }
        }
    }
    Ok(())
}
