#[cfg(test)]
use std::sync::mpsc;
use std::{io::Read as _, string::FromUtf8Error, thread, time::Duration};

use serde::de::DeserializeOwned;
use thiserror::Error;
use ureq::{
    AsSendBody,
    http::{Request, request},
};
use url::Url;

use self::limiter::Limiter;
use crate::{
    etiquette::{AOJ_CONNECTIONS, USER_AGENT},
    session::Session,
};

mod limiter;

const BODY_LIMIT: u64 = 1 << 30;
const MAX_REDIRECTS: usize = 5;
const TIMEOUT: Duration = Duration::from_secs(120);
/// The longest wait of clients without a server.
const FAKE_WAIT: Duration = Duration::from_millis(20);

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid URL: {url}")]
    InvalidUrl {
        url: String,
        source: url::ParseError,
    },
    #[error("failed to access {url}")]
    Access { url: Url, source: Box<ureq::Error> },
    #[error("{url} returned {status}")]
    Status { url: Url, status: u16 },
    #[error("too many redirects: {0}")]
    TooManyRedirects(Url),
    #[error("{url} is not UTF-8")]
    NotUtf8 { url: String, source: FromUtf8Error },
    #[error("unexpected response from {url}")]
    Unexpected {
        url: String,
        source: serde_json::Error,
    },
    #[error("this doesn't look like a valid cookie or token")]
    InvalidCredential,
}

/// An HTTP client that attaches the credentials for each judge and follows [`crate::etiquette`].
pub struct Client {
    agent: ureq::Agent,
    session: Session,
    limiter: Limiter,
    is_fake: bool,
}

pub struct Response {
    pub status: u16,
    pub location: Option<String>,
    pub body: Vec<u8>,
}

impl Client {
    #[must_use]
    pub fn new(session: Session) -> Self {
        Self::with_limiter(session, Limiter::new(limiter::interval))
    }

    fn with_limiter(session: Session, limiter: Limiter) -> Self {
        // `get` follows redirects itself, so that each request waits for its host and has only the
        // credentials for it.
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .max_redirects(0)
            .max_idle_connections_per_host(AOJ_CONNECTIONS)
            .timeout_global(Some(TIMEOUT))
            .user_agent(USER_AGENT);
        #[cfg(not(target_os = "wasi"))]
        let config = config.tls_config(tls_config());
        let agent = config.build().into();
        Self {
            agent,
            session,
            limiter,
            is_fake: false,
        }
    }

    /// Creates a client that never accesses the network. `respond` returns the page at a URL, or
    /// `None` for an error status.
    ///
    /// Tests and the recordings of `tj demo` use it.
    pub fn fake(
        session: Session,
        respond: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        Self::fake_with(session, move |_, url| {
            let page = respond(url);
            Response {
                status: if page.is_some() { 200 } else { 404 },
                location: None,
                body: page.unwrap_or_default().into_bytes(),
            }
        })
    }

    /// Does the same as [`Client::fake`], but `respond` gets the method too, and returns the response.
    pub fn fake_with(
        session: Session,
        respond: impl Fn(&str, &str) -> Response + Send + Sync + 'static,
    ) -> Self {
        Self::answering(session, move |request| {
            respond(request.method().as_str(), &request.uri().to_string())
        })
    }

    /// Does the same as [`Client::fake_with`], and passes on the requests as they are sent.
    #[cfg(test)]
    pub(crate) fn recording(
        session: Session,
        respond: impl Fn(&str, &str) -> Response + Send + Sync + 'static,
    ) -> (Self, mpsc::Receiver<Request<Vec<u8>>>) {
        let (sender, requests) = mpsc::channel();
        let client = Self::answering(session, move |request| {
            let response = respond(request.method().as_str(), &request.uri().to_string());
            // The test may not look at the requests.
            let _ = sender.send(request);
            response
        });
        (client, requests)
    }

