//! Does the same as `tj`, but takes pages from `$TJ_PAGES` instead of the network, and the time in
//! seconds from `$TJ_NOW`.
//!
//! The name of a page is its URL without the query, with `_` for all but letters and digits. Submitting to
//! AtCoder does nothing, but works if there is a form. Names that end with `.0`, `.1` and so on are for
//! the first requests to a page that changes.

use std::{
    collections::HashMap,
    env, fs,
    path::PathBuf,
    process::ExitCode,
    sync::{Mutex, PoisonError},
    time::{Duration, UNIX_EPOCH},
};

use clap::Parser as _;
use tj::{
    cli::{Cli, finish},
    http::{Client, Response},
    session::Session,
};

fn main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    // WASI programs start in the root directory, and don't know where temporary files go.
    #[cfg(target_os = "wasi")]
    {
        env::set_current_dir(env::var("PWD")?)?;
        tempfile::env::override_temp_dir("/tmp".as_ref())
            .map_err(|_| "a directory is set already")?;
    }
    let pages = PathBuf::from(env::var("TJ_PAGES")?);
    let now = UNIX_EPOCH + Duration::from_secs(env::var("TJ_NOW")?.parse()?);
    let client = || {
        let pages = pages.clone();
        let counts = Mutex::new(HashMap::new());
        Ok(Client::fake_with(Session::load()?, move |method, url| {
            let url = url.split('?').next().unwrap_or_default();
            let name = url.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            let count = {
                let mut counts = counts.lock().unwrap_or_else(PoisonError::into_inner);
                let count = counts.entry(name.clone()).or_insert(0);
                *count += 1;
                let index = *count - 1;
                drop(counts);
                index
            };
            let page = fs::read(pages.join(format!("{name}.{count}")))
                .or_else(|_| fs::read(pages.join(name)))
                .ok();
            let contest = url
                .strip_suffix("/submit")
                .filter(|contest| method == "POST" && contest.starts_with("https://atcoder.jp/"));
            Response {
                status: match (&page, contest) {
                    (None, _) => 404,
                    (Some(_), None) => 200,
                    (Some(_), Some(_)) => 302,
                },
                location: contest.map(|contest| format!("{contest}/submissions/me")),
                body: page.unwrap_or_default(),
            }
        }))
    };
    Ok(finish(&Cli::parse().run_with(client, now)))
}
