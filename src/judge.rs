use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use anyhow::{Result, bail, ensure};
use sha2::{Digest, Sha256};
use url::Url;

use crate::{
    case::{Case, DEFAULT_FORMAT, Format},
    http::Client,
    runner::CHECKER,
};

pub mod aoj;
pub mod atcoder;
pub mod library_checker;
pub mod yukicoder;

const CACHE_DIR: &str = ".verify-helper/cache";
const DOWNLOAD_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    AtCoder(atcoder::Problem),
    Aoj(aoj::Problem),
    Yukicoder(yukicoder::Problem),
    LibraryChecker(library_checker::Problem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sample,
    System,
}

impl Problem {
    /// ```
    /// use toy_verify::judge::Problem;
    ///
    /// let problem = Problem::from_url("https://atcoder.jp/contests/abc300/tasks/abc300_a")?;
    /// assert!(matches!(problem, Problem::AtCoder(_)));
    /// assert!(Problem::from_url("https://example.com/").is_err());
    /// # anyhow::Ok(())
    /// ```
    pub fn from_url(url: &str) -> Result<Self> {
        let parsed = Url::parse(url)?;
        ensure!(
            matches!(parsed.scheme(), "http" | "https"),
            "unsupported URL: {url}"
        );
        let host = parsed.host_str().unwrap_or_default();
        let path: Vec<_> = parsed
            .path_segments()
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect();
        let problem = match host {
            "atcoder.jp" => atcoder::Problem::from_path(&path).map(Self::AtCoder),
            "judge.u-aizu.ac.jp" | "onlinejudge.u-aizu.ac.jp" => {
                aoj::Problem::from_url(&parsed, &path).map(Self::Aoj)
            }
            "yukicoder.me" => yukicoder::Problem::from_path(&path).map(Self::Yukicoder),
            "judge.yosupo.jp" | "old.yosupo.jp" => {
                library_checker::Problem::from_path(&path).map(Self::LibraryChecker)
            }
            _ => None,
        };
        match problem {
            Some(problem) => Ok(problem),
            None => bail!("unsupported URL: {url}"),
        }
    }

    /// Saves the test cases, and the checker if there is one.
    pub fn download(&self, client: &Client, kind: Kind, dir: &Path, format: &Format) -> Result<()> {
        let cases = match (self, kind) {
            (Self::AtCoder(problem), Kind::Sample) => problem.samples(client)?,
            (Self::AtCoder(_), Kind::System) => {
                bail!("AtCoder no longer publishes its system test cases")
            }
            (Self::Aoj(problem), Kind::Sample) => problem.samples(client)?,
            (Self::Aoj(problem), Kind::System) => problem.system_cases(client)?,
            (Self::Yukicoder(problem), Kind::Sample) => problem.samples(client)?,
            (Self::Yukicoder(problem), Kind::System) => problem.system_cases(client)?,
            (Self::LibraryChecker(problem), _) => return problem.generate(kind, dir, format),
        };
        write_cases(dir, format, &cases)
    }
}

fn write_cases(dir: &Path, format: &Format, cases: &[Case]) -> Result<()> {
    ensure!(!cases.is_empty(), "no test cases found");
    for case in cases {
        format.write(dir, case)?;
    }
    Ok(())
}

/// Keeps test cases for verification in the current directory.
#[derive(Debug, Default)]
pub struct Cache {
    has_downloaded: bool,
}

impl Cache {
    /// Returns a directory with the cases in `test`, downloading them unless they are cached.
    pub fn problem(&mut self, client: &Client, url: &str) -> Result<PathBuf> {
        let problem = Problem::from_url(url)?;
        let has_checker = matches!(problem, Problem::LibraryChecker(_));
        let kind = if matches!(problem, Problem::AtCoder(_)) {
            Kind::Sample
        } else {
            Kind::System
        };
        if kind == Kind::Sample {
            eprintln!(
                "warning: AtCoder doesn't publish system test cases, so only samples are used"
            );
        }

        let dir = cache_dir(Path::new(CACHE_DIR), url);
        let is_cached = if has_checker {
            dir.join("test").join(CHECKER).exists()
        } else {
            dir.join("test").exists()
        };
        if !is_cached {
            if self.has_downloaded {
                thread::sleep(DOWNLOAD_INTERVAL);
            }
            self.has_downloaded = true;
            eprintln!("download: {url}");
            let format = Format::new(DEFAULT_FORMAT)?;
            fill(&dir, |dir| {
                problem.download(client, kind, &dir.join("test"), &format)
            })?;
        }
        Ok(dir)
    }

    /// Returns a directory to build files that have no problem.
    pub fn scratch(&self) -> Result<PathBuf> {
        let dir = Path::new(CACHE_DIR).join("standalone");
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }
}

fn cache_dir(root: &Path, url: &str) -> PathBuf {
    root.join(format!("{:x}", Sha256::digest(url)))
}

/// Creates a directory atomically, so that an interrupted download is never reused.
fn fill(dir: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let partial = dir.with_extension("partial");
    remove_dir_if_exists(&partial)?;
    fs::create_dir_all(&partial)?;
    write(&partial)?;
    remove_dir_if_exists(dir)?;
    fs::rename(&partial, dir)?;
    Ok(())
}

fn remove_dir_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
