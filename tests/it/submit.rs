use std::{env::consts::EXE_SUFFIX, fs, process::Output};

use crate::project::{Project, stderr, stub};

const PROJECT: &str = r#"{"contest": {"id": "abc300", "title": "ABC 300", "url": "u"}, "tasks": [
    {"id": "abc300_a", "label": "A", "title": "Choice",
     "url": "https://atcoder.jp/contests/abc300/tasks/abc300_a",
     "directory": {"path": "a", "submit": "main.cpp"}}]}"#;

fn project() -> Project {
    let project = Project::new(&[
        ("contest.acc.json", PROJECT),
        ("a/main.cpp", "int main() {}\n"),
        ("a/empty.cpp", ""),
    ]);
    fs::create_dir(project.path("bin")).unwrap();
    for name in ["pbcopy", "browser"] {
        fs::copy(stub(), project.path(&format!("bin/{name}{EXE_SUFFIX}"))).unwrap();
    }
    project
}

/// Submits from the task directory with a fake clipboard and a fake browser.
fn submit(project: &Project, args: &[&str]) -> Output {
    project
        .command_in(&project.work().join("a"), &[&["submit"], args].concat())
        .env("BROWSER", "browser")
        .output()
        .unwrap()
}

#[test]
fn hands_code_over_to_browser() {
    let project = project();
    let read = |name: &str| fs::read_to_string(project.path("home").join(name)).unwrap();

    let output = submit(&project, &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(read("clipboard"), "int main() {}\n");
    assert_eq!(
        read("opened"),
        "https://atcoder.jp/contests/abc300/submit?taskScreenName=abc300_a"
    );

    let url = "https://codeforces.com/problemset/problem/1900/A";
    assert!(submit(&project, &["main.cpp", "-u", url]).status.success());
    assert_eq!(
        read("opened"),
        "https://codeforces.com/contest/1900/submit?submittedProblemIndex=A"
    );

    let url = "https://judge.yosupo.jp/problem/aplusb";
    assert!(submit(&project, &["main.cpp", "-u", url]).status.success());
    assert_eq!(read("opened"), url);
}

#[test]
fn refuses_without_code_or_credentials() {
    let project = project();
    let url = "https://yukicoder.me/problems/no/9000";
    for (args, message) in [
        (&["empty.cpp"][..], "is empty"),
        (&["none.cpp"], "failed to read"),
        (&["main.cpp", "-u", url, "-y"], "login yukicoder"),
    ] {
        let output = submit(&project, args);
        assert!(!output.status.success());
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
    }
    assert!(!project.path("home/opened").exists());
}
