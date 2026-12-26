/// Applies codes for the terminal, such as `1;31`, unless there are none.
#[must_use]
pub fn paint(code: &str, text: &str) -> String {
    if !code.is_empty() && !text.is_empty() && console::colors_enabled_stderr() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}

#[must_use]
pub fn red(text: &str) -> String {
    paint("31", text)
}

#[must_use]
pub fn green(text: &str) -> String {
    paint("32", text)
}

#[must_use]
pub fn bold(text: &str) -> String {
    paint("1", text)
}

/// Makes a link for terminals. Those that don't support links show only the text.
#[must_use]
pub fn link(url: &str, text: &str) -> String {
    format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
}
