use clap::Args;

use super::{Error, watch::atcoder_contest};
use crate::{
    http::Client,
    judge::{self, atcoder},
};

#[derive(Debug, Args)]
pub(super) struct Standings {
    /// User on AtCoder [default: you]
    user: Option<String>,

    /// Contest ID or URL on AtCoder [default: the contest of the current directory]
    #[arg(short, long)]
    contest: Option<String>,
}

impl Standings {
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let contest = atcoder_contest(self.contest)?.ok_or(Error::NoContest)?;
        let standing = atcoder::standing(client, &contest, self.user.as_deref())
            .map_err(judge::Error::from)?;
        print!("{standing}");
        Ok(())
    }
}
