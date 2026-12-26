//! The interactive view of `tj test`: the test cases on the left, and the texts of one on the right.

use std::{
    io,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
};

use console::{AnsiCodeIterator, Key, Term, measure_text_width, strip_ansi_codes, truncate_str};

use super::{
    Error,
    screen::{
        CTRL_B, CTRL_D, CTRL_F, CTRL_U, Capture, Input, Mouse, Screen, ScrollBar, TICK, fit,
        is_quit, read_inputs,
    },
};
use crate::{
    case::CaseFiles,
    error::Chain,
    parallel, process,
    runner::{self, DIFF_TITLE, Outcome, Runner, Verdict, summary},
    style,
};

/// The lines around the text: the title, the headline of the test case and the keys.
const EXTRA_LINES: usize = 3;
/// The columns before the name of a test case: the cursor and the verdict.
const LABEL_WIDTH: usize = 6;
/// How many bytes of each text to keep and show, as a solution can print gigabytes.
const TEXT_LIMIT: usize = 1 << 20;

enum Event {
    Input(Input),
    /// The test case with the index is running.
    Start(usize),
    Finish(usize, Box<Result<Outcome, runner::Error>>),
}

enum State {
    Waiting,
    Running,
    Done(Outcome),
    Failed(runner::Error),
}

struct View<'a> {
    runner: &'a Runner,
    cases: &'a [CaseFiles],
    states: Vec<State>,
    /// The test case that the user chose. Until then, the first failure is shown.
    chosen: Option<usize>,
    /// The index of the first line of the text on the screen.
    top: usize,
    bar: ScrollBar,
    text: Text,
}

/// The wrapped text of a test case, which is kept as it can be long.
#[derive(Default)]
struct Text {
    /// The index of the test case, whether it has finished, and the width.
    key: Option<(usize, bool, usize)>,
    lines: Vec<String>,
}

