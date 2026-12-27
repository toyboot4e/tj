use std::sync::{Arc, Mutex};

use super::*;
use crate::{http::Response, session::Session};

const FORM: &str =
    "<form name='form_logout'><input type='hidden' name='csrf_token' value='a+b='></form>
    <div id='select-lang'><div id='select-lang-abc300_a'><select><option></option>
    <option value='6017'>C&#43;&#43;23 (GCC 15.2.0)</option></select></div>
    <div id='select-lang-abc300_b'><select><option value='1'>Text</option></select></div></div>";

fn problem() -> Problem {
    Problem {
        contest: "abc300".into(),
        task: "abc300_a".into(),
    }
}

fn language() -> Language {
    Language {
        id: "6017".into(),
        name: "C++23 (GCC 15.2.0)".into(),
    }
}

fn form() -> Form {
    Form {
        token: "a+b=".into(),
        languages: vec![language()],
    }
}

fn session() -> Session {
    Session {
        atcoder: Some("x".into()),
        yukicoder: None,
    }
}

#[test]
fn parses_forms() {
    assert_eq!(parse_page(FORM, "abc300_a").unwrap(), Page::Form(form()));
    for (html, task) in [
        (FORM, "abc300_c"),
        (&FORM.replace("a+b=", ""), "abc300_a"),
        (&FORM.replace("6017", ""), "abc300_a"),
        ("", "abc300_a"),
    ] {
        let error = parse_page(html, task).unwrap_err();
        assert!(matches!(error, Error::MalformedForm(_)), "{error}");
    }
}

#[test]
fn leaves_captchas_alone() {
    for captcha in [
        "<div class='cf-turnstile' data-sitekey='x'></div>",
        "<script src='https://challenges.cloudflare.com/turnstile/v0/api.js'></script>",
    ] {
        let page = parse_page(&format!("{FORM}{captcha}"), "abc300_a").unwrap();
        assert_eq!(page, Page::Captcha);
    }
}

#[test]
fn encodes_code() {
    let body = problem().body(&form(), &language(), "a + b & あ\n");
    assert_eq!(
        body,
        "data.TaskScreenName=abc300_a&data.LanguageId=6017\
         &sourceCode=a+%2B+b+%26+%E3%81%82%0A&csrf_token=a%2Bb%3D"
    );
}

#[test]
fn submits_once() {
    let submissions = "/contests/abc300/submissions/me";
    let form_page = "/contests/abc300/submit?taskScreenName=abc300_a";
    for (status, location, is_submitted, is_refused) in [
        (302, Some(submissions), true, false),
        (302, Some(form_page), false, true),
        (302, None, false, true),
        (200, None, false, true),
        (403, None, false, true),
        // The server may have taken it before it failed.
        (500, None, false, false),
    ] {
        let requests = Arc::new(Mutex::new(vec![]));
        let log = Arc::clone(&requests);
        let client = Client::fake_with(session(), move |method, url| {
            log.lock().unwrap().push(format!("{method} {url}"));
            Response {
                status,
                location: location.map(str::to_owned),
                body: vec![],
            }
        });
        let result = problem().submit(&client, &form(), &language(), "x");
        assert_eq!(result.is_ok(), is_submitted, "{status} {location:?}");
        let refused = matches!(result, Err(Error::Refused));
        assert_eq!(refused, is_refused, "{status} {location:?}");
        let expected = ["POST https://atcoder.jp/contests/abc300/submit"];
        assert_eq!(*requests.lock().unwrap(), expected);
    }
}

#[test]
fn page_needs_login() {
    let client = Client::fake(session(), |url| {
        let expected = "https://atcoder.jp/contests/abc300/submit?taskScreenName=abc300_a";
        (url == expected).then(|| FORM.to_owned())
    });
    let page = problem().submission_page(&client).unwrap();
    assert_eq!(page, Page::Form(form()));
    let client = Client::fake(Session::default(), |_| Some(FORM.to_owned()));
    let error = problem().submission_page(&client).unwrap_err();
    assert!(matches!(error, Error::NotLoggedIn), "{error}");
}
