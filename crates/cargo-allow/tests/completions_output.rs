use std::fs;
use std::process::Output;

#[path = "support/command_root.rs"]
mod command_root;
#[path = "support/isolated_command.rs"]
mod isolated_command;

const SHELLS: [&str; 5] = ["bash", "zsh", "fish", "powershell", "elvish"];

/// Single fallible boundary for the whole file: spawning the binary. Keeping
/// it in one place means one error path rather than one per call site.
fn run(args: &[&str]) -> Output {
    isolated_command::isolated(env!("CARGO_BIN_EXE_cargo-allow"))
        .args(args)
        .output()
        .unwrap_or_else(|err| std::panic::panic_any(format!("run cargo-allow {args:?}: {err}")))
}

fn stdout_of(result: &Output) -> String {
    String::from_utf8_lossy(&result.stdout).into_owned()
}

/// `completions <shell>` writes a usable script to stdout and nothing to
/// stderr, so `cargo-allow completions bash > file` produces a clean file.
#[test]
fn completions_write_a_clean_script_to_stdout() {
    for shell in SHELLS {
        let result = run(&["completions", shell]);
        let script = stdout_of(&result);

        assert!(result.status.success(), "{shell} should succeed");
        assert!(result.stderr.is_empty(), "{shell} should not emit stderr");
        assert!(script.contains("cargo-allow"), "{shell} should name binary");
        assert!(script.ends_with('\n'), "{shell} ends in newline");
    }
}

/// A failed upgrade must leave a working completion file intact. On
/// success, `emit_text` adds one extra newline only to the piped form.
#[test]
fn output_flag_writes_the_same_script_as_stdout() -> Result<(), Box<dyn std::error::Error>> {
    let root = command_root::create("shell completions")?;
    let path = root.join("cargo-allow");
    let output = path.to_str().ok_or("expected a displayable test path")?;
    for shell in SHELLS {
        let piped = generated(&["completions", shell])?;
        let stdout = generated(&["completions", shell, "--output", output])?;
        let installed = fs::read_to_string(&path)?;
        if !stdout.is_empty() || !installed.ends_with('\n') || piped != format!("{installed}\n") {
            return Err(format!("unexpected {shell} script or output on stdout").into());
        }
    }
    let previous = fs::read(&path)?;
    let rejected = run(&["completions", "--output", output, "unknown"]);
    if rejected.status.success() || fs::read(&path)? != previous {
        return Err("invalid shell must fail and preserve the installed script".into());
    }
    fs::remove_dir_all(root)?;
    Ok(())
}

/// An unknown shell must fail loudly rather than emit an empty script that a
/// user would then `source`.
#[test]
fn unknown_shell_fails_with_a_nonzero_status() {
    let result = run(&["completions", "nushell"]);

    assert!(!result.status.success(), "unknown shell should be rejected");
    assert!(result.stdout.is_empty(), "no partial script on rejection");
}

fn generated(args: &[&str]) -> Result<String, Box<dyn std::error::Error>> {
    let result = run(args);
    if !result.status.success() || !result.stderr.is_empty() {
        return Err(format!("unexpected output for {args:?}: {result:?}").into());
    }
    Ok(String::from_utf8(result.stdout)?)
}

#[test]
fn man_typo_points_to_the_generated_manual() -> Result<(), Box<dyn std::error::Error>> {
    for (args, hint) in [
        (["man"].as_slice(), "cargo-allow reference --format man"),
        (&["hooks", "man"], "plan"),
        (&["completion"], "completions"),
    ] {
        let output = run(args);
        let stderr = String::from_utf8(output.stderr)?;
        if output.status.code() != Some(2)
            || !output.stdout.is_empty()
            || !stderr.contains(hint)
            || stderr.contains("command-migration-evidence")
        {
            return Err(format!("unexpected diagnostic for {args:?}: {stderr}").into());
        }
    }
    if !generated(&["reference", "--format", "man"])?.starts_with(".TH CARGO-ALLOW 1 ") {
        return Err("expected a cargo-allow manpage".into());
    }
    Ok(())
}

