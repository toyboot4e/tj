//! The interactive view of `tj verify`: a tree of the files and their test cases on the left, and what
//! one of them printed on the right.

use std::{
    iter,
    ops::Range,
    panic::resume_unwind,
    path::{Path, PathBuf},
    sync::mpsc::{self, RecvTimeoutError, Sender},
    thread,
};

use console::{Alignment, Key, Term, measure_text_width, pad_str};

use crate::{
    case::CaseFiles,
    cli::{
        Error,
        columns::{Columns, Frame, List, page_size, wrap},
        results::{State, TEXT_LIMIT, cut},
        screen::{Capture, Input, Messages, Mouse, Screen, TICK, fit, is_quit, read_inputs},
    },
    config::Config,
    http::Client,
    parallel::{self, Slots},
    process,
    runner::{self, Runner, summary},
    style,
    verify::{self, Observer, Options, Outcome, Summary},
};

/// The columns before the name of a test case, which has a deeper indent than a file.
const LABEL_WIDTH: usize = 8;
/// The columns of the cursor and a space.
const CURSOR_WIDTH: usize = 2;
/// How many bytes to keep of each output that is not worth more, as a library can have thousands of
/// test cases.
const SHORT_LIMIT: usize = 1 << 12;
/// How many bytes to keep of all outputs, before even those of failures are cut to [`SHORT_LIMIT`].
const TOTAL_LIMIT: usize = 1 << 28;

/// The index of a file, and that of a test case in it unless the file itself is meant.
type Position = (usize, Option<usize>);

enum Event {
    Input(Input),
    /// Something happened to the file with the index.
    File(usize, Change),
}

enum Change {
    Start,
    Log(String),
    /// A solution is about to run on test cases. A file can have several, but one after another.
    Suite(Box<Runner>, Vec<CaseFiles>),
    /// The test case with the index in the last suite is running.
    StartCase(usize),
    FinishCase(usize, Box<State>),
    Finish(Outcome),
}

/// Sends what happens to the view. Nobody listens after the user quits.
struct Reporter(Sender<Event>);

impl Reporter {
    fn send(&self, file: usize, change: Change) {
        let _ = self.0.send(Event::File(file, change));
    }
}

impl Observer for Reporter {
    fn shares_terminal(&self) -> bool {
        false
    }

    fn start(&self, file: usize) {
        self.send(file, Change::Start);
    }

    fn log(&self, file: usize, text: &str) {
        self.send(file, Change::Log(text.to_owned()));
    }

    fn run_cases(
        &self,
        file: usize,
        runner: &Runner,
        cases: &[CaseFiles],
        slots: &Slots,
    ) -> Result<bool, runner::Error> {
        if cases.is_empty() {
            return Err(runner::Error::NoCases);
        }
        let suite = Change::Suite(Box::new(runner.clone()), cases.to_owned());
        self.send(file, suite);
        let indexed: Vec<_> = cases.iter().enumerate().collect();
        let results = parallel::map(&indexed, runner.jobs, |&(i, case)| {
            slots.run(|| {
                self.send(file, Change::StartCase(i));
                let state = State::run(runner, case);
                let result = match &state {
                    State::Done(outcome) => Some(outcome.measurements()),
                    _ => None,
                };
                let is_accepted = !state.is_failure();
                self.send(file, Change::FinishCase(i, Box::new(state)));
                (result, is_accepted)
            })
        });
        // The test cases show their errors themselves.
        let measurements: Option<Vec<_>> = results.iter().map(|(result, _)| *result).collect();
        if let Some(measurements) = measurements {
            self.log(
                file,
                &format!("{}\n", summary(&runner.title, &measurements)),
            );
        }
        Ok(results.iter().all(|&(_, is_accepted)| is_accepted))
    }

    fn finish(&self, file: usize, outcome: Outcome) {
        self.send(file, Change::Finish(outcome));
    }
}

