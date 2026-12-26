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
fn validates_credentials() {
    assert!(validate_credential("abc%00_-.=").is_ok());
    for value in ["", "a b", "a\nb", "a;b", "あ"] {
        assert!(validate_credential(value).is_err(), "{value:?}");
    }
}
