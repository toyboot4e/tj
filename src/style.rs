use std::io::{IsTerminal, stderr};

fn paint(code: &str, text: &str) -> String {
    if stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none() {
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
