//! What the commands that fill the terminal share.

use std::{io, time::Duration};

use console::{Alignment, Key, Term, pad_str, truncate_str};

/// How often to look at the clock and the size of the window.
pub(super) const TICK: Duration = Duration::from_millis(100);

pub(super) const CTRL_B: char = '\x02';
pub(super) const CTRL_D: char = '\x04';
pub(super) const CTRL_F: char = '\x06';
pub(super) const CTRL_U: char = '\x15';

pub(super) const fn is_quit(key: &Key) -> bool {
    matches!(key, Key::Char('q') | Key::Escape | Key::CtrlC)
}

/// Passes keys to `send` until the user quits or `send` returns `false`.
///
/// Reading a key changes the mode of the terminal, so this must not outlive the view.
pub(super) fn read_keys(send: impl Fn(Key) -> bool) {
    let term = Term::stdout();
    loop {
        let key = term.read_key().unwrap_or(Key::Escape);
        let is_last = is_quit(&key);
        if !send(key) || is_last {
            break;
        }
    }
}

/// What the terminal shows.
#[derive(Default)]
pub(super) struct Screen {
    size: (usize, usize),
    lines: Vec<String>,
}

impl Screen {
    /// Writes only the lines that changed, as clearing everything flickers.
    pub(super) fn show(
        &mut self,
        term: &Term,
        size: (usize, usize),
        lines: Vec<String>,
    ) -> io::Result<()> {
        // The terminal moves lines around when its size changes.
        if self.size != size {
            term.clear_screen()?;
            self.lines.clear();
            self.size = size;
        }
        let changes: Vec<_> = lines
            .iter()
            .enumerate()
            .filter(|&(i, line)| self.lines.get(i) != Some(line))
            .map(|(i, line)| format!("\x1b[{};1H\x1b[2K{line}", i + 1))
            .collect();
        if !changes.is_empty() {
            term.write_str(&format!("{}\x1b[{};1H", changes.concat(), lines.len()))?;
        }
        self.lines = lines;
        Ok(())
    }
}

/// Cuts or pads text to the width.
pub(super) fn fit(text: &str, width: usize) -> String {
    let text = truncate_str(text, width, "");
    pad_str(&text, width, Alignment::Left, None).into_owned()
}

/// Returns a character for each line of the page. It is blank if every row fits.
pub(super) fn scroll_bar(top: usize, page: usize, rows: usize) -> Vec<char> {
    if rows <= page {
        return vec![' '; page];
    }
    let length = (page * page / rows).max(1);
    let start = top * (page - length) / (rows - page);
    (0..page)
        .map(|i| {
            if (start..start + length).contains(&i) {
                '█'
            } else {
                '│'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
