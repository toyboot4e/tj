//! Receives problems from the [Competitive Companion] browser extension.
//!
//! [Competitive Companion]: https://github.com/jmerle/competitive-companion

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener},
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;

use crate::case::Case;

pub const DEFAULT_PORT: u16 = 10043;

const HEADER_LIMIT: u64 = 64 << 10;
const BODY_LIMIT: u64 = 64 << 20;
const TIMEOUT: Duration = Duration::from_secs(10);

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
    /// # anyhow::Ok(())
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
pub fn receive(port: u16, mut save: impl FnMut(&Problem) -> Result<()>) -> Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))
        .with_context(|| format!("failed to listen on port {port}"))?;
    eprintln!(
        "waiting for Competitive Companion on port {}",
        listener.local_addr()?.port()
    );
    let mut received = 0;
    for stream in listener.incoming() {
        let mut stream = stream?;
        stream.set_read_timeout(Some(TIMEOUT))?;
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
            Err(e) => eprintln!("warning: ignored a request: {e:#}"),
        }
    }
    Ok(())
}

fn read_problem(stream: impl Read) -> Result<Problem> {
    let mut reader = BufReader::new(stream);
    let mut header = reader.by_ref().take(HEADER_LIMIT);
    let mut line = String::new();
    header.read_line(&mut line)?;
    ensure!(line.starts_with("POST "), "not a POST request");
    let mut length = None;
    loop {
        line.clear();
        ensure!(header.read_line(&mut line)? > 0, "incomplete header");
        let Some((name, value)) = line.trim_end().split_once(':') else {
            break;
        };
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = Some(value.parse::<u64>()?),
            // Any website can send requests to localhost, but only extensions have other origins.
            "origin" if value.starts_with("http") => bail!("sent from a website: {value}"),
            _ => {}
        }
    }
    let length = length.context("no Content-Length")?;
    ensure!(length <= BODY_LIMIT, "the request is too large");
    serde_json::from_reader(reader.take(length)).context("unexpected request")
}

#[cfg(test)]
mod tests;
