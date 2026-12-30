use std::{
    io::{BufRead as _, BufReader, Write as _},
    net::TcpListener,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use super::*;
use crate::session::ShareOjTokens;

/// Creates a client that redirects each request to `/moved` of `example.com`.
fn redirected(session: Session) -> (Client, mpsc::Receiver<Request<Vec<u8>>>) {
    Client::recording(session, |_, url| Response {
        status: if url.ends_with("/moved") { 200 } else { 302 },
        location: Some("https://example.com/moved".into()),
        body: vec![],
    })
}

/// Returns the headers of a request that have credentials.
fn credentials_of(request: &Request<Vec<u8>>) -> Vec<String> {
    let find = |name: &str| {
        let value = request.headers().get(name)?.to_str().unwrap();
        Some(format!("{name}: {value}"))
    };
    ["cookie", "authorization"]
        .into_iter()
        .filter_map(find)
        .collect()
}

#[test]
fn credentials_stay_on_their_host() {
    let session = Session {
        atcoder: Some("a".into()),
        yukicoder: Some("y".into()),
        shareoj: Some(ShareOjTokens {
            access: "s".into(),
            refresh: "r".into(),
            expires_at: u64::MAX,
        }),
    };
    let (client, requests) = redirected(session);
    for (url, expected) in [
        (
            "https://atcoder.jp/contests/abc001",
            &["cookie: REVEL_SESSION=a"][..],
        ),
        ("https://yukicoder.me/api", &["authorization: Bearer y"]),
        (
            "https://api.share-oj.net/my/submissions",
            &["authorization: Bearer s"],
        ),
        (
            "https://api.share-oj.net/auth/me",
            &["authorization: Bearer s"],
        ),
        ("https://api.share-oj.net/auth/refresh", &[]),
        ("https://api.share-oj.net/problems", &[]),
        ("https://www.share-oj.net/my/submissions", &[]),
        ("http://atcoder.jp/", &[]),
        ("https://atcoder.jp.example.com/", &[]),
        ("https://example.com/?https://atcoder.jp", &[]),
        ("https://yukicoder.me@example.com/", &[]),
    ] {
        client.get(url).unwrap();
        assert_eq!(credentials_of(&requests.recv().unwrap()), expected, "{url}");
        let redirect = requests.recv().unwrap();
        assert_eq!(redirect.uri(), "https://example.com/moved");
        assert_eq!(credentials_of(&redirect), Vec::<String>::new(), "{url}");
    }

    let (client, requests) = redirected(Session::default());
    client.get("https://atcoder.jp/").unwrap();
    let request = requests.recv().unwrap();
    assert_eq!(credentials_of(&request), Vec::<String>::new());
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
        let client = Client::fake_with(Session::default(), move |_, _| Response {
            status,
            location: None,
            body: vec![],
        });
        assert_eq!(client.shows(&url).ok(), expected, "{status}");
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
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let headers: Vec<_> = BufReader::new(stream.try_clone().unwrap())
            .lines()
            .map(Result::unwrap)
            .take_while(|line| !line.is_empty())
            .collect();
        write!(stream, "HTTP/1.1 {OK}").unwrap();
        headers
    });
    let client = Client::new(Session::default());
    client.get(&format!("http://127.0.0.1:{port}/")).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let expected = format!("user-agent: tj/{version} (+https://github.com/toyboot4e/tj)");
    let headers = server.join().unwrap();
    assert!(headers.contains(&expected), "{headers:?}");
}