/// Runs the test cases and shows them until the user quits, which stops those that still run.
///
/// Returns whether every test case is accepted.
pub(super) fn show(runner: &Runner, cases: &[CaseFiles]) -> Result<bool, Error> {
    if cases.is_empty() {
        return Err(runner::Error::NoCases.into());
    }
    let mut view = View::new(runner, cases);
    let capture = Capture::new().map_err(Error::Terminal)?;
    let term = Term::stdout();
    let (sender, events) = mpsc::channel();
    thread::scope(|scope| {
        let keys = sender.clone();
        scope.spawn(move || {
            read_inputs(|input| keys.send(Event::Input(input)).is_ok());
        });
        scope.spawn(move || {
            let indices: Vec<_> = (0..cases.len()).collect();
            parallel::map(&indices, runner.jobs, |&i| {
                // Nobody listens after the user quits.
                let _ = sender.send(Event::Start(i));
                let mut result = runner.run_case(&cases[i]);
                if let Ok(outcome) = &mut result {
                    let execution = &mut outcome.execution;
                    for output in [&mut execution.stdout, &mut execution.stderr] {
                        // One more byte tells that the rest is missing.
                        output.truncate(TEXT_LIMIT + 1);
                        output.shrink_to_fit();
                    }
                }
                let _ = sender.send(Event::Finish(i, Box::new(result)));
            });
        });

        let mut screen = Screen::default();
        let mut result = Ok(());
        loop {
            let (height, width) = term.size();
            let size = (height.into(), width.into());
            // The keys have to be read until the last one even if drawing fails.
            if result.is_ok() {
                result = screen.show(&term, size, view.draw(size));
            }
            match events.recv_timeout(TICK) {
                Ok(Event::Input(Input::Key(key))) if is_quit(&key) => break,
                Ok(Event::Input(Input::Key(key))) => view.press(&key, page_size(size.0)),
                Ok(Event::Input(Input::Mouse(mouse))) => view.handle(mouse),
                Ok(Event::Start(i)) => view.states[i] = State::Running,
                Ok(Event::Finish(i, result)) => {
                    view.states[i] = match *result {
                        Ok(outcome) => State::Done(outcome),
                        Err(e) => State::Failed(e),
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        println!();
        drop(capture);
        if !view.is_finished() {
            process::kill_children_and_exit(1);
        }
        result
    })
    .map_err(|e: io::Error| Error::Terminal(e))?;
    view.result()
}

fn page_size(height: usize) -> usize {
    height.saturating_sub(EXTRA_LINES).max(1)
}

impl State {
    const fn is_finished(&self) -> bool {
        matches!(self, Self::Done(_) | Self::Failed(_))
    }

    fn is_failure(&self) -> bool {
        match self {
            Self::Done(outcome) => outcome.verdict != Verdict::Accepted,
            Self::Failed(_) => true,
            Self::Waiting | Self::Running => false,
        }
    }

    /// Returns the verdict or what stands for it, padded to three columns.
    fn label(&self) -> String {
        match self {
            Self::Waiting => "   ".to_owned(),
            Self::Running => "...".to_owned(),
            Self::Done(outcome) => outcome.verdict.paint(&fit(&outcome.verdict.to_string(), 3)),
            Self::Failed(_) => style::paint("1;31", "ERR"),
        }
    }
}

impl<'a> View<'a> {
    fn new(runner: &'a Runner, cases: &'a [CaseFiles]) -> Self {
        Self {
            runner,
            cases,
            states: cases.iter().map(|_| State::Waiting).collect(),
            chosen: None,
            top: 0,
            bar: ScrollBar::default(),
            text: Text::default(),
        }
    }

    fn is_finished(&self) -> bool {
        self.states.iter().all(State::is_finished)
    }

    fn result(self) -> Result<bool, Error> {
        let mut is_accepted = true;
        for state in self.states {
            is_accepted &= !state.is_failure();
            if let State::Failed(e) = state {
                return Err(e.into());
            }
        }
        Ok(is_accepted)
    }

    fn selected(&self) -> usize {
        let first_failure = || self.states.iter().position(State::is_failure);
        self.chosen.or_else(first_failure).unwrap_or(0)
    }

    fn press(&mut self, key: &Key, page: usize) {
        let selected = self.selected();
        let last = self.cases.len() - 1;
        let end = self.text.lines.len().saturating_sub(page);
        let half = (page / 2).max(1);
        // The window can grow.
        let top = self.top.min(end);
        let is_failure = |&i: &usize| self.states[i].is_failure();
        let (chosen, top) = match key {
            Key::ArrowDown | Key::Char('j') => ((selected + 1).min(last), None),
            Key::ArrowUp | Key::Char('k') => (selected.saturating_sub(1), None),
            Key::Home | Key::Char('g') => (0, None),
            Key::End | Key::Char('G') => (last, None),
            Key::Char('n') => (
                (selected + 1..=last).find(is_failure).unwrap_or(selected),
                None,
            ),
            Key::Char('N') => (
                (0..selected).rev().find(is_failure).unwrap_or(selected),
                None,
            ),
            Key::PageDown | Key::Char(' ' | CTRL_F) => (selected, Some(top + page)),
            Key::PageUp | Key::Char(CTRL_B) => (selected, Some(top.saturating_sub(page))),
            Key::Char(CTRL_D) => (selected, Some(top + half)),
            Key::Char(CTRL_U) => (selected, Some(top.saturating_sub(half))),
            _ => return,
        };
        self.top = match top {
            Some(top) => top.min(end),
            None if chosen == selected => self.top,
            None => 0,
        };
        self.chosen = Some(chosen);
    }

    fn handle(&mut self, mouse: Mouse) {
        if let Some(top) = self.bar.handle(mouse) {
            self.top = top;
            // Results that arrive later must not replace the text.
            self.chosen = Some(self.selected());
        }
    }

    /// Returns the lines of the screen, whose size is the height and the width.
    fn draw(&mut self, (height, width): (usize, usize)) -> Vec<String> {
        let page = page_size(height);
        let selected = self.selected();
        let names = self.cases.iter().map(|case| measure_text_width(&case.name));
        let list_width = (LABEL_WIDTH + names.max().unwrap_or(0)).min(width / 2);
        // A line separates the columns, and the scroll bar follows the text, each after a space.
        let text_width = width.saturating_sub(list_width + 5).max(1);
        self.wrap(selected, text_width);
        let text = &self.text.lines;
        let top = self.top.min(text.len().saturating_sub(page));
        // The title and the headline are above the text.
        self.bar
            .update((2, list_width + text_width + 4), top, page, text.len());
        let bar = self.bar.draw();

        let rows = page + 1;
        let first = selected
            .saturating_sub(rows / 2)
            .min(self.cases.len().saturating_sub(rows));
        let body = (0..rows).map(|row| {
            let i = first + row;
            let name = self.cases.get(i).map_or_else(String::new, |case| {
                let cursor = if i == selected { ">" } else { " " };
                let name = if i == selected {
                    style::bold(&case.name)
                } else {
                    case.name.clone()
                };
                format!("{cursor} {} {name}", self.states[i].label())
            });
            let text = if row == 0 {
                self.headline(selected)
            } else {
                let line = text.get(top + row - 1).map_or("", String::as_str);
                match bar[row - 1] {
                    ' ' => line.to_owned(),
                    bar => format!("{} {bar}", fit(line, text_width)),
                }
            };
            format!("{} │ {text}", fit(&name, list_width))
        });

        let mut lines = vec![self.title()];
        lines.extend(body);
        lines.push(
            "j/k: case  n/N: failure  g/G: ends  space/^B: page  ^D/^U: half  q: quit".to_owned(),
        );
        lines.truncate(height);
        lines
            .iter()
            .map(|line| truncate_str(line, width, "").into_owned())
            .collect()
    }

    fn title(&self) -> String {
        let outcomes = self.states.iter().filter_map(|state| match state {
            State::Done(outcome) => Some(outcome.measurements()),
            _ => None,
        });
        let outcomes: Vec<_> = outcomes.collect();
        if outcomes.len() == self.cases.len() {
            return summary(&self.runner.title, &outcomes);
        }
        let count = |f: fn(&State) -> bool| self.states.iter().filter(|state| f(state)).count();
        let failed = count(State::is_failure);
        let text = format!(
            "{}/{} finished, {failed} failed",
            count(State::is_finished),
            self.cases.len()
        );
        if failed > 0 { style::red(&text) } else { text }
    }

    fn headline(&self, i: usize) -> String {
        let name = &self.cases[i].name;
        match &self.states[i] {
            State::Waiting => format!("{name} is waiting"),
            State::Running => format!("{name} is running"),
            State::Done(outcome) => outcome.headline(name),
            State::Failed(_) => format!("{} {name}", style::paint("1;31", "ERR")),
        }
    }

    /// Prepares the text of a test case, unless it is there already.
    fn wrap(&mut self, i: usize, width: usize) {
        let key = Some((i, self.states[i].is_finished(), width));
        if self.text.key == key {
            return;
        }
        let sections = match &self.states[i] {
            State::Waiting | State::Running => Ok(vec![]),
            State::Done(outcome) => self
                .runner
                .sections(&self.cases[i], outcome)
                .map_err(|e| Chain(&e).to_string()),
            State::Failed(e) => Err(Chain(e).to_string()),
        };
        let sections = sections.unwrap_or_else(|error| vec![("error:", error)]);
        let mut lines = vec![];
        for (title, text) in sections {
            lines.push(style::bold(title));
            for line in cut(&text).trim_end().lines() {
                if title == DIFF_TITLE {
                    wrap(line, width, &mut lines);
                } else {
                    wrap(&strip_ansi_codes(line), width, &mut lines);
                }
            }
            if text.len() > TEXT_LIMIT {
                lines.push(style::bold("(the rest is not shown)"));
            }
        }
        self.text = Text { key, lines };
    }
}

/// Returns the start of a text that is too long to show.
fn cut(text: &str) -> &str {
    &text[..text.floor_char_boundary(TEXT_LIMIT)]
}

/// Splits a line up to the width, without anything that would move the cursor.
///
/// Each part has the colors of its own, so that it can be shown without the others.
fn wrap(line: &str, width: usize, lines: &mut Vec<String>) {
    const RESET: &str = "\x1b[0m";
    let line = line.replace('\t', "    ");
    let mut rest = String::new();
    let mut column = 0;
    let mut color = "";
    for (text, is_code) in AnsiCodeIterator::new(&line) {
        if is_code {
            rest.push_str(text);
            color = if text == RESET { "" } else { text };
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
                if !color.is_empty() {
                    rest.push_str(RESET);
                }
                lines.push(std::mem::replace(&mut rest, color.to_owned()));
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
