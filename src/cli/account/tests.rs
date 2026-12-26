use super::*;

#[test]
fn any_working_credentials_are_enough() {
    for (working, expected) in [
        (&[][..], false),
        (&["atcoder.jp"], true),
        (&["yukicoder.me"], true),
        (&["atcoder.jp", "yukicoder.me"], true),
    ] {
        let session = Session {
            atcoder: Some("x".into()),
            yukicoder: Some("x".into()),
        };
        let client = Client::fake(session, move |url| {
            let is_working = working.iter().any(|host| url.contains(host));
            is_working.then(String::new)
        });
        assert_eq!(show_session(&client).unwrap(), expected, "{working:?}");
        for (service, host) in [
            (Service::AtCoder, "atcoder.jp"),
            (Service::Yukicoder, "yukicoder.me"),
        ] {
            let is_logged_in = service.is_logged_in(&client).unwrap();
            assert_eq!(is_logged_in, working.contains(&host), "{host}");
        }
    }
}
