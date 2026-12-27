use std::fmt::Display;

use clap::Args;

use super::{Error, contest::Settings, current_dir};
use crate::{
    etiquette::POLL_TIMEOUT,
    http::Client,
    judge::{
        self, ContestId, atcoder,
        codeforces::{self, Problem},
    },
    project::{self, Project},
    style::{BAD, GOOD},
};

#[derive(Debug, Args)]
pub(super) struct Watch {
    /// User on Codeforces [default: `codeforces_handle` in config.toml]
    handle: Option<String>,

    /// Contest ID or URL on AtCoder [default: the contest of the current directory]
    #[arg(short, long, conflicts_with = "handle")]
    contest: Option<String>,
}

impl Watch {
    pub(super) fn run(self, client: &Client) -> Result<bool, Error> {
        let contest = match (&self.handle, self.contest) {
            (Some(_), _) => None,
            (None, name) => atcoder_contest(name)?,
        };
        if let Some(contest) = contest {
            let submission = atcoder::wait_for_verdict(client, &contest, POLL_TIMEOUT)
                .map_err(judge::Error::from)?;
            return Ok(show(&submission, submission.is_accepted()));
        }
        let handle = match self.handle {
            Some(handle) => handle,
            None => Settings::load()?.codeforces_handle.ok_or(Error::NoHandle)?,
        };
        watch(client, &handle, None)
    }
}

/// Returns the ID of the given contest, which must be on AtCoder, or of the one of the current
/// directory if it is on AtCoder.
pub(super) fn atcoder_contest(name: Option<String>) -> Result<Option<String>, Error> {
    let Some(name) = name else {
        return current_contest();
    };
    match ContestId::parse(&name)? {
        ContestId::AtCoder(id) => Ok(Some(id)),
        ContestId::Codeforces(_) => Err(judge::Error::UnsupportedContest(name).into()),
    }
}

fn current_contest() -> Result<Option<String>, Error> {
    let project = match Project::find(&current_dir()?) {
        Ok((_, project)) => project,
        Err(project::Error::NotFound(_)) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    Ok(match ContestId::parse(&project.contest.url)? {
        ContestId::AtCoder(id) => Some(id),
        ContestId::Codeforces(_) => None,
    })
}

/// Shows the verdict and returns whether the submission is accepted.
pub(super) fn watch(
    client: &Client,
    handle: &str,
    newer_than: Option<(&Problem, u64)>,
) -> Result<bool, Error> {
    let submission = codeforces::wait_for_verdict(client, handle, newer_than, POLL_TIMEOUT)
        .map_err(judge::Error::from)?;
    Ok(show(&submission, submission.is_accepted()))
}

/// Shows a verdict, and returns whether it is an accepted one.
pub(super) fn show(submission: &impl Display, is_accepted: bool) -> bool {
    let emoji = if is_accepted { GOOD } else { BAD };
    println!("{emoji} {submission}");
    is_accepted
}

#[cfg(test)]
mod tests;
