use std::{
    io::{self, IsTerminal as _},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
    time::Duration,
};

use clap::Args;

use super::{CaseArgs, Error, current_dir, parse_seconds, results};
use crate::{
    case::{self, Case, DEFAULT_FORMAT, Format},
    companion,
    compare::{Comparator, Mode},
    files,
    http::Client,
    judge::{Kind, Problem},
    parallel,
    paths::{CONTEST_TEST_DIR, TEST_DIR},
    process::{self, Stdio},
    project::{Project, current_task},
    runner::{self, Display, Runner},
    style,
};

/// What `g++` creates by default.
const DEFAULT_COMMAND: &str = if cfg!(windows) { "./a.exe" } else { "./a.out" };

impl CaseArgs {
    fn directory(&self) -> PathBuf {
        let default = || test_dir(Path::new(""));
        self.directory.clone().unwrap_or_else(default)
    }

    fn format(&self) -> Result<Format, case::Error> {
        Format::new(&self.format)
    }
}

/// Returns the directory of test cases in a directory.
pub(super) fn test_dir(dir: &Path) -> PathBuf {
    let names = [TEST_DIR, CONTEST_TEST_DIR];
    let name = names.into_iter().find(|name| dir.join(name).is_dir());
    dir.join(name.unwrap_or(TEST_DIR))
}

#[derive(Debug, Args)]
pub(super) struct Download {
    url: String,

    /// Download the system test cases instead of samples
    #[arg(short = 'a', long)]
    system: bool,

    /// Directory to create
    #[arg(short, long, default_value = TEST_DIR)]
    directory: PathBuf,

    /// File name format, with %s for the name and %e for `in` or `out`
    #[arg(short, long, default_value = DEFAULT_FORMAT)]
    format: String,
}

impl Download {
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let kind = if self.system {
            Kind::System
        } else {
            Kind::Sample
        };
        let format = Format::new(&self.format)?;
        if self.directory.exists() && !format.find(&self.directory)?.is_empty() {
            return Err(Error::HasCases(self.directory));
        }
        Problem::from_url(&self.url)?.download(client, kind, &self.directory, &format)?;
        let count = format.find(&self.directory)?.len();
        eprintln!("📥 saved {count} cases to {}", self.directory.display());
        Ok(())
    }
}

#[derive(Debug, Args)]
pub(super) struct Listen {
    #[arg(short, long, default_value_t = companion::DEFAULT_PORT)]
    port: u16,

    /// Directory of test cases, in the directory of each problem outside of contests
    #[arg(short, long, default_value = TEST_DIR)]
    directory: PathBuf,
}

impl Listen {
    pub(super) fn run(self) -> Result<(), Error> {
        let format = Format::new(DEFAULT_FORMAT)?;
        let project = Project::find(&current_dir()?).ok();
        let result = companion::receive(self.port, |problem| {
            let dir = project
                .as_ref()
                .and_then(|(root, project)| {
                    let url = Problem::from_url(&problem.url).ok()?;
                    let (_, directory) = project.task_for(&url)?;
                    let tests = directory.testdir.as_ref().map(PathBuf::from);
                    let tests = tests.unwrap_or_else(|| self.directory.clone());
                    Some(root.join(&directory.path).join(tests))
                })
                .unwrap_or_else(|| Path::new(&problem.directory()).join(&self.directory));
            for case in problem.cases() {
                format.write(&dir, &case)?;
            }
            eprintln!(
                "📥 saved to {} from:\n{}",
                dir.display(),
                style::url(&problem.url)
            );
            Ok(())
        });
        Ok(result?)
    }
}

#[expect(clippy::struct_excessive_bools, reason = "they are command line flags")]
#[derive(Debug, Args)]
pub(super) struct Test {
    /// Command to run the solution
    #[arg(short, long, default_value = DEFAULT_COMMAND)]
    command: String,

    #[command(flatten)]
    cases: CaseArgs,

    /// Names of the test cases to run, such as sample-1 or sample-1.in [default: all]
    names: Vec<String>,

    #[arg(short = 'm', long, value_enum, default_value_t)]
    compare_mode: Mode,

    /// Same as `--compare-mode ignore-spaces`
    #[arg(short = 'S', long, conflicts_with = "compare_mode")]
    ignore_spaces: bool,

    /// Same as `--compare-mode ignore-spaces-and-newlines`
    #[arg(short = 'N', long, conflicts_with_all = ["compare_mode", "ignore_spaces"])]
    ignore_spaces_and_newlines: bool,

    /// Tolerance to compare floating point numbers
    #[arg(short = 'e', long)]
    error: Option<f64>,

    /// Checker called with the input, output and expected output files [default: from downloads]
    #[arg(long)]
    judge_command: Option<String>,

    /// Time limit in seconds
    #[arg(short, long, value_parser = parse_seconds)]
    tle: Option<Duration>,