/// A script can contain every command and still dispatch to an empty option
/// table. Exercise the registered function with the words Bash supplies.
#[cfg(unix)]
#[test]
fn bash_completions_dispatch_to_subcommands() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let script = generated(&["completions", "bash"])?;
    let mut bash = Command::new("bash")
        .args(["--noprofile", "--norc", "-s"])
        .env_remove("BASH_ENV")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut input = bash.stdin.take().ok_or("missing Bash stdin")?;
    input.write_all(script.as_bytes())?;
    input.write_all(
        br#"
# The minimum and locked clap_complete versions name the function differently.
registration=$(complete -p cargo-allow) || exit 1
callback=${registration#* -F }
callback=${callback%% *}
declare -F "$callback" >/dev/null || exit 1
probe() {
    COMP_WORDS=(cargo-allow "$@")
    COMP_CWORD=$#
    "$callback" cargo-allow "${COMP_WORDS[COMP_CWORD]}" "${COMP_WORDS[COMP_CWORD-1]}"
    printf '%s\n' "${COMPREPLY[@]}"
}
probe check --mo
probe check --mode no-
probe hooks ve
probe hooks verify --bin
probe migrate --out
"#,
    )?;
    drop(input);
    let output = bash.wait_with_output()?;
    if !output.status.success()
        || !output.stderr.is_empty()
        || output.stdout != b"--mode\nno-new\nverify\n--binary\n--out\n--output\n"
    {
        return Err(format!("incorrect Bash completions: {output:?}").into());
    }
    Ok(())
}

#[test]
fn command_reference_distinguishes_write_flags_and_aliases()
-> Result<(), Box<dyn std::error::Error>> {
    use serde_json::Value;

    let json: Value = serde_json::from_str(&generated(&["reference", "--format", "json"])?)?;
    let option = |command: &str, name: &str| {
        json.get("commands")?
            .as_array()?
            .iter()
            .find(|cmd| cmd.get("name").and_then(Value::as_str) == Some(command))?
            .get("arguments")?
            .as_array()?
            .iter()
            .find(|arg| arg.get("long").and_then(Value::as_str) == Some(name))
    };
    let markdown = generated(&["reference"])?;
    let man = generated(&["reference", "--format", "man"])?;
    let output = option("migrate", "output").ok_or("missing migrate --output")?;
    if output.get("long_aliases") != Some(&serde_json::json!(["out"]))
        || !markdown.contains("| `--output, --out` |")
        || !man.contains(r"\-\-output, \-\-out")
    {
        return Err("missing migration alias in generated reference".into());
    }
    for (name, takes_values) in [
        ("propose", true),
        ("add", true),
        ("refresh", false),
        ("prune", false),
    ] {
        let section = markdown
            .split_once(&format!("## `cargo-allow {name}`\n"))
            .and_then(|(_, rest)| rest.split("\n## ").next())
            .ok_or("missing command section")?;
        let write = option(name, "write").ok_or("missing --write")?;
        let expected = if takes_values { "`WRITE`" } else { "" };
        if write.get("takes_values").and_then(Value::as_bool) != Some(takes_values)
            || !section.contains(&format!("| `--write` | no | {expected} |"))
        {
            return Err(format!("wrong operand for {name} --write").into());
        }
    }
    if man.contains("Values: QUIET") {
        return Err("--quiet is a switch".into());
    }
    Ok(())
}

#[test]
fn packaged_help_preserves_the_first_step_and_write_boundary()
-> Result<(), Box<dyn std::error::Error>> {
    let help = generated(&["--help"])?;
    if generated(&["allow", "--help"])? != help || generated(&["help"])? != help {
        return Err("Cargo-prefixed and standalone help disagree".into());
    }
    for args in [
        ["allow", "--"].as_slice(),
        &["allow", "--quiet", "--"],
        &["allow", "--version", "--"],
        &["allow", "--help", "--"],
    ] {
        let (_, standalone) = args.split_first().ok_or("missing plugin prefix")?;
        if generated(args)? != generated(standalone)? {
            return Err(format!("Cargo prefix lost at option terminator: {args:?}").into());
        }
    }
    let check_help = generated(&["check", "--help"])?;
    for args in [
        ["allow", "help", "check"].as_slice(),
        &["allow", "--color", "never", "check", "--help"],
        &[
            "allow",
            "--command-summary-output",
            "allow",
            "check",
            "--help",
        ],
    ] {
        if generated(args)? != check_help {
            return Err(format!("Cargo compatibility invocation differs: {args:?}").into());
        }
    }
    for (source, text) in [
        ("--help", help.as_str()),
        ("README", include_str!("../../../README.md")),
        ("package README", include_str!("../README.md")),
        ("onboarding", include_str!("../../../docs/onboarding.md")),
        (
            "getting started",
            include_str!("../../../docs/getting-started.md"),
        ),
    ] {
        for required in [
            "cargo-allow adopt",
            "read-only",
            "init --dry-run",
            "check --mode no-new",
        ] {
            if !text.contains(required) {
                return Err(format!("missing `{required}` in {source}").into());
            }
        }
    }
    for args in [["-h"].as_slice(), &["--help"], &["allow", "--help"], &[]] {
        let text = generated(args)?;
        if text.contains("extraction-parity") || text.contains("release-identity") {
            return Err(format!("development command in {args:?}").into());
        }
    }
    Ok(())
}

