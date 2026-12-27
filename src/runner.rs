use std::{
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

use thiserror::Error;

use self::diff::Diff;
use crate::{
    case::{self, CaseFiles, Format},
    compare::{Comparator, Mismatch, Mode},
    files,
    parallel::{self, InOrder, Slots},
    process::{self, Execution, Stdio},
    style,
};

mod diff;

/// The name of the checker that is saved along with test cases if the problem has one.
pub const CHECKER: &str = if cfg!(windows) {
    "checker.exe"
} else {
    "checker"
};

const HEAD_LINES: usize = 20;
const TAIL_LINES: usize = 10;
const LINE_LENGTH: usize = 200;
/// Shorter outputs are easy to compare without a diff.
const MIN_DIFF_LINES: usize = 3;
/// How much of the lines must match to show a diff without being asked, from 0 to 1.
const MIN_DIFF_RATIO: f32 = 0.5;
/// The title of diffs, which are the only texts with colors.
pub const DIFF_TITLE: &str = "diff";
const MEGABYTE: u64 = 1_000_000;

#[derive(Debug, Error)]
pub enum Error {
    #[error("no test cases found")]
    NoCases,
    #[error(transparent)]
    File(#[from] files::Error),
    #[error(transparent)]
    Process(#[from] process::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Accepted,
    WrongAnswer,
    RuntimeError,
    TimeLimitExceeded,
    MemoryLimitExceeded,
}

impl fmt::Display for Verdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Accepted => "AC",
            Self::WrongAnswer => "WA",
            Self::RuntimeError => "RE",
            Self::TimeLimitExceeded => "TLE",
            Self::MemoryLimitExceeded => "MLE",
        })
    }
}

impl Verdict {
    const ALL: [Self; 5] = [
        Self::Accepted,
        Self::WrongAnswer,
        Self::RuntimeError,
        Self::TimeLimitExceeded,
        Self::MemoryLimitExceeded,
    ];

    /// Makes a text bold, and colors it like AtCoder: green if the solution is accepted, or else yellow.
    #[must_use]
    pub fn paint(self, text: &str) -> String {
        let code = if self == Self::Accepted {
            "1;32"
        } else {
            "1;33"
        };
        style::paint(code, text)
    }

    /// Does the same as [`Verdict::paint`], but fills the background.
    fn badge(self, text: &str) -> String {
        let code = if self == Self::Accepted {
            "1;7;32"
        } else {
            "1;7;33"
        };
        style::paint(code, text)
    }

    /// Returns an emoji that takes two columns.
    const fn emoji(self) -> &'static str {
        match self {
            Self::Accepted => style::GOOD,
            Self::WrongAnswer => style::BAD,
            Self::RuntimeError => "💥",
            Self::TimeLimitExceeded => "⏰",
            Self::MemoryLimitExceeded => "💾",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    /// Shorten texts, and show a diff if it explains a wrong answer better than both outputs.
    #[default]
    Summary,
    /// Show inputs and outputs in full.
    All,
    Diff,
}

/// The result of running a solution on a test case.
#[derive(Debug)]
pub struct Outcome {
    pub verdict: Verdict,
    pub execution: Execution,
    /// The exit status of a solution that failed, or what the checker prints.
    pub notes: String,
}

/// The part of an [`Outcome`] that a summary needs.
#[derive(Debug, Clone, Copy)]
pub struct Measurements {
    pub verdict: Verdict,
    pub elapsed: Duration,
    /// Peak memory usage in bytes.
    pub memory: u64,
}

impl Measurements {
    fn is_accepted(&self) -> bool {
        self.verdict == Verdict::Accepted
    }

    /// Shows the time and the memory.
    #[must_use]
    pub fn usage(&self) -> String {
        measured(self.elapsed, self.memory)
    }
}

impl Outcome {
    #[must_use]
    pub const fn measurements(&self) -> Measurements {
        Measurements {
            verdict: self.verdict,
            elapsed: self.execution.elapsed,
            memory: self.execution.memory,
        }
    }

