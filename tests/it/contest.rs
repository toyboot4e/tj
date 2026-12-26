use std::path::PathBuf;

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
    assert_eq!(
        project.succeed(&["url", "1900", "A"]),
        "https://codeforces.com/contest/1900/problem/A\n"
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

#[test]
fn logs_out_of_each_service() {
    let project = Project::new(&[]);
    let path = project.path("home/.local/share/tj/session.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, r#"{"atcoder": "a", "yukicoder": "y"}"#).unwrap();
    let read = || std::fs::read_to_string(&path).unwrap();
    project.succeed(&["logout", "atcoder"]);
    assert!(read().contains(r#""atcoder": null"#) && read().contains(r#""yukicoder": "y""#));
    project.succeed(&["logout"]);
    assert!(read().contains(r#""yukicoder": null"#));
}

#[test]
fn config_dir_follows_absolute_xdg_paths() {
    let project = Project::new(&[]);
    let config_dir = |value: &str| {
        let output = project
            .command_in(&project.work(), &["config-dir"])
            .env("XDG_CONFIG_HOME", value)
            .output()
            .unwrap();
        PathBuf::from(String::from_utf8(output.stdout).unwrap().trim_end())
    };
    let xdg = project.path("xdg");
    assert_eq!(config_dir(xdg.to_str().unwrap()), xdg.join("tj"));
    assert!(config_dir("relative").ends_with("home/.config/tj"));
}
