//! Does the same as `tj`, but takes pages from `$TJ_PAGES` instead of the network, and the time in
//! seconds from `$TJ_NOW`.
//!
//! The name of a page is its URL without the query, with `_` for all but letters and digits.

use std::{
    env, fs,
    path::PathBuf,
    process::ExitCode,
    time::{Duration, UNIX_EPOCH},
};

use clap::Parser as _;
use tj::{
    cli::{Cli, finish},
    http::Client,
    session::Session,
};

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let pages = PathBuf::from(env::var("TJ_PAGES")?);
    let now = UNIX_EPOCH + Duration::from_secs(env::var("TJ_NOW")?.parse()?);
    let client = || {
        let pages = pages.clone();
        Ok(Client::fake(Session::load()?, move |url| {
            let url = url.split('?').next().unwrap_or_default();
            let name = url.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            fs::read_to_string(pages.join(name)).ok()
        }))
    };
    Ok(finish(&Cli::parse().run_with(client, now)))
}
