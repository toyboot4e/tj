//! Logging in with a Google account, which takes the browser.
//!
//! ShareOJ made this for its own command line tool. The website sends the browser to a local port with
//! a ticket, which gets tokens only together with a secret that never goes through the browser.

use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, TcpListener},
    time::Duration,
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::json;
use sha2::{Digest as _, Sha256};
use url::Url;

use super::{Error, ORIGIN, account::tokens};
use crate::{
    http::{Client, parse_url},
    session::ShareOjTokens,
};

const HEADER_LIMIT: u64 = 64 << 10;
/// Browsers can open connections that they don't use, and the ticket expires after a minute.
const TIMEOUT: Duration = Duration::from_secs(5);

/// A login that waits for the browser.
pub struct GoogleLogin {
    listener: TcpListener,
    /// Tells the answer to this login from requests of other websites.
    state: String,
    /// Proves that the ticket is for this login.
    verifier: String,
    url: Url,
}

/// What the browser brings from ShareOJ.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Ticket(String),
    Failed,
}

impl GoogleLogin {
    /// Listens on a free port of localhost.
    ///
    /// # Errors
    ///
    /// Fails if there is no port or no randomness.
    pub fn start() -> Result<Self, Error> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(Error::Listen)?;
        let port = listener.local_addr().map_err(Error::Listen)?.port();
        let state = secret()?;
        let verifier = secret()?;
        let mut url = parse_url(&format!("{ORIGIN}/auth/google"))?;
        url.query_pairs_mut()
            .append_pair("cli_port", &port.to_string())
            .append_pair("cli_state", &state)
            .append_pair(
                "cli_challenge",
                &URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier)),
            );
        Ok(Self {
            listener,
            state,
            verifier,
            url,
        })
    }

    /// Returns the page to open in a browser on this computer.
    #[must_use]
    pub fn url(&self) -> &str {
        self.url.as_str()
    }

    /// Waits for the browser, and returns `None` if ShareOJ rejects the login.
    ///
    /// # Errors
    ///
    /// Fails if the login is canceled in the browser, or if ShareOJ cannot be reached or has a problem.
    pub fn finish(self, client: &Client) -> Result<Option<ShareOjTokens>, Error> {
        let Answer::Ticket(ticket) = self.wait()? else {
            return Err(Error::GoogleLogin);
        };
        let body = json!({ "ticket": ticket, "verifier": self.verifier });
        let url = format!("{ORIGIN}/api/auth/cli/exchange");
        tokens(client, &url, &body, None)
    }

    fn wait(&self) -> Result<Answer, Error> {
        loop {
            let (mut stream, _) = self.listener.accept().map_err(Error::Listen)?;
            stream
                .set_read_timeout(Some(TIMEOUT))
                .map_err(Error::Listen)?;
            let answer = read_path(&stream)
                .ok()
                .and_then(|path| parse(&path, &self.state));
            let (status, text) = match answer {
                Some(Answer::Ticket(_)) => ("200 OK", "Go back to tj. You can close this tab."),
                Some(Answer::Failed) => ("200 OK", "The login failed. You can close this tab."),
                None => ("404 Not Found", "Not found"),
            };
            // The login works even if the browser is gone.
            let _ = write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: text/plain\r\nContent-Length: {}\r\n\
                 Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
                 Connection: close\r\n\r\n{text}",
                text.len()
            );
            if let Some(answer) = answer {
                return Ok(answer);
            }
        }
    }
}

/// Returns 32 random bytes as 43 characters.
fn secret() -> Result<String, Error> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(Error::Random)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// Reads a whole GET request, as closing the connection earlier can drop the response.
fn read_path(stream: impl Read) -> io::Result<String> {
    let mut reader = BufReader::new(stream).take(HEADER_LIMIT);
    let mut first = String::new();
    reader.read_line(&mut first)?;
    let mut line = String::new();
    while reader.read_line(&mut line)? > 0 && !line.trim_end().is_empty() {
        line.clear();
    }
    let mut words = first.split(' ');
    match (words.next(), words.next()) {
        (Some("GET"), Some(path)) => Ok(path.to_owned()),
        _ => Err(io::ErrorKind::InvalidData.into()),
    }
}

/// Returns `None` if the request is not the answer to the login with this state.
fn parse(path: &str, state: &str) -> Option<Answer> {
    let url = Url::parse("http://127.0.0.1").ok()?.join(path).ok()?;
    let value = |name: &str| {
        let mut pairs = url.query_pairs();
        let (_, value) = pairs.find(|(key, _)| key == name)?;
        Some(value.into_owned())
    };
    if url.path() != "/callback" || value("state")? != state {
        return None;
    }
    if value("error").is_some() {
        return Some(Answer::Failed);
    }
    value("ticket").map(Answer::Ticket)
}

#[cfg(test)]
mod tests;
