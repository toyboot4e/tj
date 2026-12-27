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

#[test]
fn language_queries() {
    let find = |query: &str| {
        let languages = [("cpp", "C++17"), ("cpp23", "C++23"), ("rust", "Rust")]
            .map(|(id, name)| yukicoder::Language {
                id: id.into(),
                name: name.into(),
                ver: String::new(),
            })
            .into();
        find_language(languages, query).ok().map(|l| l.id)
    };
    assert_eq!(find("cpp").as_deref(), Some("cpp"));
    assert_eq!(find("c++23").as_deref(), Some("cpp23"));
    assert_eq!(find("RUST").as_deref(), Some("rust"));
    assert_eq!(find("c++"), None);
    assert_eq!(find(""), None);
    assert_eq!(find("java"), None);
}

#[test]
fn submits_without_asking() {
    let session = Session {
        atcoder: None,
        yukicoder: Some("x".into()),
    };
    let client = Client::fake(session, |url| {
        let page = match url {
            "https://yukicoder.me/api/v1/languages" => {
                r#"[{"Id": "cpp", "Name": "C++", "Ver": "1"}]"#
            }
            "https://yukicoder.me/api/v1/problems/no/1" => r#"{"ProblemId": 5}"#,
            "https://yukicoder.me/api/v1/problems/5/submit" => "submitted",
            _ => return None,
        };
        Some(page.to_owned())
    });
    let file = files::temporary(b"x").unwrap();
    let submit = Submit {
        file: Some(file.path().to_owned()),
        url: Some("https://yukicoder.me/problems/no/1".into()),
        language: Some("cpp".into()),
        no_watch: false,
        test: false,
        command: None,
        yes: true,
    };
    assert!(submit.run(&client).unwrap());
}

#[test]
fn extensions_match_languages() {
    let names = [
        "C23 (GCC 14.2.0)",
        "C++23 (GCC 15.2.0)",
        "Java24 (OpenJDK 24.0.2)",
        "JavaScript (Deno 2.4.5)",
        "Go 1.18 (gccgo 15.2.0)",
        "Django",
    ];
    for (extension, expected) in [("cpp", names[1]), ("java", names[2]), ("go", names[4])] {
        let known = ATCODER_LANGUAGES.iter().find(|(e, _)| *e == extension);
        let found = matching(names.to_vec(), known.unwrap().1, |name| ("", name));
        assert_eq!(found, [expected], "{extension}");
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