    fn answering(
        session: Session,
        respond: impl Fn(Request<Vec<u8>>) -> Response + Send + Sync + 'static,
    ) -> Self {
        let answer = move |request: Request<ureq::SendBody<'_>>,
                           _: ureq::middleware::MiddlewareNext<'_>| {
            let (parts, body) = request.into_parts();
            let mut content = vec![];
            body.into_reader().read_to_end(&mut content)?;
            let response = respond(Request::from_parts(parts, content));
            let mut builder = ureq::http::Response::builder().status(response.status);
            if let Some(location) = response.location {
                builder = builder.header("location", location);
            }
            Ok(builder.body(ureq::Body::builder().data(response.body))?)
        };
        let agent = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .middleware(answer)
            .build()
            .into();
        Self {
            agent,
            session,
            limiter: Limiter::new(|_| Duration::ZERO),
            is_fake: true,
        }
    }

    /// Uses other credentials from now on.
    #[must_use]
    pub fn with_session(self, session: Session) -> Self {
        Self { session, ..self }
    }

    /// Returns the credentials, to replace some of them.
    pub const fn session_mut(&mut self) -> &mut Session {
        &mut self.session
    }

    #[must_use]
    pub const fn session(&self) -> &Session {
        &self.session
    }

    /// Waits before looking at a page again. Only [`Client::fake`] makes it short, as no server minds.
    pub fn wait(&self, interval: Duration) {
        thread::sleep(if self.is_fake {
            interval.min(FAKE_WAIT)
        } else {
            interval
        });
    }

    /// Fetches a page, following redirects.
    ///
    /// # Errors
    ///
    /// Fails if the URL is malformed, or if the server cannot be reached, redirects too often or
    /// returns an error status.
    pub fn get(&self, url: &str) -> Result<Vec<u8>, Error> {
        let mut url = parse_url(url)?;
        for _ in 0..=MAX_REDIRECTS {
            let response = self.get_once(&url)?;
            match (response.status, response.location) {
                (200..=299, _) => return Ok(response.body),
                (300..=399, Some(location)) => {
                    url = url.join(&location).map_err(|source| Error::InvalidUrl {
                        url: location,
                        source,
                    })?;
                }
                (status, _) => return Err(Error::Status { url, status }),
            }
        }
        Err(Error::TooManyRedirects(url))
    }

    /// Does the same as [`Client::get`] for text.
    ///
    /// # Errors
    ///
    /// Fails like [`Client::get`], or if the page is not UTF-8.
    pub fn get_text(&self, url: &str) -> Result<String, Error> {
        String::from_utf8(self.get(url)?).map_err(|source| Error::NotUtf8 {
            url: url.to_owned(),
            source,
        })
    }

    /// Does the same as [`Client::get`] for JSON.
    ///
    /// # Errors
    ///
    /// Fails like [`Client::get`], or if the response doesn't have the expected form.
    pub fn get_json<T: DeserializeOwned>(&self, url: &str) -> Result<T, Error> {
        serde_json::from_slice(&self.get(url)?).map_err(|source| Error::Unexpected {
            url: url.to_owned(),
            source,
        })
    }

    /// Sends a GET request without following redirects.
    ///
    /// # Errors
    ///
    /// Fails if the server cannot be reached. An error status is not a failure.
    pub fn get_once(&self, url: &Url) -> Result<Response, Error> {
        self.send(Request::get(url.as_str()), url, ())
    }

    /// Tells whether the server shows a page as it is, instead of refusing or redirecting.
    ///
    /// # Errors
    ///
    /// Fails if the server cannot be reached, has a problem or gets too many requests, as this says
    /// nothing about the page.
    pub fn shows(&self, url: &Url) -> Result<bool, Error> {
        is_shown(self.get_once(url)?.status, url)
    }

    /// Sends a POST request without following redirects.
    ///
    /// # Errors
    ///
    /// Fails if the server cannot be reached. An error status is not a failure.
    pub fn post(&self, url: &Url, content_type: &str, body: &[u8]) -> Result<Response, Error> {
        let request = Request::post(url.as_str()).header("Content-Type", content_type);
        self.send(request, url, body)
    }

    /// Sends a request. Nothing else may use the agent, so that [`crate::etiquette`] always holds.
    fn send(
        &self,
        mut request: request::Builder,
        url: &Url,
        body: impl AsSendBody,
    ) -> Result<Response, Error> {
        if let Some((name, value)) = credentials(&self.session, url) {
            request = request.header(name, value);
        }
        self.limiter.wait(url.host_str().unwrap_or_default());
        let response = request
            .body(body)
            .map_err(ureq::Error::from)
            .and_then(|request| self.agent.run(request));
        into_response(response, url)
    }
}

/// Parses a URL.
///
/// # Errors
///
/// Fails if the URL is malformed.
pub fn parse_url(url: &str) -> Result<Url, Error> {
    Url::parse(url).map_err(|source| Error::InvalidUrl {
        url: url.to_owned(),
        source,
    })
}

fn is_shown(status: u16, url: &Url) -> Result<bool, Error> {
    match status {
        200 => Ok(true),
        429 | 500.. => Err(Error::Status {
            url: url.clone(),
            status,
        }),
        _ => Ok(false),
    }
}

fn into_response(
    response: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    url: &Url,
) -> Result<Response, Error> {
    let access = |source: ureq::Error| Error::Access {
        url: url.clone(),
        source: source.into(),
    };
    let mut response = response.map_err(access)?;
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
            .map_err(access)?,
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
        // The other pages are public, and logging in must work with an old token.
        "api.share-oj.net" if url.path().starts_with("/my/") || url.path() == "/auth/me" => Some((
            "Authorization",
            format!("Bearer {}", session.shareoj.as_ref()?.access),
        )),
        _ => None,
    }
}

/// Checks that a credential can be sent as a header.
///
/// # Errors
///
/// Fails if the value is empty or has characters that don't belong in a cookie or a token.
pub fn validate_credential(value: &str) -> Result<(), Error> {
    if !value.is_empty() && value.bytes().all(|b| b.is_ascii_graphic() && b != b';') {
        Ok(())
    } else {
        Err(Error::InvalidCredential)
    }
}

#[cfg(not(target_os = "wasi"))]
fn tls_config() -> ureq::tls::TlsConfig {
    ureq::tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(std::sync::Arc::new(crypto_provider()))
        .build()
}

#[cfg(not(target_os = "wasi"))]
#[expect(deprecated, reason = "`Cargo.toml` has why this is `ring`")]
fn crypto_provider() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

#[cfg(test)]
mod tests;
