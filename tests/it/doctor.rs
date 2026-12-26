use crate::project::Project;

const CONTEST: &str = r#"{
    "contest": {"id": "abc300", "title": "", "url": "https://atcoder.jp/contests/abc300"},
    "tasks": [
        {"id": "abc300_a", "label": "A", "title": "",
         "url": "https://atcoder.jp/contests/abc300/tasks/abc300_a",
         "directory": {"path": "a", "testdir": "tests", "submit": "main.cpp"}},
        {"id": "abc300_b", "label": "B", "title": "",
         "url": "https://atcoder.jp/contests/abc300/tasks/abc300_b"}
    ]
}"#;

/// Returns the lines about problems.
#[track_caller]
fn problems(project: &Project) -> Vec<String> {
    let output = project.run(&["doctor"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let problems: Vec<_> = text
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("❌"))
        .map(|line| line.trim_start().to_owned())
        .collect();
    assert_eq!(output.status.success(), problems.is_empty(), "{text}");
    problems
}

#[test]
fn new_users_have_no_problem() {
    let text = Project::new(&[]).succeed(&["doctor"]);
    for part in [
        "`tj login`",
        "config.toml doesn't exist",
        "no templates",
        "not in a contest",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn checks_contest_directory() {
    let project = Project::new(&[("contest.acc.json", CONTEST)]);
    let found = problems(&project);
    assert!(
        matches!(&*found, [line] if line.starts_with("abc300_a: ")),
        "{found:?}"
    );

    project.write("a/main.cpp", "");
    let text = project.succeed(&["doctor"]);
    assert!(text.contains("with 1 of 2 tasks added"), "{text}");
    assert!(text.contains("tests is missing"), "{text}");
    assert!(!text.contains("main.cpp is missing"), "{text}");

    project.write(
        "contest.acc.json",
        &CONTEST.replace("atcoder.jp", "example.com"),
    );
    assert_eq!(problems(&project).len(), 2);
    project.write("contest.acc.json", "{");
    assert!(problems(&project)[0].contains("failed to parse"));
}

#[test]
fn checks_settings_and_templates() {
    let project = Project::new(&[]);
    let config = "../home/.config/tj/config.toml";
    let template = "../home/.config/tj/templates/cpp/template.json";
    project.write(template, r#"{"task": {"program": ["main.cpp"]}}"#);
    assert!(problems(&project)[0].contains("main.cpp is missing"));
    project.write("../home/.config/tj/templates/cpp/main.cpp", "");
    let misplaced = "../home/.config/tj/templates/rust/templates.json";
    project.write(misplaced, "{}");
    let found = problems(&project);
    assert!(
        matches!(&*found, [line] if line.starts_with("rust: template rust not found")),
        "{found:?}"
    );
    std::fs::remove_dir_all(project.path("home/.config/tj/templates/rust")).unwrap();
    let text = project.succeed(&["doctor"]);
    let shows_dir = |line: &str| line.contains('✅') && line.ends_with("tj/templates");
    assert!(text.lines().any(shows_dir), "{text}");
    assert!(!text.contains("no templates"), "{text}");

    project.write(config, "template = 'cpp'");
    let text = project.succeed(&["doctor"]);
    assert!(text.contains("✅ cpp (default)"), "{text}");
    project.write(config, "template = 'rust'");
    assert!(problems(&project)[0].contains("template rust not found"));
    project.write(config, "contest_dirname_format = '{TaskID}'");
    assert!(problems(&project)[0].starts_with("contest_dirname_format: unknown placeholder"));
    project.write(config, "unknown = 1");
    assert!(problems(&project)[0].contains("failed to parse"));
}

#[test]
fn checks_other_files() {
    let project = Project::new(&[(".verify-helper/config.toml", "[")]);
    assert_eq!(problems(&project).len(), 1);
    project.write(".verify-helper/config.toml", "");
    project.write("../home/.local/share/tj/session.json", "{");
    let found = problems(&project);
    assert!(
        matches!(&*found, [line] if line.contains("session.json")),
        "{found:?}"
    );
}
