use std::sync::{Arc, Mutex};

use super::*;
use crate::{
    http::Response,
    session::{Session, ShareOjTokens},
};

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
        shareoj: None,
    };
    let (mut client, requests) = Client::recording(session, |_, url| {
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
    let result = submit.run(&mut client);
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
        shareoj: None,
    };
    let mut client = Client::fake_with(session, move |method, url| {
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
    let result = submit.run(&mut client);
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

/// Submits to problem A of a contest on ShareOJ, and returns the requests with the result.
fn submit_to_shareoj(
    contest: &'static str,
    language: &str,
    refusal: Option<&'static str>,
) -> (Vec<(String, String)>, Result<bool, Error>) {
    let session = Session {
        shareoj: Some(ShareOjTokens {
            access: "a".into(),
            refresh: "r".into(),
            expires_at: u64::MAX,
        }),
        ..Session::default()
    };
    let (mut client, requests) = Client::recording(session, move |method, url| {
        let (status, body) = match (method, url.trim_start_matches("https://api.share-oj.net/")) {
            (_, "contests/00000000-0000-0000-0000-00000000003e") => (200, contest),
            (_, "runtimes") => (
                200,
                r#"{"items": [{"id": "cpp23-gcc", "label": "C++23 (GCC)", "language": "cpp"},
                    {"id": "cpp23-clang", "label": "C++23 (Clang)", "language": "cpp"}]}"#,
            ),
            ("POST", "my/submissions") => refusal.map_or((202, r#"{"id": "s", "problemTitle": "A", "runtime": "cpp23-gcc", "status": "QUEUED", "result": null}"#), |refusal| (429, refusal)),
            ("GET", "my/submissions/s") => (
                200,
                r#"{"id": "s", "problemTitle": "A", "runtime": "cpp23-gcc", "status": "DONE", "result": {"verdict": "AC"}}"#,
            ),
            _ => unreachable!("{method} {url}"),
        };
        Response {
            status,
            location: None,
            body: body.into(),
        }
    });
    let file = files::temporary(b"code").unwrap();
    let submit = Submit {
        file: Some(file.path().to_owned()),
        url: Some("https://www.share-oj.net/contests/0000000000000000000010/A".into()),
        language: Some(language.into()),
        no_watch: false,
        test: false,
        command: None,
        yes: true,
    };
    let result = submit.run(&mut client);
    let requests = requests.try_iter().map(|request| {
        let path = request.uri().path().to_owned();
        let body = String::from_utf8(request.into_body()).unwrap();
        (path, body)
    });
    (requests.collect(), result)
}

#[test]
fn submits_to_shareoj() {
    let running = r#"{"status": "running", "problems": [{"id": "p"}]}"#;
    let ended = r#"{"status": "ended", "problems": [{"id": "p"}]}"#;
    for (contest, id) in [
        (running, Some("00000000-0000-0000-0000-00000000003e")),
        (ended, None),
    ] {
        let (requests, result) = submit_to_shareoj(contest, "gcc", None);
        assert!(result.unwrap());
        let paths: Vec<_> = requests.iter().map(|(path, _)| &**path).collect();
        assert_eq!(
            paths[1..],
            ["/runtimes", "/my/submissions", "/my/submissions/s"]
        );
        let mut expected = serde_json::json!({
            "problemId": "p", "runtime": "cpp23-gcc", "source": "code",
        });
        if let Some(id) = id {
            expected["contestId"] = id.into();
        }
        let body: serde_json::Value = serde_json::from_str(&requests[2].1).unwrap();
        assert_eq!(body, expected);
    }

    let (requests, result) = submit_to_shareoj(running, "c++", None);
    assert_eq!(requests.len(), 2);
    assert!(matches!(result, Err(Error::AmbiguousLanguage)));

    let refusal = r#"{"error": "submission_rate_limited"}"#;
    let (requests, result) = submit_to_shareoj(running, "gcc", Some(refusal));
    assert_eq!(requests.len(), 3);
    let error = result.unwrap_err().to_string();
    assert_eq!(error, "ShareOJ returned 429: submission_rate_limited");
}

#[test]
fn extensions_choose_languages_of_shareoj() {
    let languages: Vec<_> = [
        "Java (Temurin 25)",
        "JavaScript (Bun 1.4)",
        "Go 1.27",
        "Goose 2026.3",
    ]
    .iter()
    .map(|name| shareoj::Language {
        id: (*name).to_owned(),
        name: (*name).to_owned(),
    })
    .collect();
    for (file, expected) in [("Main.java", "Java (Temurin 25)"), ("main.go", "Go 1.27")] {
        let query = query_for(Path::new(file), BTreeMap::new(), SHAREOJ_LANGUAGES);
        let matches = matching(languages.clone(), &query, |l| (&l.id, &l.name));
        let names: Vec<_> = matches.iter().map(|l| &*l.name).collect();
        assert_eq!(names, [expected]);
    }
    let settings = BTreeMap::from([("java".to_owned(), "bun".to_owned())]);
    let query = query_for(Path::new("Main.java"), settings, SHAREOJ_LANGUAGES);
    assert_eq!(query, "bun");
}
