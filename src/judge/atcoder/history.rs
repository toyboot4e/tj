use std::path::Path;

use serde::{Deserialize, Serialize};
use url::Url;

use super::Error;
use crate::{
    files,
    http::{self, Client},
};

const API: &str = "https://kenkoooo.com/atcoder/atcoder-api/v3/user/submissions";
/// The most submissions in a response.
const PAGE_SIZE: usize = 500;
/// How many seconds before the last known submission to look again, as AtCoder Problems can
/// collect submissions late and AtCoder can judge them again.
const OVERLAP: i64 = 2 * 24 * 60 * 60;

/// A submission to any contest, as [AtCoder Problems](https://kenkoooo.com/atcoder/) lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PastSubmission {
    pub id: u64,
    /// Seconds since the Unix epoch.
    pub epoch_second: i64,
    pub problem_id: String,
    pub contest_id: String,
    /// The verdict, such as `AC`.
    pub result: String,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    /// The time from which no submission is missing.
    since: i64,
    submissions: Vec<PastSubmission>,
}

/// Lists the submissions of a user since a time in seconds, from the oldest, using AtCoder Problems.
///
/// `cache_dir` keeps them, so that the next call asks only for the latest ones.
///
/// # Errors
///
/// Fails if the name is invalid, if AtCoder Problems is not available, or if the cache cannot be
/// written. An unknown user has no submissions instead.
pub fn history(
    client: &Client,
    user: &str,
    since: i64,
    cache_dir: &Path,
) -> Result<Vec<PastSubmission>, Error> {
    if user.is_empty() || !user.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(Error::InvalidUser(user.to_owned()));
    }
    let path = cache_dir.join(format!("{}.json", user.to_lowercase()));
    let Cache {
        since: start,
        mut submissions,
    } = load(&path, since);
    let last = submissions.iter().map(|s| s.epoch_second).max();
    let from = last.map_or(start, |last| start.max(last - OVERLAP));
    submissions.retain(|s| s.epoch_second < from);
    submissions.extend(fetch(client, user, from)?);
    submissions.sort_by_key(|s| (s.epoch_second, s.id));
    submissions.dedup_by_key(|s| s.id);

    // A shorter range must not make the next longer one start over.
    let mut cache = Cache {
        since: start,
        submissions,
    };
    files::write_atomically(&path, &serde_json::to_vec(&cache).map_err(Error::Encode)?)?;
    cache.submissions.retain(|s| s.epoch_second >= since);
    Ok(cache.submissions)
}

/// Reads the cache, or returns an empty one if it is broken or starts too late.
fn load(path: &Path, since: i64) -> Cache {
    files::read(path)
        .ok()
        .and_then(|json| serde_json::from_slice::<Cache>(&json).ok())
        .filter(|cache| cache.since <= since)
        .unwrap_or(Cache {
            since,
            submissions: vec![],
        })
}

fn fetch(client: &Client, user: &str, mut from: i64) -> Result<Vec<PastSubmission>, Error> {
    let mut submissions = vec![];
    loop {
        let parameters = [("user", user), ("from_second", &from.to_string())];
        let url =
            Url::parse_with_params(API, parameters).map_err(|source| http::Error::InvalidUrl {
                url: API.to_owned(),
                source,
            })?;
        let page: Vec<PastSubmission> = client.get_json(url.as_str())?;
        let is_last = page.len() < PAGE_SIZE;
        // The next page can have more submissions of the same second.
        let next = page.iter().map(|s| s.epoch_second).max();
        submissions.extend(page);
        if is_last {
            return Ok(submissions);
        }
        from = next.unwrap_or(from).max(from + 1);
    }
}

#[cfg(test)]
mod tests;
