use std::{
    fs,
    sync::{Arc, Mutex},
};

use super::*;
use crate::session::Session;

const DAY: i64 = 24 * 60 * 60;

fn submission(id: u64, epoch_second: i64, result: &str) -> PastSubmission {
    PastSubmission {
        id,
        epoch_second,
        problem_id: "abc300_a".to_owned(),
        contest_id: "abc300".to_owned(),
        result: result.to_owned(),
    }
}

/// Answers like the API, and records the start of each request.
fn server(submissions: Vec<PastSubmission>) -> (Client, Arc<Mutex<Vec<i64>>>) {
    let requests = Arc::new(Mutex::new(vec![]));
    let log = Arc::clone(&requests);
    let client = Client::fake(Session::default(), move |url| {
        let from = url.strip_prefix(
            "https://kenkoooo.com/atcoder/atcoder-api/v3/user/submissions?user=Me&from_second=",
        )?;
        let from = from.parse().ok()?;
        log.lock().unwrap().push(from);
        let page: Vec<_> = submissions
            .iter()
            .filter(|s| s.epoch_second >= from)
            .take(500)
            .collect();
        serde_json::to_string(&page).ok()
    });
    (client, requests)
}

#[test]
fn asks_only_for_latest_submissions() {
    let dir = tempfile::tempdir().unwrap();
    let old = submission(1, 10 * DAY, "AC");
    let (client, requests) = server(vec![old.clone(), submission(2, 20 * DAY, "WJ")]);
    history(&client, "Me", 5 * DAY, dir.path()).unwrap();
    assert_eq!(*requests.lock().unwrap(), [5 * DAY]);

    let latest = [submission(2, 20 * DAY, "AC"), submission(3, 21 * DAY, "WA")];
    let (client, requests) = server(latest.to_vec());
    let found = history(&client, "Me", 6 * DAY, dir.path()).unwrap();
    assert_eq!(found, [&[old], &latest[..]].concat());
    assert_eq!(*requests.lock().unwrap(), [18 * DAY]);

    let found = history(&client, "Me", 20 * DAY, dir.path()).unwrap();
    assert_eq!(found, latest);
    assert_eq!(*requests.lock().unwrap(), [18 * DAY, 19 * DAY]);

    // The shorter range has left the older submissions in the cache.
    let found = history(&client, "Me", 5 * DAY, dir.path()).unwrap();
    assert_eq!(found.len(), 3);
    assert_eq!(requests.lock().unwrap().last(), Some(&(19 * DAY)));

    // The cache lacks what is older than its start.
    history(&client, "Me", 4 * DAY, dir.path()).unwrap();
    assert_eq!(requests.lock().unwrap().last(), Some(&(4 * DAY)));
}

#[test]
fn ignores_broken_cache() {
    let dir = tempfile::tempdir().unwrap();
    let all = vec![submission(1, DAY, "AC")];
    let (client, _) = server(all.clone());
    history(&client, "Me", 0, dir.path()).unwrap();
    let files = files::walk(dir.path()).unwrap();
    assert_eq!(files.len(), 1);
    fs::write(&files[0], "{").unwrap();
    assert_eq!(history(&client, "Me", 0, dir.path()).unwrap(), all);
}

#[test]
fn follows_full_pages() {
    let dir = tempfile::tempdir().unwrap();
    // The first page ends between two submissions of the same second.
    let all: Vec<_> = (0..700)
        .map(|id| submission(id, i64::try_from(id / 2 + id % 2).unwrap(), "AC"))
        .collect();
    let (client, requests) = server(all.clone());
    assert_eq!(history(&client, "Me", 0, dir.path()).unwrap(), all);
    assert_eq!(*requests.lock().unwrap(), [0, 250]);
}

#[test]
fn full_page_of_one_second_ends() {
    let dir = tempfile::tempdir().unwrap();
    let all: Vec<_> = (0..500).map(|id| submission(id, 7, "AC")).collect();
    let (client, requests) = server(all);
    history(&client, "Me", 7, dir.path()).unwrap();
    assert_eq!(*requests.lock().unwrap(), [7, 8]);
}

#[test]
fn refuses_invalid_names() {
    let (client, requests) = server(vec![]);
    for name in ["", "../me", "a b"] {
        let result = history(&client, name, 0, Path::new("unused"));
        assert!(matches!(result, Err(Error::InvalidUser(_))), "{name}");
    }
    assert!(requests.lock().unwrap().is_empty());
}

#[test]
fn asks_again_from_the_start_of_the_overlap() {
    let dir = tempfile::tempdir().unwrap();
    let last = submission(2, 20 * DAY, "AC");
    let (client, _) = server(vec![submission(1, 18 * DAY, "WJ"), last.clone()]);
    history(&client, "Me", 0, dir.path()).unwrap();

    let latest = [submission(1, 18 * DAY, "AC"), last];
    let (client, _) = server(latest.to_vec());
    assert_eq!(history(&client, "Me", 0, dir.path()).unwrap(), latest);
}
