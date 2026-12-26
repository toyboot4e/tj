use super::*;
use crate::session::Session;

#[test]
fn chooses_tasks() {
    let task = |id: &str, is_added: bool| Task {
        id: id.into(),
        label: id.into(),
        title: id.into(),
        url: id.into(),
        directory: is_added.then(|| Directory {
            path: id.into(),
            submit: None,
            testdir: None,
        }),
    };
    let tasks = [task("a", true), task("b", false), task("c", false)];
    let choose = |choice, force| choose(&tasks, choice, force).unwrap();
    assert_eq!(choose(Choice::All, false), [1, 2]);
    assert_eq!(choose(Choice::All, true), [0, 1, 2]);
    assert_eq!(choose(Choice::Rest, true), [1, 2]);
    assert_eq!(choose(Choice::Next, false), [1]);
    assert_eq!(choose(Choice::None, true), [0; 0]);
}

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

#[test]
fn finds_tasks_by_id_or_label() {
    let tasks = || {
        ContestId::parse("1900")
            .unwrap()
            .fetch(&client())
            .unwrap()
            .1
    };
    for id in ["B", "1900B"] {
        let (index, task) = find_task(tasks(), "1900", id).unwrap();
        assert_eq!((index, &*task.title), (1, "Two"));
    }
    assert!(find_task(tasks(), "1900", "C").is_err());

    let show = |task: &str| {
        let show = ShowTask {
            contest: Some("1900".into()),
            task: Some(task.into()),
        };
        show.run(&client())
    };
    show("A").unwrap();
    assert!(matches!(show("C"), Err(Error::TaskNotFound { .. })));
}