enum Progress {
    Waiting,
    Running,
    Finished(Outcome),
}

/// The test cases that a solution runs on in one go.
struct Suite {
    runner: Runner,
    cases: Range<usize>,
    /// Where the log was when it started.
    log_start: usize,
}

struct Case {
    /// The index of the suite that it belongs to.
    suite: usize,
    files: CaseFiles,
    state: State,
    /// Whether its outputs are longer than [`SHORT_LIMIT`] and lost the rest.
    is_cut: bool,
}

struct File<'a> {
    path: &'a Path,
    progress: Progress,
    log: String,
    suites: Vec<Suite>,
    cases: Vec<Case>,
    is_open: bool,
}

struct View<'a> {
    files: Vec<File<'a>>,
    /// What the user chose. Until then, the first failure is shown, or else what is running.
    chosen: Option<Position>,
    /// Shows a diff instead of the output and the expected output.
    is_diff: bool,
    columns: Columns,
    /// What the text in the columns depends on: what is selected, how far it is, the width, and
    /// whether it has a diff. The text is kept as it can be long.
    key: Option<(Position, usize, usize, bool)>,
    /// The size of all outputs of test cases.
    kept: usize,
    /// The last message that belongs to no file.
    message: String,
}

/// Verifies files and shows them until the user quits, which stops the programs that still run. Then
/// prints the summary for the command.
///
/// Returns whether every file passed.
pub(super) fn show(
    config: &Config,
    client: &Client,
    paths: &[PathBuf],
    options: Options,
    command: &str,
) -> Result<bool, Error> {
    let mut view = View::new(paths);
    let capture = Capture::new().map_err(Error::Terminal)?;
    let mut messages = Messages::new().map_err(Error::Terminal)?;
    let term = Term::stdout();
    let (sender, events) = mpsc::channel();
    thread::scope(|scope| {
        let reporter = Reporter(sender.clone());
        scope.spawn(move || {
            read_inputs(|input| sender.send(Event::Input(input)).is_ok());
        });
        let worker =
            scope.spawn(move || verify::run(config, client, paths.to_owned(), options, &reporter));

        let mut screen = Screen::default();
        let mut result = Ok(());
        'view: loop {
            let (height, width) = term.size();
            let size = (height.into(), width.into());
            // The keys have to be read until the last one even if drawing fails.
            if result.is_ok() {
                result = messages.last().and_then(|message| {
                    view.message = message;
                    screen.show(&term, size, view.draw(size))
                });
            }
            let first = match events.recv_timeout(TICK) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            // Many test cases can finish while the screen is drawn once.
            for event in iter::once(first).chain(events.try_iter()) {
                match event {
                    Event::Input(Input::Key(key)) if is_quit(&key) => break 'view,
                    Event::Input(Input::Key(key)) => view.press(&key, page_size(size.0)),
                    Event::Input(Input::Mouse(mouse)) => view.handle(mouse),
                    Event::File(file, change) => view.update(file, change),
                }
            }
        }
        println!();
        drop(capture);
        eprint!("{}", messages.finish().unwrap_or_default());
        if !view.is_finished() && !worker.is_finished() {
            view.summary().show(command);
            process::kill_children_and_exit(1);
        }
        let summary = worker.join().unwrap_or_else(|panic| resume_unwind(panic))?;
        summary.show(command);
        result.map_err(Error::Terminal)?;
        Ok(summary.succeeded())
    })
}

impl Case {
    fn texts(&self, runner: &Runner, is_diff: bool, width: usize) -> Vec<String> {
        let mut lines = vec![];
        if self.is_cut {
            let note = "(only the start of each output is kept, as they are long)";
            wrap(&style::dim(note), width, &mut lines);
        }
        lines.extend(self.state.texts(runner, &self.files, is_diff, width));
        lines
    }
}

