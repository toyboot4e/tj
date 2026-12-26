use std::time::Duration;

use anyhow::{Context, Result};
use clap::Args;

use super::contest::Settings;
use crate::{
    http::Client,
    judge::codeforces::{self, Problem},
};

const TIMEOUT: Duration = Duration::from_mins(30);

#[derive(Debug, Args)]
pub(super) struct Watch {
    /// User on Codeforces [default: `codeforces_handle` in config.toml]
    handle: Option<String>,
}

impl Watch {
    pub(super) fn run(self, client: &Client) -> Result<bool> {
        let handle = match self.handle {
            Some(handle) => handle,
            None => Settings::load()?
                .codeforces_handle
                .context("give a handle, or set codeforces_handle in config.toml")?,
        };
        watch(client, &handle, None)
    }
}

/// Shows the verdict and returns whether the submission is accepted.
pub(super) fn watch(
    client: &Client,
    handle: &str,
    newer_than: Option<(&Problem, u64)>,
) -> Result<bool> {
    let submission = codeforces::wait_for_verdict(client, handle, newer_than, TIMEOUT)?;
    println!("{submission}");
    Ok(submission.is_accepted())
}
