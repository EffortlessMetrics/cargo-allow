use std::fs;
use std::process::{Command, Output};

const SHELLS: [&str; 5] = ["bash", "zsh", "fish", "powershell", "elvish"];

/// Single fallible boundary for the whole file: spawning the binary. Keeping
/// it in one place means one error path rather than one per call site.
fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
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

// A script can contain every command and option, pass `bash -n`, and still
// never reach the subcommand's option table. Exercise the registered function
// with the same word array and positional arguments Bash supplies on Tab.
#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn bash_completes_subcommands_options_aliases_and_values() -> std::io::Result<()> {
    let result = Command::new("bash")
        .env_remove("BASH_ENV")
        .args(["--noprofile", "--norc", "-c"])
        .arg(
            r#"
set -e
# Source the saved file as in the installation guide. A process substitution
# can close early on macOS and hides the script generator's exit status.
script=$(mktemp "${TMPDIR:-/tmp}/cargo-allow-completion.XXXXXXXX")
trap 'rm -f -- "$script"' EXIT
"$1" completions bash > "$script"
source "$script"
registration=$(complete -p cargo-allow)
function_name=${registration#* -F }
function_name=${function_name%% *}
declare -F "$function_name" >/dev/null
expect_completion() {
    local expected=$1
    shift
    COMP_WORDS=(cargo-allow "$@")
    COMP_CWORD=$#
    "$function_name" cargo-allow "${COMP_WORDS[COMP_CWORD]}" "${COMP_WORDS[COMP_CWORD-1]}"
    for word in "${COMPREPLY[@]}"; do
        if [[ "$word" == "$expected" ]]; then return 0; fi
    done
    echo "missing $expected for ${COMP_WORDS[*]}, got ${COMPREPLY[*]}" >&2
    return 1
}
expect_completion migrate mig
expect_completion --output migrate --ou
expect_completion --out migrate --ou
expect_completion --mode check --mo
expect_completion no-new check --mode no-
expect_completion apply hooks ap
expect_completion --help hooks apply --he
expect_completion identity tool id
expect_completion bash completions ba
"#,
        )
        .arg("completion-test")
        .arg(env!("CARGO_BIN_EXE_cargo-allow"))
        .output()?;
    assert!(
        result.status.success(),
        "Bash completion failed: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    Ok(())
}

/// Closing the reader before starting the command makes the failure
/// deterministic even when the entire script fits in the pipe buffer.
#[test]
fn closed_stdout_reports_a_write_error_without_panicking() -> std::io::Result<()> {
    let (reader, writer) = std::io::pipe()?;
    drop(reader);
    let result = Command::new(env!("CARGO_BIN_EXE_cargo-allow"))
        .args(["completions", "bash"])
        .stdout(writer)
        .output()?;
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert_eq!(result.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("E0007_ARTIFACT"), "{stderr}");
    assert!(stderr.contains("write stdout"), "{stderr}");
    assert!(
        stderr.contains("Next: check the receiving process"),
        "{stderr}"
    );
    assert!(!stderr.contains("panicked"), "{stderr}");
    Ok(())
}

/// A script installed with `--output` must match what stdout produces.
///
/// `emit_text` writes files verbatim but appends a newline on stdout, so
/// the piped form carries one extra trailing newline. That is the shared
/// convention for every `--output` command, not something specific to
/// completions; the script content itself must be identical.
#[test]
fn output_flag_writes_the_same_script_as_stdout() {
    let path = std::env::temp_dir().join(format!("cargo-allow-comp-{}.bash", std::process::id()));
    let path_arg = path.display().to_string();

    let piped = run(&["completions", "bash"]);
    let written = run(&["completions", "bash", "--output", &path_arg]);
    let from_file = fs::read_to_string(&path).unwrap_or_default();
    let _ = fs::remove_file(&path);

    assert!(piped.status.success(), "piped form should succeed");
    assert!(written.status.success(), "--output form should succeed");
    assert!(!from_file.is_empty(), "--output should write a script");
    assert!(from_file.ends_with('\n'), "file should end in a newline");
    assert_eq!(stdout_of(&piped), format!("{from_file}\n"), "same script");
}

/// An unknown shell must fail loudly rather than emit an empty script that a
/// user would then `source`.
#[test]
fn unknown_shell_fails_with_a_nonzero_status() {
    let result = run(&["completions", "nushell"]);

    assert!(!result.status.success(), "unknown shell should be rejected");
    assert!(result.stdout.is_empty(), "no partial script on rejection");
}
