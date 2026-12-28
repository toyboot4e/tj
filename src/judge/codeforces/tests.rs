use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::{judge, session::Session};

fn problem(path: &str) -> Option<Problem> {
    let problem = judge::Problem::from_url(&format!("https://codeforces.com/{path}"));
    match problem.ok()? {
        judge::Problem::Codeforces(problem) => Some(problem),
        problem => unreachable!("{problem:?}"),
    }
}

/// Creates a client that gets the same response from the API to each request.
fn client(response: &str) -> Client {
    let response = response.to_owned();
    Client::fake(Session::default(), move |url| {
        assert!(url.starts_with("https://codeforces.com/api/"), "{url}");
        Some(response.clone())
    })
}

#[test]
fn urls() {
    let expected = problem("contest/1900/problem/A").unwrap();
    assert_eq!(
        expected.url(),
        "https://codeforces.com/contest/1900/problem/A"
    );
    assert_eq!(
        expected.submit_url(),
        "https://codeforces.com/contest/1900/submit?submittedProblemIndex=A"
    );
    assert_eq!(problem("problemset/problem/1900/a"), Some(expected.clone()));
    let gym = problem("gym/1900/problem/A").unwrap();
    assert_ne!(gym, expected);
    assert_eq!(gym.url(), "https://codeforces.com/gym/1900/problem/A");
    for path in [
        "contest/1900",
        "contest/x/problem/A",
        "contest/1900/problem/A.",
        "contest/1900/problem/",
        "blog/entry/1",
    ] {
        assert_eq!(problem(path), None, "{path}");
    }
}

#[test]
fn contests() {
    let body = r#"{"status": "OK", "result": {"contest": {"id": 1900, "name": "Round"},
        "problems": [{"index": "F1", "name": "Easy"}], "rows": []}}"#;
    let id = judge::ContestId::parse("1900").unwrap();
    let (contest, tasks) = id.fetch(&client(body)).unwrap();
    assert_eq!((&*contest.id, &*contest.title), ("1900", "Round"));
    assert_eq!(contest.url, "https://codeforces.com/contest/1900");
    assert_eq!((&*tasks[0].id, &*tasks[0].label), ("1900F1", "F1"));
    assert_eq!(
        tasks[0].url,
        "https://codeforces.com/contest/1900/problem/F1"
    );
}

#[test]
fn api_errors() {
    let fetch = |response| submissions(&client(response), "me");
    let error = fetch(r#"{"status": "FAILED", "comment": "not found"}"#);
    assert!(matches!(error, Err(Error::Refused(comment)) if comment == "not found"));
    assert!(matches!(fetch("<html>"), Err(Error::Unexpected(_))));
}

/// Creates a client that gets the given submissions.
fn submitted(submissions: &[String]) -> Client {
    let submissions = submissions.join(", ");
    client(&format!(r#"{{"status": "OK", "result": [{submissions}]}}"#))
}

fn submission_json(id: u64, index: &str, verdict: Option<&str>, testset: &str) -> String {
    let verdict = verdict.map_or_else(String::new, |v| format!(r#""verdict": "{v}","#));
    format!(
        r#"{{"id": {id}, "contestId": 1900, "problem": {{"index": "{index}", "name": "Water"}},
            {verdict} "programmingLanguage": "C++20", "testset": "{testset}",
            "passedTestCount": 2, "timeConsumedMillis": 15, "memoryConsumedBytes": 2097152}}"#
    )
}

#[test]
fn verdicts() {
    for (verdict, testset, is_judged, expected) in [
        (None, "TESTS", false, "judging on test 3"),
        (Some("TESTING"), "TESTS", false, "judging on test 3"),
        (Some("OK"), "TESTS", true, "accepted (15 ms, 2 MB)"),
        (
            Some("OK"),
            "PRETESTS",
            true,
            "pretests passed (15 ms, 2 MB)",
        ),
        (
            Some("WRONG_ANSWER"),
            "TESTS",
            true,
            "wrong answer on test 3 (15 ms, 2 MB)",
        ),
        (
            Some("COMPILATION_ERROR"),
            "TESTS",
            true,
            "compilation error",
        ),
    ] {
        let client = submitted(&[submission_json(1, "A", verdict, testset)]);
        let submission = submissions(&client, "me").unwrap().remove(0);
        assert_eq!(submission.is_judged(), is_judged, "{expected}");
        assert_eq!(submission.is_accepted(), verdict == Some("OK"));
        assert_eq!(
            submission.to_string(),
            format!("1900A Water (C++20): {expected}")
        );
    }
}

#[test]
fn selects_new_submission_to_problem() {
    let problem = problem("contest/1900/problem/A").unwrap();
    let client = submitted(
        &[(4, "B"), (3, "A"), (2, "A")]
            .map(|(id, index)| submission_json(id, index, Some("OK"), "TESTS")),
    );
    let id = |newer_than| {
        let submission = wait_for_verdict(&client, "me", newer_than, Duration::ZERO);
        submission.ok().map(|submission| submission.id)
    };
    assert_eq!(id(None), Some(4));
    assert_eq!(id(Some((&problem, 2))), Some(3));
    assert_eq!(id(Some((&problem, 3))), None);
}

#[test]
fn gives_up_waiting() {
    let page = |id: u64, verdict: Option<&str>| {
        let submission = submission_json(id, "A", verdict, "TESTS");
        format!(r#"{{"status": "OK", "result": [{submission}]}}"#)
    };
    let client = |first: String| {
        let accepted = page(3, Some("OK"));
        let is_first = AtomicBool::new(true);
        Client::fake(Session::default(), move |url| {
            assert!(url.contains("/api/user.status?handle=me&"), "{url}");
            let is_first = is_first.swap(false, Ordering::SeqCst);
            Some(if is_first { &first } else { &accepted }.clone())
        })
    };
    let problem = problem("contest/1900/problem/A").unwrap();
    let newer_than = Some((&problem, 2));
    for (first, newer_than) in [
        (page(3, None), None),
        (page(3, None), newer_than),
        (page(2, Some("OK")), newer_than),
    ] {
        let client = client(first);
        let wait = || wait_for_verdict(&client, "me", newer_than, Duration::ZERO);
        assert!(matches!(wait(), Err(Error::TimedOut)));
        assert_eq!(wait().unwrap().id, 3);
    }

    let outcome = wait_for_verdict(&submitted(&[]), "me", None, Duration::ZERO);
    assert!(matches!(outcome, Err(Error::NoSubmissions(_))));
}
