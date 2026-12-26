use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
    thread,
    time::Duration,
};

use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::process;

const CACHE_DIR: &str = ".verify-helper/cache";
const DOWNLOAD_INTERVAL: Duration = Duration::from_secs(2);

#[expect(clippy::unwrap_used, reason = "the pattern is a constant")]
static LIBRARY_CHECKER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:https?:)?//(?:judge|old)\.yosupo\.jp/problem/(\w+)").unwrap()
});

/// Fetches test cases and judges solutions through the `oj` command.
#[derive(Debug, Default)]
pub struct Judge {
    has_downloaded: bool,
}

/// A problem whose test cases are in the local cache.
#[derive(Debug)]
pub struct Problem {
    pub dir: PathBuf,
    checker: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy)]
pub struct TestOptions<'a> {
    /// Time limit per test case in seconds.
    pub tle: f64,
    pub jobs: usize,
    /// Tolerance for comparing floating point numbers.
    pub error: Option<&'a str>,
}

impl Judge {
    /// Returns the problem, downloading its system test cases unless they are cached.
    pub fn problem(&mut self, url: &str) -> Result<Problem> {
        let name = format!("{:x}", Sha256::digest(url));
        let dir = Path::new(CACHE_DIR).join(&name);
        let library_checker_id = library_checker_id(url);

        if !dir.exists() {
            if self.has_downloaded {
                thread::sleep(DOWNLOAD_INTERVAL);
            }
            self.has_downloaded = true;

            // Only a complete download gets the final name, so an interrupted one is never reused.
            let partial = Path::new(CACHE_DIR).join(format!("{name}.partial"));
            remove_dir_if_exists(&partial)?;
            fs::create_dir_all(&partial)?;
            download(url, &partial.join("test"))?;
            if let Some(id) = library_checker_id {
                fs::copy(find_checker(&oj_cache_dir()?, id)?, partial.join("checker"))
                    .context("failed to copy the checker")?;
            }
            fs::rename(&partial, &dir)?;
        }

        Ok(Problem {
            checker: library_checker_id.map(|_| dir.join("checker")),
            dir,
        })
    }
}

impl Problem {
    /// Runs the solution against every test case.
    pub fn test(&self, execute: &[String], options: TestOptions<'_>) -> Result<()> {
        let mut argv = to_argv(&["oj", "test", "--print-input", "-c"]);
        argv.push(process::join(execute)?);
        argv.extend(["-d".into(), self.dir.join("test").display().to_string()]);
        argv.extend(["--tle".into(), options.tle.to_string()]);
        if let Some(checker) = &self.checker {
            let command = process::join(&[checker.display().to_string()])?;
            argv.extend(["--judge-command".into(), command]);
        }
        if let Some(error) = options.error {
            argv.extend(["-e".into(), error.into()]);
        }
        if options.jobs > 1 {
            argv.extend(["-j".into(), options.jobs.to_string()]);
        }
        process::run(&argv)
    }
}

/// Extracts the problem ID from a [Library Checker](https://judge.yosupo.jp) URL.
///
/// ```
/// use toy_verify::judge::library_checker_id;
///
/// assert_eq!(library_checker_id("https://judge.yosupo.jp/problem/unionfind"), Some("unionfind"));
/// assert_eq!(library_checker_id("https://yukicoder.me/problems/no/1"), None);
/// ```
#[must_use]
pub fn library_checker_id(url: &str) -> Option<&str> {
    Some(LIBRARY_CHECKER.captures(url)?.get(1)?.as_str())
}

fn download(url: &str, dir: &Path) -> Result<()> {
    let mut argv = to_argv(&["oj", "download", "--system", "--silent", "-d"]);
    argv.extend([dir.display().to_string(), url.into()]);

    let mut secrets = vec![];
    for (variable, option) in [
        ("DROPBOX_TOKEN", "--dropbox-token"),
        ("YUKICODER_TOKEN", "--yukicoder-token"),
    ] {
        if let Some(token) = env::var(variable).ok().filter(|t| !t.is_empty()) {
            secrets.extend([option.to_owned(), token]);
        }
    }

    process::run_with_secrets(&argv, &secrets)?;
    ensure!(
        fs::read_dir(dir).is_ok_and(|mut entries| entries.next().is_some()),
        "no test cases found for {url}"
    );
    Ok(())
}

/// Finds the checker that `oj download` built in its clone of `library-checker-problems`.
fn find_checker(oj_cache_dir: &Path, id: &str) -> Result<PathBuf> {
    #[derive(Deserialize)]
    struct Info {
        checker: Option<String>,
    }

    let repository = oj_cache_dir.join("library-checker-problems");
    let problem = fs::read_dir(&repository)
        .with_context(|| format!("failed to read {}", repository.display()))?
        .filter_map(Result::ok)
        .map(|category| category.path().join(id))
        .find(|dir| dir.join("info.toml").is_file())
        .with_context(|| format!("problem {id} not found in {}", repository.display()))?;
    let info: Info = toml::from_str(&fs::read_to_string(problem.join("info.toml"))?)?;
    let source = info.checker.unwrap_or_else(|| "checker.cpp".into());
    Ok(problem.join(source).with_extension(""))
}

/// Mirrors `appdirs.user_cache_dir("online-judge-tools")`, where `oj` keeps its clones.
fn oj_cache_dir() -> Result<PathBuf> {
    let home = || {
        env::var_os("HOME")
            .map(PathBuf::from)
            .context("$HOME is not set")
    };
    let base = if cfg!(target_os = "macos") {
        home()?.join("Library/Caches")
    } else if let Some(dir) = env::var_os("XDG_CACHE_HOME") {
        dir.into()
    } else {
        home()?.join(".cache")
    };
    Ok(base.join("online-judge-tools"))
}

fn remove_dir_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

fn to_argv(args: &[&str]) -> Vec<String> {
    args.iter().map(|&s| s.to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checker_path() {
        let cache = tempfile::tempdir().unwrap();
        let repository = cache.path().join("library-checker-problems");
        for (problem, info) in [("graph/a", ""), ("math/b", "checker = 'judge.cpp'")] {
            fs::create_dir_all(repository.join(problem)).unwrap();
            fs::write(repository.join(problem).join("info.toml"), info).unwrap();
        }

        let find = |id| find_checker(cache.path(), id);
        assert_eq!(find("a").unwrap(), repository.join("graph/a/checker"));
        assert_eq!(find("b").unwrap(), repository.join("math/b/judge"));
        assert!(find("c").is_err());
    }
}
