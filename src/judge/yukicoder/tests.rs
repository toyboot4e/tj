use std::io::Write as _;

use zip::{ZipWriter, write::SimpleFileOptions};

use super::*;
use crate::session::Session;

#[test]
fn samples() {
    let cases = parse_samples(
        "<pre>x</pre><div class='sample'><h5>サンプル1</h5><div class='paragraph'>\
         <h6>入力</h6><pre>1 2\n</pre><h6>出力</h6><pre>3\n</pre>\
         <p>note</p><pre>y</pre></div></div>",
    )
    .unwrap();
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
    let cases = parse_zip(zip.finish().unwrap().get_ref()).unwrap();
    assert_eq!(
        cases,
        [Case {
            name: "a.txt".into(),
            input: b"test_in/a.txt".to_vec(),
            output: b"test_out/a.txt".to_vec(),
        }]
    );
    assert!(parse_zip(b"not a zip").is_err());
}

#[test]
fn multipart_body() {
    let (content_type, body) = multipart(&[("lang", b"cpp"), ("source", b"tj-boundary")]);
    assert_eq!(content_type, "multipart/form-data; boundary=tj-boundaryx");
    assert_eq!(
        String::from_utf8(body).unwrap(),
        "--tj-boundaryx\r\nContent-Disposition: form-data; name=\"lang\"\r\n\r\ncpp\r\n\
         --tj-boundaryx\r\nContent-Disposition: form-data; name=\"source\"\r\n\r\n\
         tj-boundary\r\n--tj-boundaryx--\r\n"
    );
}

fn client(key: Option<&str>) -> Client {
    let session = Session {
        atcoder: None,
        yukicoder: key.map(str::to_owned),
    };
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
