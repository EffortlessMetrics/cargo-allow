//! Command rendering shared by source-tree reports and the operator summary.

/// Format an argument vector for the current platform. When the arguments
/// cannot be safely pasted, return a diagnostic in place of the command.
/// Structured arguments remain authoritative for programmatic use.
pub fn render_argv_for_display(program: &str, args: &[String]) -> String {
    try_render_argv_for_display(program, args).unwrap_or_else(str::to_owned)
}

/// Render one POSIX shell or Windows cmd.exe command. Return a diagnostic
/// when a caller needs to fall back to its structured arguments instead.
pub fn try_render_argv_for_display(program: &str, args: &[String]) -> Result<String, &'static str> {
    render_for_platform(program, args, cfg!(windows))
}

fn render_for_platform(
    program: &str,
    args: &[String],
    windows: bool,
) -> Result<String, &'static str> {
    let parts = std::iter::once(program).chain(args.iter().map(String::as_str));
    if parts.clone().any(|part| part.chars().any(char::is_control)) {
        return Err("[use structured argv; command contains non-pasteable control text]");
    }
    // cmd.exe expands percent references and can expand exclamation marks
    // even between quotes. Backslash escaping a literal quote only handles
    // the program's argv parser, not the command interpreter.
    if windows && parts.clone().any(|part| part.contains(['%', '!', '"'])) {
        return Err("[use structured argv; command is unsafe to paste through cmd.exe]");
    }
    let quote = if windows {
        quote_windows_cmd
    } else {
        quote_posix
    };
    Ok(parts.map(quote).collect::<Vec<_>>().join(" "))
}

fn quote_posix(argument: &str) -> String {
    if argument.is_empty() {
        return "''".to_string();
    }
    if argument.bytes().all(|byte| {
        matches!(
            byte,
            b'a'..=b'z'
                | b'A'..=b'Z'
                | b'0'..=b'9'
                | b'_'
                | b'-'
                | b'.'
                | b'/'
                | b':'
                | b'@'
                | b'+'
                | b'='
                | b','
                | b'%'
        )
    }) {
        return argument.to_string();
    }
    let mut output = String::from("'");
    for character in argument.chars() {
        if character == '\'' {
            output.push_str("'\\''");
        } else {
            output.push(character);
        }
    }
    output.push('\'');
    output
}

fn quote_windows_cmd(argument: &str) -> String {
    if !argument.is_empty()
        && !argument.contains([' ', '&', '|', '<', '>', '^', '(', ')', ',', ';', '='])
    {
        return argument.to_owned();
    }
    // Only backslashes before the closing quote need doubling. Embedded
    // quotes were refused before token rendering.
    let trailing = argument.len() - argument.trim_end_matches('\\').len();
    format!("\"{argument}{}\"", "\\".repeat(trailing))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_cmd_preserves_empty_tokens_and_trailing_backslashes() {
        assert_eq!(quote_windows_cmd(""), "\"\"");
        assert_eq!(quote_windows_cmd("src/ordinary.rs"), "src/ordinary.rs");
        assert_eq!(
            quote_windows_cmd("src/has space.rs"),
            "\"src/has space.rs\""
        );
        assert_eq!(
            quote_windows_cmd("src/a;echo injected.rs"),
            "\"src/a;echo injected.rs\""
        );
        assert_eq!(quote_windows_cmd(r"C:\one two\"), "\"C:\\one two\\\\\"");
        assert_eq!(quote_windows_cmd(r"C:\one\\"), r"C:\one\\");
        assert_eq!(
            quote_windows_cmd("src/文 & test.rs"),
            "\"src/文 & test.rs\""
        );
        let parts = ["add", "", "a=b", "src/a&b.rs", "a|b"].map(str::to_owned);
        assert_eq!(
            render_for_platform("cargo-allow", &parts, true).as_deref(),
            Ok("cargo-allow add \"\" \"a=b\" \"src/a&b.rs\" \"a|b\"")
        );
    }

    #[test]
    fn reject_controls_and_windows_expansion_without_mutating_arguments() {
        for text in ["a\nb", "src/\tescape.rs", "a\u{1b}b", "x\u{7f}"] {
            for windows in [true, false] {
                assert!(render_for_platform("cmd", &[text.to_owned()], windows).is_err());
                assert!(render_for_platform(text, &[], windows).is_err());
            }
        }
        for text in [
            "src/100%.rs",
            "src/%PATH%.rs",
            "a!name!.rs",
            "inside\"quote",
        ] {
            let args = [text.to_owned()];
            assert!(render_for_platform("cmd", &args, true).is_err());
            assert!(render_for_platform(text, &[], true).is_err());
            assert!(render_for_platform("cmd", &args, false).is_ok());
            assert_eq!(args, [text]);
        }
    }

    #[test]
    fn posix_quotes_spaces_and_metacharacters_as_one_token() {
        assert_eq!(quote_posix("src/ordinary.rs"), "src/ordinary.rs");
        assert_eq!(quote_posix("src/has space.rs"), "'src/has space.rs'");
        assert_eq!(
            quote_posix("src/quote'and\"double.rs"),
            "'src/quote'\\''and\"double.rs'"
        );
        assert_eq!(
            quote_posix("src/$(touch pwned).rs"),
            "'src/$(touch pwned).rs'"
        );
        assert_eq!(
            quote_posix("src/a;echo injected.rs"),
            "'src/a;echo injected.rs'"
        );
        assert_eq!(quote_posix("-leading-dash.rs"), "-leading-dash.rs");
        assert_eq!(quote_posix("src/ユニコード.rs"), "'src/ユニコード.rs'");
    }
}