impl<'a> File<'a> {
    const fn new(path: &'a Path) -> Self {
        Self {
            path,
            progress: Progress::Waiting,
            log: String::new(),
            suites: vec![],
            cases: vec![],
            is_open: false,
        }
    }

    const fn is_failure(&self) -> bool {
        matches!(
            self.progress,
            Progress::Finished(Outcome::Failed | Outcome::CompileError)
        )
    }

    /// Returns the indices of the test cases that failed.
    fn failures(&self) -> impl Iterator<Item = usize> {
        let cases = self.cases.iter().enumerate();
        cases.filter_map(|(i, case)| case.state.is_failure().then_some(i))
    }

    /// Returns a mark that tells whether there are test cases to see, and the result.
    fn label(&self, is_open: bool) -> String {
        let mark = match (self.cases.is_empty(), is_open) {
            (true, _) => " ",
            (false, true) => "▾",
            (false, false) => "▸",
        };
        let result = match self.progress {
            Progress::Waiting => style::dim("WJ "),
            Progress::Running => style::paint("1;36", "RUN"),
            Progress::Finished(Outcome::Verified) => style::paint("1;32", "AC "),
            Progress::Finished(Outcome::Unchanged) => style::green("AC "),
            Progress::Finished(Outcome::Ignored) => style::dim("-  "),
            Progress::Finished(Outcome::Skipped) => style::red("-  "),
            Progress::Finished(Outcome::CompileError) => format!("{} ", style::compile_error()),
            Progress::Finished(Outcome::Failed) => self.failures().next().map_or_else(
                || style::paint("1;31", "ERR"),
                |i| self.cases[i].state.label(),
            ),
        };
        format!("{} {result} ", style::dim(mark))
    }

    fn headline(&self) -> String {
        let path = self.path.display();
        let state = match self.progress {
            Progress::Waiting => return format!("{path} is waiting"),
            Progress::Running => return format!("{path} is running{}", self.count()),
            Progress::Finished(Outcome::Verified) => "passed",
            Progress::Finished(Outcome::Unchanged) => "passed before",
            Progress::Finished(Outcome::Ignored) => "is ignored",
            Progress::Finished(Outcome::Failed) => "failed",
            Progress::Finished(Outcome::CompileError) => {
                return format!("{} {} {path}", style::BAD, style::compile_error());
            }
            Progress::Finished(Outcome::Skipped) => "did not run",
        };
        let emoji = match self.progress {
            Progress::Finished(Outcome::Verified | Outcome::Unchanged) => style::GOOD,
            Progress::Finished(Outcome::Ignored) => style::NOTE,
            _ => style::BAD,
        };
        format!("{emoji} {path} {state}{}", self.count())
    }

    /// Tells how many of the test cases have finished, if there are any.
    fn count(&self) -> String {
        let total = self.cases.len();
        let finished = self.cases.iter().filter(|case| case.state.is_finished());
        match finished.count() {
            _ if total == 0 => String::new(),
            count if count == total => style::dim(&format!(" · {total} cases")),
            count => style::dim(&format!(" · {count}/{total} cases")),
        }
    }

    /// Returns the test cases of the last suite.
    fn last_suite(&mut self) -> &mut [Case] {
        let cases = self.suites.last().map_or(0..0, |suite| suite.cases.clone());
        &mut self.cases[cases]
    }

    /// Returns a line for each test case of a suite, with its time and memory in columns.
    fn results(&self, suite: &Suite) -> Vec<String> {
        let cases = &self.cases[suite.cases.clone()];
        let usages = cases.iter().map(|case| match &case.state {
            State::Done(outcome) => outcome.measurements().usage(),
            _ => String::new(),
        });
        let usages: Vec<_> = usages.collect();
        let names = cases.iter().map(|case| case.files.file.as_str());
        let name_width = names.map(measure_text_width).max().unwrap_or(0);
        let usage_width = usages.iter().map(|usage| measure_text_width(usage)).max();
        let usage_width = usage_width.unwrap_or(0);
        let rows = cases.iter().zip(&usages).map(|(case, usage)| {
            let label = case.state.label();
            let name = fit(&case.files.file, name_width);
            let usage = pad_str(usage, usage_width, Alignment::Right, None);
            format!("{label} {name}  {}", style::dim(&usage))
        });
        rows.collect()
    }