    /// Shows the verdict, the name of the test case, the time and the memory in one line.
    #[must_use]
    pub fn headline(&self, name: &str) -> String {
        let label = self.verdict.paint(&self.verdict.to_string());
        let emoji = self.verdict.emoji();
        let measured = style::dim(&self.measurements().usage());
        format!("{emoji} {label} {name}  {measured}")
    }
}

/// Runs a solution against test cases.
#[derive(Debug, Clone, Default)]
pub struct Runner {
    /// What is tested, for the summary.
    pub title: String,
    pub command: Vec<String>,
    pub comparator: Comparator,
    /// A command that takes the input, the actual output and the expected output as files.
    pub checker: Option<Vec<String>>,
    pub time_limit: Option<Duration>,
    /// Memory limit in megabytes.
    pub memory_limit: Option<u64>,
    pub jobs: usize,
    pub display: Display,
    pub silent: bool,
}

impl Runner {
    /// Runs the solution, reports the results on stderr in the order of the test cases, and returns
    /// whether every test case is accepted.
    ///
    /// # Errors
    ///
    /// Fails if there are no test cases, if a file cannot be read, or if a program cannot be
    /// started.
    pub fn run(&self, cases: &[CaseFiles]) -> Result<bool, Error> {
        self.run_in(cases, &Slots::new(self.jobs), &|report| eprint!("{report}"))
    }

    /// Does the same as [`Runner::run`], but shares `slots` with others and passes reports to `log`.
    ///
    /// # Errors
    ///
    /// Fails if there are no test cases, if a file cannot be read, or if a program cannot be
    /// started.
    pub fn run_in(
        &self,
        cases: &[CaseFiles],
        slots: &Slots,
        log: &(dyn Fn(&str) + Sync),
    ) -> Result<bool, Error> {
        if cases.is_empty() {
            return Err(Error::NoCases);
        }
        let printer = InOrder::new(log);
        let indexed: Vec<_> = cases.iter().enumerate().collect();
        let results = parallel::map(&indexed, self.jobs, |&(i, case)| {
            let result = slots.run(|| {
                let outcome = self.run_case(case)?;
                let report = self.report(case, &outcome)?;
                Ok((outcome, report))
            });
            if let Ok((_, report)) = &result {
                printer.write(i, report);
            }
            printer.finish(i);
            result.map(|(outcome, _)| outcome.measurements())
        })
        .into_iter()
        .collect::<Result<Vec<_>, Error>>()?;

        log(&format!("{}\n", summary(&self.title, &results)));
        Ok(results.iter().all(Measurements::is_accepted))
    }

    /// Runs the solution on a test case.
    ///
    /// # Errors
    ///
    /// Fails if a file cannot be read, or if a program cannot be started.
    pub fn run_case(&self, case: &CaseFiles) -> Result<Outcome, Error> {
        let input = files::open(&case.input)?;
        let execution = process::execute(&self.command, input.into(), self.time_limit)?;
        let expected = case.output.as_deref().map(files::read).transpose()?;

        let mut notes = String::new();
        let verdict = if execution.timed_out {
            Verdict::TimeLimitExceeded
        } else if self
            .memory_limit
            .is_some_and(|limit| execution.memory > limit * MEGABYTE)
        {
            Verdict::MemoryLimitExceeded
        } else if !execution.status.success() {
            notes = format!("{}\n", execution.status);
            Verdict::RuntimeError
        } else if self.is_accepted(case, &execution.stdout, expected.as_deref(), &mut notes)? {
            Verdict::Accepted
        } else {
            Verdict::WrongAnswer
        };

        Ok(Outcome {
            verdict,
            execution,
            notes,
        })
    }

    fn is_accepted(
        &self,
        case: &CaseFiles,
        actual: &[u8],
        expected: Option<&[u8]>,
        notes: &mut String,
    ) -> Result<bool, Error> {
        let Some(checker) = &self.checker else {
            return Ok(expected.is_none_or(|expected| self.comparator.matches(actual, expected)));
        };
        let actual_file = files::temporary(actual)?;
        let mut argv = checker.clone();
        argv.push(display(&case.input));
        argv.push(display(actual_file.path()));
        argv.extend(case.output.as_deref().map(display));
        let execution = process::execute(&argv, Stdio::null(), None)?;
        for output in [&execution.stdout, &execution.stderr] {
            notes.push_str(&String::from_utf8_lossy(output));
        }
        Ok(execution.succeeded())
    }

