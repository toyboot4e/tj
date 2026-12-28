use std::fs;

use proptest::prelude::*;

use super::*;

fn contest() -> Contest {
    Contest {
        id: "abc300".into(),
        title: "Contest 300 / Final".into(),
        url: atcoder::contest_url("abc300"),
    }
}

fn task(dir: Option<&str>) -> Task {
    Task {
        id: "abc300_a".into(),
        label: "Ex".into(),
        title: "../x".into(),
        url: "https://atcoder.jp/contests/abc300/tasks/abc300_a".into(),
        directory: dir.map(|path| Directory {
            path: path.into(),
            submit: None,
            testdir: None,
        }),
    }
}

#[test]
fn placeholders() {
    let task = task(None);
    let format = |format: &str| format_name(format, &contest(), Some((27, &task))).unwrap();
    assert_eq!(format("{ContestID} {CONTESTID}"), "abc300 ABC300");
    assert_eq!(format("{TailNumberOfContestID}"), "300");
    assert_eq!(format("{ContestTitle}"), "Contest 300 _ Final");
    assert_eq!(format("{TaskID} {TASKID}"), "abc300_a ABC300_A");
    assert_eq!(format("{TaskLabel} {tasklabel} {TASKLABEL}"), "Ex ex EX");
    assert_eq!(format("{TaskTitle}"), ".._x");
    assert_eq!(format("{index0} {index1}"), "27 28");
    assert_eq!(format("{alphabet} {ALPHABET}"), "ab AB");
    assert_eq!(format("plain {}"), "plain {}");
    assert!(format_name("{Unknown}", &contest(), Some((0, &task))).is_err());
    assert!(format_name("{TaskID}", &contest(), None).is_err());
}

#[test]
fn names_fit_file_system() {
    let mut contest = contest();
    contest.title = r"a/b\c:d?".into();
    let expected = if cfg!(windows) {
        "a_b_c_d_"
    } else {
        "a_b_c:d?"
    };
    let name = format_name("{ContestTitle}", &contest, None).unwrap();
    assert_eq!(name, expected);
}

/// Returns the letters of a task by its index.
fn letters(index: usize) -> String {
    format_name("{ALPHABET}", &contest(), Some((index, &task(None)))).unwrap()
}

#[test]
fn tasks_have_letters() {
    for (index, expected) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA")] {
        assert_eq!(letters(index), expected);
    }
}

proptest! {
    #[test]
    fn letters_are_ordered(a in 0_usize..100_000, b in 0_usize..100_000) {
        let key = |index| {
            let letters = letters(index);
            (letters.len(), letters)
        };
        prop_assert_eq!(a.cmp(&b), key(a).cmp(&key(b)));
    }
}

#[test]
fn finds_project_from_below() {
    let dir = tempfile::tempdir().unwrap();
    let nested = dir.path().join("a/tests");
    fs::create_dir_all(&nested).unwrap();
    assert!(Project::find(&nested).is_err());

    let project = Project {
        contest: contest(),
        tasks: vec![task(Some("ab")), task(Some("a"))],
    };
    project.save(dir.path()).unwrap();
    let (root, found) = Project::find(&nested).unwrap();
    assert_eq!(root, dir.path());
    assert_eq!(found, project);
    assert_eq!(found.task_at(&root, &nested), Some(&project.tasks[1]));
    assert_eq!(found.task_at(&root, &root), None);
}

#[test]
fn reads_projects_of_atcoder_cli() {
    let json = r#"{"contest": {"id": "a", "title": "A", "url": "u"}, "tasks": [
        {"id": "a_1", "label": "A", "title": "T", "url": "u",
         "directory": {"path": "a", "testdir": "tests", "submit": "main.cpp"}},
        {"id": "a_2", "label": "B", "title": "T", "url": "u"}]}"#;
    let project: Project = serde_json::from_str(json).unwrap();
    let directory = project.tasks[0].directory.as_ref().unwrap();
    assert_eq!(directory.submit.as_deref(), Some("main.cpp"));
    assert_eq!(project.tasks[1].directory, None);
}

