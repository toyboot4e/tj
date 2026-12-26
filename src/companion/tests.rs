use super::*;

const BODY: &str = r#"{"name": "../A", "url": "https://codeforces.com/a",
    "tests": [{"input": "1\n", "output": "2\n"}], "batch": {"id": "x", "size": 2}}"#;

fn request(method: &str, headers: &str, length: usize) -> Result<Problem, RequestError> {
    let request = format!("{method} / HTTP/1.1\r\n{headers}content-length: {length}\r\n\r\n{BODY}");
    read_problem(request.as_bytes())
}

#[test]
fn parses_requests() {
    let problem = request("POST", "Origin: chrome-extension://x\r\n", BODY.len()).unwrap();
    assert_eq!(problem.directory(), "A");
    assert_eq!(problem.batch.size, 2);
    let cases = problem.cases();
    assert_eq!(cases[0].name, "sample-1");
    assert_eq!(
        (&*cases[0].input, &*cases[0].output),
        (&b"1\n"[..], &b"2\n"[..])
    );
}

#[test]
fn rejects_requests() {
    assert!(request("GET", "", BODY.len()).is_err());
    assert!(request("POST", "Origin: https://example.com\r\n", BODY.len()).is_err());
    assert!(request("POST", "", 10).is_err());
    let limit = usize::try_from(BODY_LIMIT).unwrap();
    assert!(request("POST", "", limit).is_ok());
    assert!(request("POST", "", limit + 1).is_err());
    assert!(read_problem(&b"POST / HTTP/1.1\r\nA: b\r\n"[..]).is_err());
    assert!(read_problem(&b"POST / HTTP/1.1\r\n\r\n{}"[..]).is_err());
}

#[test]
fn directory_is_never_empty() {
    let mut problem = request("POST", "", BODY.len()).unwrap();
    problem.name = "../..".into();
    assert_eq!(problem.directory(), "problem");
}
