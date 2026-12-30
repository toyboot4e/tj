use std::io::Write as _;

use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;
use crate::{http::Response, session::Session};

#[test]
fn samples() {
    let client = Client::fake(Session::default(), |_| {
        let html = "<pre>x</pre><div class='sample'><h5>サンプル1</h5><div class='paragraph'>\
            <h6>入力</h6><pre>1 2\n</pre><h6>出力</h6><pre>3\n</pre>\
            <p>note</p><pre>y</pre></div></div>";
        Some(html.to_owned())
    });
    let cases = Problem::Id(1).samples(&client).unwrap();
    assert_eq!(cases.len(), 1);
    assert_eq!(cases[0].input, b"1 2\n");
    assert_eq!(cases[0].output, b"3\n");
}

#[test]
fn zip_archive() {
    let mut zip = ZipWriter::new(Cursor::new(vec![]));
    for name in [
        "test_in/a.txt",
        "test_out/a.txt",
        "test_in/unpaired.txt",
        "test_in/nested/b.txt",
        "test_out/nested/b.txt",
        "readme.md",
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(name.as_bytes()).unwrap();
    }
    let zip = zip.finish().unwrap().into_inner();
    let client = Client::fake_with(session("x"), move |_, _| Response {
        status: 200,
        location: None,
        body: zip.clone(),
    });
    let cases = Problem::Number(9000).system_cases(&client).unwrap();
    assert_eq!(
        cases,
        [Case {
            name: "a.txt".into(),
            input: b"test_in/a.txt".to_vec(),
            output: b"test_out/a.txt".to_vec(),
        }]
    );
}

fn session(key: &str) -> Session {
    Session {
        atcoder: None,
        yukicoder: Some(key.to_owned()),
        shareoj: None,
    }
}

#[test]
fn sends_any_code() {
    for code in ["int main() {}\n", "tj-boundary", "--tj-boundary--\r\n--"] {
        let (client, requests) = Client::recording(session("x"), |_, _| Response {
            status: 200,
            location: None,
            body: br#"{"ProblemId": 5}"#.to_vec(),
        });
        let problem = Problem::Id(5);
        problem.submit(&client, "cpp", code.as_bytes()).unwrap();
        let request = requests.try_iter().last().unwrap();
        let content_type = request.headers()["content-type"].to_str().unwrap();
        let boundary = content_type
            .strip_prefix("multipart/form-data; boundary=")
            .unwrap();
        let body = str::from_utf8(request.body()).unwrap();
        let parts: Vec<_> = body.split(&format!("--{boundary}")).collect();
        let field = |name: &str, value: &str| {
            format!("\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n")
        };
        let expected = ["", &field("lang", "cpp"), &field("source", code), "--\r\n"];
        assert_eq!(parts, expected);
    }
}

fn client(key: Option<&str>) -> Client {
    let session = key.map_or_default(session);
    Client::fake(session, |url| {
        let page = match url {
            "https://yukicoder.me/problems/no/9000" => {
                "<div class='sample'><h6>入力</h6><pre>1</pre><h6>出力</h6><pre>2</pre></div>"
            }
            "https://yukicoder.me/problems/no/9000/testcase.zip" => "not a zip",
            "https://yukicoder.me/api/v1/problems/no/9000" => r#"{"ProblemId": 5}"#,
            "https://yukicoder.me/api/v1/problems/5/submit" => "submitted",
            "https://yukicoder.me/api/v1/problems/6" => r#"{"ProblemId": 6}"#,
            "https://yukicoder.me/api/v1/languages" => {
                r#"[{"Id": "cpp", "Name": "C++", "Ver": "1"}]"#
            }
            "https://yukicoder.me/api/v1/authUser" => "",
            _ => return None,
        };
        Some(page.to_owned())
    })
}

#[test]
fn downloads() {
    let problem = Problem::Number(9000);
    let samples = problem.samples(&client(None)).unwrap();
    assert_eq!(
        (&*samples[0].input, &*samples[0].output),
        (&b"1\n"[..], &b"2\n"[..])
    );
    assert!(matches!(
        problem.system_cases(&client(None)),
        Err(Error::NoKey)
    ));
    assert!(problem.system_cases(&client(Some("x"))).is_err());
}

#[test]
fn submits() {
    let client = client(Some("x"));
    assert_eq!(languages(&client).unwrap()[0].id, "cpp");
    let submit = |problem: Problem| problem.submit(&client, "cpp", b"x");
    assert_eq!(submit(Problem::Number(9000)).unwrap(), "submitted");
    assert!(matches!(
        submit(Problem::Id(6)),
        Err(Error::Refused { status: 404, .. })
    ));
}

#[test]
fn login_needs_working_key() {
    assert!(is_logged_in(&client(Some("x"))).unwrap());
    assert!(!is_logged_in(&client(None)).unwrap());
    let session = client(Some("x")).session().clone();
    assert!(!is_logged_in(&Client::fake(session, |_| None)).unwrap());
}
