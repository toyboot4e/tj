use std::iter;

use scraper::Html;
use serde::Deserialize;
use thiserror::Error;
use url::Url;

use super::{
    InvalidSelector,
    atcoder::{previous_element, selector, text},
};
use crate::{
    case::{self, Case, pair_samples},
    etiquette::AOJ_CONNECTIONS,
    http::{self, Client},
    parallel,
};

const DATA: &str = "https://judgedat.u-aizu.ac.jp/testcases";
const API: &str = "https://judgeapi.u-aizu.ac.jp";

#[derive(Debug, Error)]
pub enum Error {
    #[error("problem {letter} not found in arena {arena}")]
    NotInArena { arena: String, letter: char },
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Selector(#[from] InvalidSelector),
    #[error(transparent)]
    Case(#[from] case::Error),
}

/// A problem on [Aizu Online Judge](https://onlinejudge.u-aizu.ac.jp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    Id(String),
    /// A problem of a contest, called arena, whose ID only the API tells.
    Arena {
        arena: String,
        letter: char,
    },
}

#[derive(Deserialize)]
struct ArenaProblem {
    id: String,
    #[serde(rename = "problemId")]
    problem_id: String,
}

#[derive(Deserialize)]
struct Sample {
    serial: u32,
    #[serde(rename = "in")]
    input: String,
    out: String,
}

#[derive(Deserialize)]
struct Cases {
    headers: Vec<CaseHeader>,
}

#[derive(Deserialize)]
struct CaseHeader {
    serial: u32,
    name: String,
}

#[derive(Deserialize)]
struct Description {
    html: String,
}

impl Problem {
    pub(super) fn from_url(url: &Url, path: &[&str]) -> Option<Self> {
        let id = match path {
            ["onlinejudge", "description.jsp"] => url
                .query_pairs()
                .find(|(key, _)| key == "id")?
                .1
                .into_owned(),
            ["services", "room.html"] => return Self::from_fragment(url.fragment()?),
            ["problems", id]
            | ["challenges", "sources", _, _, id]
            | ["courses", "library" | "lesson", _, _, _, id] => (*id).to_owned(),
            _ => return None,
        };
        is_id(&id).then_some(Self::Id(id))
    }

    /// Parses the end of a URL such as
    /// `https://onlinejudge.u-aizu.ac.jp/services/room.html#RitsCamp19Day2/problems/A`.
    fn from_fragment(fragment: &str) -> Option<Self> {
        let (arena, letter) = fragment.split_once("/problems/")?;
        let mut letters = letter.chars();
        let letter = letters.next().filter(char::is_ascii_alphabetic)?;
        (is_id(arena) && letters.next().is_none()).then(|| Self::Arena {
            arena: arena.to_owned(),
            letter: letter.to_ascii_uppercase(),
        })
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Self::Id(id) => format!("https://onlinejudge.u-aizu.ac.jp/problems/{id}"),
            Self::Arena { arena, letter } => format!(
                "https://onlinejudge.u-aizu.ac.jp/services/room.html#{arena}/problems/{letter}"
            ),
        }
    }

    fn id(&self, client: &Client) -> Result<String, Error> {
        let (arena, letter) = match self {
            Self::Id(id) => return Ok(id.clone()),
            Self::Arena { arena, letter } => (arena, *letter),
        };
        let problems: Vec<ArenaProblem> =
            client.get_json(&format!("{API}/arenas/{arena}/problems"))?;
        problems
            .into_iter()
            .find(|problem| problem.id == letter.to_string())
            .map(|problem| problem.problem_id)
            .ok_or_else(|| Error::NotInArena {
                arena: arena.clone(),
                letter,
            })
    }

    pub(super) fn samples(&self, client: &Client) -> Result<Vec<Case>, Error> {
        let id = self.id(client)?;
        let samples: Vec<Sample> = client.get_json(&format!("{DATA}/samples/{id}"))?;
        if samples.is_empty() {
            // Old problems have samples only in their statements.
            let description: Description =
                client.get_json(&format!("{API}/resources/descriptions/ja/{id}"))?;
            return parse_samples(&description.html);
        }
        Ok(samples
            .into_iter()
            .map(|sample| Case {
                name: format!("sample-{}", sample.serial),
                input: sample.input.into(),
                output: sample.out.into(),
            })
            .collect())
    }

    pub(super) fn system_cases(&self, client: &Client) -> Result<Vec<Case>, Error> {
        let id = self.id(client)?;
        let Cases { headers } = client.get_json(&format!("{DATA}/{id}/header"))?;
        // The JSON API truncates large files, but these endpoints don't.
        let urls: Vec<_> = headers
            .iter()
            .flat_map(|case| {
                ["in", "out"].map(|file| format!("{DATA}/{id}/{}/{file}", case.serial))
            })
            .collect();
        let mut files =
            parallel::try_map(&urls, AOJ_CONNECTIONS, |url| client.get(url))?.into_iter();
        Ok(headers
            .into_iter()
            .zip(iter::from_fn(|| files.next().zip(files.next())))
            .map(|(case, (input, output))| Case {
                name: case.name,
                input,
                output,
            })
            .collect())
    }
}

fn is_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn parse_samples(html: &str) -> Result<Vec<Case>, Error> {
    let html = Html::parse_fragment(html);
    let pre = selector("pre")?;
    Ok(pair_samples(html.select(&pre).filter_map(|pre| {
        let title = previous_element(pre).filter(|e| e.value().name() == "h3")?;
        let title = text(title);
        ["入力例", "出力例", "Sample Input", "Sample Output"]
            .iter()
            .any(|s| title.contains(s))
            .then(|| (title, text(pre)))
    }))?)
}

#[cfg(test)]
mod tests;