    fn report(&self, case: &CaseFiles, outcome: &Outcome) -> Result<String, files::Error> {
        let mut report = outcome.headline(&case.file) + "\n";
        if self.silent {
            return Ok(report);
        }
        let mut mismatch = None;
        let is_expected = outcome.verdict == Verdict::Accepted && case.output.is_some();
        let sections = if is_expected {
            stderr_section(&outcome.execution).into_iter().collect()
        } else {
            let texts = Texts::read(case, outcome)?;
            let requested = texts.expected.as_deref();
            let requested = requested.filter(|_| self.display == Display::Diff);
            let mut diff =
                requested.map(|expected| self.diff(&texts.output, expected).render(LINE_LENGTH));
            if let Some(expected) = &texts.expected
                && self.display == Display::Summary
                && outcome.verdict == Verdict::WrongAnswer
                && self.checker.is_none()
            {
                diff = self.helpful_diff(&texts.output, expected);
                mismatch = self.comparator.mismatch(&texts.output, expected);
            }
            texts.sections(outcome, diff)
        };
        for (title, content) in sections {
            let content = if self.display == Display::All {
                content
            } else if title == DIFF_TITLE {
                // Its lines are short already, and cutting them again could break the colors.
                shorten(&content, None, usize::MAX)
            } else {
                let is_compared = matches!(title, "output" | "expected");
                shorten(&content, mismatch.filter(|_| is_compared), LINE_LENGTH)
            };
            report.extend([&heading(title), "\n", content.trim_end(), "\n"]);
        }
        Ok(report)
    }

    /// Returns the texts that explain an outcome with their titles, in full. A diff can replace the
    /// output and the expected output.
    ///
    /// # Errors
    ///
    /// Fails if a file of the test case cannot be read.
    pub fn sections(
        &self,
        case: &CaseFiles,
        outcome: &Outcome,
        is_diff: bool,
    ) -> Result<Vec<Section>, files::Error> {
        let texts = Texts::read(case, outcome)?;
        let expected = texts.expected.as_deref().filter(|_| is_diff);
        let diff = expected.map(|expected| self.diff(&texts.output, expected).render(usize::MAX));
        Ok(texts.sections(outcome, diff))
    }

    /// Returns a diff if it is easier to read than both outputs and shows only what matters.
    fn helpful_diff(&self, output: &str, expected: &str) -> Option<String> {
        let is_short = |text: &str| text.lines().nth(MIN_DIFF_LINES - 1).is_none();
        if !self.comparator.is_exact() || is_short(output) || is_short(expected) {
            return None;
        }
        let diff = self.diff(output, expected);
        // The difference may be in the part of a long line that is cut.
        (diff.ratio >= MIN_DIFF_RATIO && !diff.has_longer_line(LINE_LENGTH))
            .then(|| diff.render(LINE_LENGTH))
    }

    fn diff(&self, output: &str, expected: &str) -> Diff {
        if self.comparator.mode == Mode::ExactMatch {
            return Diff::new(expected, output);
        }
        let normalize = |text: &str| text.replace("\r\n", "\n");
        Diff::new(&normalize(expected), &normalize(output))
    }
}

struct Texts {
    input: String,
    output: String,
    expected: Option<String>,
}

impl Texts {
    fn read(case: &CaseFiles, outcome: &Outcome) -> Result<Self, files::Error> {
        let text = |content: &[u8]| String::from_utf8_lossy(content).into_owned();
        let expected = case.output.as_deref().map(files::read).transpose()?;
        Ok(Self {
            input: text(&files::read(&case.input)?),
            output: text(&outcome.execution.stdout),
            expected: expected.as_deref().map(text),
        })
    }

