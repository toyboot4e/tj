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

fn session() -> Session {
    Session {
        atcoder: Some("x".into()),
        yukicoder: None,
        shareoj: None,
    }
}

/// Fetches the submission page of a task with the given content.
fn fetch(html: &str, task: &str) -> Result<Page, Error> {
    let html = html.to_owned();
    let expected = format!("https://atcoder.jp/contests/abc300/submit?taskScreenName={task}");
    let client = Client::fake(session(), move |url| {
        (url == expected).then(|| html.clone())
    });
    let problem = Problem {
        task: task.into(),
        ..problem()
    };
    problem.submission_page(&client)
}

fn form() -> Form {
    match fetch(FORM, "abc300_a").unwrap() {
        Page::Form(form) => form,
        Page::Captcha => unreachable!("this has no captcha"),
    }
}

#[test]
fn parses_forms() {
    assert_eq!(form().languages, [language()]);
    for (html, task) in [
        (FORM, "abc300_c"),
        (&FORM.replace("a+b=", ""), "abc300_a"),
        (&FORM.replace("6017", ""), "abc300_a"),
        ("", "abc300_a"),
    ] {
        let error = fetch(html, task).unwrap_err();
        assert!(matches!(error, Error::MalformedForm(_)), "{error}");
    }
}

#[test]
fn leaves_captchas_alone() {
    for captcha in [
        "<div class='cf-turnstile' data-sitekey='x'></div>",
        "<script src='https://challenges.cloudflare.com/turnstile/v0/api.js'></script>",
    ] {
        let page = fetch(&format!("{FORM}{captcha}"), "abc300_a").unwrap();
        assert_eq!(page, Page::Captcha);
    }
}

#[test]
fn encodes_code() {
    let (client, requests) = Client::recording(session(), |_, _| Response {
        status: 302,
        location: Some("/contests/abc300/submissions/me".into()),
        body: vec![],
    });
    problem()
        .submit(&client, &form(), &language(), "a + b & あ\n")
        .unwrap();
    let request = requests.recv().unwrap();
    assert_eq!(
        request.headers()["content-type"],
        "application/x-www-form-urlencoded"
    );
    assert_eq!(
        str::from_utf8(request.body()).unwrap(),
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
        let (client, requests) = Client::recording(session(), move |_, _| Response {
            status,
            location: location.map(str::to_owned),
            body: vec![],
        });
        let result = problem().submit(&client, &form(), &language(), "x");
        assert_eq!(result.is_ok(), is_submitted, "{status} {location:?}");
        let refused = matches!(result, Err(Error::Refused));
        assert_eq!(refused, is_refused, "{status} {location:?}");
        let requests: Vec<_> = requests.try_iter().collect();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method(), "POST");
        assert_eq!(
            requests[0].uri(),
            "https://atcoder.jp/contests/abc300/submit"
        );
    }
}

#[test]
fn page_needs_login() {
    let client = Client::fake(Session::default(), |_| Some(FORM.to_owned()));
    let error = problem().submission_page(&client).unwrap_err();
    assert!(matches!(error, Error::NotLoggedIn), "{error}");
}
