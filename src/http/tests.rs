use std::{
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::TcpListener,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use super::*;

#[test]
fn credentials_stay_on_their_host() {
    let session = Session {
        atcoder: Some("a".into()),
        yukicoder: Some("y".into()),
    };
    let header = |url: &str| credentials(&session, &Url::parse(url).unwrap());
    assert_eq!(
        header("https://atcoder.jp/contests/abc001"),
        Some(("Cookie", "REVEL_SESSION=a".into()))
    );
    assert_eq!(
        header("https://yukicoder.me/api"),
        Some(("Authorization", "Bearer y".into()))
    );
    for url in [
        "http://atcoder.jp/",
        "https://atcoder.jp.example.com/",
        "https://example.com/?https://atcoder.jp",
        "https://yukicoder.me@example.com/",
    ] {
        assert_eq!(header(url), None, "{url}");
    }
    let url = Url::parse("https://atcoder.jp/").unwrap();
    assert_eq!(credentials(&Session::default(), &url), None);
}

#[test]
fn problems_of_servers_are_not_refusals() {
    let url = Url::parse("https://atcoder.jp/").unwrap();
    for (status, expected) in [
        (200, Some(true)),
        (302, Some(false)),
        (401, Some(false)),
        (404, Some(false)),
        (429, None),
        (500, None),
        (503, None),
    ] {
        assert_eq!(is_shown(status, &url).ok(), expected, "{status}");
    }
}

#[test]
fn validates_credentials() {
    assert!(validate_credential("abc%00_-.=").is_ok());
    for value in ["", "a b", "a\nb", "a;b", "あ"] {
        assert!(validate_credential(value).is_err(), "{value:?}");
    }
}

/// Serves one response for each connection, and returns the base URL.
fn serve(responses: Vec<&'static str>) -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for response in responses {
            let (mut stream, _) = listener.accept().unwrap();
            let mut line = String::new();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            while reader.read_line(&mut line).unwrap() > 2 {
                line.clear();
            }
            write!(stream, "HTTP/1.1 {response}").unwrap();
        }
    });
    format!("http://127.0.0.1:{port}/a/b")
}

const REDIRECT: &str = "302 Found\r\nLocation: c\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
const OK: &str = "200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n42";
const NOT_FOUND: &str = "404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

#[test]
fn follows_redirects() {
    let client = Client::with_limiter(Session::default(), Limiter::new(|_| Duration::ZERO));
    assert_eq!(client.get_text(&serve(vec![REDIRECT, OK])).unwrap(), "42");
    assert_eq!(client.get_json::<u32>(&serve(vec![OK])).unwrap(), 42);

    let error = client.get(&serve(vec![REDIRECT, NOT_FOUND])).unwrap_err();
    assert!(error.to_string().ends_with("/a/c returned 404"), "{error}");
    let error = client.get(&serve(vec![REDIRECT; 6])).unwrap_err();
    assert!(error.to_string().contains("too many redirects"), "{error}");
}

#[test]
fn starts_tls_for_https() {
    const HANDSHAKE: u8 = 22;
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let (sender, first_byte) = mpsc::channel();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        sender.send(byte[0]).unwrap();
    });
    let client = Client::with_limiter(Session::default(), Limiter::new(|_| Duration::ZERO));
    assert!(client.get(&format!("https://127.0.0.1:{port}/")).is_err());
    // The server sends this before it closes the connection, which is what ends the request.
    assert_eq!(first_byte.try_recv(), Ok(HANDSHAKE));
}

#[test]
fn spaces_every_request() {
    let interval = Duration::from_millis(50);
    let limiter = Limiter::new(|_| Duration::from_millis(50));
    let client = Client::with_limiter(Session::default(), limiter);
    let start = Instant::now();
    client.get(&serve(vec![REDIRECT, OK])).unwrap();
    let url = Url::parse(&serve(vec![OK])).unwrap();
    client.post(&url, "text/plain", b"").unwrap();
    assert!(start.elapsed() >= interval * 2);
}

#[test]
fn user_agent_has_version_and_repository() {
    let version = env!("CARGO_PKG_VERSION");
    let expected = format!("tj/{version} (+https://github.com/toyboot4e/tj)");
    assert_eq!(USER_AGENT, expected);
}
