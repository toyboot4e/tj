use std::{
    fmt,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use similar::TextDiff;
use thiserror::Error;

use crate::{
    case::{self, CaseFiles, Format},
    compare::Comparator,
    files,
    parallel::{self, InOrder, Slots},
    process::{self, Execution},
    style,
};

/// The name of the checker that is saved along with test cases if the problem has one.
pub const CHECKER: &str = if cfg!(windows) {
    "checker.exe"
} else {
    "checker"
};

const HEAD_LINES: usize = 20;
const TAIL_LINES: usize = 10;
const LINE_LENGTH: usize = 200;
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
    /// Makes a text bold, and colors it by whether the solution is accepted.
    #[must_use]
    pub fn paint(self, text: &str) -> String {
        let code = if self == Self::Accepted {
            "1;32"
        } else {
            "1;31"
        };
        style::paint(code, text)
    }

    /// Returns an emoji that takes two columns.
    const fn emoji(self) -> &'static str {
        match self {
            Self::Accepted => "✅",
            Self::WrongAnswer => "❌",
            Self::RuntimeError => "💥",
            Self::TimeLimitExceeded => "⏰",
            Self::MemoryLimitExceeded => "💾",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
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
        let Execution {
            elapsed, memory, ..
        } = self.execution;
        let label = self.verdict.paint(&self.verdict.to_string());
        let emoji = self.verdict.emoji();
        format!("{emoji} {label} {name} ({})", measured(elapsed, memory))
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
        let mut report = outcome.headline(&case.name) + "\n";
        if self.silent {
            return Ok(report);
        }
        let is_expected = outcome.verdict == Verdict::Accepted && case.output.is_some();
        let sections = if is_expected {
            stderr_section(&outcome.execution).into_iter().collect()
        } else {
            self.sections(case, outcome)?
        };
        for (i, (title, content)) in sections.into_iter().enumerate() {
            let content = if self.display == Display::All {
                content
            } else {
                shorten(&content)
            };
            if i > 0 {
                report.push('\n');
            }
            report.extend([&style::bold(title), "\n", content.trim_end(), "\n"]);
        }
        Ok(report)
    }

    /// Returns the texts that explain an outcome with their titles, in full.
    ///
    /// # Errors
    ///
    /// Fails if a file of the test case cannot be read.
    pub fn sections(
        &self,
        case: &CaseFiles,
        outcome: &Outcome,
    ) -> Result<Vec<Section>, files::Error> {
        let text = |content: &[u8]| String::from_utf8_lossy(content).into_owned();
        let output = text(&outcome.execution.stdout);
        let expected = case.output.as_deref().map(files::read).transpose()?;
        let mut sections = vec![("input:", text(&files::read(&case.input)?))];
        match expected.as_deref().map(text) {
            Some(expected) if self.display == Display::Diff => {
                let diff = TextDiff::from_lines(&expected, &output);
                let diff = diff.unified_diff().header("expected", "output").to_string();
                sections.push(("diff:", diff));
            }
            expected => {
                sections.push(("output:", output));
                sections.extend(expected.map(|expected| ("expected:", expected)));
            }
        }
        sections.extend(stderr_section(&outcome.execution));
        if !outcome.notes.is_empty() {
            sections.push(("note:", outcome.notes.clone()));
        }
        Ok(sections)
    }
}

/// A title and a text.
pub type Section = (&'static str, String);

fn stderr_section(execution: &Execution) -> Option<Section> {
    let text = String::from_utf8_lossy(&execution.stderr);
    (!text.is_empty()).then(|| ("stderr:", text.into_owned()))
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

/// Cuts long lines and leaves out the middle of long texts.
fn shorten(text: &str) -> String {
    let lines: Vec<_> = text.lines().collect();
    let omitted = lines.len().saturating_sub(HEAD_LINES + TAIL_LINES);
    let mut result = String::new();
    for (i, line) in lines.iter().enumerate() {
        if omitted > 0 && i == HEAD_LINES {
            result.extend(["... (", &omitted.to_string(), " lines)\n"]);
        }
        if (HEAD_LINES..HEAD_LINES + omitted).contains(&i) {
            continue;
        }
        if let Some((end, _)) = line.char_indices().nth(LINE_LENGTH) {
            result.push_str(&line[..end]);
            result.push_str("...");
        } else {
            result.push_str(line);
        }
        result.push('\n');
    }
    result
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

/// Sums up the test cases in one line, which looks different from [`Outcome::headline`].
///
/// It has the first verdict other than AC, if any, the number of accepted test cases, the title
/// unless it is empty, the longest time and the peak memory usage.
#[must_use]
pub fn summary(title: &str, results: &[Measurements]) -> String {
    let accepted = results.iter().filter(|r| r.is_accepted()).count();
    let verdict = results
        .iter()
        .find(|r| !r.is_accepted())
        .map_or(Verdict::Accepted, |r| r.verdict);
    let title = if title.is_empty() {
        String::new()
    } else {
        format!(" ({title})")
    };
    let slowest = results.iter().map(|r| r.elapsed).max().unwrap_or_default();
    let heaviest = results.iter().map(|r| r.memory).max().unwrap_or_default();
    verdict.paint(&format!(
        "━━ {verdict} {accepted}/{}{title} ━━ max {} ━━",
        results.len(),
        measured(slowest, heaviest)
    ))
}

fn measured(elapsed: Duration, memory: u64) -> String {
    format!("{:.3} s, {} MB", elapsed.as_secs_f64(), memory / MEGABYTE)
}

#[cfg(test)]
mod tests;
