use allow_core::json_escape;

pub(crate) fn markdown_inline_code(value: &str) -> String {
    json_escape(value).replace('`', "\\`")
}

pub(crate) fn markdown_cell(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`");
    crate::sanitize_terminal_text(&escaped)
}

pub(crate) fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