    /// Memory limit in megabytes
    #[arg(long)]
    mle: Option<u64>,

    /// Number of test cases to run in parallel. Use 1 to measure the time accurately [default: half
    /// of the CPUs, up to 8]
    #[arg(short, long)]
    jobs: Option<usize>,

    /// Always show differences from the expected output. By default, only wrong answers where most
    /// lines match have them
    #[arg(short = 'D', long)]
    diff: bool,

    /// Show inputs and outputs in full, without differences
    #[arg(long, conflicts_with = "diff")]
    full: bool,

    /// Show only the result of each test case
    #[arg(short, long)]
    silent: bool,

    /// Browse the results, with everything that each test case printed. Without a terminal, this
    /// does nothing
    #[arg(short, long, conflicts_with_all = ["silent", "full"])]
    interactive: bool,
}

impl Test {
    pub(super) fn run(self) -> Result<bool, Error> {
        let (mut cases, checker) = runner::load(&self.cases.directory(), &self.cases.format()?)?;
        if let Some(name) = self
            .names
            .iter()
            .find(|name| cases.iter().all(|c| c.name != **name && c.file != **name))
        {
            return Err(Error::CaseNotFound(name.clone()));
        }
        if !self.names.is_empty() {
            cases.retain(|case| self.names.contains(&case.name) || self.names.contains(&case.file));
        }
        let mode = if self.ignore_spaces {
            Mode::IgnoreSpaces
        } else if self.ignore_spaces_and_newlines {
            Mode::IgnoreSpacesAndNewlines
        } else {
            self.compare_mode
        };
        let checker = match self.judge_command {
            Some(command) => Some(process::split(&command)?),
            None => checker.map(|path| vec![path.display().to_string()]),
        };
        let title = current_task().map_or_else(
            |_| self.command.clone(),
            |(_, project, task)| format!("{} {}", project.contest.id, task.label),
        );
        let runner = Runner {
            title,
            command: process::split(&self.command)?,
            comparator: Comparator {
                mode,
                error: self.error,
            },
            checker,
            time_limit: self.tle,
            memory_limit: self.mle,
            jobs: self.jobs.unwrap_or_else(parallel::timed_jobs),
            display: if self.diff {
                Display::Diff
            } else if self.full {
                Display::All
            } else {
                Display::Summary
            },
            silent: self.silent,
        };
        if self.interactive && io::stdout().is_terminal() && io::stdin().is_terminal() {
            return results::show(&runner, &cases);
        }
        Ok(runner.run(&cases)?)
    }
}

#[derive(Debug, Args)]
pub(super) struct TestReactive {
    /// Command to run the judge, whose exit status is the verdict
    judge: String,

    /// Command to run the solution
    #[arg(short, long, default_value = DEFAULT_COMMAND)]
    command: String,
}

impl TestReactive {
    pub(super) fn run(self) -> Result<bool, Error> {
        let (solution, judge) = process::interact(
            &process::split(&self.command)?,
            &process::split(&self.judge)?,
        )?;
        for (name, status) in [("solution", solution), ("judge", judge)] {
            let emoji = if status.success() {
                style::GOOD
            } else {
                style::BAD
            };
            eprintln!("{emoji} {name}: {status}");
        }
        Ok(solution.success() && judge.success())
    }
}

#[derive(Debug, Args)]
pub(super) struct GenerateInput {
    /// Command to print an input. `{seed}` becomes a new number each time
    generator: String,

    #[command(flatten)]
    cases: CaseArgs,

    /// Reference solution to generate outputs
    #[arg(short, long)]
    command: Option<String>,

    /// Solution to break. Only the inputs that break it are saved
    #[arg(long)]
    hack: Option<String>,

    /// Number of test cases to save [default: 100, or 1 with --hack]
    #[arg(short = 'n', long)]
    count: Option<usize>,

    /// Give up breaking the solution after this many inputs
    #[arg(long, default_value_t = 10_000)]
    attempts: usize,

    /// Prefix of file names [default: random, or hack with --hack]
    #[arg(long)]
    name: Option<String>,

    /// Time limit in seconds
    #[arg(short, long, value_parser = parse_seconds)]
    tle: Option<Duration>,

    /// Number of processes to run in parallel
    #[arg(short, long, default_value_t = 1)]
    jobs: usize,
}

