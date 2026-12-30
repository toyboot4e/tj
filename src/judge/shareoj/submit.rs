use std::{
    fmt::{self, Display, Formatter},
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::json;

use super::{API, Error, Id, ORIGIN, Problem, post};
use crate::{
    etiquette::SHAREOJ_POLL_INTERVAL,
    http::{self, Client},
};

#[derive(Deserialize)]
struct Runtimes {
    items: Vec<Language>,
}

/// A language for submission.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Language {
    pub id: String,
    /// The name with the version, such as `C++23 (GCC)`.
    #[serde(rename = "label")]
    pub name: String,
}

/// Where to submit solutions to a problem.
#[derive(Debug, PartialEq, Eq)]
pub struct Target {
    problem: String,
    /// The contest if it is running.
    contest: Option<String>,
}

/// A submission of the user.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Submission {
    id: String,
    problem_title: String,
    /// The ID of the language.
    runtime: String,
    status: String,
    progress: Option<Progress>,
    result: Option<Judgement>,
}

#[derive(Debug, Deserialize)]
struct Progress {
    completed: u64,
    total: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Judgement {
    verdict: String,
    cpu_time_ms: Option<f64>,
    memory_bytes: Option<u64>,
    scoring: Option<Score>,
}

/// Hundredths of points.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Score {
    score: u64,
    max_score: u64,
}

impl Problem {
    /// Finds where to submit.
    ///
    /// # Errors
    ///
    /// Fails if ShareOJ cannot be reached, or if the contest doesn't show the problem.
    pub fn target(&self, client: &Client) -> Result<Target, Error> {
        match self {
            Self::Id(id) => Ok(Target {
                problem: id.uuid(),
                contest: None,
            }),
            Self::Contest { contest, label } => {
                let (id, is_ended) = super::contest_problem(client, *contest, label)?;
                Ok(Target {
                    problem: id,
                    contest: (!is_ended).then(|| contest.uuid()),
                })
            }
        }
    }
}

impl Target {
    /// Submits a solution.
    ///
    /// # Errors
    ///
    /// Fails if ShareOJ cannot be reached or refuses the submission, such as without a login.
    pub fn submit(&self, client: &Client, language: &str, code: &str) -> Result<Submission, Error> {
        let mut body = json!({
            "problemId": self.problem,
            "runtime": language,
            "source": code,
        });
        if let Some(contest) = &self.contest {
            body["contestId"] = json!(contest);
        }
        post(client, &format!("{API}/my/submissions"), &body)
    }
}

impl Submission {
    /// Returns the URL of its page, which only the user can see.
    #[must_use]
    pub fn url(&self) -> String {
        let id = Id::parse(&self.id).map_or_else(|| self.id.clone(), Id::short);
        format!("{ORIGIN}/my/submissions/{id}")
    }

    #[must_use]
    pub fn is_accepted(&self) -> bool {
        self.judged().is_some_and(|result| result.verdict == "AC")
    }

    fn judged(&self) -> Option<&Judgement> {
        self.result.as_ref().filter(|_| self.status == "DONE")
    }
}

impl Display for Submission {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}): ", self.problem_title, self.runtime)?;
        let Some(result) = self.judged() else {
            return match &self.progress {
                Some(Progress { completed, total }) if *total > 0 => {
                    write!(f, "judging {completed}/{total}")
                }
                _ => write!(f, "waiting for the judge"),
            };
        };
        write!(f, "{}", result.verdict)?;
        if let Some(Score { score, max_score }) = result.scoring {
            let points = |hundredths: u64| {
                let points = format!("{}.{:02}", hundredths / 100, hundredths % 100);
                points
                    .trim_end_matches('0')
                    .trim_end_matches('.')
                    .to_owned()
            };
            write!(f, " {}/{} points", points(score), points(max_score))?;
        }
        if let (Some(time), Some(memory)) = (result.cpu_time_ms, result.memory_bytes) {
            write!(f, " ({time:.0} ms, {} MB)", memory >> 20)?;
        }
        Ok(())
    }
}

/// Lists the languages for submission.
///
/// # Errors
///
/// Fails if ShareOJ cannot be reached.
pub fn languages(client: &Client) -> Result<Vec<Language>, http::Error> {
    let Runtimes { items } = client.get_json(&format!("{API}/runtimes"))?;
    Ok(items)
}

/// Waits for the verdict on a submission, showing the progress on stderr.
///
/// # Errors
///
/// Fails if ShareOJ cannot be reached, or if `timeout` passes first.
pub fn wait_for_verdict(
    client: &Client,
    mut submission: Submission,
    timeout: Duration,
) -> Result<Submission, Error> {
    let start = Instant::now();
    let url = format!("{API}/my/submissions/{}", submission.id);
    let mut shown = String::new();
    while submission.judged().is_none() {
        let status = submission.to_string();
        if status != shown {
            eprintln!("{status}");
            shown = status;
        }
        if start.elapsed() >= timeout {
            return Err(Error::TimedOut);
        }
        client.wait(SHAREOJ_POLL_INTERVAL);
        submission = client.get_json(&url)?;
    }
    Ok(submission)
}

#[cfg(test)]
mod tests;
