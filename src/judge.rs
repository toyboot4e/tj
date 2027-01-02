use std::{
    fs, io,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use tempfile::TempDir;
use thiserror::Error;
use url::Url;

use crate::{
    case::{self, Case, DEFAULT_FORMAT, Format},
    error::Chain,
    files,
    http::{self, Client},
    paths::{TEST_DIR, VERIFY_CACHE, VERIFY_RECORDS},
    runner::CHECKER,
    style,
};

pub mod aoj;
pub mod atcoder;
pub mod codeforces;
mod downloads;
pub mod library_checker;
pub mod shareoj;
pub mod yukicoder;

pub use downloads::{Downloads, Judge};

#[derive(Debug, Error)]
pub enum Error {
    #[error("unsupported URL: {0}")]
    UnsupportedUrl(String),
    #[error("unsupported contest: {0}")]
    UnsupportedContest(String),
    #[error("AtCoder no longer publishes its system test cases")]
    AtCoderSystemCases,
    #[error("Codeforces shows problems only to browsers: use `tj listen` instead")]
    CodeforcesSamples,
    #[error("Codeforces doesn't publish its system test cases")]
    CodeforcesSystemCases,
    #[error("ShareOJ doesn't publish its system test cases")]
    ShareOjSystemCases,
    #[error("no test cases found")]
    NoCases,
    #[error(transparent)]
    AtCoder(#[from] atcoder::Error),
    #[error(transparent)]
    Aoj(#[from] aoj::Error),
    #[error(transparent)]
    Codeforces(#[from] codeforces::Error),
    #[error(transparent)]
    Yukicoder(#[from] yukicoder::Error),
    #[error(transparent)]
    LibraryChecker(#[from] library_checker::Error),
    #[error(transparent)]
    ShareOj(#[from] shareoj::Error),
    #[error(transparent)]
    Case(#[from] case::Error),
    #[error(transparent)]
    File(#[from] files::Error),
    #[error(transparent)]
    Http(#[from] http::Error),
}

/// A CSS selector of this program is malformed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("invalid selector: {0}")]
pub struct InvalidSelector(&'static str);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    AtCoder(atcoder::Problem),
    Aoj(aoj::Problem),
    Codeforces(codeforces::Problem),
    Yukicoder(yukicoder::Problem),
    LibraryChecker(library_checker::Problem),
    ShareOj(shareoj::Problem),
}

/// A contest on AtCoder or Codeforces.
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
    /// # Ok::<_, tj::judge::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if it is neither an ID nor the URL of a contest on AtCoder or Codeforces.
    pub fn parse(name: &str) -> Result<Self, Error> {
        if let Ok(id) = name.parse() {
            return Ok(Self::Codeforces(codeforces::ContestId {
                id,
                is_gym: false,
            }));
        }
        if atcoder::is_id(name) {
            return Ok(Self::AtCoder(name.to_owned()));
        }
        let url = Url::parse(name).map_err(|_| Error::UnsupportedContest(name.to_owned()))?;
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
        contest.ok_or_else(|| Error::UnsupportedContest(name.to_owned()))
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
    /// Fails if the contest doesn't exist or is a gym, or if the judge cannot be reached.
    pub fn info(&self, client: &Client) -> Result<atcoder::Contest, Error> {
        match self {
            Self::AtCoder(id) => Ok(atcoder::contest(client, id)?),
            Self::Codeforces(id) => Ok(id.fetch(client)?.0),
        }
    }

    /// Gets a contest with its tasks.
    ///
    /// # Errors
    ///
    /// Fails if the contest is a gym, or if it or its tasks are not available, such as before it
    /// starts.
    pub fn fetch(&self, client: &Client) -> Result<(atcoder::Contest, Vec<atcoder::Task>), Error> {
        match self {
            Self::AtCoder(id) => Ok((atcoder::contest(client, id)?, atcoder::tasks(client, id)?)),
            Self::Codeforces(id) => Ok(id.fetch(client)?),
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
    /// # Ok::<_, tj::judge::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the URL is not of a problem on a supported judge.
    pub fn from_url(url: &str) -> Result<Self, Error> {
        let parsed = http::parse_url(url)?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(Error::UnsupportedUrl(url.to_owned()));
        }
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
            "www.share-oj.net" => shareoj::Problem::from_path(&path).map(Self::ShareOj),
            _ => None,
        };
        problem.ok_or_else(|| Error::UnsupportedUrl(url.to_owned()))
    }

    /// Saves the test cases, and the checker if there is one.
    ///
    /// # Errors
    ///
    /// Fails if the judge doesn't provide this kind of cases, or if they cannot be downloaded or saved.
    pub fn download(
        &self,
        client: &Client,
        kind: Kind,
        dir: &Path,
        format: &Format,
    ) -> Result<(), Error> {
        self.fetch(client, kind)?.save(dir, format)
    }

    /// Gets the test cases without saving them. Those of Library Checker are generated only when
    /// they are saved.
    ///
    /// # Errors
    ///
    /// Fails if the judge doesn't provide this kind of cases, or if they cannot be downloaded.
    pub fn fetch(&self, client: &Client, kind: Kind) -> Result<Fetched<'_>, Error> {
        let cases = match (self, kind) {
            (Self::AtCoder(problem), Kind::Sample) => problem.samples(client)?,
            (Self::AtCoder(_), Kind::System) => return Err(Error::AtCoderSystemCases),
            (Self::Aoj(problem), Kind::Sample) => problem.samples(client)?,
            (Self::Aoj(problem), Kind::System) => problem.system_cases(client)?,
            (Self::Codeforces(_), Kind::Sample) => return Err(Error::CodeforcesSamples),
            (Self::Codeforces(_), Kind::System) => return Err(Error::CodeforcesSystemCases),
            (Self::Yukicoder(problem), Kind::Sample) => problem.samples(client)?,
            (Self::Yukicoder(problem), Kind::System) => problem.system_cases(client)?,
            (Self::ShareOj(problem), Kind::Sample) => problem.samples(client)?,
            (Self::ShareOj(_), Kind::System) => return Err(Error::ShareOjSystemCases),
            (Self::LibraryChecker(problem), _) => {
                return Ok(Fetched(Source::Generator(problem, kind)));
            }
        };
        Ok(Fetched(Source::Cases(cases)))
    }
}

/// Test cases from [`Problem::fetch`] that are not saved yet.
#[derive(Debug)]
pub struct Fetched<'a>(Source<'a>);

#[derive(Debug)]
enum Source<'a> {
    Cases(Vec<Case>),
    Generator(&'a library_checker::Problem, Kind),
}

impl Fetched<'_> {
    /// Saves the test cases, and the checker if there is one.
    ///
    /// # Errors
    ///
    /// Fails if there are no cases, or if they cannot be generated or saved.
    pub fn save(&self, dir: &Path, format: &Format) -> Result<(), Error> {
        match &self.0 {
            Source::Cases(cases) => write_cases(dir, format, cases),
            Source::Generator(problem, kind) => Ok(problem.generate(*kind, dir, format)?),
        }
    }
}

fn write_cases(dir: &Path, format: &Format, cases: &[Case]) -> Result<(), Error> {
    if cases.is_empty() {
        return Err(Error::NoCases);
    }
    for case in cases {
        format.write(dir, case)?;
    }
    Ok(())
}

/// The file that identifies the test cases of Library Checker in [`Cache`].
const VERSION: &str = "version";

/// Test cases for verification, in the current directory.
#[derive(Debug)]
pub struct Cache;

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
    pub fn problem(client: &Client, url: &str) -> Result<PathBuf, Error> {
        let problem = Problem::from_url(url)?;
        let kind = if matches!(problem, Problem::AtCoder(_) | Problem::ShareOj(_)) {
            Kind::Sample
        } else {
            Kind::System
        };
        let dir = cache_dir(Path::new(VERIFY_CACHE), url);
        if !is_cached(&dir, &problem) {
            eprintln!("\ndownload: {}", style::url(url));
            let format = Format::new(DEFAULT_FORMAT)?;
            fill(&dir, |dir| {
                problem.download(client, kind, &dir.join(TEST_DIR), &format)?;
                if let Problem::LibraryChecker(problem) = &problem {
                    files::write(&dir.join(VERSION), problem.version()?)?;
                }
                Ok(())
            })?;
        }
        Ok(dir)
    }

    /// Returns a file that changes with the test cases of a problem, if they can change.
    #[must_use]
    pub fn version(url: &str) -> Option<PathBuf> {
        Some(Self::find(url)?.join(VERSION)).filter(|path| path.exists())
    }

    /// Deletes the test cases that changed on Library Checker, so that they are generated again.
    ///
    /// Only warns if it cannot tell, such as without a connection.
    pub fn remove_outdated<'a>(urls: impl IntoIterator<Item = &'a str>) {
        let cached: Vec<_> = urls
            .into_iter()
            .filter_map(|url| match Problem::from_url(url) {
                Ok(Problem::LibraryChecker(problem)) => Some((problem, Self::find(url)?)),
                _ => None,
            })
            .collect();
        if cached.is_empty() {
            return;
        }
        let warn = |error: &Error| {
            eprintln!(
                "{} test cases of Library Checker may be outdated: {}",
                style::warning(),
                style::code_stderr(&Chain(error).to_string())
            );
        };
        if let Err(e) = library_checker::update_repository(false) {
            return warn(&e.into());
        }
        for (problem, dir) in cached {
            if let Err(e) = remove_if_outdated(&problem, &dir) {
                warn(&e);
            }
        }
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
pub fn build_dir() -> Result<TempDir, files::Error> {
    files::create_dir(Path::new(VERIFY_CACHE))?;
    tempfile::Builder::new()
        .prefix("build-")
        .tempdir_in(VERIFY_CACHE)
        .map_err(files::Error::Temporary)
}

fn remove_if_outdated(problem: &library_checker::Problem, dir: &Path) -> Result<(), Error> {
    let version = problem.version()?;
    if fs::read_to_string(dir.join(VERSION)).is_ok_and(|cached| cached == version) {
        return Ok(());
    }
    Ok(remove_dir_if_exists(dir)?)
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
fn fill(dir: &Path, write: impl FnOnce(&Path) -> Result<(), Error>) -> Result<(), Error> {
    let partial = dir.with_extension("partial");
    remove_dir_if_exists(&partial)?;
    files::create_dir(&partial)?;
    write(&partial)?;
    remove_dir_if_exists(dir)?;
    Ok(fs::rename(&partial, dir).map_err(files::Error::write(dir))?)
}

fn remove_dir_if_exists(path: &Path) -> Result<(), files::Error> {
    match fs::remove_dir_all(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(files::Error::delete(path)(e)),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
