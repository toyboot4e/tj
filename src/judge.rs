use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use url::Url;

use crate::{
    case::{Case, DEFAULT_FORMAT, Format},
    http::Client,
    paths::{TEST_DIR, VERIFY_CACHE, VERIFY_RECORDS},
    runner::CHECKER,
};

pub mod aoj;
pub mod atcoder;
pub mod codeforces;
pub mod library_checker;
pub mod yukicoder;

const DOWNLOAD_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    AtCoder(atcoder::Problem),
    Aoj(aoj::Problem),
    Codeforces(codeforces::Problem),
    Yukicoder(yukicoder::Problem),
    LibraryChecker(library_checker::Problem),
}

/// A contest on a judge that has contest pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContestId {
    AtCoder(String),
    Codeforces(codeforces::ContestId),
}

impl ContestId {
    /// Parses a URL or an ID. Numbers are contests on Codeforces.
    ///
    /// ```
    /// use tj::judge::ContestId;
    ///
    /// for (name, url) in [
    ///     ("abc300", "https://atcoder.jp/contests/abc300"),
    ///     ("1900", "https://codeforces.com/contest/1900"),
    ///     ("https://codeforces.com/gym/100001/problem/A", "https://codeforces.com/gym/100001"),
    /// ] {
    ///     assert_eq!(ContestId::parse(name)?.url(), url);
    /// }
    /// assert!(ContestId::parse("https://example.com/contest/1900").is_err());
    /// # anyhow::Ok(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if it is neither an ID nor the URL of a contest on AtCoder or Codeforces.
    pub fn parse(name: &str) -> Result<Self> {
        if let Ok(id) = name.parse() {
            return Ok(Self::Codeforces(codeforces::ContestId {
                id,
                is_gym: false,
            }));
        }
        if atcoder::is_id(name) {
            return Ok(Self::AtCoder(name.to_owned()));
        }
        let url = Url::parse(name).with_context(|| format!("invalid contest: {name}"))?;
        let path: Vec<_> = url.path_segments().into_iter().flatten().collect();
        let contest = match (url.host_str().unwrap_or_default(), &*path) {
            ("atcoder.jp", ["contests", id, ..]) if atcoder::is_id(id) => {
                Some(Self::AtCoder((*id).to_owned()))
            }
            ("codeforces.com" | "www.codeforces.com" | "mirror.codeforces.com", path) => {
                codeforces::ContestId::from_path(path).map(Self::Codeforces)
            }
            _ => None,
        };
        contest.with_context(|| format!("unsupported contest: {name}"))
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Self::AtCoder(id) => atcoder::contest_url(id),
            Self::Codeforces(id) => id.url(),
        }
    }

    /// Gets a contest without its tasks, which may be hidden before it starts.
    ///
    /// # Errors
    ///
    /// Fails if the contest doesn't exist or the judge cannot be reached.
    pub fn info(&self, client: &Client) -> Result<atcoder::Contest> {
        match self {
            Self::AtCoder(id) => atcoder::contest(client, id),
            Self::Codeforces(id) => Ok(id.fetch(client)?.0),
        }
    }

    /// Gets a contest with its tasks.
    ///
    /// # Errors
    ///
    /// Fails if the contest or its tasks are not available, such as before it starts.
    pub fn fetch(&self, client: &Client) -> Result<(atcoder::Contest, Vec<atcoder::Task>)> {
        match self {
            Self::AtCoder(id) => Ok((atcoder::contest(client, id)?, atcoder::tasks(client, id)?)),
            Self::Codeforces(id) => id.fetch(client),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sample,
    System,
}

impl Problem {
    /// Parses the URL of a problem on any of the judges.
    ///
    /// ```
    /// use tj::judge::Problem;
    ///
    /// let problem = Problem::from_url("https://atcoder.jp/contests/abc300/tasks/abc300_a")?;
    /// assert!(matches!(problem, Problem::AtCoder(_)));
    /// assert!(Problem::from_url("https://example.com/").is_err());
    /// # anyhow::Ok(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the URL is not of a problem on a supported judge.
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
            "codeforces.com" | "www.codeforces.com" | "mirror.codeforces.com" => {
                codeforces::Problem::from_path(&path).map(Self::Codeforces)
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
    ///
    /// # Errors
    ///
    /// Fails if the judge doesn't provide this kind of cases, or if they cannot be downloaded or saved.
    pub fn download(&self, client: &Client, kind: Kind, dir: &Path, format: &Format) -> Result<()> {
        let cases = match (self, kind) {
            (Self::AtCoder(problem), Kind::Sample) => problem.samples(client)?,
            (Self::AtCoder(_), Kind::System) => {
                bail!("AtCoder no longer publishes its system test cases")
            }
            (Self::Aoj(problem), Kind::Sample) => problem.samples(client)?,
            (Self::Aoj(problem), Kind::System) => problem.system_cases(client)?,
            (Self::Codeforces(_), Kind::Sample) => {
                bail!("Codeforces shows problems only to browsers: use `tj listen` instead")
            }
            (Self::Codeforces(_), Kind::System) => {
                bail!("Codeforces doesn't publish its system test cases")
            }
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
    /// Returns the directory of a problem if it is already downloaded.
    #[must_use]
    pub fn find(url: &str) -> Option<PathBuf> {
        let problem = Problem::from_url(url).ok()?;
        let dir = cache_dir(Path::new(VERIFY_CACHE), url);
        is_cached(&dir, &problem).then_some(dir)
    }

    /// Returns a directory with the cases in `test`, downloading them unless they are cached.
    ///
    /// # Errors
    ///
    /// Fails if the URL is not supported or the download fails.
    pub fn problem(&mut self, client: &Client, url: &str) -> Result<PathBuf> {
        let problem = Problem::from_url(url)?;
        let kind = if matches!(problem, Problem::AtCoder(_)) {
            Kind::Sample
        } else {
            Kind::System
        };
        let dir = cache_dir(Path::new(VERIFY_CACHE), url);
        if !is_cached(&dir, &problem) {
            if self.has_downloaded {
                thread::sleep(DOWNLOAD_INTERVAL);
            }
            self.has_downloaded = true;
            eprintln!("download: {url}");
            let format = Format::new(DEFAULT_FORMAT)?;
            fill(&dir, |dir| {
                problem.download(client, kind, &dir.join(TEST_DIR), &format)
            })?;
        }
        Ok(dir)
    }
}

/// Returns the directory for [`crate::record::Records`].
#[must_use]
pub fn records_dir() -> PathBuf {
    PathBuf::from(VERIFY_RECORDS)
}

/// Creates a directory to build a solution in. It is deleted when the value is dropped.
///
/// # Errors
///
/// Fails if the directory cannot be created.
pub fn build_dir() -> Result<TempDir> {
    fs::create_dir_all(VERIFY_CACHE)?;
    Ok(tempfile::Builder::new()
        .prefix("build-")
        .tempdir_in(VERIFY_CACHE)?)
}

fn is_cached(dir: &Path, problem: &Problem) -> bool {
    let tests = dir.join(TEST_DIR);
    if matches!(problem, Problem::LibraryChecker(_)) {
        tests.join(CHECKER).exists()
    } else {
        tests.exists()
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
