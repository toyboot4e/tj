use std::{
    fmt, thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, de::DeserializeOwned};
use thiserror::Error;
use url::Url;

use super::atcoder::{Contest, Task};
use crate::http::{self, Client};

const ORIGIN: &str = "https://codeforces.com";
/// The time between requests. The API allows one per two seconds.
const POLL_INTERVAL: Duration = Duration::from_secs(3);
/// The number of latest submissions to look at.
const RECENT: usize = 20;

#[derive(Debug, Error)]
pub enum Error {
    #[error(
        "Codeforces doesn't list the problems of gyms without an account: use `tj listen` instead"
    )]
    Gym,
    #[error("Codeforces may be down or busy")]
    Unexpected(#[from] serde_json::Error),
    #[error("Codeforces refused the request: {0}")]
    Refused(String),
    #[error("{0} has no submissions")]
    NoSubmissions(String),
    #[error("timed out")]
    TimedOut,
    #[error(transparent)]
    Http(#[from] http::Error),
}

/// A contest or a gym on [Codeforces](https://codeforces.com).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContestId {
    pub id: u32,
    pub is_gym: bool,
}

/// A problem on [Codeforces](https://codeforces.com).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub contest: ContestId,
    /// What the contest calls the problem, such as `A` or `F1`.
    pub index: String,
}

impl ContestId {
    pub(super) fn from_path(path: &[&str]) -> Option<Self> {
        let (kind, id) = match path {
            [kind @ ("contest" | "gym"), id, ..] => (*kind, id),
            _ => return None,
        };
        Some(Self {
            id: id.parse().ok()?,
            is_gym: kind == "gym",
        })
    }

    #[must_use]
    pub fn url(self) -> String {
        let kind = if self.is_gym { "gym" } else { "contest" };
        format!("{ORIGIN}/{kind}/{}", self.id)
    }

    pub(super) fn fetch(self, client: &Client) -> Result<(Contest, Vec<Task>), Error> {
        if self.is_gym {
            return Err(Error::Gym);
        }
        // The API refuses parameters that would shorten the standings.
        let standings: Standings = call(client, "contest.standings", &[("contestId", &self.id)])?;
        Ok(self.with_problems(standings))
    }

    fn with_problems(self, standings: Standings) -> (Contest, Vec<Task>) {
        let contest = Contest {
            id: self.id.to_string(),
            title: standings.contest.name,
            url: self.url(),
        };
        let tasks = standings.problems.into_iter().map(|problem| Task {
            id: format!("{}{}", self.id, problem.index),
            title: problem.name,
            url: Problem {
                contest: self,
                index: problem.index.clone(),
            }
            .url(),
            label: problem.index,
        });
        (contest, tasks.collect())
    }
}

impl Problem {
    pub(super) fn from_path(path: &[&str]) -> Option<Self> {
        let (contest, index) = match path {
            ["contest" | "gym", _, "problem", index] => (ContestId::from_path(path)?, index),
            ["problemset", "problem", id, index] => {
                (ContestId::from_path(&["contest", id])?, index)
            }
            _ => return None,
        };
        let is_index = !index.is_empty() && index.bytes().all(|b| b.is_ascii_alphanumeric());
        is_index.then(|| Self {
            contest,
            index: index.to_ascii_uppercase(),
        })
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("{}/problem/{}", self.contest.url(), self.index)
    }

    #[must_use]
    pub fn submit_url(&self) -> String {
        format!(
            "{}/submit?submittedProblemIndex={}",
            self.contest.url(),
            self.index
        )
    }
}

#[derive(Deserialize)]
struct Response<T> {
    comment: Option<String>,
    result: Option<T>,
}

#[derive(Deserialize)]
struct Standings {
    contest: ContestInfo,
    problems: Vec<ProblemInfo>,
}

#[derive(Deserialize)]
struct ContestInfo {
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct ProblemInfo {
    index: String,
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    pub id: u64,
    contest_id: Option<u32>,
    problem: ProblemInfo,
    programming_language: String,
    verdict: Option<String>,
    testset: String,
    passed_test_count: u32,
    time_consumed_millis: u32,
    memory_consumed_bytes: u64,
}

impl Submission {
    #[must_use]
    pub fn is_judged(&self) -> bool {
        self.verdict
            .as_deref()
            .is_some_and(|verdict| !matches!(verdict, "TESTING" | "SUBMITTED"))
    }

