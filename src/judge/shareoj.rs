use std::io;

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::Value;
use thiserror::Error;

use crate::{
    case::{self, Case, pair_samples},
    http::{self, Client, parse_url},
};

pub use account::{is_logged_in, log_in, refresh};
pub use google::GoogleLogin;
pub use submit::{Language, Submission, Target, languages, wait_for_verdict};

mod account;
mod google;
mod submit;

const ORIGIN: &str = "https://www.share-oj.net";
const API: &str = "https://api.share-oj.net";

#[derive(Debug, Error)]
pub enum Error {
    #[error("problem {0} not found in the contest, which shows its problems only after it starts")]
    NotInContest(String),
    #[error("ShareOJ returned {status}: {code}")]
    Refused { status: u16, code: String },
    #[error("ShareOJ needs more steps to log in, so log in at {ORIGIN}/login first")]
    IncompleteLogin,
    #[error("the login with Google failed or was canceled in the browser")]
    GoogleLogin,
    #[error("failed to wait for the browser")]
    Listen(#[source] io::Error),
    #[error("failed to get random bytes")]
    Random(#[source] getrandom::Error),
    #[error("timed out")]
    TimedOut,
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Case(#[from] case::Error),
}

/// A UUID, which URLs of pages have as 22 digits in base 62.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Id(u128);

/// A problem on [ShareOJ](https://www.share-oj.net).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// `/problems/{id}`
    Id(Id),
    /// `/contests/{contest}/{label}`
    Contest { contest: Id, label: String },
}

#[derive(Deserialize)]
struct Contest {
    status: String,
    problems: Vec<ContestProblem>,
}

/// The response to requests that ShareOJ refuses.
#[derive(Deserialize)]
struct Refusal {
    /// Such as `submission_rate_limited`.
    error: String,
}

#[derive(Deserialize)]
struct ContestProblem {
    /// Empty before the contest starts.
    id: String,
}

#[derive(Deserialize)]
struct Samples {
    items: Vec<Sample>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sample {
    input: String,
    output: String,
    input_file: Option<File>,
    output_file: Option<File>,
}

/// Replaces text that is too long for the response.
#[derive(Deserialize)]
struct File {
    url: String,
}

#[derive(Deserialize)]
struct Statement {
    markdown: String,
}

impl Id {
    const DIGITS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    const LEN: usize = 22;

    fn parse(id: &str) -> Option<Self> {
        if id.len() == Self::LEN {
            return id
                .bytes()
                .try_fold(0_u128, |n, byte| {
                    let digit = Self::DIGITS.iter().position(|&digit| digit == byte)?;
                    n.checked_mul(62)?.checked_add(digit.try_into().ok()?)
                })
                .map(Self);
        }
        let parts: Vec<_> = id.split('-').collect();
        let is_uuid = parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
            && id.bytes().all(|b| b == b'-' || b.is_ascii_hexdigit());
        is_uuid.then(|| u128::from_str_radix(&parts.concat(), 16).ok().map(Self))?
    }

    fn short(self) -> String {
        let mut rest = self.0;
        let mut digits = [' '; Self::LEN];
        for digit in digits.iter_mut().rev() {
            *digit = Self::DIGITS[(rest % 62) as usize].into();
            rest /= 62;
        }
        digits.iter().collect()
    }

    fn uuid(self) -> String {
        let hex = format!("{:032x}", self.0);
        [
            &hex[..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..],
        ]
        .join("-")
    }
}

impl Problem {
    pub(super) fn from_path(path: &[&str]) -> Option<Self> {
        match path {
            ["problems", id] => Id::parse(id).map(Self::Id),
            ["contests", contest, label] => {
                index(label)?;
                Some(Self::Contest {
                    contest: Id::parse(contest)?,
                    label: (*label).to_owned(),
                })
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Self::Id(id) => format!("{ORIGIN}/problems/{}", id.short()),
            Self::Contest { contest, label } => {
                format!("{ORIGIN}/contests/{}/{label}", contest.short())
            }
        }
    }

    pub(super) fn samples(&self, client: &Client) -> Result<Vec<Case>, Error> {
        let (contest, label) = match self {
            Self::Id(id) => return published_samples(client, &id.uuid()),
            Self::Contest { contest, label } => (contest, label),
        };
        let (id, is_ended) = contest_problem(client, *contest, label)?;
        if is_ended {
            return published_samples(client, &id);
        }
        // The samples have their own page only after the contest.
        let contest = contest.uuid();
        statement_samples(client, &format!("{API}/contests/{contest}/problems/{id}"))
    }
}

/// Returns the ID of a problem, and whether its contest is over.
fn contest_problem(client: &Client, contest: Id, label: &str) -> Result<(String, bool), Error> {
    let Contest { status, problems } =
        client.get_json(&format!("{API}/contests/{}", contest.uuid()))?;
    let id = index(label)
        .and_then(|index| problems.into_iter().nth(index))
        .map(|problem| problem.id)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| Error::NotInContest(label.to_owned()))?;
    Ok((id, status == "ended"))
}

fn post<T: DeserializeOwned>(client: &Client, url: &str, body: &Value) -> Result<T, Error> {
    let target = parse_url(url)?;
    let response = client.post(&target, "application/json", body.to_string().as_bytes())?;
    let status = response.status;
    if !(200..300).contains(&status) {
        return Err(match serde_json::from_slice(&response.body) {
            Ok(Refusal { error: code }) => Error::Refused { status, code },
            Err(_) => http::Error::Status {
                url: target,
                status,
            }
            .into(),
        });
    }
    let source = match serde_json::from_slice(&response.body) {
        Ok(value) => return Ok(value),
        Err(source) => source,
    };
    let url = url.to_owned();
    Err(http::Error::Unexpected { url, source }.into())
}

/// Converts `A`, …, `Z`, `AA`, … to an index from zero.
fn index(label: &str) -> Option<usize> {
    if !(1..=3).contains(&label.len()) || !label.bytes().all(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let number = label
        .bytes()
        .fold(0, |n, letter| n * 26 + usize::from(letter - b'A') + 1);
    Some(number - 1)
}

fn published_samples(client: &Client, id: &str) -> Result<Vec<Case>, Error> {
    let url = format!("{API}/problems/{id}");
    let Samples { items } = client.get_json(&format!("{url}/samples"))?;
    if items.is_empty() {
        // The author may have written them only in the statement.
        return statement_samples(client, &url);
    }
    let content = |text: String, file: Option<File>| match file {
        Some(file) => client.get(&file.url),
        None => Ok(text.into_bytes()),
    };
    items
        .into_iter()
        .zip(1..)
        .map(|(sample, number)| {
            Ok(Case {
                // Their own names can be empty.
                name: format!("sample-{number}"),
                input: content(sample.input, sample.input_file)?,
                output: content(sample.output, sample.output_file)?,
            })
        })
        .collect()
}

fn statement_samples(client: &Client, url: &str) -> Result<Vec<Case>, Error> {
    let Statement { markdown } = client.get_json(url)?;
    Ok(pair_samples(sample_blocks(&markdown))?)
}

/// Returns the first code block below each heading of a sample, with the heading.
///
/// Authors write `## 入力例 1`, or `### 入力` below `## サンプル 1`.
fn sample_blocks(markdown: &str) -> Vec<(String, String)> {
    let mut blocks = vec![];
    // The current heading and those above it, with their levels.
    let mut headings: Vec<(usize, &str)> = vec![];
    let mut is_taken = false;
    let mut lines = markdown.lines();
    while let Some(line) = lines.next() {
        if let Some((level, title)) = heading(line) {
            headings.retain(|&(above, _)| above < level);
            headings.push((level, title));
            is_taken = false;
        } else if let Some(fence) = fence(line) {
            let code: Vec<_> = lines
                .by_ref()
                .take_while(|line| !closes(line, fence))
                .collect();
            if !is_taken && is_sample(&headings) {
                let title = headings.last().map_or("", |&(_, title)| title);
                blocks.push((title.to_owned(), code.join("\n")));
                is_taken = true;
            }
        }
    }
    blocks
}

fn is_sample(headings: &[(usize, &str)]) -> bool {
    let has = |title: &str, words: &[&str]| {
        let title = title.to_ascii_lowercase();
        words.iter().any(|word| title.contains(word))
    };
    headings.last().is_some_and(|(_, title)| {
        // Interactive problems show both sides under `入出力例`.
        has(title, &["入力", "出力", "input", "output"]) && !has(title, &["入出力", "説明"])
    }) && headings
        .iter()
        .any(|(_, title)| has(title, &["例", "サンプル", "sample", "example"]))
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let title = line.trim_start_matches('#');
    let level = line.len() - title.len();
    ((1..=6).contains(&level) && title.starts_with(' ')).then(|| (level, title.trim()))
}

/// Returns the characters that open a code block.
fn fence(line: &str) -> Option<&str> {
    let line = line.trim_start();
    ['`', '~'].into_iter().find_map(|mark| {
        let len = line.len() - line.trim_start_matches(mark).len();
        (len >= 3).then(|| &line[..len])
    })
}

fn closes(line: &str, fence: &str) -> bool {
    let line = line.trim();
    line.starts_with(fence) && line.trim_start_matches(&fence[..1]).is_empty()
}

#[cfg(test)]
mod tests;
