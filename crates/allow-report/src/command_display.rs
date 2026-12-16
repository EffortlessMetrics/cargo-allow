//! Command rendering shared by source-tree reports and the operator summary.

/// Append one long option without letting a flag-shaped value change the
/// command. Use the familiar separate form for ordinary values.
pub fn push_option_value(args: &mut Vec<String>, option: &str, value: &str) {
    if value.starts_with('-') {
        args.push(format!("{option}={value}"));
    } else {
        args.extend([option.to_string(), value.to_string()]);
    }
}

/// Format an argument vector for the current platform. When the arguments
/// cannot be safely pasted, return a diagnostic in place of the command.
/// Structured arguments remain authoritative for programmatic use.
pub fn render_argv_for_display(program: &str, args: &[String]) -> String {
    try_render_argv_for_display(program, args).unwrap_or_else(str::to_string)
}

/// Require a copyable display command and report unsafe text explicitly.
pub fn try_render_argv_for_display(program: &str, args: &[String]) -> Result<String, &'static str> {
    let parts = std::iter::once(program).chain(args.iter().map(String::as_str));
    if parts.clone().any(|part| part.chars().any(char::is_control)) {
        return Err("[use structured argv; command contains non-pasteable control text]");
    }
    let quoted = parts
        .map(|part| {
            if cfg!(windows) {
                quote_windows_cmd(part)
            } else {
                Ok(quote_posix(part))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(quoted.join(" "))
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

fn quote_windows_cmd(argument: &str) -> Result<String, &'static str> {
    // cmd.exe can expand variables inside quotes. A backslash before a
    // double quote only escapes it for the target's argv parser, not cmd.
    if argument.contains(['%', '!', '"']) {
        return Err("[use structured argv; command is unsafe to paste through cmd.exe]");
    }
    if !argument.is_empty()
        && !argument.contains([' ', '\t', '&', '|', '<', '>', '^', '(', ')', ',', ';', '='])
    {
        return Ok(argument.to_string());
    }
    // Windows argv parsing consumes a backslash before the closing quote.
    let trailing = argument.len() - argument.trim_end_matches('\\').len();
    Ok(format!(r#""{argument}{}""#, "\\".repeat(trailing)))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn windows_quotes_spaces_and_metacharacters_as_one_token() {
        for (argument, expected) in [
            ("src/ordinary.rs", "src/ordinary.rs"),
            ("src/has space.rs", r#""src/has space.rs""#),
            ("src/a;echo injected.rs", r#""src/a;echo injected.rs""#),
            ("x&y", r#""x&y""#),
            ("", r#""""#),
            (r"C:\repo name\", r#""C:\repo name\\""#),
        ] {
            assert_eq!(quote_windows_cmd(argument).as_deref(), Ok(expected));
        }
    }

    #[test]
    fn windows_rejects_expansion_and_embedded_quotes() {
        for argument in ["%USERPROFILE%", "!OWNER!", "src/quote\"double.rs", "a\"&b"] {
            assert!(quote_windows_cmd(argument).is_err(), "{argument:?}");
        }
    }
}
