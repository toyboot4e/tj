//! Tests that need a person at the terminal, at any time. Run them with `just test-manual`.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::{
    person::{ask, command, confirm, isolated_command, succeed, verdict, wait_for},
    project::Project,
};

/// Makes the code differ each time, as Codeforces refuses code that was submitted before.
fn unique(code: &str) -> String {
    let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    format!("# {}\n{code}\n", time.as_secs())
}

/// Logs in and out without touching the saved credentials.
fn logs_in(service: &str, options: &[&str]) {
    let project = Project::new(&[]);
    let run = |args: &[&str]| isolated_command(&project, &project.work(), args);
    succeed(run(&[&["login", service], options].concat()));
    let session = succeed(run(&["session"]));
    assert!(session.contains(&format!("{service}: logged in")));
    succeed(run(&["logout", service]));
    let output = run(&["session"]).output().unwrap();
    assert!(!output.status.success(), "still logged in");
}

#[test]
#[ignore = "asks for a cookie of AtCoder"]
fn atcoder_logs_in() {
    logs_in("atcoder", &[]);
}

#[test]
#[ignore = "asks for an API key of yukicoder"]
fn yukicoder_logs_in() {
    logs_in("yukicoder", &[]);
}

#[test]
#[ignore = "asks for a password of ShareOJ"]
fn shareoj_logs_in() {
    logs_in("shareoj", &[]);
}

#[test]
#[ignore = "logs in to ShareOJ with Google in the browser"]
fn shareoj_logs_in_with_google() {
    logs_in("shareoj", &["--google"]);
}

#[test]
#[ignore = "asks to choose tasks"]
fn chooses_tasks() {
    let project = Project::new(&[]);
    eprintln!("choose only A and C");
    succeed(isolated_command(
        &project,
        &project.work(),
        &["new", "abc300", "--no-tests"],
    ));
    for (task, is_chosen) in [("a", true), ("b", false), ("c", true), ("d", false)] {
        let dir = project.work().join("abc300").join(task);
        assert_eq!(dir.is_dir(), is_chosen, "{task}");
    }
}

#[test]
#[ignore = "needs Competitive Companion"]
fn listens_to_problem() {
    let project = Project::new(&[]);
    eprintln!("click the extension on https://codeforces.com/contest/4/problem/A");
    succeed(isolated_command(&project, &project.work(), &["listen"]));
    assert_eq!(project.read("A-Watermelon/test/sample-1.in").trim(), "8");
    assert_eq!(project.read("A-Watermelon/test/sample-1.out").trim(), "YES");
}

#[test]
#[ignore = "needs Competitive Companion"]
fn listens_to_contest() {
    let project = Project::new(&[]);
    project.succeed(&["new", "1900", "--choice", "all"]);
    eprintln!("click the extension on https://codeforces.com/contest/1900");
    let root = project.work().join("1900");
    succeed(isolated_command(&project, &root, &["listen"]));
    for task in ["a", "b", "c", "d", "e", "f"] {
        project.read(&format!("1900/{task}/tests/sample-1.in"));
        project.read(&format!("1900/{task}/tests/sample-1.out"));
    }
}

#[test]
#[ignore = "submits to AtCoder"]
fn atcoder_submits() {
    let project = Project::new(&[("main.py", &unique("print(int(input()) ** 3)"))]);
    let run = |args: &[&str]| command(&project, &project.work(), args);
    let url = "https://atcoder.jp/contests/abc140/tasks/abc140_a";
    succeed(run(&["submit", "main.py", "-u", url]));
    wait_for("paste the code and submit it as Python");
    let verdict = verdict(run(&["watch", "-c", "abc140"]));
    assert!(verdict.contains("): AC"), "{verdict}");
    confirm("Does it match the page, with the time and the memory?");
}

#[test]
#[ignore = "submits to Codeforces"]
fn codeforces_submits() {
    let code = unique("w = int(input())\nprint('YES' if w % 2 == 0 and w > 2 else 'NO')");
    let project = Project::new(&[("main.py", &code)]);
    let handle = ask("Your handle on Codeforces");
    let settings = format!("codeforces_handle = {handle:?}\n");
    project.write("../home/.config/tj/config.toml", &settings);
    eprintln!("paste the code and submit it as Python 3");
    let url = "https://codeforces.com/contest/4/problem/A";
    let verdict = verdict(command(
        &project,
        &project.work(),
        &["submit", "main.py", "-u", url],
    ));
    assert!(verdict.contains("): accepted"), "{verdict}");
    confirm("Does it match the page, with the time and the memory?");
}

#[test]
#[ignore = "submits to yukicoder"]
fn yukicoder_submits() {
    let project = Project::new(&[("main.py", &unique("print('Hello World!')"))]);
    let url = "https://yukicoder.me/problems/no/9000";
    let args = ["submit", "main.py", "-u", url, "-l", "python3"];
    succeed(command(&project, &project.work(), &args));
    confirm("Is the submission on yukicoder accepted?");
}

#[test]
#[ignore = "submits to ShareOJ"]
fn shareoj_submits() {
    let project = Project::new(&[("main.py", &unique("print('Cat Is Cute')"))]);
    let url = "https://www.share-oj.net/problems/433c733e-fde7-423c-993e-f2db4f0a93a7";
    let args = ["submit", "main.py", "-u", url, "-l", "python314"];
    let verdict = verdict(command(&project, &project.work(), &args));
    assert!(verdict.contains("AC"), "{verdict}");
    confirm("Does it match the page, with the time and the memory?");
}

#[test]
#[ignore = "needs an API key of yukicoder"]
fn yukicoder_downloads_system_cases() {
    let project = Project::new(&[]);
    let run = |args: &[&str]| command(&project, &project.work(), args);
    let url = "https://yukicoder.me/problems/no/9000";
    succeed(run(&["download", "--system", url]));
    succeed(run(&["test", "-c", "stub print 'Hello World!'"]));
}
