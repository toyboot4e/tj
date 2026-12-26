use crate::project::Project;

const PROJECT: &str = r#"{"contest": {"id": "abc300", "title": "ABC 300", "url": "u"}, "tasks": [
    {"id": "abc300_a", "label": "A", "title": "Choice", "url": "ua", "directory": {"path": "a"}},
    {"id": "abc300_b", "label": "B", "title": "Map", "url": "ub"}]}"#;

#[test]
fn shows_current_contest() {
    let project = Project::new(&[("contest.acc.json", PROJECT), ("a/tests/x.in", "")]);
    assert_eq!(project.succeed(&["contest"]), "abc300\tABC 300\tu\n");
    assert_eq!(project.succeed(&["tasks"]).lines().count(), 2);
    let output = project
        .command_in(&project.work().join("a/tests"), &["task"])
        .output()
        .unwrap();
    assert_eq!(output.stdout, b"abc300_a\tA\tChoice\tua\n");
    project.fail(&["task"]);
}

#[test]
fn shows_urls_offline() {
    let project = Project::new(&[]);
    assert_eq!(
        project.succeed(&["url", "abc300", "abc300_a"]),
        "https://atcoder.jp/contests/abc300/tasks/abc300_a\n"
    );
    assert_eq!(
        project.succeed(&["url", "abc300"]),
        "https://atcoder.jp/contests/abc300\n"
    );
    project.fail(&["url", "../x"]);
}

#[test]
fn lists_templates() {
    let project = Project::new(&[]);
    assert_eq!(project.succeed(&["templates"]), "");
    let dir = project.succeed(&["config-dir"]);
    let template = std::path::Path::new(dir.trim()).join("templates/cpp");
    std::fs::create_dir_all(&template).unwrap();
    std::fs::write(template.join("template.json"), "{}").unwrap();
    assert_eq!(project.succeed(&["templates"]), "cpp\n");
}

#[test]
fn rejects_malformed_credentials() {
    let project = Project::new(&[]);
    let stderr = project.fail(&["login"]);
    assert!(stderr.contains("nothing is given"), "{stderr}");
    assert!(!project.path("home/.local").exists());
}
