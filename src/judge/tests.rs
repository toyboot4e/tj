use std::sync::{Arc, Mutex};

use super::*;
use crate::session::Session;

/// Returns the first page that the samples of a problem need.
fn first_page(url: &str) -> Option<String> {
    let requests = Arc::new(Mutex::new(vec![]));
    let log = Arc::clone(&requests);
    let client = Client::fake(Session::default(), move |url| {
        log.lock().unwrap().push(url.to_owned());
        None
    });
    let format = Format::new(DEFAULT_FORMAT).unwrap();
    let problem = Problem::from_url(url).unwrap();
    let result = problem.download(&client, Kind::Sample, Path::new("unused"), &format);
    assert!(result.is_err(), "{url}");
    let requests = requests.lock().unwrap();
    requests.first().cloned()
}

#[test]
fn urls() {
    for (url, expected) in [
        (
            "https://atcoder.jp/contests/abc300/tasks/abc300_a?lang=en",
            "https://atcoder.jp/contests/abc300/tasks/abc300_a",
        ),
        (
            "http://judge.u-aizu.ac.jp/onlinejudge/description.jsp?id=DSL_1_A&lang=jp",
            "https://judgedat.u-aizu.ac.jp/testcases/samples/DSL_1_A",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/problems/0423",
            "https://judgedat.u-aizu.ac.jp/testcases/samples/0423",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/courses/library/4/CGL/3/CGL_3_B",
            "https://judgedat.u-aizu.ac.jp/testcases/samples/CGL_3_B",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/challenges/sources/JAG/Prelim/2881",
            "https://judgedat.u-aizu.ac.jp/testcases/samples/2881",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/services/room.html#RitsCamp19Day2/problems/a",
            "https://judgeapi.u-aizu.ac.jp/arenas/RitsCamp19Day2/problems",
        ),
        (
            "https://yukicoder.me/problems/no/499",
            "https://yukicoder.me/problems/no/499",
        ),
        (
            "https://yukicoder.me/problems/1476",
            "https://yukicoder.me/problems/1476",
        ),
        (
            "https://www.share-oj.net/problems/0000000000000000000010",
            "https://api.share-oj.net/problems/00000000-0000-0000-0000-00000000003e/samples",
        ),
        (
            "https://www.share-oj.net/contests/0000000000000000000010/A",
            "https://api.share-oj.net/contests/00000000-0000-0000-0000-00000000003e",
        ),
    ] {
        assert_eq!(first_page(url).as_deref(), Some(expected), "{url}");
    }
    let problem = Problem::from_url("https://judge.yosupo.jp/problem/unionfind").unwrap();
    assert!(matches!(problem, Problem::LibraryChecker(problem) if problem.id == "unionfind"));
    for url in [
        "",
        "ftp://atcoder.jp/contests/abc300/tasks/abc300_a",
        "https://atcoder.jp/contests/abc300",
        "https://atcoder.jp/contests/abc300/tasks",
        "https://atcoder.jp/contests/abc300/tasks/a.b",
        "https://atcoder.jp/contests/a.b/tasks/abc300_a",
        "https://judge.u-aizu.ac.jp/onlinejudge/description.jsp",
        "https://judge.u-aizu.ac.jp/onlinejudge/description.jsp?id=",
        "https://judge.u-aizu.ac.jp/onlinejudge/description.jsp?id=a.b",
        "https://onlinejudge.u-aizu.ac.jp/home",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A/problems/",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A/problems/AB",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#A/problems/1",
        "https://onlinejudge.u-aizu.ac.jp/services/room.html#a.b/problems/A",
        "https://yukicoder.me/problems/no/x",
        "https://yukicoder.me/contests/276",
        "https://www.share-oj.net/problems/new",
        "https://www.share-oj.net/contests/0000000000000000000010",
        "https://www.share-oj.net/contests/0000000000000000000010/watch",
        "https://judge.yosupo.jp/problem/..%2f",
        "https://judge.yosupo.jp/submission/1",
        "https://example.com/problem/unionfind",
    ] {
        assert!(Problem::from_url(url).is_err(), "{url}");
    }
}

#[test]
fn contest_urls_need_valid_ids() {
    assert!(ContestId::parse("https://atcoder.jp/contests/abc300/tasks").is_ok());
    assert!(ContestId::parse("https://atcoder.jp/contests/a.b").is_err());
}

#[test]
fn only_missing_directories_need_no_deletion() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a");
    remove_dir_if_exists(&path).unwrap();
    files::write(&path, "").unwrap();
    assert!(remove_dir_if_exists(&path).is_err());
}
