//! Logging in with a password, which the API takes from programs too.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{API, Error, post};
use crate::{
    etiquette::POLL_TIMEOUT,
    http::{self, Client, parse_url, validate_credential},
    session::ShareOjTokens,
};

/// Every field is missing if the account needs more steps to log in.
#[derive(Deserialize)]
struct Login {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
}

impl ShareOjTokens {
    /// Tells whether to get a new access token before using it.
    #[must_use]
    pub fn is_expiring(&self) -> bool {
        // It has to last until the verdict.
        let end = SystemTime::now() + POLL_TIMEOUT + Duration::from_mins(1);
        self.expires_at <= seconds(end)
    }
}

/// Logs in, and returns `None` if the email address or the password is wrong.
///
/// # Errors
///
/// Fails if ShareOJ cannot be reached or has a problem, or if the account needs more steps.
pub fn log_in(
    client: &Client,
    email: &str,
    password: &str,
) -> Result<Option<ShareOjTokens>, Error> {
    let body = json!({ "username": email, "password": password });
    tokens(client, &format!("{API}/auth/login"), &body, None)
}

/// Gets a new access token, and returns `None` if the login is no longer valid.
///
/// # Errors
///
/// Fails if ShareOJ cannot be reached or has a problem.
pub fn refresh(client: &Client, tokens: &ShareOjTokens) -> Result<Option<ShareOjTokens>, Error> {
    let body = json!({ "refresh_token": tokens.refresh });
    let url = format!("{API}/auth/refresh");
    self::tokens(client, &url, &body, Some(&tokens.refresh))
}

/// Tells whether the client has an access token that works.
///
/// # Errors
///
/// Fails if ShareOJ cannot be reached or has a problem.
pub fn is_logged_in(client: &Client) -> Result<bool, http::Error> {
    let url = parse_url(&format!("{API}/auth/me"))?;
    Ok(client.session().shareoj.is_some() && client.shows(&url)?)
}

/// `refresh` is the token to keep if the response has no other one.
pub(super) fn tokens(
    client: &Client,
    url: &str,
    body: &Value,
    refresh: Option<&str>,
) -> Result<Option<ShareOjTokens>, Error> {
    let login: Login = match post(client, url, body) {
        Ok(login) => login,
        Err(Error::Refused { status: 401, .. }) => return Ok(None),
        Err(e) => return Err(e),
    };
    let refresh = login.refresh_token.as_deref().or(refresh);
    let (Some(access), Some(refresh), Some(lifetime)) =
        (login.access_token, refresh, login.expires_in)
    else {
        return Err(Error::IncompleteLogin);
    };
    validate_credential(&access)?;
    Ok(Some(ShareOjTokens {
        access,
        refresh: refresh.to_owned(),
        expires_at: seconds(SystemTime::now()).saturating_add(lifetime),
    }))
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

#[cfg(test)]
mod tests;