    #[must_use]
    pub fn is_accepted(&self) -> bool {
        self.verdict.as_deref() == Some("OK")
    }

    fn is_for(&self, problem: &Problem) -> bool {
        self.contest_id == Some(problem.contest.id) && self.problem.index == problem.index
    }
}

impl fmt::Display for Submission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let contest = self
            .contest_id
            .map_or_else(String::new, |id| id.to_string());
        write!(
            f,
            "{contest}{} {} ({}): ",
            self.problem.index, self.problem.name, self.programming_language
        )?;
        let next_test = self.passed_test_count + 1;
        match self.verdict.as_deref() {
            _ if !self.is_judged() => return write!(f, "judging on test {next_test}"),
            Some("OK") if self.testset == "PRETESTS" => write!(f, "pretests passed")?,
            Some("OK") => write!(f, "accepted")?,
            Some(verdict @ ("COMPILATION_ERROR" | "SKIPPED" | "REJECTED")) => {
                return write!(f, "{}", words(verdict));
            }
            verdict => write!(
                f,
                "{} on test {next_test}",
                words(verdict.unwrap_or_default())
            )?,
        }
        write!(
            f,
            " ({} ms, {} MB)",
            self.time_consumed_millis,
            self.memory_consumed_bytes >> 20
        )
    }
}

fn words(verdict: &str) -> String {
    verdict.to_ascii_lowercase().replace('_', " ")
}

/// Lists the latest submissions of a user, the newest first.
///
/// # Errors
///
/// Fails if the API cannot be reached or refuses the request, such as for an unknown user.
pub fn submissions(client: &Client, handle: &str) -> Result<Vec<Submission>, Error> {
    call(
        client,
        "user.status",
        &[("handle", &handle), ("from", &1), ("count", &RECENT)],
    )
}

/// Waits for the verdict on the latest submission of a user.
///
/// With a problem and an ID, it waits for a submission to the problem that is newer than the ID.
///
/// # Errors
///
/// Fails if the API does, if there is nothing to wait for, or if `timeout` passes first.
pub fn wait_for_verdict(
    client: &Client,
    handle: &str,
    newer_than: Option<(&Problem, u64)>,
    timeout: Duration,
) -> Result<Submission, Error> {
    let start = Instant::now();
    let mut shown = String::new();
    loop {
        let submissions = submissions(client, handle)?;
        let submission = select(submissions, newer_than);
        if submission.is_none() && newer_than.is_none() {
            return Err(Error::NoSubmissions(handle.to_owned()));
        }
        if let Some(submission) = submission {
            if submission.is_judged() {
                return Ok(submission);
            }
            let status = submission.to_string();
            if status != shown {
                eprintln!("{status}");
                shown = status;
            }
        }
        if start.elapsed() >= timeout {
            return Err(Error::TimedOut);
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn select(submissions: Vec<Submission>, newer_than: Option<(&Problem, u64)>) -> Option<Submission> {
    submissions
        .into_iter()
        .find(|s| newer_than.is_none_or(|(problem, id)| s.id > id && s.is_for(problem)))
}

fn call<T: DeserializeOwned>(
    client: &Client,
    method: &str,
    parameters: &[(&str, &dyn ToString)],
) -> Result<T, Error> {
    let parameters = parameters
        .iter()
        .map(|(key, value)| (key, value.to_string()));
    let url = format!("{ORIGIN}/api/{method}");
    let url = Url::parse_with_params(&url, parameters)
        .map_err(|source| http::Error::InvalidUrl { url, source })?;
    parse(&client.get_once(&url)?.body)
}

fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, Error> {
    let response: Response<T> = serde_json::from_slice(body)?;
    response.result.ok_or_else(|| {
        let comment = response.comment;
        Error::Refused(comment.unwrap_or_else(|| "no result".to_owned()))
    })
}

#[cfg(test)]
mod tests;