    /// Returns the lines of the log with the result of every test case and what the first failure
    /// printed, or why there is nothing.
    fn texts(&self, is_diff: bool, width: usize) -> Vec<String> {
        let mut lines = vec![];
        let log = cut(&self.log);
        let mut end = 0;
        for suite in &self.suites {
            let start = suite.log_start.min(log.len());
            for line in log[end..start]
                .lines()
                .map(str::to_owned)
                .chain(self.results(suite))
            {
                wrap(&line, width, &mut lines);
            }
            end = start;
        }
        for line in log[end..].trim_end().lines() {
            wrap(line, width, &mut lines);
        }
        if self.log.len() > TEXT_LIMIT {
            lines.push(style::dim("(the rest is not shown)"));
        }
        if let Some(i) = self.failures().next() {
            let case = &self.cases[i];
            lines.push(String::new());
            let headline = case.state.headline(&self.case_name(i));
            wrap(&headline, width, &mut lines);
            lines.extend(case.texts(&self.suites[case.suite].runner, is_diff, width));
        }
        let note = match self.progress {
            Progress::Finished(Outcome::Unchanged) => {
                "Nothing has changed since this file passed. Run it again with --force."
            }
            Progress::Finished(Outcome::Skipped) => "The time was up before this file started.",
            _ => return lines,
        };
        wrap(&style::dim(note), width, &mut lines);
        lines
    }

    /// Returns the name of a test case, with the environment if the file has several.
    fn case_name(&self, i: usize) -> String {
        let case = &self.cases[i];
        let title = &self.suites[case.suite].runner.title;
        let path = self.path.display().to_string();
        let environment = title.strip_prefix(&path).and_then(|t| t.strip_prefix(", "));
        environment.map_or_else(
            || case.files.file.clone(),
            |environment| format!("{} · {environment}", case.files.file),
        )
    }
}

impl<'a> View<'a> {
    fn new(paths: &'a [PathBuf]) -> Self {
        Self {
            files: paths.iter().map(|path| File::new(path)).collect(),
            chosen: None,
            is_diff: false,
            columns: Columns::default(),
            key: None,
            kept: 0,
            message: String::new(),
        }
    }

    fn update(&mut self, file: usize, change: Change) {
        let file = &mut self.files[file];
        match change {
            Change::Start => file.progress = Progress::Running,
            // One more byte tells that the rest is missing.
            Change::Log(text) if file.log.len() <= TEXT_LIMIT => file.log.push_str(&text),
            Change::Log(_) => {}
            Change::Suite(runner, cases) => {
                let start = file.cases.len();
                let suite = file.suites.len();
                file.cases.extend(cases.into_iter().map(|files| Case {
                    suite,
                    files,
                    state: State::Waiting,
                    is_cut: false,
                }));
                file.suites.push(Suite {
                    runner: *runner,
                    cases: start..file.cases.len(),
                    log_start: file.log.len(),
                });
            }
            Change::StartCase(i) => {
                file.last_suite()[i].state = State::Running;
            }
            Change::FinishCase(i, mut state) => {
                let is_worth_more = state.is_failure() && self.kept < TOTAL_LIMIT;
                let is_cut = !is_worth_more && state.limit(SHORT_LIMIT);
                if let State::Done(outcome) = &*state {
                    self.kept += outcome.execution.stdout.len() + outcome.execution.stderr.len();
                }
                let case = &mut file.last_suite()[i];
                case.state = *state;
                case.is_cut = is_cut;
            }
            Change::Finish(outcome) => file.progress = Progress::Finished(outcome),
        }
    }

