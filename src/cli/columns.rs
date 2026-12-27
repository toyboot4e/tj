//! Two columns that fill the terminal: a list on the left, and the text of an item on the right.

use console::{AnsiCodeIterator, Key, measure_text_width, truncate_str};

use super::screen::{
    CTRL_B, CTRL_D, CTRL_E, CTRL_F, CTRL_Q, CTRL_U, CTRL_Y, Mouse, ScrollBar, fit, fit_keys,
    paint_bar, titled,
};
use crate::style;

/// The lines around the text: the title, and the borders with the headline of the item and the keys.
const EXTRA_LINES: usize = 3;
/// The columns that the borders take with their spaces.
const BORDERS: usize = 7;

#[derive(Default)]
pub(super) struct Columns {
    /// The index of the first line of the text on the screen.
    pub(super) top: usize,
    /// The lines of the text, which [`wrap`] makes for [`List::text_width`].
    pub(super) lines: Vec<String>,
    bar: ScrollBar,
}

/// The items on the left, each with a cursor, a label and a name.
pub(super) struct List<'a> {
    pub(super) names: Vec<&'a str>,
    /// The columns that the widest label takes.
    pub(super) label_width: usize,
    pub(super) selected: usize,
}

/// The lines around both columns.
pub(super) struct Frame<'a> {
    pub(super) title: String,
    pub(super) headline: String,
    pub(super) keys: &'a [(&'a str, &'a str)],
}

pub(super) fn page_size(height: usize) -> usize {
    height.saturating_sub(EXTRA_LINES).max(1)
}

impl List<'_> {
    fn width(&self, window: usize) -> usize {
        let names = self.names.iter().map(|name| measure_text_width(name));
        // The cursor comes before the label, with a space.
        (2 + self.label_width + names.max().unwrap_or(0)).min(window / 2)
    }

    pub(super) fn text_width(&self, window: usize) -> usize {
        // Three borders surround the columns, with spaces between them and the text.
        window.saturating_sub(self.width(window) + BORDERS).max(1)
    }
}

impl Columns {
    /// Returns the item to select after a key, or `None` if the key does nothing.
    pub(super) fn press(
        &mut self,
        key: &Key,
        page: usize,
        selected: usize,
        count: usize,
    ) -> Option<usize> {
        let last = count.saturating_sub(1);
        let half = (page / 2).max(1);
        let end = self.lines.len().saturating_sub(page);
        // The window can grow.
        let top = self.top.min(end);
        let top = match key {
            Key::ArrowDown | Key::Char('j') => {
                return Some(self.select(selected, (selected + 1).min(last)));
            }
            Key::ArrowUp | Key::Char('k') => {
                return Some(self.select(selected, selected.saturating_sub(1)));
            }
            Key::Home | Key::Char('g') => return Some(self.select(selected, 0)),
            Key::End | Key::Char('G') => return Some(self.select(selected, last)),
            Key::PageDown | Key::Char(' ' | CTRL_F) => top + page,
            Key::PageUp | Key::Char(CTRL_B) => top.saturating_sub(page),
            Key::Char(CTRL_D) => top + half,
            Key::Char(CTRL_U) => top.saturating_sub(half),
            Key::Char(CTRL_E) => top + 1,
            Key::Char(CTRL_Y | CTRL_Q) => top.saturating_sub(1),
            _ => return None,
        };
        self.top = top.min(end);
        Some(selected)
    }

    /// Goes to the top of the text if another item is chosen, which it returns.
    pub(super) const fn select(&mut self, selected: usize, chosen: usize) -> usize {
        if chosen != selected {
            self.top = 0;
        }
        chosen
    }

    /// Returns whether the mouse scrolled the text.
    pub(super) fn handle(&mut self, mouse: Mouse) -> bool {
        let top = self.bar.handle(mouse);
        self.top = top.unwrap_or(self.top);
        top.is_some()
    }

    /// Returns the lines of the screen, whose size is the height and the width.
    pub(super) fn draw(
        &mut self,
        (height, width): (usize, usize),
        list: &List<'_>,
        label: impl Fn(usize) -> String,
        frame: &Frame<'_>,
    ) -> Vec<String> {
        let page = page_size(height);
        let list_width = list.width(width);
        let text_width = list.text_width(width);
        let text = &self.lines;
        let top = self.top.min(text.len().saturating_sub(page));
        // The title and a border are above the text. The scroll bar is a part of the right border.
        self.bar.update(
            (2, list_width + text_width + BORDERS - 1),
            top,
            page,
            text.len(),
        );
        let bar = self.bar.draw();

        let first = list
            .selected
            .saturating_sub(page / 2)
            .min(list.names.len().saturating_sub(page));
        let body = (0..page).map(|row| {
            let i = first + row;
            let name = list.names.get(i).map_or_else(String::new, |&name| {
                if i == list.selected {
                    format!(
                        "{} {}{}",
                        style::paint("1;36", "❯"),
                        label(i),
                        style::bold(name)
                    )
                } else {
                    format!("  {}{name}", label(i))
                }
            });
            let text = text.get(top + row).map_or("", String::as_str);
            let border = style::dim("│");
            format!(
                "{border} {} {border} {} {}",
                fit(&name, list_width),
                fit(text, text_width),
                paint_bar(bar[row])
            )
        });

        let line = |width: usize| "─".repeat(width + 2);
        let right = titled(&format!("{}╮", line(text_width)), &frame.headline);
        let bottom = format!("╰{}┴{}╯", line(list_width), line(text_width));
        let keys = fit_keys(frame.keys, bottom.chars().count().saturating_sub(6));
        let mut lines = vec![
            frame.title.clone(),
            style::dim(&format!("╭{}┬", line(list_width))) + &right,
        ];
        lines.extend(body);
        lines.push(titled(&bottom, &keys));
        lines.truncate(height);
        lines
            .iter()
            .map(|line| truncate_str(line, width, "").into_owned())
            .collect()
    }
}

/// Splits a line up to the width, without anything that would move the cursor.
///
/// Each part has the colors of its own, so that it can be shown without the others. Links are lost.
pub(super) fn wrap(line: &str, width: usize, lines: &mut Vec<String>) {
    const RESET: &str = "\x1b[0m";
    let line = line.replace('\t', "    ");
    let mut rest = String::new();
    let mut column = 0;
    let mut colors = String::new();
    for (text, is_code) in AnsiCodeIterator::new(&line) {
        if is_code {
            if text == RESET {
                colors.clear();
            } else if text.starts_with("\x1b[") && text.ends_with('m') {
                colors.push_str(text);
            } else {
                continue;
            }
            rest.push_str(text);
            continue;
        }
        for c in text.chars() {
            let c = if c.is_control() { '\u{fffd}' } else { c };
            let size = if c.is_ascii() {
                1
            } else {
                measure_text_width(c.encode_utf8(&mut [0; 4]))
            };
            if column + size > width && column > 0 {
                if !colors.is_empty() {
                    rest.push_str(RESET);
                }
                lines.push(std::mem::replace(&mut rest, colors.clone()));
                column = 0;
            }
            rest.push(c);
            column += size;
        }
    }
    lines.push(rest);
}

#[cfg(test)]
mod tests;
