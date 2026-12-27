use std::{
    fmt, thread,
    time::{Duration, Instant},
};

use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::InvalidSelector;
use crate::{
    case::{self, Case, pair_samples},
    etiquette::ATCODER_POLL_INTERVAL,
    files,
    http::{self, Client, parse_url},
};

mod history;
mod performance;
mod standings;
mod submit;

pub use history::{PastSubmission, history};
pub use performance::{Predictor, predictor};
pub use standings::{Account, Row, Score, Standings, account, standings};
pub use submit::{Form, Language, Page};

const ORIGIN: &str = "https://atcoder.jp";

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid contest ID: {0}")]
    InvalidContest(String),
    #[error("contest {id} not found")]
    ContestNotFound {
        id: String,
        source: Box<http::Error>,
    },
    #[error("failed to get the tasks (running contests need `tj login`)")]
    Tasks(#[source] http::Error),
    #[error("failed to get the problem (running contests need `tj login`)")]
    Problem(#[source] http::Error),
    #[error("contest {0} has no tasks")]
    NoTasks(String),
    #[error("the page has no title")]
    NoTitle,
    #[error("a task has no link")]
    NoLink,
    #[error("invalid task ID: {0}")]
    InvalidTask(String),
    #[error("no samples found in the statement")]
    NoSamples,
    #[error("AtCoder shows this only with a login: run `tj login`")]
    NotLoggedIn,
    #[error("no submissions to {0}")]
    NoSubmissions(String),
    #[error("a submission has no {0}")]
    MalformedSubmission(&'static str),
    #[error("the list of favorite users has an unknown form")]
    MalformedFavorites,
    #[error("the submission page has no {0}")]
    MalformedForm(&'static str),
    #[error("AtCoder refused the submission")]
    Refused,
    #[error("invalid user name: {0}")]
    InvalidUser(String),
    #[error("failed to encode the submissions")]
    Encode(#[source] serde_json::Error),
    #[error("timed out")]
    TimedOut,
    #[error(transparent)]
    File(#[from] files::Error),
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Selector(#[from] InvalidSelector),
    #[error(transparent)]
    Case(#[from] case::Error),
}

/// A problem on [AtCoder](https://atcoder.jp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub contest: String,
    pub task: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contest {
    pub id: String,
    pub title: String,
    pub url: String,
}

/// A task of a contest on AtCoder or Codeforces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub label: String,
    pub title: String,
    pub url: String,
}

/// A row of the submission list of a contest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    task: String,
    language: String,
    /// The label on the page, such as `AC`, `WJ` or `2/7 WA`.
    status: String,
    is_judged: bool,
    /// The execution time and the memory. Empty before the verdict and for compile errors.
    usage: Vec<String>,
}

impl Submission {
    #[must_use]
    pub const fn is_judged(&self) -> bool {
        self.is_judged
    }

    #[must_use]
    pub fn is_accepted(&self) -> bool {
        self.is_judged && self.status == "AC"
    }
}

impl fmt::Display for Submission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}): {}", self.task, self.language, self.status)?;
        if !self.usage.is_empty() {
            write!(f, " ({})", self.usage.join(", "))?;
        }
        Ok(())
    }
}

impl Problem {
    pub(super) fn from_path(path: &[&str]) -> Option<Self> {
        match path {
            ["contests", contest, "tasks", task] if is_id(contest) && is_id(task) => Some(Self {
                contest: (*contest).to_owned(),
                task: (*task).to_owned(),
            }),
            _ => None,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("{}/tasks/{}", contest_url(&self.contest), self.task)
    }

    #[must_use]
    pub fn submit_url(&self) -> String {
        format!(
            "{}/submit?taskScreenName={}",
            contest_url(&self.contest),
            self.task
        )
    }

    pub(super) fn samples(&self, client: &Client) -> Result<Vec<Case>, Error> {
        let html = client.get_text(&self.url()).map_err(Error::Problem)?;
        parse_samples(&html)
    }
}

/// Returns the URL of a contest.
///
/// ```
/// use tj::judge::atcoder::contest_url;
/// assert_eq!(contest_url("abc300"), "https://atcoder.jp/contests/abc300");
/// ```
#[must_use]
pub fn contest_url(id: &str) -> String {
    format!("{ORIGIN}/contests/{id}")
}

/// Returns the URL of the submissions of the user to a contest.
#[must_use]
pub fn submissions_url(contest: &str) -> String {
    format!("{}/submissions/me", contest_url(contest))
}

/// Gets a contest without its tasks.
///
/// # Errors
///
/// Fails if the ID is invalid or the page is not available.
pub fn contest(client: &Client, id: &str) -> Result<Contest, Error> {
    if !is_id(id) {
        return Err(Error::InvalidContest(id.to_owned()));
    }
    let url = contest_url(id);
    let html = client.get_text(&url).map_err(|e| Error::ContestNotFound {
        id: id.to_owned(),
        source: e.into(),
    })?;
    Ok(Contest {
        id: id.to_owned(),
        title: parse_title(&html)?,
        url,
    })
}

/// Lists the tasks of a contest.
///
/// # Errors
///
/// Fails if the ID is invalid, or if the tasks are not visible, such as without a login during a
/// contest.
pub fn tasks(client: &Client, contest: &str) -> Result<Vec<Task>, Error> {
    if !is_id(contest) {
        return Err(Error::InvalidContest(contest.to_owned()));
    }
    let html = client
        .get_text(&format!("{}/tasks", contest_url(contest)))
        .map_err(Error::Tasks)?;
    let tasks = parse_tasks(&html)?;
    if tasks.is_empty() {
        return Err(Error::NoTasks(contest.to_owned()));
    }
    Ok(tasks)
}

/// Waits for the verdict on the latest submission of the user to a contest, showing the progress on
/// stderr.
///
/// # Errors
///
/// Fails without a login, if the page is not available, if there is nothing to wait for, or if
/// `timeout` passes first.
pub fn wait_for_verdict(
    client: &Client,
    contest: &str,
    timeout: Duration,
) -> Result<Submission, Error> {
    let start = Instant::now();
    let mut shown = String::new();
    loop {
        let submission = latest_submission(client, contest)?
            .ok_or_else(|| Error::NoSubmissions(contest.to_owned()))?;
        if submission.is_judged() {
            return Ok(submission);
        }
        let status = submission.to_string();
        if status != shown {
            eprintln!("{status}");
            shown = status;
        }
        if start.elapsed() >= timeout {
            return Err(Error::TimedOut);
        }
        thread::sleep(ATCODER_POLL_INTERVAL);
    }
}

fn latest_submission(client: &Client, contest: &str) -> Result<Option<Submission>, Error> {
    if !is_id(contest) {
        return Err(Error::InvalidContest(contest.to_owned()));
    }
    let url = submissions_url(contest);
    let html = String::from_utf8(get_private(client, &url)?)
        .map_err(|source| http::Error::NotUtf8 { url, source })?;
    parse_latest_submission(&html)
}

/// Fetches a page that needs a login.
fn get_private(client: &Client, url: &str) -> Result<Vec<u8>, Error> {
    if client.session().atcoder.is_none() {
        return Err(Error::NotLoggedIn);
    }
    let url = parse_url(url)?;
    let response = client.get_once(&url)?;
    match response.status {
        200 => Ok(response.body),
        // An expired session redirects to the login page.
        300..=399 => Err(Error::NotLoggedIn),
        status => Err(http::Error::Status { url, status }.into()),
    }
}

/// Tells whether the session of the client works.
///
/// # Errors
///
/// Fails if AtCoder cannot be reached or has a problem.
pub fn is_logged_in(client: &Client) -> Result<bool, http::Error> {
    // This page redirects to the login page without a session.
    let url = parse_url(&format!("{}/submit", contest_url("abc001")))?;
    client.shows(&url)
}

#[must_use]
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn parse_title(html: &str) -> Result<String, Error> {
    let html = Html::parse_document(html);
    let title = html
        .select(&selector("title")?)
        .next()
        .map(text)
        .ok_or(Error::NoTitle)?;
    let title = title.trim();
    Ok(title.strip_suffix(" - AtCoder").unwrap_or(title).to_owned())
}

fn parse_tasks(html: &str) -> Result<Vec<Task>, Error> {
    let html = Html::parse_document(html);
    let link = selector("td a")?;
    let mut tasks = vec![];
    for row in html.select(&selector("#main-div table > tbody > tr")?) {
        let mut links = row.select(&link);
        let (Some(label), Some(title)) = (links.next(), links.next()) else {
            continue;
        };
        let path = label.attr("href").ok_or(Error::NoLink)?;
        let id = path.rsplit('/').next().unwrap_or_default();
        if !is_id(id) {
            return Err(Error::InvalidTask(id.to_owned()));
        }
        tasks.push(Task {
            id: id.to_owned(),
            label: text(label).trim().to_owned(),
            title: text(title).trim().to_owned(),
            url: format!("{ORIGIN}{path}"),
        });
    }
    Ok(tasks)
}

fn parse_latest_submission(html: &str) -> Result<Option<Submission>, Error> {
    let html = Html::parse_document(html);
    let rows = selector("table > tbody > tr")?;
    let score = selector("td.submission-score")?;
    let row = html
        .select(&rows)
        .find(|row| row.select(&score).next().is_some());
    let Some(row) = row else {
        return Ok(None);
    };
    let find = |css, name| {
        let element = row.select(&selector(css)?).next();
        let element = element.ok_or(Error::MalformedSubmission(name))?;
        Ok::<_, Error>(text(element).trim().to_owned())
    };
    let usage = row
        .select(&selector("td")?)
        .map(|cell| text(cell).trim().to_owned())
        .filter(|cell| cell.ends_with(" ms") || cell.ends_with(" KB"))
        .collect();
    Ok(Some(Submission {
        task: find("a[href*='/tasks/']", "task")?,
        language: find("a[href*='f.Language=']", "language")?,
        status: find("span.label", "status")?,
        is_judged: row.select(&selector("td.waiting-judge")?).next().is_none(),
        usage,
    }))
}

fn parse_samples(html: &str) -> Result<Vec<Case>, Error> {
    let html = Html::parse_document(html);
    let mut first_language = None;
    let mut blocks = vec![];
    for pre in html.select(&selector("#task-statement pre")?) {
        let Some(title) = sample_title(pre) else {
            continue;
        };
        // The statement repeats the samples in each language.
        let language = language(pre);
        if *first_language.get_or_insert(language) == language {
            blocks.push((title, text(pre)));
        }
    }
    let cases = pair_samples(blocks)?;
    if cases.is_empty() {
        return Err(Error::NoSamples);
    }
    Ok(cases)
}

fn sample_title(pre: ElementRef<'_>) -> Option<String> {
    let (header, name) = if let Some(previous) = previous_element(pre) {
        // Very old statements have `p + pre.literal-block`.
        let is_literal = pre.value().classes().any(|c| c == "literal-block");
        let name = previous.value().name();
        (previous, if is_literal && name == "p" { "p" } else { "h3" })
    } else {
        // Old statements have `h3 + section > pre:first-child`.
        let section = pre.parent().and_then(ElementRef::wrap)?;
        (section.value().name() == "section")
            .then(|| previous_element(section))
            .flatten()
            .map(|header| (header, "h3"))?
    };
    let title = text(header);
    let is_sample = ["入力例", "出力例", "Sample Input", "Sample Output"]
        .iter()
        .any(|s| title.contains(s));
    (header.value().name() == name && is_sample).then_some(title)
}

fn language(element: ElementRef<'_>) -> Option<&str> {
    element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .flat_map(|e| e.value().classes())
        .find(|class| class.starts_with("lang-"))
}

pub(super) fn previous_element(element: ElementRef<'_>) -> Option<ElementRef<'_>> {
    element.prev_siblings().find_map(ElementRef::wrap)
}

pub(super) fn text(element: ElementRef<'_>) -> String {
    element.text().collect()
}

pub(super) fn selector(css: &'static str) -> Result<Selector, InvalidSelector> {
    Selector::parse(css).map_err(|_| InvalidSelector(css))
}

#[cfg(test)]
mod tests;