#[test]
fn command_reference_and_shell_completions_share_the_public_surface()
-> Result<(), Box<dyn std::error::Error>> {
    let json = generated(&["reference", "--format", "json"])?;
    let mut reference: serde_json::Value = serde_json::from_str(&json)?;
    let schema = serde_json::from_str(include_str!(
        "../../../docs/schemas/cargo-allow.cli-reference.v1.schema.json"
    ))?;
    let validator = jsonschema::validator_for(&schema)?;
    validator
        .validate(&reference)
        .map_err(|err| err.to_string())?;
    let groups = reference
        .get("command_groups")
        .and_then(|value| value.as_array())
        .ok_or("this binary must emit command_groups")?;
    let markdown = generated(&["reference"])?;
    let man = generated(&["reference", "--format", "man"])?;
    let scripts = SHELLS
        .into_iter()
        .map(|shell| generated(&["completions", shell]).map(|script| (shell, script)))
        .collect::<Result<Vec<_>, _>>()?;
    for (shell, script) in &scripts {
        let has_alias = if *shell == "fish" {
            script.contains("-l out ")
        } else {
            script
                .split(|c: char| c.is_whitespace() || "'=,)".contains(c))
                .any(|token| token == "--out")
        };
        if !has_alias {
            return Err(format!("{shell} omitted the migration --out alias").into());
        }
    }
    for text in [json.as_str(), markdown.as_str(), man.as_str()]
        .into_iter()
        .chain(scripts.iter().map(|(_, script)| script.as_str()))
    {
        let normalized = text.replace("\\-", "-");
        if normalized.contains("extraction-parity") || normalized.contains("release-identity") {
            return Err("developer command in generated output".into());
        }
    }
    for group in groups {
        let purpose = group
            .get("purpose")
            .and_then(|v| v.as_str())
            .ok_or("purpose")?;
        let tier = group
            .get("maturity")
            .and_then(|v| v.as_str())
            .ok_or("maturity")?;
        let row = markdown
            .lines()
            .find(|line| line.starts_with(&format!("| {purpose} |")))
            .ok_or_else(|| format!("missing {purpose} in Markdown"))?;
        if !row.ends_with(&format!("| {tier} |"))
            || !man
                .replace("\\-", "-")
                .contains(&format!(".B {purpose} ({tier})"))
        {
            return Err(format!("wrong maturity for {purpose}").into());
        }
        for command in group
            .get("commands")
            .and_then(|v| v.as_array())
            .ok_or("commands")?
        {
            let name = command.as_str().ok_or("command name")?;
            if !row.contains(&format!("[`{name}`](#cargo-allow-{name})"))
                || !markdown.contains(&format!("## `cargo-allow {name}`"))
                || !man.contains(&format!(".B cargo\\-allow {name}\n"))
            {
                return Err(format!("broken command reference for {name}").into());
            }
            for (shell, script) in &scripts {
                let marker = match *shell {
                    "bash" => format!("cargo__allow,{name})"),
                    "zsh" => format!("'{name}:"),
                    "fish" => format!("-a \"{name}\""),
                    "powershell" => format!("::new('{name}',"),
                    "elvish" => format!("cand {name} '"),
                    _ => return Err(format!("missing completion check for {shell}").into()),
                };
                if !script.contains(&marker) {
                    return Err(format!("{shell} does not complete {name}").into());
                }
            }
        }
    }
    *reference
        .pointer_mut("/command_groups/0/maturity")
        .ok_or("missing first group")? = serde_json::Value::from("Stable");
    if validator.is_valid(&reference) {
        return Err("schema admitted an unsupported promotion".into());
    }
    Ok(())
}
