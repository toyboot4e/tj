use std::sync::{Arc, Mutex};

use super::*;
use crate::{http::Response, session::Session};

const SUBMISSIONS: &str = "<table><tbody><tr><td><time>2026-12-27 21:00:00+0900</time></td>\
    <td><a href='/contests/abc300/tasks/abc300_a'>A</a></td>\
    <td><a href='/contests/abc300/submissions/me?f.Language=1'>C++</a></td>\
    <td class='submission-score'>0</td><td><span class='label'>WA</span></td></tr></tbody></table>";
const FORM: &str = "<input name='csrf_token' value='t'><div id='select-lang'>\
    <div id='select-lang-abc300_a'><select><option value='1'>C++ (GCC)</option>\
    <option value='2'>C++ (Clang)</option></select></div></div>";

/// Submits to yukicoder with a language, and returns the ID of the one that is sent.
fn submit_to_yukicoder(query: &str) -> Option<String> {
    let session = Session {
        atcoder: None,
        yukicoder: Some("x".into()),
    };
    let (client, requests) = Client::recording(session, |_, url| {
        let body = match url {
            "https://yukicoder.me/api/v1/languages" => {
                r#"[{"Id": "cpp", "Name": "C++17", "Ver": "1"},
                    {"Id": "cpp23", "Name": "C++23", "Ver": "1"},
                    {"Id": "rust", "Name": "Rust", "Ver": "1"}]"#
            }
            "https://yukicoder.me/api/v1/problems/no/1" => r#"{"ProblemId": 5}"#,
            "https://yukicoder.me/api/v1/problems/5/submit" => "submitted",
            _ => unreachable!("{url}"),
        };
        Response {
            status: 200,
            location: None,
            body: body.into(),
        }
    });
    let file = files::temporary(b"x").unwrap();
    let submit = Submit {
        file: Some(file.path().to_owned()),
        url: Some("https://yukicoder.me/problems/no/1".into()),
        language: Some(query.into()),
        no_watch: false,
        test: false,
        command: None,
        yes: true,
    };
    let result = submit.run(&client);
    let submission = requests
        .try_iter()
        .find(|request| request.method() == "POST");
    assert_eq!(
        result.is_ok_and(|is_accepted| is_accepted),
        submission.is_some()
    );
    let body = String::from_utf8(submission?.into_body()).unwrap();
    let (_, language) = body.split_once("name=\"lang\"\r\n\r\n").unwrap();
    Some(language.lines().next().unwrap().to_owned())
}

#[test]
fn language_queries() {
    for (query, expected) in [
        ("cpp", Some("cpp")),
        ("c++23", Some("cpp23")),
        ("RUST", Some("rust")),
        ("c++", None),
        ("", None),
        ("java", None),
    ] {
        assert_eq!(submit_to_yukicoder(query).as_deref(), expected, "{query}");
    }
}

/// Submits to AtCoder, and returns the methods and paths of the requests with the result.
fn submit_to_atcoder(language: &str) -> (Vec<String>, Result<bool, Error>) {
    let requests = Arc::new(Mutex::new(vec![]));
    let log = Arc::clone(&requests);
    let session = Session {
        atcoder: Some("x".into()),
        yukicoder: None,
    };
    let client = Client::fake_with(session, move |method, url| {
        let path = url.trim_start_matches("https://atcoder.jp/contests/abc300/");
        log.lock().unwrap().push(format!("{method} {path}"));
        let (status, location, body) = match (method, path) {
            ("POST", _) => (302, Some("/contests/abc300/submissions/me"), ""),
            (_, "submissions/me") => (200, None, SUBMISSIONS),
            _ => (200, None, FORM),
        };
        Response {
            status,
            location: location.map(str::to_owned),
            body: body.into(),
        }
    });
    let file = files::temporary(b"x").unwrap();
    let submit = Submit {
        file: Some(file.path().to_owned()),
        url: Some("https://atcoder.jp/contests/abc300/tasks/abc300_a".into()),
        language: Some(language.into()),
        no_watch: false,
        test: false,
        command: None,
        yes: true,
    };
    let result = submit.run(&client);
    let requests = requests.lock().unwrap().clone();
    (requests, result)
}

#[test]
fn submits_to_running_contests() {
    let page = "GET submit?taskScreenName=abc300_a";
    let (requests, result) = submit_to_atcoder("gcc");
    assert_eq!(requests, [page, "POST submit", "GET submissions/me"]);
    // The verdict is WA.
    assert!(!result.unwrap());

    let (requests, result) = submit_to_atcoder("rust");
    assert_eq!(requests, [page]);
    assert!(matches!(result, Err(Error::AmbiguousLanguage)));
}
