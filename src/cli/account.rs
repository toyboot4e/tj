use std::io::{IsTerminal, stdin};

use clap::{Args, ValueEnum};

use super::Error;
use crate::{
    http::{self, Client, validate_credential},
    judge::{atcoder, yukicoder},
    session::Session,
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
        let prompt = match self.service {
            Service::AtCoder => {
                eprintln!(
                    "AtCoder doesn't allow tools to log in. Log in with your browser, open the \
                     developer tools (F12),\nand copy the value of the REVEL_SESSION cookie of \
                     https://atcoder.jp from Application or Storage."
                );
                "REVEL_SESSION"
            }
            Service::Yukicoder => {
                eprintln!("Copy your API key from https://yukicoder.me/auth/profile/edit");
                "API key"
            }
        };
        let secret = read_secret(prompt)?;
        validate_credential(&secret)?;

        let mut session = Session::load_saved()?;
        *self.service.credential(&mut session) = Some(secret);
        let client = client.with_session(session.clone());
        if !self.service.is_logged_in(&client)? {
            eprintln!("failed to log in: the judge rejected it");
            return Ok(false);
        }
        session.save()?;
        eprintln!("logged in");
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
    for (name, service) in [
        ("atcoder", Service::AtCoder),
        ("yukicoder", Service::Yukicoder),
    ] {
        let is_logged_in = service.is_logged_in(client)?;
        println!(
            "{name}: {}",
            if is_logged_in {
                "logged in"
            } else {
                "not logged in"
            }
        );
        any |= is_logged_in;
    }
    Ok(any)
}

fn read_secret(prompt: &str) -> Result<String, Error> {
    let secret = if stdin().is_terminal() {
        dialoguer::Password::new().with_prompt(prompt).interact()?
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
