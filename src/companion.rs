//! Receives problems from the [Competitive Companion] browser extension.
//!
//! [Competitive Companion]: https://github.com/jmerle/competitive-companion

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener},
    num::ParseIntError,
    time::Duration,
};

use serde::Deserialize;
use thiserror::Error;

use crate::{
    case::{self, Case},
    error::Chain,
    style,
};

pub const DEFAULT_PORT: u16 = 10043;

const HEADER_LIMIT: u64 = 64 << 10;
const BODY_LIMIT: u64 = 64 << 20;
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Error)]
pub enum Error {
    #[error("failed to listen on port {port}")]
    Listen { port: u16, source: io::Error },
    #[error("failed to accept a connection")]
    Connection(#[source] io::Error),
    #[error(transparent)]
    Save(#[from] case::Error),
}

#[derive(Debug, Error)]
enum RequestError {
    #[error("the connection is broken")]
    Connection(#[from] io::Error),
    #[error("not a POST request")]
    NotPost,
    #[error("incomplete header")]
    IncompleteHeader,
    #[error("sent from a website: {0}")]
    Website(String),
    #[error("no Content-Length")]
    NoLength,
    #[error("invalid Content-Length")]
    InvalidLength(#[from] ParseIntError),
    #[error("the request is too large")]
    TooLarge,
    #[error("unexpected request")]
    Unexpected(#[source] serde_json::Error),
}

#[derive(Debug, Clone, Deserialize)]
pub struct Problem {
    pub name: String,
    pub url: String,
    pub tests: Vec<Test>,
    #[serde(default)]
    pub batch: Batch,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Test {
    input: String,
    output: String,
}

/// The number of problems that the extension sends in a row.
#[derive(Debug, Clone, Deserialize)]
pub struct Batch {
    pub size: usize,
}

impl Default for Batch {
    fn default() -> Self {
        Self { size: 1 }
    }
}

impl Problem {
    /// Turns the name of the problem into a name for its directory.
    ///
    /// ```
    /// let problem: tj::companion::Problem = serde_json::from_str(
    ///     r#"{"name": "A. Two / Sum", "url": "https://example.com", "tests": []}"#,
    /// )?;
    /// assert_eq!(problem.directory(), "A-Two-Sum");
    /// # Ok::<_, serde_json::Error>(())
    /// ```
    #[must_use]
    pub fn directory(&self) -> String {
        let name = self
            .name
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join("-");
        if name.is_empty() {
            "problem".to_owned()
        } else {
            name
        }
    }

    #[must_use]
    pub fn cases(&self) -> Vec<Case> {
        self.tests
            .iter()
            .enumerate()
            .map(|(i, test)| Case {
                name: format!("sample-{}", i + 1),
                input: test.input.clone().into(),
                output: test.output.clone().into(),
            })
            .collect()
    }
}

/// Listens on localhost until every problem of a batch arrives.
///
/// # Errors
///
/// Fails if the port is not available or `save` fails. Malformed requests are only reported.
pub fn receive(
    port: u16,
    mut save: impl FnMut(&Problem) -> Result<(), case::Error>,
) -> Result<(), Error> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .map_err(|source| Error::Listen { port, source })?;
    eprintln!(
        "waiting for Competitive Companion on port {}",
        listener.local_addr().map_err(Error::Connection)?.port()
    );
    let mut received = 0;
    for stream in listener.incoming() {
        let mut stream = stream.map_err(Error::Connection)?;
        stream
            .set_read_timeout(Some(TIMEOUT))
            .map_err(Error::Connection)?;
        let problem = read_problem(&stream);
        let status = if problem.is_ok() {
            "200 OK"
        } else {
            "400 Bad Request"
        };
        // The extension doesn't look at the response.
        let _ = write!(
            stream,
            "HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
        match problem {
            Ok(problem) => {
                save(&problem)?;
                received += 1;
                if received >= problem.batch.size {
                    break;
                }
            }
            Err(e) => eprintln!("{} ignored a request: {}", style::warning(), Chain(&e)),
        }
    }
    Ok(())
}

fn read_problem(stream: impl Read) -> Result<Problem, RequestError> {
    let mut reader = BufReader::new(stream);
    let mut header = reader.by_ref().take(HEADER_LIMIT);
    let mut line = String::new();
    header.read_line(&mut line)?;
    if !line.starts_with("POST ") {
        return Err(RequestError::NotPost);
    }
    let mut length = None;
    loop {
        line.clear();
        if header.read_line(&mut line)? == 0 {
            return Err(RequestError::IncompleteHeader);
        }
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = Some(value.parse::<u64>()?),
            // Any website can send requests to localhost, but only extensions have other origins.
            "origin" if value.starts_with("http") => {
                return Err(RequestError::Website(value.to_owned()));
            }
            _ => {}
        }
    }
    let length = length.ok_or(RequestError::NoLength)?;
    if length > BODY_LIMIT {
        return Err(RequestError::TooLarge);
    }
    serde_json::from_reader(reader.take(length)).map_err(RequestError::Unexpected)
}

#[cfg(test)]
mod tests;
