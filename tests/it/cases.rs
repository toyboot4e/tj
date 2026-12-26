use std::{
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::TcpStream,
    process::Stdio,
};

use crate::project::Project;

const DOUBLE: &str = "read -r x\necho $((x * 2))\n";

fn project() -> Project {
    Project::new(&[
        ("test/a.in", "1\n"),
        ("test/a.out", "2\n"),
        ("test/b.in", "2\n"),
        ("test/b.out", "4\n"),
        ("double.sh", DOUBLE),
        ("square.sh", "read -r x\necho $((x * x))\n"),
    ])
}

#[test]
fn tests_solutions() {
    let project = project();
    project.succeed(&["test", "-c", "sh double.sh"]);
    let stderr = project.fail(&["t", "-c", "sh square.sh", "-j", "2"]);
    assert!(stderr.contains("1/2 accepted"), "{stderr}");
    project.succeed(&["test", "-c", "sh square.sh", "b"]);
    let stderr = project.fail(&["test", "-c", "sh square.sh", "c"]);
    assert!(stderr.contains("test case c not found"), "{stderr}");
    let stderr = project.fail(&["test", "-c", "sh square.sh", "--diff", "a"]);
    assert!(stderr.contains("-2\n+1"), "{stderr}");
}

#[test]
fn falls_back_to_tests_directory() {
    let project = Project::new(&[("tests/a.in", "1\n"), ("tests/a.out", "1\n")]);
    project.succeed(&["test", "-c", "cat"]);
    project.write("test/a.in", "1\n");
    project.write("test/a.out", "2\n");
    project.fail(&["test", "-c", "cat"]);
}

#[test]
fn compares_loosely() {
    let project = project();
    project.write("spaces.sh", "read -r x\necho \" $((x * 2)) \"\n");
    let args = ["test", "-c", "sh spaces.sh"];
    project.fail(&args);
    project.succeed(&[&args[..], &["-S"]].concat());
    project.succeed(&[&args[..], &["-N"]].concat());
    project.succeed(&[&args[..], &["-e", "0.1"]].concat());
    project.succeed(&[&args[..], &["--judge-command", "true"]].concat());
    project.write("test/checker", "");
    project.fail(&[&args[..], &["--judge-command", "false"]].concat());
}

#[test]
fn generates_cases() {
    let project = project();
    let generator = ["generate-input", "echo {seed}", "-j", "2"];
    let reference = ["-c", "sh double.sh"];
    project.succeed(&[&generator[..], &["-n", "3"]].concat());
    for name in ["000", "001", "002"] {
        project.read(&format!("test/random-{name}.in"));
        assert!(
            !project
                .work()
                .join(format!("test/random-{name}.out"))
                .exists()
        );
    }
    project.succeed(&[&["generate-output"][..], &reference].concat());
    for name in ["000", "001", "002"] {
        let number = |ext: &str| -> u32 {
            let text = project.read(&format!("test/random-{name}.{ext}"));
            text.trim().parse().unwrap()
        };
        assert_eq!(number("out"), number("in") * 2);
    }
    project.succeed(&["test", "-c", "sh double.sh"]);

    // 0 * 2 == 0 * 0 and 2 * 2 == 2 + 2, but not for 1.
    let hack = [&generator[..], &reference, &["--hack", "sh square.sh"]].concat();
    project.succeed(&hack);
    let input: u32 = project.read("test/hack-000.in").trim().parse().unwrap();
    assert!(![0, 2].contains(&input));
    let correct = ["--hack", "sh double.sh", "--attempts", "5"];
    let stderr = project.fail(&[&generator[..], &reference, &correct].concat());
    assert!(stderr.contains("0 of 1 cases in 5 attempts"), "{stderr}");
}

#[test]
fn interactive_judge() {
    let project = project();
    project.write("judge.sh", "echo 21\nread -r x\n[ \"$x\" = 42 ]\n");
    project.succeed(&["test-reactive", "sh judge.sh", "-c", "sh double.sh"]);
    project.fail(&["t/i", "sh judge.sh", "-c", "sh square.sh"]);
}

/// Runs `listen` and sends problems like Competitive Companion does.
fn listen(project: &Project, problems: &[(&str, &str)]) {
    let mut listener = project
        .command_in(&project.work(), &["listen", "--port", "0"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = BufReader::new(listener.stderr.take().unwrap());
    let mut line = String::new();
    stderr.read_line(&mut line).unwrap();
    let port: u16 = line.trim().rsplit(' ').next().unwrap().parse().unwrap();
    let size = problems.len();
    for (name, url) in problems {
        let body = format!(
            r#"{{"name": "{name}", "url": "{url}", "batch": {{"size": {size}}},
                "tests": [{{"input": "1\n", "output": "2\n"}}]}}"#
        );
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(
            stream,
            "POST / HTTP/1.1\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    }
    assert!(listener.wait().unwrap().success());
}

#[test]
fn receives_problems_from_browser() {
    let project = Project::new(&[]);
    let url = "https://codeforces.com/contest/1900/problem/A";
    listen(
        &project,
        &[("A. One", url), ("B. Two", "https://example.com")],
    );
    assert_eq!(project.read("A-One/test/sample-1.in"), "1\n");
    assert_eq!(project.read("B-Two/test/sample-1.out"), "2\n");
}

#[test]
fn receives_samples_of_current_contest() {
    let contest = r#"{"contest": {"id": "1900", "title": "Round", "url": "u"}, "tasks": [
        {"id": "1900A", "label": "A", "title": "One",
         "url": "https://codeforces.com/contest/1900/problem/A",
         "directory": {"path": "a", "testdir": "tests"}}]}"#;
    let project = Project::new(&[("contest.acc.json", contest)]);
    listen(
        &project,
        &[
            ("A. One", "https://codeforces.com/problemset/problem/1900/A"),
            ("B. Two", "https://codeforces.com/contest/1900/problem/B"),
        ],
    );
    assert_eq!(project.read("a/tests/sample-1.in"), "1\n");
    assert_eq!(project.read("B-Two/test/sample-1.in"), "1\n");
}

#[test]
fn codeforces_needs_browser() {
    let url = "https://codeforces.com/contest/1900/problem/A";
    let stderr = Project::new(&[]).fail(&["download", url]);
    assert!(stderr.contains("use `tj listen`"), "{stderr}");
    let stderr = Project::new(&[]).fail(&["new", "https://codeforces.com/gym/100001"]);
    assert!(stderr.contains("use `tj listen`"), "{stderr}");
}

#[test]
fn atcoder_has_no_system_cases() {
    let url = "https://atcoder.jp/contests/abc300/tasks/abc300_a";
    let stderr = Project::new(&[]).fail(&["download", "--system", url]);
    assert!(stderr.contains("no longer publishes"), "{stderr}");
}
