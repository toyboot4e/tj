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
    http::{self, Client},
};

const DATA: &str = "https://judgedat.u-aizu.ac.jp/testcases";

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Selector(#[from] InvalidSelector),
    #[error(transparent)]
    Case(#[from] case::Error),
}

/// A problem on [Aizu Online Judge](https://onlinejudge.u-aizu.ac.jp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub id: String,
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
            ["problems", id]
            | ["challenges", "sources", _, _, id]
            | ["courses", "library" | "lesson", _, _, _, id] => (*id).to_owned(),
            _ => return None,
        };
        let is_valid = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        is_valid.then_some(Self { id })
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("https://onlinejudge.u-aizu.ac.jp/problems/{}", self.id)
    }

    pub(super) fn samples(&self, client: &Client) -> Result<Vec<Case>, Error> {
        let samples: Vec<Sample> = client.get_json(&format!("{DATA}/samples/{}", self.id))?;
        if samples.is_empty() {
            // Old problems have samples only in their statements.
            let description: Description = client.get_json(&format!(
                "https://judgeapi.u-aizu.ac.jp/resources/descriptions/ja/{}",
                self.id
            ))?;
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
        let cases: Cases = client.get_json(&format!("{DATA}/{}/header", self.id))?;
        cases
            .headers
            .into_iter()
            .map(|case| {
                // The JSON API truncates large files, but these endpoints don't.
                let url = format!("{DATA}/{}/{}", self.id, case.serial);
                Ok(Case {
                    input: client.get(&format!("{url}/in"))?,
                    output: client.get(&format!("{url}/out"))?,
                    name: case.name,
                })
            })
            .collect()
    }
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
