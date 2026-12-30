use std::{
    collections::BTreeSet,
    env, io,
    path::{Path, PathBuf},
    str::FromStr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant, TryFromFloatSecsError},
};

use thiserror::Error;

use crate::{
    attributes::{self, Attributes},
    case::{self, CaseFiles, DEFAULT_FORMAT, Format},
    compare::Comparator,
    config::Config,
    error::Chain,
    files,
    http::Client,
    judge::{self, Cache, Downloads, Judge, Problem},
    language::{self, Language, Target},
    parallel::{self, InOrder, Slots},
    paths,
    process::{self, ExitStatus, Stdio},
    record::{self, Record, Records},
    runner::{self, Runner},
    style,
};

mod split;

pub use split::Split;

#[derive(Debug, Error)]
pub enum Error {
    #[error("the current directory is unknown")]
    CurrentDir(#[source] io::Error),
    #[error("PROBLEM is not specified")]
    NoProblem,
    #[error("{0} needs a value")]
    NoValue(&'static str),
    #[error("the environment variable {0} with the result of the unit tests is not set")]
    NoUnitTestResult(String),
    #[error("the unit tests failed: {name}={value}")]
    UnitTestsFailed { name: String, value: String },
    #[error("invalid {key}: {value}")]
    InvalidNumber { key: &'static str, value: String },
    #[error("invalid TLE")]
    InvalidTimeLimit(#[from] TryFromFloatSecsError),
    #[error("failed to prepare {url}")]
    Problem {
        url: String,
        source: Arc<judge::Error>,
    },
    #[error("the time limit is exceeded")]
    TimedOut,
    #[error("the program failed: {0}")]
    Failed(ExitStatus),
    #[error(transparent)]
    Compile(process::Error),
    #[error("the solution is not accepted")]
    NotAccepted,
    #[error(transparent)]
    Language(#[from] language::Error),
    #[error(transparent)]
    Record(#[from] record::Error),
    #[error(transparent)]
    Case(#[from] case::Error),
    #[error(transparent)]
    Runner(#[from] runner::Error),
    #[error(transparent)]
    Process(#[from] process::Error),
    #[error(transparent)]
    File(#[from] files::Error),
}

impl Error {
    const fn is_compile_error(&self) -> bool {
        use process::Error::Failed;
        matches!(
            self,
            // Without comments, the attributes come from the preprocessor.
            Self::Compile(Failed { .. }) | Self::Language(language::Error::Process(Failed { .. }))
        )
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Time limit per test case, unless the file specifies another.
    pub tle: Duration,
    /// How many files and test cases to run at the same time.
    pub jobs: usize,
    /// No new file is started after this much time.
    pub timeout: Option<Duration>,
    /// Verifies files even if nothing has changed since they passed.
    pub force: bool,
}

/// Follows files while they are verified. Their indices are those in the paths given to [`run`].
///
/// Files that don't need to run only finish.
pub trait Observer: Sync {
    /// Whether a compiler can print to the terminal itself if nothing else runs at the same time.
    fn shares_terminal(&self) -> bool;

    fn start(&self, file: usize);

    fn log(&self, file: usize, text: &str);

    /// Runs a solution on test cases, and returns whether every one is accepted.
    ///
    /// # Errors
    ///
    /// Fails like [`Runner::run_in`].
    fn run_cases(
        &self,
        file: usize,
        runner: &Runner,
        cases: &[CaseFiles],
        slots: &Slots,
    ) -> Result<bool, runner::Error>;

    fn finish(&self, file: usize, outcome: Outcome);
}

/// Prints to stderr, with files in order so that they don't mix.
pub struct Printer<'a> {
    paths: &'a [PathBuf],
    texts: InOrder<fn(&str)>,
}

impl<'a> Printer<'a> {
    #[must_use]
    pub fn new(paths: &'a [PathBuf]) -> Self {
        Self {
            paths,
            texts: InOrder::new(|text| eprint!("{text}")),
        }
    }
}

impl Observer for Printer<'_> {
    fn shares_terminal(&self) -> bool {
        true
    }

    fn start(&self, file: usize) {
        let title = format!("━━ verify: {} ━━", self.paths[file].display());
        self.log(file, &format!("{}\n", style::paint("1;36", &title)));
    }

    fn log(&self, file: usize, text: &str) {
        self.texts.write(file, text);
    }

    fn run_cases(
        &self,
        file: usize,
        runner: &Runner,
        cases: &[CaseFiles],
        slots: &Slots,
    ) -> Result<bool, runner::Error> {
        runner.run_in(cases, slots, &|text| self.log(file, text))
    }

    fn finish(&self, file: usize, _: Outcome) {
        self.texts.finish(file);
    }
}

/// An observer for a single file.
#[derive(Clone, Copy)]
struct Reporter<'a> {
    observer: &'a dyn Observer,
    file: usize,
}

impl Reporter<'_> {
    fn log(&self, text: &str) {
        self.observer.log(self.file, text);
    }
}

/// What the threads that verify files share.
struct Verifier<'a> {
    config: &'a Config,
    basedir: &'a Path,
    options: Options,
    downloads: Downloads<'a>,
    slots: Slots,
    records: Records,
}

/// What became of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It ran and passed.
    Verified,
    /// It passed before and hasn't changed since then.
    Unchanged,
    Ignored,
    Failed,
    /// It failed, as it doesn't compile.
    CompileError,
    /// It is left out because of the timeout.
    Skipped,
}

#[derive(Debug, Default)]
pub struct Summary {
    /// Files that ran and passed.
    pub verified: Vec<PathBuf>,
    /// Files that passed before and haven't changed since then.
    pub unchanged: Vec<PathBuf>,
    pub ignored: Vec<PathBuf>,
    pub failed: Vec<PathBuf>,
    /// Those of the failed files that don't compile.
    pub compile_errors: BTreeSet<PathBuf>,
    /// Files left out because of the timeout.
    pub skipped: Vec<PathBuf>,
}

impl FromIterator<(PathBuf, Outcome)> for Summary {
    fn from_iter<I: IntoIterator<Item = (PathBuf, Outcome)>>(files: I) -> Self {
        let mut summary = Self::default();
        for (path, outcome) in files {
            let paths = match outcome {
                Outcome::Verified => &mut summary.verified,
                Outcome::Unchanged => &mut summary.unchanged,
                Outcome::Ignored => &mut summary.ignored,
                Outcome::Failed => &mut summary.failed,
                Outcome::CompileError => {
                    summary.compile_errors.insert(path.clone());
                    &mut summary.failed
                }
                Outcome::Skipped => &mut summary.skipped,
            };
            paths.push(path);
        }
        summary
    }
}

impl Summary {
    #[must_use]
    pub const fn succeeded(&self) -> bool {
        self.failed.is_empty() && self.skipped.is_empty()
    }

    /// Prints the results under the command that led to them, as it can be far above.
    pub fn show(&self, command: &str) {
        // Nothing is above the summary to separate it from if no file ran.
        let ran = [&self.verified, &self.ignored, &self.failed, &self.skipped];
        if ran.iter().any(|paths| !paths.is_empty()) {
            eprintln!(
                "{}",
                style::paint("1;36", &format!("━━ summary: {command} ━━"))
            );
        }
        for (label, paths) in [("failed", &self.failed), ("not run", &self.skipped)] {
            for path in paths {
                let label = style::paint("1;31", &format!("{label}:"));
                if self.compile_errors.contains(path) {
                    eprintln!("{label} {} {}", path.display(), style::compile_error());
                } else {
                    eprintln!("{label} {}", path.display());
                }
            }
        }
        eprintln!("{}", self.counts());
    }

    /// Tells in one line how many files have each outcome.
    #[must_use]
    pub fn counts(&self) -> String {
        let unchanged = self.unchanged.len();
        let counts = [
            ("verified", self.verified.len() + unchanged, "1;32"),
            ("failed", self.failed.len(), "1;31"),
            ("ignored", self.ignored.len(), ""),
            ("not run", self.skipped.len(), "1;31"),
        ];
        let counts = counts.map(|(label, count, code)| {
            let code = if count == 0 { "2" } else { code };
            let text = style::paint(code, &format!("{count} {label}"));
            if label == "verified" && unchanged > 0 {
                format!("{text} ({unchanged} passed before)")
            } else {
                text
            }
        });
        counts.join(", ")
    }
}

/// Verifies files, up to `options.jobs` at the same time, and collects the results.
///
/// # Errors
///
/// Fails if the current directory is unknown. Problems with a file only make that file fail.
pub fn run(
    config: &Config,
    client: &Client,
    paths: Vec<PathBuf>,
    options: Options,
    observer: &dyn Observer,
) -> Result<Summary, Error> {
    let basedir = env::current_dir().map_err(Error::CurrentDir)?;
    let start = Instant::now();
    let urls: BTreeSet<_> = paths
        .iter()
        .filter_map(|path| guess_problem(path))
        .collect();
    Cache::remove_outdated(urls.iter().map(String::as_str));
    let verifier = Verifier {
        config,
        basedir: &basedir,
        options,
        downloads: Downloads::new(client),
        slots: Slots::new(options.jobs),
        records: Records::new(judge::records_dir()),
    };
    let verify = |path: &Path, reporter: Reporter<'_>| {
        if !options.force && verifier.is_unchanged(path) {
            return Outcome::Unchanged;
        }
        if options.timeout.is_some_and(|t| start.elapsed() >= t) {
            return Outcome::Skipped;
        }
        verifier.verify(path, reporter)
    };
    let indexed: Vec<_> = paths.iter().enumerate().collect();
    let finished = AtomicBool::new(false);
    let download_ahead = || {
        verifier.download_ahead(&paths, || {
            finished.load(Ordering::Relaxed)
                || options.timeout.is_some_and(|t| start.elapsed() >= t)
        });
    };
    let ((), outcomes) = parallel::join(download_ahead, || {
        let outcomes = parallel::map(&indexed, options.jobs, |&(file, path)| {
            let outcome = verify(path, Reporter { observer, file });
            observer.finish(file, outcome);
            outcome
        });
        finished.store(true, Ordering::Relaxed);
        outcomes
    });

    Ok(paths.into_iter().zip(outcomes).collect())
}

/// Lists the files that make any of the given ones run again when they change, including themselves.
/// Those under the current directory are relative to it.
///
/// # Errors
///
/// Fails if a file is not supported or cannot be read, or if its dependencies are unknown.
pub fn dependencies(config: &Config, paths: &[PathBuf]) -> Result<BTreeSet<PathBuf>, Error> {
    let basedir = env::current_dir().map_err(Error::CurrentDir)?;
    let mut found = BTreeSet::new();
    for path in paths {
        let targets = Language::detect(config, path)?.targets(path, &basedir)?;
        found.insert(path.clone());
        found.extend(target_dependencies(&targets, path, &basedir)?);
    }
    let relative = |path: PathBuf| {
        let short = path.strip_prefix(&basedir).unwrap_or(&path);
        short.strip_prefix(".").unwrap_or(short).to_owned()
    };
    Ok(found.into_iter().map(relative).collect())
}

fn add_dependencies(
    mut record: Record,
    targets: &[Target],
    path: &Path,
    basedir: &Path,
) -> Result<Record, Error> {
    record.add(target_dependencies(targets, path, basedir)?)?;
    Ok(record)
}

fn target_dependencies(
    targets: &[Target],
    path: &Path,
    basedir: &Path,
) -> Result<Vec<PathBuf>, Error> {
    let mut files = vec![];
    for target in targets {
        files.extend(target.dependencies(path, basedir)?);
        if let Some(dir) = local_cases(&target.attributes, path)? {
            let cases = Format::new(DEFAULT_FORMAT)?.find(&dir)?;
            files.extend(
                cases
                    .into_iter()
                    .flat_map(|c| [Some(c.input), c.output])
                    .flatten(),
            );
            files.push(dir);
        }
    }
    Ok(files)
}

impl Verifier<'_> {
    fn is_unchanged(&self, path: &Path) -> bool {
        Language::detect(self.config, path)
            .is_ok_and(|language| self.records.is_current(path, &self.settings(&language)))
    }

    fn settings(&self, language: &Language) -> String {
        // Older records lack the versions of test cases.
        format!("v2 {} --tle {:?}", language.settings(), self.options.tle)
    }

    fn verify(&self, path: &Path, reporter: Reporter<'_>) -> Outcome {
        reporter.observer.start(reporter.file);
        match self.verify_file(path, reporter) {
            Ok(true) => Outcome::Verified,
            Ok(false) => {
                reporter.log(&format!("{} {}\n", style::dim("ignored:"), path.display()));
                Outcome::Ignored
            }
            Err(e) => {
                let (label, outcome) = if e.is_compile_error() {
                    (style::compile_error(), Outcome::CompileError)
                } else {
                    (style::error(), Outcome::Failed)
                };
                reporter.log(&format!(
                    "{} {}: {}\n",
                    label,
                    path.display(),
                    style::code_stderr(&Chain(&e).to_string())
                ));
                if env::var_os("GITHUB_ACTIONS").is_some() {
                    println!("::error file={}::failed to verify", path.display());
                }
                outcome
            }
        }
    }

    /// Verifies a file. Returns `false` if it is ignored in every environment.
    fn verify_file(&self, path: &Path, reporter: Reporter<'_>) -> Result<bool, Error> {
        let language = Language::detect(self.config, path)?;
        // Hash files before reading and building them, in case someone edits them in the meantime.
        let record = Record::new(self.settings(&language), [path.to_owned()])?;
        let targets = self.slots.run(|| language.targets(path, self.basedir))?;
        self.records.remove(path)?;
        // The files don't tell whether unit tests pass, so their result is never remembered.
        let has_unit_tests = targets
            .iter()
            .any(|target| target.attributes.contains_key("UNITTEST"));
        let record = (!has_unit_tests).then(|| {
            self.slots
                .run(|| add_dependencies(record, &targets, path, self.basedir))
        });
        for target in &targets {
            let title = match target.environment() {
                Some(name) if targets.len() > 1 => format!("{}, {name}", path.display()),
                _ => path.display().to_string(),
            };
            self.verify_target(target, path, title, reporter)?;
        }
        if targets.is_empty() {
            return Ok(false);
        }
        match record {
            None => {}
            Some(Ok(mut record)) => {
                let urls = targets.iter().filter_map(|t| t.attributes.get("PROBLEM"));
                record.add(urls.filter_map(|url| Cache::version(url)))?;
                self.records.save(path, &record)?;
            }
            Some(Err(e)) => reporter.log(&format!(
                "warning: this file will be verified again, as its dependencies are unknown: {}\n",
                style::code_stderr(&Chain(&e).to_string())
            )),
        }
        Ok(true)
    }

    /// Downloads the test cases that files will need, until `stop` returns `true`.
    ///
    /// Library Checker is left out, as generating its test cases would slow down the programs whose
    /// time is limited.
    fn download_ahead(&self, paths: &[PathBuf], stop: impl Fn() -> bool + Sync) {
        let urls: Vec<_> = paths
            .iter()
            .filter_map(|path| Some((path, guess_problem(path)?)))
            .collect();
        parallel::map(&Judge::ALL, Judge::ALL.len(), |&judge| {
            for (path, url) in &urls {
                if stop() {
                    break;
                }
                let is_needed = Problem::from_url(url).is_ok_and(|p| Judge::of(&p) == Some(judge))
                    && Cache::find(url).is_none()
                    && (self.options.force || !self.is_unchanged(path));
                if is_needed {
                    // The file that needs the problem reports the error.
                    drop(self.downloads.get(url));
                }
            }
        });
    }

    /// Returns the directory of a problem, downloading its test cases if needed.
    fn problem(&self, url: &str, reporter: Reporter<'_>) -> Result<PathBuf, Error> {
        let judge = match Problem::from_url(url) {
            Ok(Problem::AtCoder(_)) => Some("AtCoder"),
            Ok(Problem::ShareOj(_)) => Some("ShareOJ"),
            _ => None,
        };
        if let Some(judge) = judge {
            reporter.log(&format!(
                "warning: {judge} doesn't publish system test cases, so only samples are used\n"
            ));
        }
        self.downloads.get(url).map_err(|source| Error::Problem {
            url: url.to_owned(),
            source,
        })
    }

    fn verify_target(
        &self,
        target: &Target,
        path: &Path,
        title: String,
        reporter: Reporter<'_>,
    ) -> Result<(), Error> {
        let options = self.options;
        let attributes = &target.attributes;
        check_unit_tests(attributes)?;
        if attributes::has_only_unit_tests(attributes) {
            return Ok(());
        }
        let is_standalone = attributes.contains_key("STANDALONE");
        let local_cases = local_cases(attributes, path)?;
        let url = match attributes.get("PROBLEM") {
            _ if is_standalone => None,
            None if local_cases.is_none() => return Err(Error::NoProblem),
            url => url,
        };

        let mut runner = Runner {
            title,
            comparator: Comparator {
                error: number(attributes, "ERROR")?,
                ..Comparator::default()
            },
            time_limit: Some(match number(attributes, "TLE")? {
                Some(seconds) => Duration::try_from_secs_f64(seconds)?,
                None => options.tle,
            }),
            memory_limit: number(attributes, "MLE")?,
            jobs: options.jobs,
            ..Runner::default()
        };
        let build = judge::build_dir()?;
        let compile = target.compile_command(path, self.basedir, build.path())?;
        let (problem, compiled) = parallel::join(
            || url.map(|url| self.problem(url, reporter)).transpose(),
            || {
                compile.map_or(Ok(()), |compile| {
                    self.slots.run(|| {
                        if options.jobs <= 1 && reporter.observer.shares_terminal() {
                            process::run(&compile)
                        } else {
                            process::run_logged(&compile, &|text| reporter.log(text))
                        }
                    })
                })
            },
        );
        let problem = problem?;
        compiled.map_err(Error::Compile)?;
        runner.command = target.execute_command(path, self.basedir, build.path())?;

        if is_standalone {
            let execution = self
                .slots
                .run(|| process::execute(&runner.command, Stdio::null(), runner.time_limit))?;
            reporter.log(&String::from_utf8_lossy(&execution.stderr));
            if execution.timed_out {
                return Err(Error::TimedOut);
            }
            if !execution.succeeded() {
                return Err(Error::Failed(execution.status));
            }
        }
        let run = |runner: &Runner, cases: &[CaseFiles]| {
            let Reporter { observer, file } = reporter;
            observer.run_cases(file, runner, cases, &self.slots)
        };
        let format = Format::new(DEFAULT_FORMAT)?;
        if let Some(dir) = local_cases
            && !run(&runner, &format.find(&dir)?)?
        {
            return Err(Error::NotAccepted);
        }
        if let Some(dir) = problem {
            let (cases, checker) = runner::load(&dir.join(paths::TEST_DIR), &format)?;
            runner.checker = checker.map(|path| vec![path.display().to_string()]);
            if !run(&runner, &cases)? {
                return Err(Error::NotAccepted);
            }
        }
        Ok(())
    }
}

/// Finds the problem of a file without running a compiler, which can miss it or be wrong.
fn guess_problem(path: &Path) -> Option<String> {
    let source = files::read(path).ok()?;
    let source = String::from_utf8_lossy(&source);
    let mut attributes = attributes::from_comments(&source);
    if attributes.is_empty() {
        attributes = attributes::from_macros(&source);
    }
    if attributes.contains_key("IGNORE") {
        return None;
    }
    attributes.remove("PROBLEM")
}

/// Checks the environment variable that says whether the unit tests of a file passed, if any.
fn check_unit_tests(attributes: &Attributes) -> Result<(), Error> {
    let Some(name) = value(attributes, "UNITTEST")? else {
        return Ok(());
    };
    let result = env::var_os(name).ok_or_else(|| Error::NoUnitTestResult(name.to_owned()))?;
    if result == "0" || result.eq_ignore_ascii_case("false") {
        return Err(Error::UnitTestsFailed {
            name: name.to_owned(),
            value: result.display().to_string(),
        });
    }
    Ok(())
}

/// Returns the directory with the test cases that come with a file, if any.
///
/// Paths are relative to the root with `//`, and to the file with `./` or `../`. For others, the
/// root comes first. If nothing exists there, the other one counts, as in `competitive-verifier`.
fn local_cases(attributes: &Attributes, path: &Path) -> Result<Option<PathBuf>, Error> {
    let Some(value) = value(attributes, "LOCALCASE")? else {
        return Ok(None);
    };
    if let Some(from_root) = value.strip_prefix("//") {
        return Ok(Some(from_root.into()));
    }
    let from_root = PathBuf::from(value);
    let from_file = path.with_file_name("").join(value);
    let (first, second) = if value.starts_with("./") || value.starts_with("../") {
        (from_file, from_root)
    } else {
        (from_root, from_file)
    };
    let is_second = !first.exists() && second.exists();
    Ok(Some(if is_second { second } else { first }))
}

fn value<'a>(attributes: &'a Attributes, key: &'static str) -> Result<Option<&'a str>, Error> {
    match attributes.get(key).map(String::as_str) {
        Some("") => Err(Error::NoValue(key)),
        value => Ok(value),
    }
}

fn number<T: FromStr>(attributes: &Attributes, key: &'static str) -> Result<Option<T>, Error> {
    let parse = |value: &String| {
        value.parse().map_err(|_| Error::InvalidNumber {
            key,
            value: value.clone(),
        })
    };
    attributes.get(key).map(parse).transpose()
}

/// Lists the verification files under a directory, skipping the same files as [`files::list`].
///
/// # Errors
///
/// Fails if a directory cannot be read.
pub fn find_files(config: &Config, root: &Path) -> Result<Vec<PathBuf>, files::Error> {
    files::list(root, |path| Language::is_verification_file(config, path))
}
