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
    parallel::{self, Slots},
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Display {
    #[default]
    Summary,
    /// Show inputs and outputs in full.
    All,
    Diff,
}

/// Runs a solution against test cases.
#[derive(Debug, Clone, Default)]
pub struct Runner {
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
    /// Runs the solution, reports each result on stderr, and returns whether every test case is
    /// accepted.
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
        let results = parallel::map(cases, self.jobs, |case| {
            let (verdict, execution, report) = slots.run(|| self.run_case(case))?;
            log(&report);
            Ok((verdict, execution.elapsed, execution.memory))
        })
        .into_iter()
        .collect::<Result<Vec<_>, Error>>()?;

        let accepted = results
            .iter()
            .filter(|(verdict, ..)| *verdict == Verdict::Accepted)
            .count();
        let slowest = results.iter().map(|r| r.1).max().unwrap_or_default();
        let heaviest = results.iter().map(|r| r.2).max().unwrap_or_default();
        let summary = format!("{accepted}/{} accepted", cases.len());
        log(&format!(
            "{} (max {:.3} s, {} MB)\n",
            if accepted == cases.len() {
                style::green(&summary)
            } else {
                style::red(&summary)
            },
            slowest.as_secs_f64(),
            heaviest / MEGABYTE
        ));
        Ok(accepted == cases.len())
    }

    fn run_case(&self, case: &CaseFiles) -> Result<(Verdict, Execution, String), Error> {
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

        let report = self.report(case, verdict, &execution, expected.as_deref(), &notes)?;
        Ok((verdict, execution, report))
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
        notes.push_str(&String::from_utf8_lossy(&execution.stdout));
        Ok(execution.succeeded())
    }

    fn report(
        &self,
        case: &CaseFiles,
        verdict: Verdict,
        execution: &Execution,
        expected: Option<&[u8]>,
        notes: &str,
    ) -> Result<String, files::Error> {
        let label = verdict.to_string();
        let label = if verdict == Verdict::Accepted {
            style::green(&label)
        } else {
            style::red(&label)
        };
        let mut report = format!(
            "{label} {} ({:.3} s, {} MB)\n",
            case.name,
            execution.elapsed.as_secs_f64(),
            execution.memory / MEGABYTE
        );
        let has_details = verdict != Verdict::Accepted || expected.is_none();
        if self.silent || !has_details {
            return Ok(report);
        }

        let mut section = |title: &str, content: &[u8]| {
            let content = String::from_utf8_lossy(content);
            let content = if self.display == Display::All {
                content.into_owned()
            } else {
                shorten(&content)
            };
            report.extend([&style::bold(title), "\n", content.trim_end(), "\n"]);
        };
        section("input:", &files::read(&case.input)?);
        match expected {
            Some(expected) if self.display == Display::Diff => {
                let expected = String::from_utf8_lossy(expected);
                let actual = String::from_utf8_lossy(&execution.stdout);
                let diff = TextDiff::from_lines(&expected, &actual);
                let diff = diff.unified_diff().header("expected", "output").to_string();
                section("diff:", diff.as_bytes());
            }
            _ => {
                section("output:", &execution.stdout);
                if let Some(expected) = expected {
                    section("expected:", expected);
                }
            }
        }
        if !notes.is_empty() {
            section("note:", notes.as_bytes());
        }
        Ok(report)
    }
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

#[cfg(test)]
mod tests;