impl GenerateInput {
    /// Returns whether all the test cases are found.
    pub(super) fn run(self) -> Result<bool, Error> {
        let format = self.cases.format()?;
        let dir = self.cases.directory();
        let generator = process::split(&self.generator)?;
        let reference = self.command.as_deref().map(process::split).transpose()?;
        let hack = self.hack.as_deref().map(process::split).transpose()?;
        let (default_prefix, default_count) = if hack.is_some() {
            ("hack", 1)
        } else {
            ("random", 100)
        };
        let prefix = self.name.as_deref().unwrap_or(default_prefix);
        let count = self.count.unwrap_or(default_count);
        let attempts = if hack.is_some() { self.attempts } else { count };
        let mut names = (0..)
            .map(|i| format!("{prefix}-{i:03}"))
            .filter(|name| !dir.join(format.path(name, "in")).exists());

        let generate = |seed| {
            generate(
                &generator,
                reference.as_deref(),
                hack.as_deref(),
                self.tle,
                seed,
            )
        };
        let mut save_all = |cases: &mut dyn Iterator<Item = Result<Option<Generated>, Error>>| {
            let mut saved = 0;
            for case in cases {
                if let Some((input, output)) = case? {
                    let name = names.next().unwrap_or_default();
                    save(&format, &dir, name, input, output)?;
                    saved += 1;
                }
                if saved == count {
                    return Ok(true);
                }
            }
            if saved != count {
                eprintln!(
                    "{} found {saved} of {count} cases in {attempts} attempts",
                    style::BAD
                );
            }
            Ok(saved == count)
        };
        if self.jobs <= 1 || !parallel::HAS_THREADS {
            return save_all(&mut (0..attempts).map(generate));
        }

        let next_seed = AtomicUsize::new(0);
        let is_done = AtomicBool::new(false);
        let (sender, receiver) = std::sync::mpsc::channel();
        thread::scope(|scope| {
            for _ in 0..self.jobs {
                let sender = sender.clone();
                scope.spawn(|| {
                    let sender = sender;
                    while !is_done.load(Ordering::Relaxed) {
                        let seed = next_seed.fetch_add(1, Ordering::Relaxed);
                        if seed >= attempts {
                            break;
                        }
                        if sender.send(generate(seed)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(sender);

            let result = save_all(&mut receiver.iter());
            is_done.store(true, Ordering::Relaxed);
            drop(receiver);
            result
        })
    }
}

type Generated = (Vec<u8>, Option<Vec<u8>>);

/// Generates a case, or returns `None` if the solution to break handles it.
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "placeholders of command templates"
)]
fn generate(
    generator: &[String],
    reference: Option<&[String]>,
    hack: Option<&[String]>,
    tle: Option<Duration>,
    seed: usize,
) -> Result<Option<Generated>, Error> {
    let generator: Vec<_> = generator
        .iter()
        .map(|word| word.replace("{seed}", &seed.to_string()))
        .collect();
    let input = process::capture(&generator, Stdio::null(), tle)?;
    let file = files::temporary(&input)?;
    let stdin = || files::open(file.path()).map(Stdio::from);

    let output = reference
        .map(|command| Ok::<_, Error>(process::capture(command, stdin()?, tle)?))
        .transpose()?;
    if let Some(command) = hack {
        let execution = process::execute(command, stdin()?, tle)?;
        eprint!("{}", String::from_utf8_lossy(&execution.stderr));
        let is_correct = execution.succeeded()
            && output
                .as_ref()
                .is_none_or(|expected| Comparator::default().matches(&execution.stdout, expected));
        if is_correct {
            return Ok(None);
        }
    }
    Ok(Some((input, output)))
}

fn save(
    format: &Format,
    dir: &Path,
    name: String,
    input: Vec<u8>,
    output: Option<Vec<u8>>,
) -> Result<(), case::Error> {
    let has_output = output.is_some();
    let case = Case {
        name,
        input,
        output: output.unwrap_or_default(),
    };
    format.write(dir, &case)?;
    if !has_output {
        files::remove(&dir.join(format.path(&case.name, "out")))?;
    }
    let input = dir.join(format.path(&case.name, "in"));
    eprintln!("📥 saved {}", input.display());
    Ok(())
}

#[derive(Debug, Args)]
pub(super) struct GenerateOutput {
    /// Reference solution
    #[arg(short, long, default_value = DEFAULT_COMMAND)]
    command: String,

    #[command(flatten)]
    cases: CaseArgs,

    /// Time limit in seconds
    #[arg(short, long, value_parser = parse_seconds)]
    tle: Option<Duration>,

    /// Number of processes to run in parallel
    #[arg(short, long, default_value_t = 1)]
    jobs: usize,
}

impl GenerateOutput {
    pub(super) fn run(self) -> Result<(), Error> {
        let format = self.cases.format()?;
        let dir = self.cases.directory();
        let command = process::split(&self.command)?;
        let mut cases = format.find(&dir)?;
        cases.retain(|case| case.output.is_none());
        parallel::map(&cases, self.jobs, |case| {
            let output = process::capture(&command, files::open(&case.input)?.into(), self.tle)?;
            let path = dir.join(format.path(&case.name, "out"));
            files::write(&path, output)?;
            eprintln!("📥 saved {}", path.display());
            Ok(())
        })
        .into_iter()
        .collect()
    }
}
