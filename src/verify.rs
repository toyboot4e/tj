use std::{
    env,
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    str::FromStr,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};

use crate::{
    attributes::Attributes,
    case::{DEFAULT_FORMAT, Format},
    compare::Comparator,
    config::Config,
    http::Client,
    judge::{self, Cache, Problem},
    language::{Language, Target},
    parallel::{self, Slots},
    process,
    runner::{self, Runner},
};

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Time limit per test case, unless the file specifies another.
    pub tle: Duration,
    /// How many files and test cases to run at the same time.
    pub jobs: usize,
    /// No new file is started after this much time.
    pub timeout: Option<Duration>,
}

type Log<'a> = &'a (dyn Fn(&str) + Sync);

/// What the threads that verify files share.
struct Verifier<'a> {
    config: &'a Config,
    client: &'a Client,
    basedir: &'a Path,
    options: Options,
    cache: Mutex<Cache>,
    slots: Slots,
}

enum Outcome {
    Verified,
    Ignored,
    Failed,
    Skipped,
}

#[derive(Debug, Default)]
pub struct Summary {
    pub verified: Vec<PathBuf>,
    pub ignored: Vec<PathBuf>,
    pub failed: Vec<PathBuf>,
    /// Files left out because of the timeout.
    pub skipped: Vec<PathBuf>,
}

impl Summary {
    #[must_use]
    pub const fn succeeded(&self) -> bool {
        self.failed.is_empty() && self.skipped.is_empty()
    }

    pub fn show(&self) {
        for (label, paths) in [("failed", &self.failed), ("not run", &self.skipped)] {
            for path in paths {
                eprintln!("{label}: {}", path.display());
            }
        }
        eprintln!(
            "{} verified, {} failed, {} ignored, {} not run",
            self.verified.len(),
            self.failed.len(),
            self.ignored.len(),
            self.skipped.len()
        );
    }
}

/// Verifies files, up to `options.jobs` at the same time, and collects the results.
pub fn run(
    config: &Config,
    client: &Client,
    paths: Vec<PathBuf>,
    options: Options,
) -> Result<Summary> {
    let basedir = env::current_dir().context("failed to get the current directory")?;
    let start = Instant::now();
    let verifier = Verifier {
        config,
        client,
        basedir: &basedir,
        options,
        cache: Mutex::default(),
        slots: Slots::new(options.jobs),
    };
    let outcomes = parallel::map(&paths, options.jobs, |path| {
        if options.timeout.is_some_and(|t| start.elapsed() >= t) {
            return Outcome::Skipped;
        }
        if options.jobs <= 1 {
            return verifier.verify(path, &|text| eprint!("{text}"));
        }
        // Print at once, so that files don't mix.
        let buffer = Mutex::new(String::new());
        let outcome = verifier.verify(path, &|text| {
            buffer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push_str(text);
        });
        eprint!(
            "{}",
            buffer.into_inner().unwrap_or_else(PoisonError::into_inner)
        );
        outcome
    });

    let mut summary = Summary::default();
    for (path, outcome) in paths.into_iter().zip(outcomes) {
        match outcome {
            Outcome::Verified => summary.verified.push(path),
            Outcome::Ignored => summary.ignored.push(path),
            Outcome::Failed => summary.failed.push(path),
            Outcome::Skipped => summary.skipped.push(path),
        }
    }
    Ok(summary)
}

impl Verifier<'_> {
    fn verify(&self, path: &Path, log: Log<'_>) -> Outcome {
        log(&format!("verify: {}\n", path.display()));
        match self.verify_file(path, log) {
            Ok(true) => Outcome::Verified,
            Ok(false) => {
                log(&format!("ignored: {}\n", path.display()));
                Outcome::Ignored
            }
            Err(e) => {
                log(&format!("error: {}: {e:#}\n", path.display()));
                if env::var_os("GITHUB_ACTIONS").is_some() {
                    println!("::error file={}::failed to verify", path.display());
                }
                Outcome::Failed
            }
        }
    }

    /// Returns `false` if the file is ignored in every environment.
    fn verify_file(&self, path: &Path, log: Log<'_>) -> Result<bool> {
        let language = Language::detect(self.config, path)?;
        let targets = self.slots.run(|| language.targets(path, self.basedir))?;
        for target in &targets {
            self.verify_target(target, path, log)?;
        }
        Ok(!targets.is_empty())
    }

    /// Returns the directory of a problem. Only one thread downloads at a time.
    fn problem(&self, url: &str, log: Log<'_>) -> Result<PathBuf> {
        if matches!(Problem::from_url(url), Ok(Problem::AtCoder(_))) {
            log("warning: AtCoder doesn't publish system test cases, so only samples are used\n");
        }
        if let Some(dir) = Cache::find(url) {
            return Ok(dir);
        }
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .problem(self.client, url)
            .with_context(|| format!("failed to prepare {url}"))
    }

    fn verify_target(&self, target: &Target<'_>, path: &Path, log: Log<'_>) -> Result<()> {
        let options = self.options;
        let attributes = &target.attributes;
        let problem = if attributes.contains_key("STANDALONE") {
            None
        } else {
            let url = attributes
                .get("PROBLEM")
                .context("PROBLEM is not specified")?;
            Some(self.problem(url, log)?)
        };

        let mut runner = Runner {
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
        if let Some(compile) = target.compile_command(path, self.basedir, build.path())? {
            self.slots.run(|| {
                if options.jobs <= 1 {
                    process::run(&compile)
                } else {
                    process::run_logged(&compile, log)
                }
            })?;
        }
        runner.command = target.execute_command(path, self.basedir, build.path())?;

        let Some(dir) = problem else {
            let execution = self
                .slots
                .run(|| process::execute(&runner.command, Stdio::null(), runner.time_limit))?;
            ensure!(!execution.timed_out, "the time limit is exceeded");
            ensure!(execution.succeeded(), "{}", execution.status);
            return Ok(());
        };
        let (cases, checker) = runner::load(&dir.join("test"), &Format::new(DEFAULT_FORMAT)?)?;
        runner.checker = checker.map(|path| vec![path.display().to_string()]);
        ensure!(
            runner.run_in(&cases, &self.slots, log)?,
            "the solution is not accepted"
        );
        Ok(())
    }
}

fn number<T>(attributes: &Attributes, key: &str) -> Result<Option<T>>
where
    T: FromStr<Err: Error + Send + Sync + 'static>,
{
    attributes
        .get(key)
        .map(|value| {
            value
                .parse()
                .with_context(|| format!("invalid {key}: {value}"))
        })
        .transpose()
}

/// Finds verification files, except for hidden ones and build products of Cargo.
pub fn find_files(config: &Config, root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = vec![];
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_target = name == "target" && dir.join("Cargo.toml").exists();
            if name.starts_with('.') || is_target {
                continue;
            }
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else if path.is_file() && Language::is_verification_file(config, &path) {
                found.push(path.strip_prefix(root).unwrap_or(&path).to_owned());
            }
        }
    }
    found.sort();
    Ok(found)
}
