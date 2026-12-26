//! Tests that access the judges. Run them with `just test-live`.

use std::env::consts::EXE_SUFFIX;

use crate::project::Project;

#[test]
#[ignore = "accesses judges"]
fn downloads_samples() {
    for (url, input, output) in [
        (
            "https://atcoder.jp/contests/abc300/tasks/abc300_a",
            "3 125 175\n200 300 400\n",
            "2\n",
        ),
        (
            "https://onlinejudge.u-aizu.ac.jp/problems/ITP1_1_B",
            "2\n",
            "8\n",
        ),
        (
            "https://yukicoder.me/problems/no/9000",
            "yukicoder\n",
            "Hello World!\n",
        ),
    ] {
        let project = Project::new(&[]);
        project.succeed(&["download", url]);
        assert_eq!(project.read("test/sample-1.in"), input, "{url}");
        assert_eq!(project.read("test/sample-1.out"), output, "{url}");
    }
}

#[test]
#[ignore = "accesses judges"]
fn downloads_system_cases() {
    let project = Project::new(&[]);
    let url = "http://judge.u-aizu.ac.jp/onlinejudge/description.jsp?id=ITP1_1_B";
    project.succeed(&["download", "--system", url]);
    project.succeed(&["test", "-c", "stub cube"]);
}

#[test]
#[ignore = "accesses judges"]
fn generates_library_checker_cases() {
    let project = Project::new(&[]);
    let url = "https://judge.yosupo.jp/problem/aplusb";
    project.succeed(&["download", "--system", url]);
    assert!(
        project
            .path(&format!("work/test/checker{EXE_SUFFIX}"))
            .exists()
    );
    project.succeed(&["test", "-c", "stub add"]);
}

#[test]
#[ignore = "accesses judges"]
fn creates_contests() {
    let project = Project::new(&[]);
    project.succeed(&["new", "abc300", "--choice", "next"]);
    project.read("abc300/contest.acc.json");
    project.read("abc300/a/tests/sample-1.in");
    let root = project.work().join("abc300");
    let add = project
        .command_in(&root, &["add", "--choice", "next"])
        .status()
        .unwrap();
    assert!(add.success());
    project.read("abc300/b/tests/sample-1.in");
}

#[test]
#[ignore = "accesses judges"]
fn codeforces() {
    let project = Project::new(&[]);
    project.succeed(&["new", "1900", "--choice", "all"]);
    assert!(project.work().join("1900/f").is_dir());
    let tasks = project.succeed(&["tasks", "1900"]);
    let expected = "1900A\tA\tCover in Water\thttps://codeforces.com/contest/1900/problem/A\n";
    assert!(tasks.starts_with(expected), "{tasks}");

    let output = project.run(&["watch", "tourist"]);
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains(" ms, ") || stdout.contains("error"),
        "{stdout}"
    );
    let stderr = project.fail(&["watch", "no such user"]);
    assert!(stderr.contains("handle"), "{stderr}");
}
