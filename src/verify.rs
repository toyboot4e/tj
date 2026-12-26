use std::{
    env,
    error::Error,
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    str::FromStr,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};

use crate::{
    attributes::Attributes,
    case::{DEFAULT_FORMAT, Format},
    compare::Comparator,
    config::Config,
    http::Client,
    judge::Cache,
    language::{Language, Target},
    process,
    runner::{self, Runner},
};

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Time limit per test case, unless the file specifies another.
    pub tle: Duration,
    pub jobs: usize,
    /// No new file is started after this much time.
    pub timeout: Option<Duration>,
}

struct Judge<'a> {
    client: &'a Client,
    cache: Cache,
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

/// Verifies each file in order and collects the results.
pub fn run(
    config: &Config,
    client: &Client,
    paths: Vec<PathBuf>,
    options: Options,
) -> Result<Summary> {
    let basedir = env::current_dir().context("failed to get the current directory")?;
    let start = Instant::now();
    let mut judge = Judge {
        client,
        cache: Cache::default(),
    };
    let mut summary = Summary::default();

    for path in paths {
        if options.timeout.is_some_and(|t| start.elapsed() >= t) {
            summary.skipped.push(path);
            continue;
        }
        eprintln!("verify: {}", path.display());
        match verify_file(config, &mut judge, &path, &basedir, options) {
            Ok(true) => summary.verified.push(path),
            Ok(false) => {
                eprintln!("ignored: {}", path.display());
                summary.ignored.push(path);
            }
            Err(e) => {
                eprintln!("error: {}: {e:#}", path.display());
                if env::var_os("GITHUB_ACTIONS").is_some() {
                    println!("::error file={}::failed to verify", path.display());
                }
                summary.failed.push(path);
            }
        }
    }
    Ok(summary)
}

/// Returns `false` if the file is ignored in every environment.
fn verify_file(
    config: &Config,
    judge: &mut Judge<'_>,
    path: &Path,
    basedir: &Path,
    options: Options,
) -> Result<bool> {
    let language = Language::detect(config, path)?;
    let targets = language.targets(path, basedir)?;
    for target in &targets {
        verify_target(judge, target, path, basedir, options)?;
    }
    Ok(!targets.is_empty())
}

fn verify_target(
    judge: &mut Judge<'_>,
    target: &Target<'_>,
    path: &Path,
    basedir: &Path,
    options: Options,
) -> Result<()> {
    let attributes = &target.attributes;
    let is_standalone = attributes.contains_key("STANDALONE");
    let dir = if is_standalone {
        judge.cache.scratch()?
    } else {
        let url = attributes
            .get("PROBLEM")
            .context("PROBLEM is not specified")?;
        judge
            .cache
            .problem(judge.client, url)
            .with_context(|| format!("failed to prepare {url}"))?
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
    if let Some(compile) = target.compile_command(path, basedir, &dir)? {
        process::run(&compile)?;
    }
    runner.command = target.execute_command(path, basedir, &dir)?;

    if is_standalone {
        let execution = process::execute(&runner.command, Stdio::null(), runner.time_limit)?;
        ensure!(!execution.timed_out, "the time limit is exceeded");
        ensure!(execution.succeeded(), "{}", execution.status);
        return Ok(());
    }
    let (cases, checker) = runner::load(&dir.join("test"), &Format::new(DEFAULT_FORMAT)?)?;
    runner.checker = checker.map(|path| vec![path.display().to_string()]);
    ensure!(runner.run(&cases)?, "the solution is not accepted");
    Ok(())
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
