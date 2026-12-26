use std::time::Duration;

use clap::Args;

use super::{Error, contest::Settings, current_dir};
use crate::{
    http::Client,
    judge::{
        self, ContestId, atcoder,
        codeforces::{self, Problem},
    },
    project::{self, Project},
};

const TIMEOUT: Duration = Duration::from_mins(30);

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
            (None, Some(name)) => match ContestId::parse(&name)? {
                ContestId::AtCoder(id) => Some(id),
                ContestId::Codeforces(_) => {
                    return Err(judge::Error::UnsupportedContest(name).into());
                }
            },
            (None, None) => current_contest()?,
        };
        if let Some(contest) = contest {
            let submission =
                atcoder::wait_for_verdict(client, &contest, TIMEOUT).map_err(judge::Error::from)?;
            println!("{submission}");
            return Ok(submission.is_accepted());
        }
        let handle = match self.handle {
            Some(handle) => handle,
            None => Settings::load()?.codeforces_handle.ok_or(Error::NoHandle)?,
        };
        watch(client, &handle, None)
    }
}

/// Returns the ID of the contest of the current directory if it is on AtCoder.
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
    let submission = codeforces::wait_for_verdict(client, handle, newer_than, TIMEOUT)
        .map_err(judge::Error::from)?;
    println!("{submission}");
    Ok(submission.is_accepted())
}