    /// Lists the texts, with the diff in place of both outputs if there is one.
    fn sections(self, outcome: &Outcome, diff: Option<String>) -> Vec<Section> {
        let mut sections = vec![("input", self.input)];
        if let Some(diff) = diff {
            sections.push((DIFF_TITLE, diff));
        } else {
            sections.push(("output", self.output));
            sections.extend(self.expected.map(|expected| ("expected", expected)));
        }
        sections.extend(stderr_section(&outcome.execution));
        if !outcome.notes.is_empty() {
            sections.push(("note", outcome.notes.clone()));
        }
        sections
    }
}

/// A title and a text.
pub type Section = (&'static str, String);

/// Shows the title of a section as a line that stands out from the text.
#[must_use]
pub fn heading(title: &str) -> String {
    let line = format!("{} {}", style::dim("──"), style::bold(title));
    if title == DIFF_TITLE {
        let [expected, output] = [style::red("- expected"), style::green("+ output")];
        format!("{line}  {expected}  {output}")
    } else {
        line
    }
}

fn stderr_section(execution: &Execution) -> Option<Section> {
    let text = String::from_utf8_lossy(&execution.stderr);
    (!text.is_empty()).then(|| ("stderr", text.into_owned()))
}

/// Finds the cases in a directory and the checker that belongs to them.
///
/// # Errors
///
/// Fails if the directory cannot be read, or if an output has no input.
pub fn load(dir: &Path, format: &Format) -> Result<(Vec<CaseFiles>, Option<PathBuf>), case::Error> {
    let checker = dir.join(CHECKER);
    Ok((format.find(dir)?, checker.is_file().then_some(checker)))
}

/// Cuts long lines and leaves out the middle of long texts, or what is far from the mismatch if that
/// would hide it.
fn shorten(text: &str, mismatch: Option<Mismatch>, line_length: usize) -> String {
    let lines: Vec<_> = text.lines().collect();
    let shown = HEAD_LINES + TAIL_LINES;
    let last_start = lines.len().saturating_sub(shown);
    let ranges = match mismatch {
        _ if last_start == 0 => [0..0, 0..lines.len()],
        Some(Mismatch { line, .. }) if line >= HEAD_LINES => {
            let start = (line - shown / 2).min(last_start);
            [0..0, start..start + shown]
        }
        _ => [0..HEAD_LINES, lines.len() - TAIL_LINES..lines.len()],
    };

    let mut result = String::new();
    let omit = |result: &mut String, count: usize| {
        if count > 0 {
            result.extend(["... (", &count.to_string(), " lines)\n"]);
        }
    };
    let mut end = 0;
    for range in ranges {
        omit(&mut result, range.start - end);
        end = range.end;
        for i in range {
            let column = mismatch.filter(|m| m.line == i).map_or(0, |m| m.column);
            result.push_str(&shorten_line(lines[i], column, line_length));
            result.push('\n');
        }
    }
    omit(&mut result, lines.len() - end);
    result
}

/// Cuts a long line so that the character at `column` is left.
fn shorten_line(line: &str, column: usize, length: usize) -> String {
    let start = if column < length {
        0
    } else {
        column - length / 2
    };
    let mut chars = line.chars().skip(start);
    let mut result = if start > 0 { "..." } else { "" }.to_owned();
    result.extend(chars.by_ref().take(length));
    if chars.next().is_some() {
        result.push_str("...");
    }
    result
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

/// Sums up the test cases in one line, which looks different from [`Outcome::headline`].
///
/// Like on AtCoder, it has the first verdict other than AC, if any, and how many test cases have each
/// verdict. The longest time, the peak memory usage and the title follow, unless it is empty. The
/// title is last, as it can be a long path.
#[must_use]
pub fn summary(title: &str, results: &[Measurements]) -> String {
    let verdict = results
        .iter()
        .find(|r| !r.is_accepted())
        .map_or(Verdict::Accepted, |r| r.verdict);
    let counts = Verdict::ALL.iter().filter_map(|&verdict| {
        let count = results.iter().filter(|r| r.verdict == verdict).count();
        (count > 0).then(|| verdict.paint(&format!("{verdict} × {count}")))
    });
    let counts = counts.collect::<Vec<_>>().join(", ");
    let title = if title.is_empty() {
        String::new()
    } else {
        format!(" · {title}")
    };
    let slowest = results.iter().map(|r| r.elapsed).max().unwrap_or_default();
    let heaviest = results.iter().map(|r| r.memory).max().unwrap_or_default();
    let line = verdict.paint("━━");
    let badge = verdict.badge(&format!(" {verdict} "));
    let rest = style::dim(&format!("· max {}{title}", measured(slowest, heaviest)));
    format!("{line}{badge} {counts} {rest}")
}

fn measured(elapsed: Duration, memory: u64) -> String {
    format!("{:.3} s · {} MB", elapsed.as_secs_f64(), memory / MEGABYTE)
}

#[cfg(test)]
mod tests;
