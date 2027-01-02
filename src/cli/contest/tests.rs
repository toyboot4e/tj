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

/// Sets up two tasks of AtCoder with a template that runs `command` for each.
#[cfg(unix)]
fn add_with_command(root: &Path, client: &Client, command: &str) -> Result<(), Error> {
    let template = root.join("templates/t");
    files::write(
        &template.join("template.json"),
        serde_json::json!({"task": {"program": [], "submit": "x", "cmd": command}}).to_string(),
    )
    .unwrap();
    let template = Template::load(&root.join("templates"), "t").unwrap();
    let task = |label: &str| {
        serde_json::json!({"id": format!("x_{label}"), "label": label, "title": label,
            "url": format!("https://atcoder.jp/contests/x/tasks/x_{label}")})
    };
    let mut project: Project = serde_json::from_value(serde_json::json!({
        "contest": {"id": "x", "title": "X", "url": "https://atcoder.jp/contests/x"},
        "tasks": [task("a"), task("b")],
    }))
    .unwrap();
    let options = TaskOptions {
        choice: Some(Choice::All),
        force: false,
        task_dirname_format: Some("{tasklabel}".into()),
        no_tests: false,
        template: None,
        no_template: false,
    };
    options.add(
        client,
        &Settings::default(),
        Some(&template),
        root,
        &mut project,
    )
}

/// A client whose samples hold the label of the task, and that creates a file in `root` when it
/// gets those of the last task.
#[cfg(unix)]
fn samples_client(root: &Path) -> Client {
    let fetched = root.join("fetched");
    Client::fake(Session::default(), move |url| {
        let label = url.rsplit('_').next()?;
        if label == "b" {
            files::write(&fetched, "").unwrap();
        }
        Some(format!(
            r#"<div id="task-statement"><div class="part"><h3>Sample Input 1</h3><pre>{label}
</pre></div><div class="part"><h3>Sample Output 1</h3><pre>{label}
</pre></div></div>"#
        ))
    })
}

#[cfg(unix)]
#[test]
fn downloads_samples_while_commands_run() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    // The command of the first task waits for the samples of the second one.
    let command = "test -e tests/sample-1.in || exit 1
        for _ in $(seq 100); do test -e ../fetched && exit; sleep 0.1; done; exit 1";
    add_with_command(root, &samples_client(root), command).unwrap();
    for label in ["a", "b"] {
        let input = files::read_to_string(&root.join(label).join("tests/sample-1.in")).unwrap();
        assert_eq!(input.trim(), label);
    }
}

#[cfg(unix)]
#[test]
fn failed_command_leaves_later_tasks_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    add_with_command(root, &samples_client(root), "exit 1").unwrap_err();
    assert!(root.join("a").is_dir());
    assert!(!root.join("b").exists());
}
