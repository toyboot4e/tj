//! What the commands that fill the terminal share.

use std::{io, time::Duration};

use console::{Alignment, Key, Term, measure_text_width, pad_str, truncate_str};

use crate::style;

pub(super) use messages::Messages;
pub(super) use mouse::{Action, Capture, Input, Mouse, release};

#[cfg(unix)]
mod keys;
mod messages;
mod mouse;

/// How often to look at the clock and the size of the window.
pub(super) const TICK: Duration = Duration::from_millis(100);

/// How many rows the wheel scrolls.
const WHEEL: usize = 3;

pub(super) const CTRL_B: char = '\x02';
pub(super) const CTRL_D: char = '\x04';
pub(super) const CTRL_E: char = '\x05';
pub(super) const CTRL_F: char = '\x06';
pub(super) const CTRL_Q: char = '\x11';
pub(super) const CTRL_U: char = '\x15';
pub(super) const CTRL_Y: char = '\x19';

pub(super) const fn is_quit(key: &Key) -> bool {
    matches!(key, Key::Char('q') | Key::Escape | Key::CtrlC)
}

/// Passes keys and the mouse to `send` until the user quits or `send` returns `false`.
///
/// Reading a key changes the mode of the terminal, so this must not outlive the view.
pub(super) fn read_inputs(send: impl Fn(Input) -> bool) {
    let term = Term::stdout();
    loop {
        let input = mouse::read(&term).unwrap_or(Input::Key(Key::Escape));
        let is_last = matches!(&input, Input::Key(key) if is_quit(key));
        if !send(input) || is_last {
            break;
        }
    }
}

/// Asks for a secret, and shows a `*` for each character.
pub(super) fn read_secret(prompt: &str) -> io::Result<String> {
    let term = Term::stderr();
    if !term.is_term() {
        return Err(io::ErrorKind::NotConnected.into());
    }
    let _capture = Capture::keys()?;
    let mut secret = String::new();
    loop {
        term.clear_line()?;
        let width = term.size().1.into();
        term.write_str(&stars(prompt, secret.chars().count(), width))?;
        match term.read_key()? {
            Key::Enter => break,
            Key::Backspace => {
                secret.pop();
            }
            Key::Char(CTRL_U) => secret.clear(),
            Key::Char(c) if !c.is_control() => secret.push(c),
            _ => {}
        }
    }
    term.write_line("")?;
    Ok(secret)
}

/// Draws a prompt with a `*` for each character, or with their number if they don't fit in a line.
fn stars(prompt: &str, count: usize, width: usize) -> String {
    let line = format!("{prompt}: {}", "*".repeat(count));
    // The cursor takes a column too.
    if line.len() < width {
        return line;
    }
    let end = format!("... ({count} characters)");
    let line = truncate_str(&line, width.saturating_sub(end.len() + 1), "");
    format!("{line}{end}")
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

/// Draws a border with a text in it, which is cut if it is too long.
pub(super) fn titled(border: &str, text: &str) -> String {
    // The text comes after two characters of the border, between spaces.
    let width = border.chars().count();
    let text = truncate_str(text, width.saturating_sub(6), "…");
    let rest = measure_text_width(&text) + 4;
    if width < rest + 2 || text.is_empty() {
        return style::dim(border);
    }
    let start: String = border.chars().take(2).collect();
    let end: String = border.chars().skip(rest).collect();
    format!("{} {text} {}", style::dim(&start), style::dim(&end))
}

/// Shows the keys that fit in the width, with what they do. The first ones matter most.
pub(super) fn fit_keys(keys: &[(&str, &str)], width: usize) -> String {
    let mut count = keys.len();
    while count > 0 && measure_text_width(&style::keys(&keys[..count])) > width {
        count -= 1;
    }
    style::keys(&keys[..count])
}

/// Dims the part of a scroll bar without the thumb.
pub(super) fn paint_bar(bar: char) -> String {
    match bar {
        '│' => style::dim("│"),
        _ => bar.to_string(),
    }
}

/// A scroll bar that the mouse can move.
#[derive(Default)]
pub(super) struct ScrollBar {
    /// The first row and the column on the screen.
    position: (usize, usize),
    top: usize,
    page: usize,
    rows: usize,
    /// How far below the start of the thumb the user holds it.
    held: Option<usize>,
}

impl ScrollBar {
    /// Updates what the bar shows: a page of the rows from `top`.
    pub(super) const fn update(
        &mut self,
        position: (usize, usize),
        top: usize,
        page: usize,
        rows: usize,
    ) {
        self.position = position;
        self.top = top;
        self.page = page;
        self.rows = rows;
    }

    /// Returns where the thumb starts and its length, or `None` if every row fits.
    fn thumb(&self) -> Option<(usize, usize)> {
        let hidden = self.rows.checked_sub(self.page).filter(|&n| n > 0)?;
        let length = (self.page * self.page / self.rows).max(1);
        Some((self.top * (self.page - length) / hidden, length))
    }

    /// Returns a character for each line of the page, which looks like a border if every row fits.
    pub(super) fn draw(&self) -> Vec<char> {
        let Some((start, length)) = self.thumb() else {
            return vec!['│'; self.page];
        };
        (0..self.page)
            .map(|i| {
                if (start..start + length).contains(&i) {
                    '┃'
                } else {
                    '│'
                }
            })
            .collect()
    }

    /// Returns the new first row if the mouse scrolls.
    pub(super) fn handle(&mut self, mouse: Mouse) -> Option<usize> {
        let (start, length) = self.thumb()?;
        let (first, column) = self.position;
        match mouse.action {
            Action::WheelUp => return Some(self.top.saturating_sub(WHEEL)),
            Action::WheelDown => return Some((self.top + WHEEL).min(self.rows - self.page)),
            Action::Release => {
                self.held = None;
                return None;
            }
            Action::Press => {
                // One column is hard to hit, and nothing else is next to it.
                let is_hit = mouse.column.abs_diff(column) <= 1
                    && (first..first + self.page).contains(&mouse.row);
                let row = mouse.row.saturating_sub(first);
                self.held = is_hit.then(|| {
                    if (start..start + length).contains(&row) {
                        row - start
                    } else {
                        length / 2
                    }
                });
            }
            Action::Drag => {}
        }
        let free = self.page - length;
        let target = mouse.row.saturating_sub(first).saturating_sub(self.held?);
        let target = target.min(free);
        // Many rows share a position of the thumb, so don't move between them.
        (target != start).then(|| (target * (self.rows - self.page)).div_ceil(free))
    }
}

#[cfg(test)]
mod tests;
