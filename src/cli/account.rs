use std::{
    io::{IsTerminal, Write as _, stderr, stdin},
    thread,
};

use clap::{Args, ValueEnum};

use super::{Error, screen};
use crate::{
    desktop::Browser,
    error::Chain,
    http::{Client, validate_credential},
    judge::{self, atcoder, shareoj, yukicoder},
    session::{Session, ShareOjTokens},
    style::{self, BAD, GOOD, NOTE, bold, code_stderr, paint, url},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Service {
    #[value(name = "atcoder")]
    AtCoder,
    Yukicoder,
    #[value(name = "shareoj")]
    ShareOj,
}

#[derive(Debug, Args)]
pub(super) struct Login {
    #[arg(value_enum, default_value = "atcoder")]
    service: Service,
    /// Log in to ShareOJ with a Google account, in the browser
    #[arg(long)]
    google: bool,
}

#[derive(Debug, Args)]
pub(super) struct Logout {
    /// Service to log out of [default: all]
    #[arg(value_enum)]
    service: Option<Service>,
}

impl Login {
    pub(super) fn run(&self, mut client: Client) -> Result<bool, Error> {
        if self.google && self.service != Service::ShareOj {
            return Err(Error::GoogleElsewhere);
        }
        // Without credentials, the answer needs no request.
        let is_logged_in = self.service.has_credential(client.session())
            && self.service.is_logged_in(&mut client)?;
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

        let mut session = Session::load_saved()?;
        match self.service {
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
                session.atcoder = Some(read_credential("REVEL_SESSION")?);
            }
            Service::Yukicoder => {
                eprintln!("{}\n", bold("Log in to yukicoder (set an API key)"));
                eprintln!(
                    "Log in with your browser first:\n{}\n",
                    url("https://yukicoder.me")
                );
                eprintln!("Open your user page, and copy the API key (APIキー) near the bottom.\n");
                session.yukicoder = Some(read_credential("API key")?);
            }
            Service::ShareOj if self.google => {
                eprintln!("{}\n", bold("Log in to ShareOJ with Google"));
                session.shareoj = log_in_with_google(&client)?;
            }
            Service::ShareOj => {
                eprintln!("{}\n", bold("Log in to ShareOJ"));
                let steps = "If you log in with Google, use `tj login shareoj --google` instead.\n\n\
                             tj sends the password only to ShareOJ, and saves the tokens that it \
                             returns instead.\n";
                eprintln!("{}", code_stderr(steps));
                let email = read_line("Email")?.trim().to_owned();
                let password = read_secret("Password")?;
                session.shareoj =
                    shareoj::log_in(&client, &email, &password).map_err(judge::Error::from)?;
            }
        }
        let mut client = client.with_session(session.clone());
        if !self.service.is_logged_in(&mut client)? {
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
                service.forget(&mut session);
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
            Self::ShareOj => "shareoj",
        }
    }

    const fn has_credential(self, session: &Session) -> bool {
        match self {
            Self::AtCoder => session.atcoder.is_some(),
            Self::Yukicoder => session.yukicoder.is_some(),
            Self::ShareOj => session.shareoj.is_some(),
        }
    }

    fn forget(self, session: &mut Session) {
        match self {
            Self::AtCoder => session.atcoder = None,
            Self::Yukicoder => session.yukicoder = None,
            Self::ShareOj => session.shareoj = None,
        }
    }

    fn is_logged_in(self, client: &mut Client) -> Result<bool, Error> {
        match self {
            Self::AtCoder => Ok(atcoder::is_logged_in(client)?),
            Self::Yukicoder => Ok(yukicoder::is_logged_in(client)?),
            Self::ShareOj => is_logged_in_to_shareoj(client),
        }
    }
}

fn log_in_with_google(client: &Client) -> Result<Option<ShareOjTokens>, Error> {
    let login = shareoj::GoogleLogin::start().map_err(judge::Error::from)?;
    eprintln!(
        "Log in with a browser on this computer:\n{}\n",
        url(login.url())
    );
    if let Some(browser) = Browser::find() {
        let page = login.url().to_owned();
        // Some commands run until the browser is closed.
        thread::spawn(move || {
            if let Err(e) = browser.open(&page) {
                eprintln!("{} {}, so open it yourself", style::warning(), Chain(&e));
            }
        });
    }
    eprintln!("waiting for the browser. Press Ctrl+C to cancel");
    Ok(login.finish(client).map_err(judge::Error::from)?)
}

pub(super) fn is_logged_in_to_shareoj(client: &mut Client) -> Result<bool, Error> {
    Ok(renew_shareoj(client)? && shareoj::is_logged_in(client)?)
}

/// Gets and saves a new access token for ShareOJ if the last one expires soon. Returns whether there is
/// one to use.
pub(super) fn renew_shareoj(client: &mut Client) -> Result<bool, Error> {
    let Some(tokens) = &client.session().shareoj else {
        return Ok(false);
    };
    if !tokens.is_expiring() {
        return Ok(true);
    }
    let Some(tokens) = shareoj::refresh(client, tokens).map_err(judge::Error::from)? else {
        return Ok(false);
    };
    client.session_mut().shareoj = Some(tokens.clone());
    let mut session = Session::load_saved()?;
    session.shareoj = Some(tokens);
    session.save()?;
    Ok(true)
}

/// Shows the status of each service, and returns whether any of them has working credentials.
pub(super) fn show_session(client: &mut Client) -> Result<bool, Error> {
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

/// Reads a secret to send as a header.
fn read_credential(prompt: &str) -> Result<String, Error> {
    let secret = read_secret(prompt)?.trim().to_owned();
    validate_credential(&secret)?;
    Ok(secret)
}

fn read_secret(prompt: &str) -> Result<String, Error> {
    if !stdin().is_terminal() {
        return read_line(prompt);
    }
    let secret = screen::read_secret(prompt).map_err(Error::Terminal)?;
    if secret.trim().is_empty() {
        return Err(Error::NoSecret);
    }
    Ok(secret)
}

/// Reads a line, which can have spaces around it as passwords do.
fn read_line(prompt: &str) -> Result<String, Error> {
    if stdin().is_terminal() {
        write!(stderr(), "{prompt}: ").map_err(Error::Terminal)?;
    }
    let mut line = String::new();
    stdin().read_line(&mut line).map_err(Error::Stdin)?;
    let line = line.trim_end_matches(['\r', '\n']);
    if line.trim().is_empty() {
        return Err(Error::NoSecret);
    }
    Ok(line.to_owned())
}

#[cfg(test)]
mod tests;
