use std::time::Duration;

use anyhow::{Context, Result, bail, ensure};
use serde::de::DeserializeOwned;
use url::Url;

use crate::session::Session;

const BODY_LIMIT: u64 = 1 << 30;
const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(120);
const USER_AGENT: &str = concat!("tj/", env!("CARGO_PKG_VERSION"));

/// An HTTP client that attaches the credentials for each judge.
pub struct Client {
    agent: ureq::Agent,
    session: Session,
}

pub struct Response {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

impl Client {
    #[must_use]
    pub fn new(session: Session) -> Self {
        // Redirects are followed by hand, so that credentials never go to another host.
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .timeout_global(Some(TIMEOUT))
            .user_agent(USER_AGENT)
            .build()
            .into();
        Self { agent, session }
    }

    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }

    /// Fetches a page, following redirects.
    ///
    /// # Errors
    ///
    /// Fails if the server cannot be reached, redirects too often or returns an error status.
    pub fn get(&self, url: &str) -> Result<Vec<u8>> {
        let mut url = Url::parse(url)?;
        for _ in 0..=MAX_REDIRECTS {
            let response = self.get_once(&url)?;
            match (response.status, response.location) {
                (200..=299, _) => return Ok(response.body),
                (300..=399, Some(location)) => url = url.join(&location)?,
                (status, _) => bail!("{url} returned {status}"),
            }
        }
        bail!("too many redirects: {url}")
    }

    /// Does the same as [`Client::get`] for text.
    ///
    /// # Errors
    ///
    /// Fails like [`Client::get`], or if the page is not UTF-8.
    pub fn get_text(&self, url: &str) -> Result<String> {
        String::from_utf8(self.get(url)?).with_context(|| format!("{url} is not UTF-8"))
    }

    /// Does the same as [`Client::get`] for JSON.
    ///
    /// # Errors
    ///
    /// Fails like [`Client::get`], or if the response doesn't have the expected form.
    pub fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T> {
        serde_json::from_slice(&self.get(url)?)
            .with_context(|| format!("unexpected response from {url}"))
    }

    /// Sends a GET request without following redirects.
    ///
    /// # Errors
    ///
    /// Fails if the server cannot be reached. An error status is not a failure.
    pub fn get_once(&self, url: &Url) -> Result<Response> {
        let mut request = self.agent.get(url.as_str());
        if let Some((name, value)) = credentials(&self.session, url) {
            request = request.header(name, value);
        }
        into_response(request.call(), url)
    }

    /// Sends a POST request without following redirects.
    ///
    /// # Errors
    ///
    /// Fails if the server cannot be reached. An error status is not a failure.
    pub fn post(&self, url: &Url, content_type: &str, body: &[u8]) -> Result<Response> {
        let mut request = self.agent.post(url.as_str()).content_type(content_type);
        if let Some((name, value)) = credentials(&self.session, url) {
            request = request.header(name, value);
        }
        into_response(request.send(body), url)
    }
}

fn into_response(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    url: &Url,
) -> Result<Response> {
    let mut response = response.with_context(|| format!("failed to access {url}"))?;
    let location = response
        .headers()
        .get("location")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    Ok(Response {
        status: response.status().as_u16(),
        location,
        body: response
            .body_mut()
            .with_config()
            .limit(BODY_LIMIT)
            .read_to_vec()
            .with_context(|| format!("failed to read {url}"))?,
    })
}

fn credentials(session: &Session, url: &Url) -> Option<(&'static str, String)> {
    if url.scheme() != "https" {
        return None;
    }
    match url.host_str()? {
        "atcoder.jp" => Some((
            "Cookie",
            format!("REVEL_SESSION={}", session.atcoder.as_ref()?),
        )),
        "yukicoder.me" => Some((
            "Authorization",
            format!("Bearer {}", session.yukicoder.as_ref()?),
        )),
        _ => None,
    }
}

/// Checks that a credential can be sent as a header.
///
/// # Errors
///
/// Fails if the value is empty or has characters that don't belong in a cookie or a token.
pub fn validate_credential(value: &str) -> Result<()> {
    ensure!(
        !value.is_empty() && value.bytes().all(|b| b.is_ascii_graphic() && b != b';'),
        "this doesn't look like a valid cookie or token"
    );
    Ok(())
}

#[cfg(test)]
mod tests;
