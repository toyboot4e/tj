use std::io::{IsTerminal, stdin};

use clap::{Args, ValueEnum};

use super::{Error, screen};
use crate::{
    http::{self, Client, validate_credential},
    judge::{atcoder, yukicoder},
    session::Session,
    style::{BAD, GOOD, NOTE, bold, code_stderr, paint, url},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Service {
    #[value(name = "atcoder")]
    AtCoder,
    Yukicoder,
}

#[derive(Debug, Args)]
pub(super) struct Login {
    #[arg(value_enum, default_value = "atcoder")]
    service: Service,
}

#[derive(Debug, Args)]
pub(super) struct Logout {
    /// Service to log out of [default: all]
    #[arg(value_enum)]
    service: Option<Service>,
}

impl Login {
    pub(super) fn run(&self, client: Client) -> Result<bool, Error> {
        // Without credentials, the answer needs no request.
        let is_logged_in =
            self.service.has_credential(client.session()) && self.service.is_logged_in(&client)?;
        let status = format!("{}: {}", self.service.name(), status(is_logged_in));
        if is_logged_in {
            eprintln!("{GOOD} {}", paint("1;32", &status));
            eprintln!(
                "A new login replaces this one, but only if it works. Press Ctrl+C to keep this \
                 one.\n"
            );
        } else {
            eprintln!("{NOTE} {}\n", bold(&status));
        }

        let prompt = match self.service {
            Service::AtCoder => {
                eprintln!("{}\n", bold("Log in to AtCoder (set REVEL_SESSION)"));
                eprintln!(
                    "Log in with your browser first:\n{}\n",
                    url("https://atcoder.jp")
                );
                let steps = "Open the developer tools (F12), and copy the value of the \
                             `REVEL_SESSION` cookie\nfrom `Application` (Chrome) or `Storage` \
                             (Firefox).\n";
                eprintln!("{}", code_stderr(steps));
                "REVEL_SESSION"
            }
            Service::Yukicoder => {
                eprintln!("{}\n", bold("Log in to yukicoder (set an API key)"));
                eprintln!(
                    "Log in with your browser first:\n{}\n",
                    url("https://yukicoder.me")
                );
                eprintln!("Open your user page, and copy the API key (APIキー) near the bottom.\n");
                "API key"
            }
        };
        let secret = read_secret(prompt)?;
        validate_credential(&secret)?;

        let mut session = Session::load_saved()?;
        *self.service.credential(&mut session) = Some(secret);
        let client = client.with_session(session.clone());
        if !self.service.is_logged_in(&client)? {
            eprintln!("{BAD} failed to log in: the judge rejected it");
            return Ok(false);
        }
        session.save()?;
        eprintln!("{GOOD} logged in");
        Ok(true)
    }
}

impl Logout {
    pub(super) fn run(&self) -> Result<(), Error> {
        let mut session = Session::load_saved()?;
        for &service in Service::value_variants() {
            if self.service.is_none_or(|s| s == service) {
                *service.credential(&mut session) = None;
            }
        }
        Ok(session.save()?)
    }
}

impl Service {
    const fn name(self) -> &'static str {
        match self {
            Self::AtCoder => "atcoder",
            Self::Yukicoder => "yukicoder",
        }
    }

    const fn has_credential(self, session: &Session) -> bool {
        match self {
            Self::AtCoder => session.atcoder.is_some(),
            Self::Yukicoder => session.yukicoder.is_some(),
        }
    }

    const fn credential(self, session: &mut Session) -> &mut Option<String> {
        match self {
            Self::AtCoder => &mut session.atcoder,
            Self::Yukicoder => &mut session.yukicoder,
        }
    }

    fn is_logged_in(self, client: &Client) -> Result<bool, http::Error> {
        match self {
            Self::AtCoder => atcoder::is_logged_in(client),
            Self::Yukicoder => yukicoder::is_logged_in(client),
        }
    }
}

/// Shows the status of each service, and returns whether any of them has working credentials.
pub(super) fn show_session(client: &Client) -> Result<bool, Error> {
    let mut any = false;
    for &service in Service::value_variants() {
        let is_logged_in = service.is_logged_in(client)?;
        let emoji = if is_logged_in { GOOD } else { NOTE };
        println!("{emoji} {}: {}", service.name(), status(is_logged_in));
        any |= is_logged_in;
    }
    Ok(any)
}

const fn status(is_logged_in: bool) -> &'static str {
    if is_logged_in {
        "logged in"
    } else {
        "not logged in"
    }
}

fn read_secret(prompt: &str) -> Result<String, Error> {
    let secret = if stdin().is_terminal() {
        screen::read_secret(prompt).map_err(Error::Terminal)?
    } else {
        let mut line = String::new();
        stdin().read_line(&mut line).map_err(Error::Stdin)?;
        line
    };
    let secret = secret.trim();
    if secret.is_empty() {
        return Err(Error::NoSecret);
    }
    Ok(secret.to_owned())
}

#[cfg(test)]
mod tests;
