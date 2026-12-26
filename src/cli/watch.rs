use std::time::Duration;

use clap::Args;

use super::{Error, contest::Settings};
use crate::{
    http::Client,
    judge::{
        self,
        codeforces::{self, Problem},
    },
};

const TIMEOUT: Duration = Duration::from_mins(30);

#[derive(Debug, Args)]
pub(super) struct Watch {
    /// User on Codeforces [default: `codeforces_handle` in config.toml]
    handle: Option<String>,
}

impl Watch {
    pub(super) fn run(self, client: &Client) -> Result<bool, Error> {
        let handle = match self.handle {
            Some(handle) => handle,
            None => Settings::load()?.codeforces_handle.ok_or(Error::NoHandle)?,
        };
        watch(client, &handle, None)
    }
}

/// Shows the verdict and returns whether the submission is accepted.
pub(super) fn watch(
    client: &Client,
    handle: &str,
    newer_than: Option<(&Problem, u64)>,
) -> Result<bool, Error> {
    let submission = codeforces::wait_for_verdict(client, handle, newer_than, TIMEOUT)
        .map_err(judge::Error::from)?;
    println!("{submission}");
    Ok(submission.is_accepted())
}
