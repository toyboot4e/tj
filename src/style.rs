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

#[must_use]
pub fn dim(text: &str) -> String {
    paint("2", text)
}

/// The start of a warning, for stderr.
#[must_use]
pub fn warning() -> String {
    paint("1;33", "warning:")
}

/// The start of an error, for stderr.
#[must_use]
pub fn error() -> String {
    paint("1;31", "error:")
}

/// The verdict of code that doesn't compile, in the color that AtCoder gives it, for stderr.
#[must_use]
pub fn compile_error() -> String {
    paint("1;33", "CE")
}

/// Emoji that tell how something is, each with two columns.
pub const GOOD: &str = "✅";
pub const BAD: &str = "❌";
pub const NOTE: &str = "💡";

/// Shows keys with what they do, such as `[("q", "quit")]`.
#[must_use]
pub fn keys(keys: &[(&str, &str)]) -> String {
    let keys = keys
        .iter()
        .map(|(key, action)| format!("{} {}", bold(key), dim(action)));
    keys.collect::<Vec<_>>().join("  ")
}

/// Highlights what is in backticks and drops them, or keeps the text as it is without colors.
///
/// ```
/// use tj::style::code;
/// assert_eq!(code("run `tj login`", true), "run \x1b[1;36mtj login\x1b[0m");
/// assert_eq!(code("run `tj login`", false), "run `tj login`");
/// ```
#[must_use]
pub fn code(text: &str, has_colors: bool) -> String {
    let parts: Vec<_> = text.split('`').collect();
    // An even number of parts means that a backtick has no partner.
    if !has_colors || parts.len().is_multiple_of(2) {
        return text.to_owned();
    }
    let parts = parts.iter().enumerate().map(|(i, part)| {
        if i % 2 == 1 && !part.is_empty() {
            format!("\x1b[1;36m{part}\x1b[0m")
        } else {
            (*part).to_owned()
        }
    });
    parts.collect()
}

/// Does the same as [`code`] for text on stderr.
#[must_use]
pub fn code_stderr(text: &str) -> String {
    code(text, console::colors_enabled_stderr())
}

/// Makes a URL a link, unless there are no codes for the terminal.
#[must_use]
pub fn url(url: &str) -> String {
    if console::colors_enabled_stderr() {
        link(url, url)
    } else {
        url.to_owned()
    }
}

/// Makes an underlined link for terminals. Those that don't support links show only the text.
#[must_use]
pub fn link(url: &str, text: &str) -> String {
    format!("\x1b]8;;{url}\x1b\\\x1b[4m{text}\x1b[0m\x1b]8;;\x1b\\")
}
