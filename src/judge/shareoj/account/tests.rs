use super::*;
use crate::{http::Response, session::Session};

fn client(status: u16, body: &'static str) -> Client {
    Client::fake_with(Session::default(), move |_, _| Response {
        status,
        location: None,
        body: body.into(),
    })
}

fn old() -> ShareOjTokens {
    ShareOjTokens {
        access: "old".into(),
        refresh: "keep".into(),
        expires_at: 0,
    }
}

#[test]
fn sends_password_once_and_returns_tokens() {
    let (client, requests) = Client::recording(Session::default(), |_, _| Response {
        status: 200,
        location: None,
        body:
            br#"{"access_token": "a", "id_token": "i", "refresh_token": "r", "expires_in": 3600}"#
                .into(),
    });
    let tokens = log_in(&client, "me@example.com", " \"p ").unwrap().unwrap();
    assert_eq!((&*tokens.access, &*tokens.refresh), ("a", "r"));
    assert!(!tokens.is_expiring());

    let request = requests.recv().unwrap();
    assert_eq!(request.uri(), "https://api.share-oj.net/auth/login");
    let body: Value = serde_json::from_slice(request.body()).unwrap();
    assert_eq!(
        body,
        json!({ "username": "me@example.com", "password": " \"p " })
    );
    assert!(requests.try_recv().is_err());
}

#[test]
fn refreshing_keeps_the_token_for_it() {
    assert!(old().is_expiring());
    let page = r#"{"access_token": "new", "expires_in": 3600}"#;
    let tokens = refresh(&client(200, page), &old()).unwrap().unwrap();
    assert_eq!((&*tokens.access, &*tokens.refresh), ("new", "keep"));

    let page = r#"{"access_token": "new", "refresh_token": "other", "expires_in": 1800}"#;
    let tokens = refresh(&client(200, page), &old()).unwrap().unwrap();
    assert_eq!(tokens.refresh, "other");
    // This may be too short to wait for a verdict.
    assert!(tokens.is_expiring());
}

#[test]
fn only_wrong_credentials_are_no_login() {
    let refused = r#"{"error": "invalid_credentials"}"#;
    assert!(refresh(&client(401, refused), &old()).unwrap().is_none());

    let result = refresh(&client(429, r#"{"error": "too_many_requests"}"#), &old());
    let error = result.err().unwrap().to_string();
    assert_eq!(error, "ShareOJ returned 429: too_many_requests");

    let result = refresh(&client(502, "<html>"), &old());
    assert!(matches!(
        result,
        Err(Error::Http(http::Error::Status { status: 502, .. }))
    ));

    let challenge = r#"{"challenge_name": "NEW_PASSWORD_REQUIRED", "session": "s"}"#;
    let result = log_in(&client(200, challenge), "me", "p");
    assert!(matches!(result, Err(Error::IncompleteLogin)));

    let broken = r#"{"access_token": "a\nb", "refresh_token": "r", "expires_in": 3600}"#;
    let result = log_in(&client(200, broken), "me", "p");
    assert!(matches!(
        result,
        Err(Error::Http(http::Error::InvalidCredential))
    ));
}