#[test]
fn templates() {
    let dir = tempfile::tempdir().unwrap();
    let templates = dir.path().join("templates");
    assert_eq!(Template::list(&templates).unwrap(), Vec::<String>::new());
    let template = templates.join("cpp");
    fs::create_dir_all(template.join("lib")).unwrap();
    fs::create_dir_all(templates.join("not-a-template")).unwrap();
    fs::write(template.join("main.cpp"), "new").unwrap();
    fs::write(template.join("lib/a.hpp"), "new").unwrap();
    let command = if cfg!(windows) {
        "echo %TASK_ID% %TASK_INDEX% %CONTEST_ID%> log"
    } else {
        "echo $TASK_ID $TASK_INDEX $CONTEST_ID > log"
    };
    let spec = r#"{"contest": {"static": [["lib", "{ContestID}-lib"]]},
            "task": {"submit": "{TaskID}.cpp", "testdir": "t",
                     "program": ["main.cpp", ["main.cpp", "{TaskID}.cpp"]],
                     "static": [["main.cpp", "static.cpp"]],
                     "cmd": "COMMAND"}}"#;
    fs::write(
        template.join(TEMPLATE_FILE),
        spec.replace("COMMAND", command),
    )
    .unwrap();
    fs::create_dir(templates.join(".git")).unwrap();
    fs::write(templates.join("README.md"), "").unwrap();
    assert_eq!(Template::list(&templates).unwrap(), ["cpp"]);
    let candidates = Template::candidates(&templates).unwrap();
    assert_eq!(candidates, ["cpp", "not-a-template"]);
    assert!(Template::load(&templates, "none").is_err());

    let template = Template::load(&templates, "cpp").unwrap();
    assert_eq!(template.submit(), Some("{TaskID}.cpp"));
    assert_eq!(template.test_dir(), Some("t"));
    let root = dir.path().join("abc300");
    let task_dir = root.join("a");
    fs::create_dir_all(&task_dir).unwrap();
    fs::write(task_dir.join("main.cpp"), "old").unwrap();
    fs::write(task_dir.join("static.cpp"), "old").unwrap();
    template.install_contest(&contest(), &root).unwrap();
    template
        .install_task(&contest(), (0, &task(None)), &root, &task_dir)
        .unwrap();

    let read = |path: &str| fs::read_to_string(root.join(path)).unwrap();
    assert_eq!(read("abc300-lib/a.hpp"), "new");
    assert_eq!(read("a/main.cpp"), "old");
    assert_eq!(read("a/abc300_a.cpp"), "new");
    assert_eq!(read("a/static.cpp"), "new");
    assert_eq!(read("a/log").trim_end(), "abc300_a 0 abc300");
}

#[test]
fn checks_templates() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("x")).unwrap();
    fs::write(dir.path().join("x/a"), "").unwrap();
    let check = |json: &str| {
        fs::write(dir.path().join("x").join(TEMPLATE_FILE), json).unwrap();
        Template::load(dir.path(), "x").unwrap().check()
    };
    for json in [
        r#"{"task": {}}"#,
        r#"{"task": {"program": ["a", ["a", "{TaskID}"]], "static": ["a"], "submit": "{TaskID}"}}"#,
        r#"{"contest": {"static": [["a", "{ContestID}"]]}, "task": {"testdir": "{alphabet}"}}"#,
    ] {
        assert!(check(json).is_empty(), "{json}");
    }
    for json in [
        r#"{"task": {"submit": "{x}"}}"#,
        r#"{"task": {"testdir": "{x}"}}"#,
        r#"{"task": {"program": [["a", "{x}"]]}}"#,
        r#"{"contest": {"static": [["a", "{TaskID}"]]}, "task": {}}"#,
    ] {
        assert!(
            matches!(&*check(json), [Error::UnknownPlaceholder { .. }]),
            "{json}"
        );
    }
    for json in [
        r#"{"task": {"program": ["b"]}}"#,
        r#"{"task": {"static": ["b"]}}"#,
        r#"{"contest": {"static": ["b"]}, "task": {}}"#,
    ] {
        assert!(matches!(&*check(json), [Error::MissingFile(_)]), "{json}");
    }
    let json = r#"{"task": {"submit": "{x}", "program": ["b", ["c", "{y}"]]}}"#;
    assert_eq!(check(json).len(), 4);
}
