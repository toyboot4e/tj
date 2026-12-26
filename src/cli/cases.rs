use std::{
    env,
    fs::{self, File},
    io::Write as _,
    path::{Path, PathBuf},
    process::Stdio,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, anyhow, ensure};
use clap::Args;

use super::{CaseArgs, parse_seconds};
use crate::{
    case::{Case, DEFAULT_FORMAT, Format},
    companion,
    compare::{Comparator, Mode},
    http::Client,
    judge::{Kind, Problem},
    parallel,
    paths::{CONTEST_TEST_DIR, TEST_DIR},
    process,
    project::Project,
    runner::{self, Display, Runner},
};

/// What `g++` creates by default.
const DEFAULT_COMMAND: &str = if cfg!(windows) { "./a.exe" } else { "./a.out" };

impl CaseArgs {
    fn directory(&self) -> &Path {
        self.directory.as_deref().unwrap_or_else(|| {
            if !Path::new(TEST_DIR).is_dir() && Path::new(CONTEST_TEST_DIR).is_dir() {
                Path::new(CONTEST_TEST_DIR)
            } else {
                Path::new(TEST_DIR)
            }
        })
    }

    fn format(&self) -> Result<Format> {
        Format::new(&self.format)
    }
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
    pub(super) fn run(self, client: &Client) -> Result<()> {
        let kind = if self.system {
            Kind::System
        } else {
            Kind::Sample
        };
        let format = Format::new(&self.format)?;
        if self.directory.exists() {
            ensure!(
                format.find(&self.directory)?.is_empty(),
                "{} already has test cases",
                self.directory.display()
            );
        }
        Problem::from_url(&self.url)?.download(client, kind, &self.directory, &format)?;
        let count = format.find(&self.directory)?.len();
        eprintln!("saved {count} cases to {}", self.directory.display());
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
    pub(super) fn run(self) -> Result<()> {
        let format = Format::new(DEFAULT_FORMAT)?;
        let project = Project::find(&env::current_dir()?).ok();
        companion::receive(self.port, |problem| {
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
            eprintln!("{}: saved to {}", problem.url, dir.display());
            Ok(())
        })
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

    /// Names of the test cases to run [default: all]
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

    /// Number of test cases to run in parallel
    #[arg(short, long, default_value_t = 1)]
    jobs: usize,

    /// Show differences from the expected output
    #[arg(short = 'D', long)]
    diff: bool,

    /// Show inputs and outputs in full
    #[arg(long, conflicts_with = "diff")]
    full: bool,

    /// Show only the result of each test case
    #[arg(short, long)]
    silent: bool,
}

impl Test {
    pub(super) fn run(self) -> Result<bool> {
        let (mut cases, checker) = runner::load(self.cases.directory(), &self.cases.format()?)?;
        if let Some(name) = self
            .names
            .iter()
            .find(|name| cases.iter().all(|c| c.name != **name))
        {
            return Err(anyhow!("test case {name} not found"));
        }
        if !self.names.is_empty() {
            cases.retain(|case| self.names.contains(&case.name));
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
        Runner {
            command: process::split(&self.command)?,
            comparator: Comparator {
                mode,
                error: self.error,
            },
            checker,
            time_limit: self.tle,
            memory_limit: self.mle,
            jobs: self.jobs,
            display: if self.diff {
                Display::Diff
            } else if self.full {
                Display::All
            } else {
                Display::Summary
            },
            silent: self.silent,
        }
        .run(&cases)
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
    pub(super) fn run(self) -> Result<bool> {
        let (solution, judge) = process::interact(
            &process::split(&self.command)?,
            &process::split(&self.judge)?,
        )?;
        eprintln!("solution: {solution}\njudge: {judge}");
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
    pub(super) fn run(self) -> Result<bool> {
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

        let next_seed = AtomicUsize::new(0);
        let is_done = AtomicBool::new(false);
        let (sender, receiver) = std::sync::mpsc::channel();
        thread::scope(|scope| {
            for _ in 0..self.jobs.max(1) {
                let sender = sender.clone();
                scope.spawn(|| {
                    let sender = sender;
                    while !is_done.load(Ordering::Relaxed) {
                        let seed = next_seed.fetch_add(1, Ordering::Relaxed);
                        if seed >= attempts {
                            break;
                        }
                        let case = generate(
                            &generator,
                            reference.as_deref(),
                            hack.as_deref(),
                            self.tle,
                            seed,
                        );
                        if sender.send(case).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(sender);

            let mut saved = 0;
            let result = (|| {
                for case in &receiver {
                    if let Some((input, output)) = case? {
                        let name = names.next().context("too many files")?;
                        save(&format, dir, name, input, output)?;
                        saved += 1;
                    }
                    if saved == count {
                        break;
                    }
                }
                Ok(saved == count)
            })();
            is_done.store(true, Ordering::Relaxed);
            drop(receiver);
            if matches!(result, Ok(false)) {
                eprintln!("found {saved} of {count} cases in {attempts} attempts");
            }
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
) -> Result<Option<Generated>> {
    let generator: Vec<_> = generator
        .iter()
        .map(|word| word.replace("{seed}", &seed.to_string()))
        .collect();
    let input = capture(&generator, Stdio::null(), tle)?;
    let mut file = tempfile::NamedTempFile::new()?;
    file.write_all(&input)?;
    let stdin = || anyhow::Ok(Stdio::from(File::open(file.path())?));

    let output = reference
        .map(|command| capture(command, stdin()?, tle))
        .transpose()?;
    if let Some(command) = hack {
        let execution = process::execute(command, stdin()?, tle)?;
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

fn capture(argv: &[String], stdin: Stdio, tle: Option<Duration>) -> Result<Vec<u8>> {
    let execution = process::execute(argv, stdin, tle)?;
    ensure!(
        execution.succeeded(),
        "{} failed: {}",
        process::join(argv)?,
        execution.status
    );
    Ok(execution.stdout)
}

fn save(
    format: &Format,
    dir: &Path,
    name: String,
    input: Vec<u8>,
    output: Option<Vec<u8>>,
) -> Result<()> {
    let has_output = output.is_some();
    let case = Case {
        name,
        input,
        output: output.unwrap_or_default(),
    };
    format.write(dir, &case)?;
    if !has_output {
        fs::remove_file(dir.join(format.path(&case.name, "out")))?;
    }
    eprintln!("saved {}", case.name);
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
    pub(super) fn run(self) -> Result<()> {
        let format = self.cases.format()?;
        let dir = self.cases.directory();
        let command = process::split(&self.command)?;
        let mut cases = format.find(dir)?;
        cases.retain(|case| case.output.is_none());
        parallel::map(&cases, self.jobs, |case| {
            let output = capture(&command, File::open(&case.input)?.into(), self.tle)?;
            let path = dir.join(format.path(&case.name, "out"));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, output)?;
            eprintln!("saved {}", path.display());
            Ok(())
        })
        .into_iter()
        .collect()
    }
}
