use super::*;
use crate::session::Session;

/// A client that knows a contest of Codeforces, whose samples are never downloaded.
fn client() -> Client {
    Client::fake(Session::default(), |url| {
        let page = r#"{"status": "OK", "result": {"contest": {"id": 1900, "name": "Round"},
            "problems": [{"index": "A", "name": "One"}, {"index": "B", "name": "Two"}],
            "rows": []}}"#;
        url.contains("contest.standings").then(|| page.to_owned())
    })
}

#[test]
fn creates_contest_directory_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("contest");
    // These options take precedence over the settings of whoever runs the tests.
    let create = |force| {
        let new = New {
            contest: "1900".into(),
            contest_dirname_format: Some(root.to_str().unwrap().into()),
            options: TaskOptions {
                choice: Some(Choice::All),
                force,
                task_dirname_format: Some("{tasklabel}".into()),
                no_tests: true,
                template: None,
                no_template: true,
            },
        };
        new.run(&client())
    };
    create(false).unwrap();
    assert!(root.join("a").is_dir() && root.join("b").is_dir());
    assert!(matches!(create(false), Err(Error::Exists(path)) if path == root));
    create(true).unwrap();
}
