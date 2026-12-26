use std::{
    collections::BTreeMap,
    io::{self, Cursor, Read},
};

use scraper::Html;
use serde::Deserialize;
use thiserror::Error;
use zip::{ZipArchive, result::ZipError};

use super::{
    InvalidSelector,
    atcoder::{previous_element, selector, text},
};
use crate::{
    case::{self, Case, pair_samples},
    http::{self, Client, parse_url},
};

const ORIGIN: &str = "https://yukicoder.me";

#[derive(Debug, Error)]
pub enum Error {
    #[error("yukicoder needs an API key: run `tj login yukicoder` or set $YUKICODER_TOKEN")]
    NoKey,
    #[error("yukicoder returned {status}: {message}")]
    Refused { status: u16, message: String },
    #[error("invalid ZIP file")]
    InvalidZip(#[source] Box<ZipError>),
    #[error("failed to extract the ZIP file")]
    Extract(#[from] io::Error),
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Selector(#[from] InvalidSelector),
    #[error(transparent)]
    Case(#[from] case::Error),
}

impl From<ZipError> for Error {
    fn from(error: ZipError) -> Self {
        Self::InvalidZip(Box::new(error))
    }
}

/// A problem on [yukicoder](https://yukicoder.me).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// `/problems/no/{number}`
    Number(u32),
    /// `/problems/{id}`
    Id(u32),
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Language {
    pub id: String,
    pub name: String,
    pub ver: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Info {
    problem_id: u32,
}

impl Problem {
    pub(super) fn from_path(path: &[&str]) -> Option<Self> {
        match path {
            ["problems", "no", number] => number.parse().ok().map(Self::Number),
            ["problems", id] => id.parse().ok().map(Self::Id),
            _ => None,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("{ORIGIN}/{}", self.path())
    }

    fn path(&self) -> String {
        match self {
            Self::Number(number) => format!("problems/no/{number}"),
            Self::Id(id) => format!("problems/{id}"),
        }
    }

    pub(super) fn samples(&self, client: &Client) -> Result<Vec<Case>, Error> {
        parse_samples(&client.get_text(&self.url())?)
    }

    pub(super) fn system_cases(&self, client: &Client) -> Result<Vec<Case>, Error> {
        if client.session().yukicoder.is_none() {
            return Err(Error::NoKey);
        }
        parse_zip(&client.get(&format!("{}/testcase.zip", self.url()))?)
    }

    /// Submits a solution and returns the response of the judge.
    ///
    /// # Errors
    ///
    /// Fails if yukicoder cannot be reached or refuses the submission, such as without an API key.
    pub fn submit(&self, client: &Client, language: &str, code: &[u8]) -> Result<String, Error> {
        let info: Info = client.get_json(&format!("{ORIGIN}/api/v1/{}", self.path()))?;
        let url = format!("{ORIGIN}/api/v1/problems/{}/submit", info.problem_id);
        let (content_type, body) = multipart(&[("lang", language.as_bytes()), ("source", code)]);
        let response = client.post(&parse_url(&url)?, &content_type, &body)?;
        let message = String::from_utf8_lossy(&response.body).into_owned();
        if response.status != 200 {
            let status = response.status;
            return Err(Error::Refused { status, message });
        }
        Ok(message)
    }
}

/// Lists the languages for submission.
///
/// # Errors
///
/// Fails if yukicoder cannot be reached.
pub fn languages(client: &Client) -> Result<Vec<Language>, http::Error> {
    client.get_json(&format!("{ORIGIN}/api/v1/languages"))
}

/// Tells whether the client has an API key that works.
///
/// # Errors
///
/// Fails if yukicoder cannot be reached or has a problem.
pub fn is_logged_in(client: &Client) -> Result<bool, http::Error> {
    let url = parse_url(&format!("{ORIGIN}/api/v1/authUser"))?;
    Ok(client.session().yukicoder.is_some() && client.shows(&url)?)
}

fn parse_samples(html: &str) -> Result<Vec<Case>, Error> {
    let html = Html::parse_document(html);
    let blocks = html
        .select(&selector(".sample pre")?)
        .filter_map(|pre| {
            let title = previous_element(pre).filter(|e| e.value().name() == "h6")?;
            Some((text(title), text(pre)))
        })
        .collect::<Vec<_>>();
    Ok(pair_samples(blocks)?)
}

/// Reads `test_in/NAME` and `test_out/NAME`. Archives may contain unrelated files as well.
fn parse_zip(data: &[u8]) -> Result<Vec<Case>, Error> {
    let mut archive = ZipArchive::new(Cursor::new(data))?;
    let mut inputs = BTreeMap::new();
    let mut outputs = BTreeMap::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i)?;
        let path = file.name()?.into_owned();
        let (files, name) = if let Some(name) = path.strip_prefix("test_in/") {
            (&mut inputs, name)
        } else if let Some(name) = path.strip_prefix("test_out/") {
            (&mut outputs, name)
        } else {
            continue;
        };
        if !name.is_empty() && !name.contains('/') {
            let mut content = vec![];
            file.read_to_end(&mut content)?;
            files.insert(name.to_owned(), content);
        }
    }
    Ok(inputs
        .into_iter()
        .filter_map(|(name, input)| {
            Some(Case {
                output: outputs.remove(&name)?,
                name,
                input,
            })
        })
        .collect())
}

fn multipart(fields: &[(&str, &[u8])]) -> (String, Vec<u8>) {
    let mut boundary = "tj-boundary".to_owned();
    while fields.iter().any(|(_, value)| {
        value
            .windows(boundary.len())
            .any(|w| w == boundary.as_bytes())
    }) {
        boundary.push('x');
    }
    let mut body = vec![];
    for (name, value) in fields {
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n")
                .as_bytes(),
        );
        body.extend_from_slice(value);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[cfg(test)]
mod tests;
