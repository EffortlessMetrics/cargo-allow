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
    if cfg!(windows)
        && parts
            .clone()
            .any(|part| part.contains('%') || part.contains('!'))
    {
        return Err("[use structured argv; command is unsafe to paste through cmd.exe]");
    }
    Ok(parts.map(quote_for_platform).collect::<Vec<_>>().join(" "))
}

fn quote_for_platform(argument: &str) -> String {
    if cfg!(windows) {
        quote_windows_cmd(argument)
    } else {
        quote_posix(argument)
    }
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
    if argument.is_empty() {
        return "\"\"".to_string();
    }
    if !argument.chars().any(|character| {
        matches!(
            character,
            ' ' | '\t' | '"' | '&' | '|' | '<' | '>' | '^' | '(' | ')' | ',' | ';' | '='
        )
    }) {
        return argument.to_string();
    }
    let mut output = String::from("\"");
    let mut backslashes = 0usize;
    for character in argument.chars() {
        match character {
            '\\' => backslashes += 1,
            '"' => {
                for _ in 0..(backslashes * 2 + 1) {
                    output.push('\\');
                }
                backslashes = 0;
                output.push('"');
            }
            _ => {
                for _ in 0..backslashes {
                    output.push('\\');
                }
                backslashes = 0;
                output.push(character);
            }
        }
    }
    for _ in 0..(backslashes * 2) {
        output.push('\\');
    }
    output.push('"');
    output
}
