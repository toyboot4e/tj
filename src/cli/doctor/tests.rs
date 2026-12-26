use super::*;
use crate::session::Session;

fn has_problem(session: Session, working: &'static [&str]) -> bool {
    let client = Client::fake(session, move |url| {
        let is_working = working.iter().any(|host| url.contains(host));
        is_working.then(String::new)
    });
    let mut report = Report::default();
    check_accounts(&mut report, &client);
    report.has_problem
}

#[test]
fn only_rejected_credentials_are_problems() {
    let session = |atcoder: bool, yukicoder: bool| Session {
        atcoder: atcoder.then(|| "x".to_owned()),
        yukicoder: yukicoder.then(|| "x".to_owned()),
    };
    assert!(!has_problem(session(false, false), &[]));
    assert!(!has_problem(session(true, false), &["atcoder.jp"]));
    assert!(!has_problem(session(false, true), &["yukicoder.me"]));
    assert!(has_problem(session(true, true), &["atcoder.jp"]));
    assert!(has_problem(session(true, true), &["yukicoder.me"]));
}
