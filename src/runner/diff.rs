//! Diffs of outputs, with colors like those of `delta`.

use std::{
    iter,
    ops::Range,
    sync::LazyLock,
    time::{Duration, Instant},
};

use regex::Regex;
use similar::{ChangeTag, TextDiff};

use crate::style;

/// After this, a diff may be longer than needed.
const TIMEOUT: Duration = Duration::from_millis(200);
/// How many equal lines to show around each difference.
const CONTEXT: usize = 3;
/// How much of two lines must match to highlight what differs, from 0 to 1.
const MIN_LINE_RATIO: f32 = 0.5;

#[expect(clippy::unwrap_used, reason = "the pattern is a constant")]
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\w+|\W").unwrap());

/// A part of a line, with whether it is what differs from a similar line.
type Part = (bool, String);

pub(super) struct Diff {
    rows: Vec<Row>,
    /// How much of the lines match, from 0 to 1.
    pub(super) ratio: f32,
}

enum Row {
    Line {
        tag: ChangeTag,
        parts: Vec<Part>,
        has_newline: bool,
    },
    /// How many equal lines are left out.
    Omitted(usize),
}

impl Diff {
    pub(super) fn new(expected: &str, output: &str) -> Self {
        let deadline = Instant::now() + TIMEOUT;
        let diff = TextDiff::configure()
            .deadline(deadline)
            .diff_lines(expected, output);
        let (old, new) = (diff.old_slices(), diff.new_slices());
        let mut rows = vec![];
        let mut end = 0;
        for op in diff.grouped_ops(CONTEXT).iter().flatten() {
            let (tag, old_range, new_range) = op.as_tag_tuple();
            rows.extend(omitted(end..old_range.start));
            end = old_range.end;
            let (old, new) = (&old[old_range], &new[new_range]);
            if tag == similar::DiffTag::Equal {
                rows.extend(old.iter().map(|line| {
                    let parts = vec![(false, printable(line))];
                    Row::new(ChangeTag::Equal, line, parts)
                }));
                continue;
            }
            let mut deleted: Vec<_> = old
                .iter()
                .map(|line| vec![(false, printable(line))])
                .collect();
            let mut inserted: Vec<_> = new
                .iter()
                .map(|line| vec![(false, printable(line))])
                .collect();
            for (old, new) in deleted.iter_mut().zip(&mut inserted) {
                if let Some(parts) = compare_words(&old[0].1, &new[0].1, deadline) {
                    [*old, *new] = parts;
                }
            }
            for (tag, lines, parts) in [
                (ChangeTag::Delete, old, deleted),
                (ChangeTag::Insert, new, inserted),
            ] {
                let lines = lines.iter().zip(parts);
                rows.extend(lines.map(|(line, parts)| Row::new(tag, line, parts)));
            }
        }
        if !rows.is_empty() {
            rows.extend(omitted(end..old.len()));
        }
        Self {
            rows,
            ratio: diff.ratio(),
        }
    }

    pub(super) fn has_longer_line(&self, length: usize) -> bool {
        self.rows.iter().any(|row| match row {
            Row::Line { parts, .. } => is_longer(parts, length),
            Row::Omitted(_) => false,
        })
    }

    /// Returns the lines with their signs, and cuts those that are longer than `length`.
    ///
    /// The only codes for the terminal in it are its own colors, and each line resets them.
    pub(super) fn render(&self, length: usize) -> String {
        self.rows.iter().map(|row| row.render(length)).collect()
    }
}

impl Row {
    fn new(tag: ChangeTag, line: &str, parts: Vec<Part>) -> Self {
        Self::Line {
            tag,
            parts,
            has_newline: line.ends_with(['\n', '\r']),
        }
    }

    fn render(&self, length: usize) -> String {
        let (tag, parts, has_newline) = match self {
            Self::Line {
                tag,
                parts,
                has_newline,
            } => (*tag, parts, *has_newline),
            Self::Omitted(count) => return format!("... ({count} lines)\n"),
        };
        // These set the text color too, so that they are readable in both dark and light terminals.
        let (sign, color, highlight) = match tag {
            ChangeTag::Equal => (" ", "", ""),
            ChangeTag::Delete => ("-", "38;5;255;48;5;52", "38;5;255;48;5;124"),
            ChangeTag::Insert => ("+", "38;5;255;48;5;22", "38;5;255;48;5;28"),
        };
        // A minus sign of a number would be hard to tell from the other sign without the space.
        let mut result = style::paint(color, &format!("{sign} "));
        let mut left = length;
        for (is_changed, text) in parts {
            let shown: String = text.chars().take(left).collect();
            left -= shown.chars().count();
            result.push_str(&style::paint(
                if *is_changed { highlight } else { color },
                &shown,
            ));
        }
        if is_longer(parts, length) {
            result.push_str("...");
        }
        result.push('\n');
        if !has_newline && tag != ChangeTag::Equal {
            result.push_str("\\ no newline at the end\n");
        }
        result
    }
}

fn omitted(range: Range<usize>) -> Option<Row> {
    (!range.is_empty()).then(|| Row::Omitted(range.len()))
}

fn is_longer(parts: &[Part], length: usize) -> bool {
    let mut chars = parts.iter().flat_map(|(_, text)| text.chars());
    chars.nth(length).is_some()
}

/// Splits two lines by whether each part differs, unless too much of them does.
fn compare_words(old: &str, new: &str, deadline: Instant) -> Option<[Vec<Part>; 2]> {
    let words = |line| WORD.find_iter(line).map(|m| m.as_str()).collect::<Vec<_>>();
    let (old, new) = (words(old), words(new));
    let diff = TextDiff::configure()
        .deadline(deadline)
        .diff_slices(&old, &new);
    if diff.ratio() < MIN_LINE_RATIO {
        return None;
    }
    let mut result = [vec![], vec![]];
    for change in diff.iter_all_changes() {
        let is_changed = change.tag() != ChangeTag::Equal;
        for (parts, excluded) in result
            .iter_mut()
            .zip([ChangeTag::Insert, ChangeTag::Delete])
        {
            if change.tag() != excluded {
                push(parts, is_changed, change.value());
            }
        }
    }
    Some(result)
}

/// Adds text to the last part if it is of the same kind.
fn push(parts: &mut Vec<Part>, is_changed: bool, text: &str) {
    match parts.last_mut() {
        Some((last, part)) if *last == is_changed => part.push_str(text),
        _ => parts.push((is_changed, text.to_owned())),
    }
}

/// Drops the newline, and replaces what would move the cursor or change colors.
fn printable(line: &str) -> String {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let mut result = String::with_capacity(line.len());
    for c in line.chars() {
        match c {
            '\t' => result.extend(iter::repeat_n(' ', 4)),
            '\r' => result.push('␍'),
            c if c.is_control() => result.push('\u{fffd}'),
            c => result.push(c),
        }
    }
    result
}

#[cfg(test)]
mod tests;
