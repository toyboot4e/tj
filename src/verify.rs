use std::{
    env, fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context, Result};

use crate::{
    config::Config,
    judge::{Judge, TestOptions},
    language::Language,
    process,
};

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Time limit per test case in seconds.
    pub tle: f64,
    pub jobs: usize,
    /// No new file is started after this much time.
    pub timeout: Option<Duration>,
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
pub fn run(config: &Config, paths: Vec<PathBuf>, options: Options) -> Result<Summary> {
    let basedir = env::current_dir().context("failed to get the current directory")?;
    let start = Instant::now();
    let mut judge = Judge::default();
    let mut summary = Summary::default();

    for path in paths {
        if options.timeout.is_some_and(|t| start.elapsed() > t) {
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
    judge: &mut Judge,
    path: &Path,
    basedir: &Path,
    options: Options,
) -> Result<bool> {
    let language = Language::detect(config, path)?;
    let targets = language.targets(path, basedir)?;

    for target in &targets {
        let url = target
            .attributes
            .get("PROBLEM")
            .context("PROBLEM is not specified")?;
        let problem = judge
            .problem(url)
            .with_context(|| format!("failed to prepare {url}"))?;

        if let Some(compile) = target.compile_command(path, basedir, &problem.dir)? {
            process::run(&compile)?;
        }
        problem.test(
            &target.execute_command(path, basedir, &problem.dir)?,
            TestOptions {
                tle: options.tle,
                jobs: options.jobs,
                error: target.attributes.get("ERROR").map(String::as_str),
            },
        )?;
    }
    Ok(!targets.is_empty())
}

/// Finds `*.test.*` files in supported languages, except for hidden ones.
pub fn find_files(config: &Config, root: &Path) -> io::Result<Vec<PathBuf>> {
    let mut found = vec![];
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                pending.push(path);
            } else if name.contains(".test.")
                && Language::is_supported(config, &path)
                && path.is_file()
            {
                found.push(path.strip_prefix(root).unwrap_or(&path).to_owned());
            }
        }
    }
    found.sort();
    Ok(found)
}