    fn is_finished(&self) -> bool {
        let mut files = self.files.iter();
        files.all(|file| matches!(file.progress, Progress::Finished(_)))
    }

    /// Sums up the files, where those that have not finished count as not run.
    fn summary(&self) -> Summary {
        let outcomes = self.files.iter().map(|file| {
            let outcome = match file.progress {
                Progress::Finished(outcome) => outcome,
                Progress::Waiting | Progress::Running => Outcome::Skipped,
            };
            (file.path.to_owned(), outcome)
        });
        outcomes.collect()
    }

    /// Returns the test cases that failed, and the files that failed without any, in order.
    fn failures(&self) -> impl DoubleEndedIterator<Item = Position> {
        let failures = self.files.iter().enumerate().flat_map(|(i, file)| {
            let mut failures: Vec<_> = file.failures().map(|case| (i, Some(case))).collect();
            if failures.is_empty() && file.is_failure() {
                failures.push((i, None));
            }
            failures
        });
        failures.collect::<Vec<_>>().into_iter()
    }

    fn selected(&self) -> Position {
        let is_running = |file: &File<'_>| matches!(file.progress, Progress::Running);
        self.chosen
            .or_else(|| self.failures().next())
            .or_else(|| Some((self.files.iter().position(is_running)?, None)))
            .unwrap_or((0, None))
    }

    /// Tells whether the test cases of a file are listed, which a selected one always is.
    fn is_open(&self, file: usize, selected: Position) -> bool {
        self.files[file].is_open || (selected.0 == file && selected.1.is_some())
    }

    fn rows(&self, selected: Position) -> Vec<Position> {
        let mut rows = vec![];
        for (i, file) in self.files.iter().enumerate() {
            rows.push((i, None));
            if self.is_open(i, selected) {
                rows.extend((0..file.cases.len()).map(|case| (i, Some(case))));
            }
        }
        rows
    }

    fn press(&mut self, key: &Key, page: usize) {
        let selected = self.selected();
        let (i, case) = selected;
        let target = match key {
            Key::Char('l') | Key::ArrowRight | Key::Enter => {
                let file = &mut self.files[i];
                let has_cases = !file.cases.is_empty();
                if case.is_none() && file.is_open && has_cases {
                    (i, Some(0))
                } else {
                    file.is_open |= has_cases;
                    selected
                }
            }
            Key::Char('h') | Key::ArrowLeft => {
                self.files[i].is_open = false;
                (i, None)
            }
            Key::Char('n') => {
                let next = self.failures().find(|&failure| failure > selected);
                next.unwrap_or(selected)
            }
            Key::Char('N') => {
                let previous = self.failures().rfind(|&failure| failure < selected);
                previous.unwrap_or(selected)
            }
            Key::Char('J') if i + 1 < self.files.len() => (i + 1, None),
            Key::Char('K') if case.is_none() => (i.saturating_sub(1), None),
            Key::Char('K') => (i, None),
            Key::Char('d') => {
                self.is_diff = !self.is_diff;
                selected
            }
            _ => {
                let rows = self.rows(selected);
                let row = rows.iter().position(|&row| row == selected).unwrap_or(0);
                let Some(row) = self.columns.press(key, page, row, rows.len()) else {
                    return;
                };
                rows[row]
            }
        };
        if target != selected {
            self.columns.top = 0;
        }
        // The list must not lose rows when the selection leaves a file that it opened.
        let is_closed = matches!(key, Key::Char('h') | Key::ArrowLeft);
        for (file, case) in [selected, target] {
            self.files[file].is_open |= case.is_some() && !is_closed;
        }
        // Results that arrive later must not replace the text.
        self.chosen = Some(target);
    }

    fn handle(&mut self, mouse: Mouse) {
        if self.columns.handle(mouse) {
            self.chosen = Some(self.selected());
        }
    }

