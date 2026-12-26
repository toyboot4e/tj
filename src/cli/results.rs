//! The interactive view of `tj test`: the test cases on the left, and the texts of one on the right.

use std::{
    io,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
};

use console::{Key, Term, strip_ansi_codes};

use super::{
    Error,
    columns::{Columns, Frame, List, page_size, wrap},
    screen::{Capture, Input, Mouse, Screen, TICK, fit, is_quit, read_inputs},
};
use crate::{
    case::CaseFiles,
    error::Chain,
    parallel, process,
    runner::{self, DIFF_TITLE, Display, Outcome, Runner, Verdict, heading, summary},
    style,
};

/// The columns of a verdict and a space.
const LABEL_WIDTH: usize = 4;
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
    /// Shows a diff instead of the output and the expected output.
    is_diff: bool,
    columns: Columns,
    /// The index of the test case whose text is in the columns, whether it has finished, the width,
    /// and whether it has a diff. The text is kept as it can be long.
    key: Option<(usize, bool, usize, bool)>,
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
            // AtCoder calls this "waiting for judging".
            Self::Waiting | Self::Running => style::dim("WJ "),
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
            is_diff: runner.display == Display::Diff,
            columns: Columns::default(),
            key: None,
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
        let count = self.cases.len();
        let is_failure = |&i: &usize| self.states[i].is_failure();
        let failure = match key {
            Key::Char('n') => (selected + 1..count).find(is_failure),
            Key::Char('N') => (0..selected).rev().find(is_failure),
            Key::Char('d') => {
                self.is_diff = !self.is_diff;
                // Results that arrive later must not replace the text.
                self.chosen = Some(selected);
                return;
            }
            _ => {
                let chosen = self.columns.press(key, page, selected, count);
                self.chosen = chosen.or(self.chosen);
                return;
            }
        };
        let chosen = failure.unwrap_or(selected);
        self.chosen = Some(self.columns.select(selected, chosen));
    }

    fn handle(&mut self, mouse: Mouse) {
        if self.columns.handle(mouse) {
            // Results that arrive later must not replace the text.
            self.chosen = Some(self.selected());
        }
    }

    /// Returns the lines of the screen, whose size is the height and the width.
    fn draw(&mut self, size: (usize, usize)) -> Vec<String> {
        let selected = self.selected();
        let list = List {
            names: self.cases.iter().map(|case| case.name.as_str()).collect(),
            label_width: LABEL_WIDTH,
            selected,
        };
        self.wrap(selected, list.text_width(size.1));
        let frame = Frame {
            title: self.title(),
            headline: self.headline(selected),
            keys: &[
                ("j/k", "case"),
                ("n/N", "failure"),
                ("d", if self.is_diff { "outputs" } else { "diff" }),
                ("q", "quit"),
                ("space/^B", "page"),
                ("^D/^U", "half"),
                ("g/G", "ends"),
            ],
        };
        let label = |i: usize| format!("{} ", self.states[i].label());
        self.columns.draw(size, &list, label, &frame)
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
        let key = Some((i, self.states[i].is_finished(), width, self.is_diff));
        if self.key == key {
            return;
        }
        let sections = match &self.states[i] {
            State::Waiting | State::Running => Ok(vec![]),
            State::Done(outcome) => self
                .runner
                .sections(&self.cases[i], outcome, self.is_diff)
                .map_err(|e| Chain(&e).to_string()),
            State::Failed(e) => Err(Chain(e).to_string()),
        };
        let sections = sections.unwrap_or_else(|error| vec![("error", error)]);
        let mut lines = vec![];
        for (title, text) in sections {
            lines.push(heading(title));
            for line in cut(&text).trim_end().lines() {
                if title == DIFF_TITLE {
                    wrap(line, width, &mut lines);
                } else {
                    wrap(&strip_ansi_codes(line), width, &mut lines);
                }
            }
            if text.len() > TEXT_LIMIT {
                lines.push(style::dim("(the rest is not shown)"));
            }
        }
        self.columns.lines = lines;
        self.key = key;
    }
}

/// Returns the start of a text that is too long to show.
fn cut(text: &str) -> &str {
    &text[..text.floor_char_boundary(TEXT_LIMIT)]
}

#[cfg(test)]
mod tests;
