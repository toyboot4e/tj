//! Recordings of real runs of `tj`, for `tj demo`.
//!
//! `tests/it/demo.rs` runs the commands of [`command`] again, and fails if the output differs.
//! To change a recording, edit these commands or the comments, which are the lines that start with
//! `$ # `, and run `just demo-update`.

/// The recordings with their names, in the order to show them. What new users need comes first.
pub const RECORDINGS: [(&str, &str); 13] = [
    ("login", include_str!("../demo/login.ansi")),
    ("doctor", include_str!("../demo/doctor.ansi")),
    ("new", include_str!("../demo/new.ansi")),
    ("download", include_str!("../demo/download.ansi")),
    ("test", include_str!("../demo/test.ansi")),
    ("submit", include_str!("../demo/submit.ansi")),
    ("test-reactive", include_str!("../demo/test-reactive.ansi")),
    (
        "generate-input",
        include_str!("../demo/generate-input.ansi"),
    ),
    ("standings", include_str!("../demo/standings.ansi")),
    ("history", include_str!("../demo/history.ansi")),
    ("templates", include_str!("../demo/templates.ansi")),
    ("verify", include_str!("../demo/verify.ansi")),
    ("languages", include_str!("../demo/languages.ansi")),
];

/// Returns the command in a line of a recording, or `None` if the line is output.
///
/// The output of `tj verify` has lines with `$` too.
#[must_use]
pub fn command(line: &str) -> Option<&str> {
    line.strip_prefix("$ ")
        .filter(|command| command.starts_with("tj ") || command.starts_with("cd "))
}

/// Tells whether a line of a recording is a comment on the next command.
#[must_use]
pub fn is_comment(line: &str) -> bool {
    line.starts_with("$ # ")
}

/// Returns the width of the window for the commands after a line of a recording, if it has one.
///
/// ```
/// use tj::demo::window_width;
/// assert_eq!(window_width("$ # In a window with 60 columns"), Some(60));
/// assert_eq!(window_width("$ tj history"), None);
/// ```
#[must_use]
pub fn window_width(line: &str) -> Option<u16> {
    let width = line.strip_prefix("$ # In a window with ")?;
    width.strip_suffix(" columns")?.parse().ok()
}

/// Splits a line of a recording that replaces lines above it into their number and its text.
///
/// ```
/// use tj::demo::replacing;
/// assert_eq!(replacing("\x1b[2A\x1b[JAC"), Some((2, "AC")));
/// assert_eq!(replacing("AC"), None);
/// ```
#[must_use]
pub fn replacing(line: &str) -> Option<(usize, &str)> {
    let (count, text) = line.strip_prefix("\x1b[")?.split_once("A\x1b[J")?;
    Some((count.parse().ok()?, text))
}

/// Returns a recording that keeps the lines which others replace, to show each step.
#[must_use]
pub fn steps(recording: &str) -> String {
    let lines = recording.split_inclusive('\n');
    lines
        .map(|line| replacing(line).map_or(line, |(_, text)| text))
        .collect()
}

/// Makes the commands and the comments of a recording stand out from their output.
///
/// ```
/// use tj::demo::highlight;
/// assert_eq!(
///     highlight("$ # Doubles\n$ tj test\n$ sh\n"),
///     "\x1b[1;36m$ # Doubles\x1b[0m\n\x1b[1;36m$ tj test\x1b[0m\n$ sh\n"
/// );
/// ```
#[must_use]
pub fn highlight(recording: &str) -> String {
    let lines = recording.split_inclusive('\n').map(|line| {
        if is_comment(line) || command(line).is_some() {
            format!("\x1b[1;36m{}\x1b[0m\n", line.trim_end())
        } else {
            line.to_owned()
        }
    });
    lines.collect()
}
