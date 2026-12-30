use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock, PoisonError},
};

use super::{Cache, Error, Problem};
use crate::http::Client;

type Outcome = Result<PathBuf, Arc<Error>>;

/// The judges whose test cases [`Downloads`] can get over HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Judge {
    AtCoder,
    Aoj,
    Yukicoder,
    ShareOj,
}

impl Judge {
    pub const ALL: [Self; 4] = [Self::AtCoder, Self::Aoj, Self::Yukicoder, Self::ShareOj];

    /// Returns `None` if the test cases don't come over HTTP.
    #[must_use]
    pub const fn of(problem: &Problem) -> Option<Self> {
        match problem {
            Problem::AtCoder(_) => Some(Self::AtCoder),
            Problem::Aoj(_) => Some(Self::Aoj),
            Problem::Yukicoder(_) => Some(Self::Yukicoder),
            Problem::ShareOj(_) => Some(Self::ShareOj),
            Problem::Codeforces(_) | Problem::LibraryChecker(_) => None,
        }
    }
}

/// Gets the test cases of each problem at most once, and of one problem at a time from each judge.
pub struct Downloads<'a> {
    client: &'a Client,
    problems: Mutex<HashMap<String, Arc<OnceLock<Outcome>>>>,
    judges: [Mutex<()>; Judge::ALL.len()],
    /// For the test cases that are generated.
    generating: Mutex<()>,
}

impl<'a> Downloads<'a> {
    #[must_use]
    pub fn new(client: &'a Client) -> Self {
        Self {
            client,
            problems: Mutex::default(),
            judges: Default::default(),
            generating: Mutex::default(),
        }
    }

    /// Returns a directory with the cases in `test`, downloading them unless they are cached.
    ///
    /// # Errors
    ///
    /// Fails if the URL is not supported or the download fails, now or before.
    pub fn get(&self, url: &str) -> Outcome {
        self.get_with(url, || Cache::problem(self.client, url))
    }

    fn get_with(&self, url: &str, download: impl FnOnce() -> Result<PathBuf, Error>) -> Outcome {
        let problem = Problem::from_url(url)?;
        let outcome = Arc::clone(
            self.problems
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .entry(url.to_owned())
                .or_default(),
        );
        outcome
            .get_or_init(|| {
                let turn = Judge::of(&problem)
                    .map_or(&self.generating, |judge| &self.judges[judge as usize]);
                let _guard = turn.lock().unwrap_or_else(PoisonError::into_inner);
                download().map_err(Arc::new)
            })
            .clone()
    }
}

#[cfg(test)]
mod tests;