    /// Returns the lines of the screen, whose size is the height and the width.
    fn draw(&mut self, size: (usize, usize)) -> Vec<String> {
        let selected = self.selected();
        let rows = self.rows(selected);
        let name_width = (size.1 / 2).saturating_sub(CURSOR_WIDTH + LABEL_WIDTH);
        let names: Vec<_> = rows
            .iter()
            .map(|&(i, case)| {
                let file = &self.files[i];
                case.map_or_else(
                    // The indent of files is smaller.
                    || end_of(&file.path.display().to_string(), name_width + 2),
                    |case| file.case_name(case),
                )
            })
            .collect();
        let list = List {
            names: names.iter().map(String::as_str).collect(),
            label_width: LABEL_WIDTH,
            selected: rows.iter().position(|&row| row == selected).unwrap_or(0),
        };
        self.wrap(selected, list.text_width(size.1));
        let file = &self.files[selected.0];
        let headline = selected.1.map_or_else(
            || file.headline(),
            |case| file.cases[case].state.headline(&file.case_name(case)),
        );
        let frame = Frame {
            title: self.title(),
            headline,
            keys: &[
                ("j/k", "move"),
                ("h/l", "fold"),
                ("n/N", "failure"),
                ("d", if self.is_diff { "outputs" } else { "diff" }),
                ("q", "quit"),
                ("J/K", "file"),
                ("space/^B", "page"),
                ("^D/^U", "half"),
                ("g/G", "ends"),
            ],
        };
        let labels = rows.iter().map(|&(i, case)| {
            let file = &self.files[i];
            case.map_or_else(
                || file.label(self.is_open(i, selected)),
                |case| format!("    {} ", file.cases[case].state.label()),
            )
        });
        let labels: Vec<_> = labels.collect();
        self.columns
            .draw(size, &list, |row| labels[row].clone(), &frame)
    }

    fn title(&self) -> String {
        if self.is_finished() {
            return self.summary().counts();
        }
        let count = |f: fn(&File<'_>) -> bool| self.files.iter().filter(|file| f(file)).count();
        let finished = count(|file| matches!(file.progress, Progress::Finished(_)));
        let failed = count(|file| file.is_failure() || file.failures().next().is_some());
        let total = self.files.len();
        let text = format!("{finished}/{total} files finished, {failed} failed");
        let text = if failed > 0 { style::red(&text) } else { text };
        if self.message.is_empty() {
            text
        } else {
            format!("{text} {}", style::dim(&format!("· {}", self.message)))
        }
    }

    /// Prepares the text of what is selected, unless it is there already.
    fn wrap(&mut self, selected: Position, width: usize) {
        let file = &self.files[selected.0];
        let case = selected.1.map(|case| &file.cases[case]);
        let progress = case.map_or_else(
            || {
                let finished = file.cases.iter().filter(|case| case.state.is_finished());
                let changes = file.log.len() + file.cases.len() + finished.count();
                2 * changes + usize::from(matches!(file.progress, Progress::Finished(_)))
            },
            |case| usize::from(case.state.is_finished()),
        );
        let key = Some((selected, progress, width, self.is_diff));
        if self.key == key {
            return;
        }
        self.columns.lines = case.map_or_else(
            || file.texts(self.is_diff, width),
            |case| case.texts(&file.suites[case.suite].runner, self.is_diff, width),
        );
        self.key = key;
    }
}

/// Cuts the start of a path that is too long, as its end tells more.
fn end_of(path: &str, width: usize) -> String {
    if measure_text_width(path) <= width {
        return path.to_owned();
    }
    let mut starts = path.char_indices().map(|(start, _)| start);
    let end = starts.find(|&start| measure_text_width(&path[start..]) < width);
    format!("…{}", end.map_or("", |start| &path[start..]))
}

#[cfg(test)]
mod tests;
