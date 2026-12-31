use std::{collections::HashMap, net::TcpStream, thread};

use serde_json::Value;

use super::*;
use crate::{http::Response, session::Session};

fn visit(port: &str, path: &str) -> String {
    let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

fn parameters(login: &GoogleLogin) -> HashMap<String, String> {
    login.url.query_pairs().into_owned().collect()
}

#[test]
fn exchanges_the_ticket_with_the_secret() {
    let (client, requests) = Client::recording(Session::default(), |_, _| Response {
        status: 200,
        location: None,
        body: br#"{"access_token": "a", "refresh_token": "r", "expires_in": 3600}"#.into(),
    });
    let login = GoogleLogin::start().unwrap();
    assert!(
        login
            .url()
            .starts_with("https://www.share-oj.net/auth/google?")
    );
    let parameters = parameters(&login);
    let verifier = login.verifier.clone();
    assert!(!login.url().contains(&verifier));
    assert_eq!((login.state.len(), verifier.len()), (43, 43));
    assert_ne!(login.state, verifier);

    let browser = thread::spawn(move || {
        let (port, state) = (&parameters["cli_port"], &parameters["cli_state"]);
        let forged = visit(port, "/callback?state=x&ticket=forged");
        assert!(forged.starts_with("HTTP/1.1 404"), "{forged}");
        let done = visit(port, &format!("/callback?state={state}&ticket=a.b%2B"));
        assert!(done.starts_with("HTTP/1.1 200"), "{done}");
        parameters["cli_challenge"].clone()
    });
    let tokens = login.finish(&client).unwrap().unwrap();
    assert_eq!((&*tokens.access, &*tokens.refresh), ("a", "r"));
    let challenge = browser.join().unwrap();
    assert_eq!(challenge, URL_SAFE_NO_PAD.encode(Sha256::digest(&verifier)));

    let request = requests.recv().unwrap();
    assert_eq!(
        request.uri(),
        "https://www.share-oj.net/api/auth/cli/exchange"
    );
    let body: Value = serde_json::from_slice(request.body()).unwrap();
    assert_eq!(body, json!({ "ticket": "a.b+", "verifier": verifier }));
    assert!(requests.try_recv().is_err());
}

#[test]
fn canceled_login_sends_no_request() {
    let (client, requests) = Client::recording(Session::default(), |_, _| unreachable!());
    let login = GoogleLogin::start().unwrap();
    let parameters = parameters(&login);
    let browser = thread::spawn(move || {
        let state = &parameters["cli_state"];
        let path = format!("/callback?state={state}&error=login_failed");
        visit(&parameters["cli_port"], &path)
    });
    assert!(matches!(login.finish(&client), Err(Error::GoogleLogin)));
    assert!(browser.join().unwrap().contains("failed"));
    assert!(requests.try_recv().is_err());
}

#[test]
fn ignores_other_requests() {
    let ticket = Some(Answer::Ticket("t".into()));
    assert_eq!(parse("/callback?state=s&ticket=t", "s"), ticket);
    for path in [
        "/callback?ticket=t",
        "/callback?state=x&ticket=t",
        "/callback?state=x&error=e",
        "/callback?state=s",
        "/favicon.ico?state=s&ticket=t",
    ] {
        assert_eq!(parse(path, "s"), None, "{path}");
    }
    assert!(read_path(&b"POST /callback HTTP/1.1\r\n\r\n"[..]).is_err());
    assert!(read_path(&b""[..]).is_err());
}
