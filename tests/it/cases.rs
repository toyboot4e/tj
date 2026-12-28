use std::{
    env::consts::EXE_SUFFIX,
    io::{BufRead as _, BufReader, Read as _, Write as _},
    net::TcpStream,
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::project::{Project, stderr};

fn project() -> Project {
    Project::new(&[
        ("test/a.in", "1\n"),
        ("test/a.out", "2\n"),
        ("test/b.in", "2\n"),
        ("test/b.out", "4\n"),
    ])
}

#[test]
fn tests_solutions() {
    let project = project();
    project.succeed(&["test", "-c", "stub multiply 2"]);
    let stderr = project.fail(&["t", "-c", "stub square", "-j", "2"]);
    assert!(stderr.contains("━━ WA  AC × 1, WA × 1 · max "), "{stderr}");
    assert!(stderr.contains(" MB · stub square"), "{stderr}");
    project.succeed(&["test", "-c", "stub square", "b"]);
    project.succeed(&["test", "-c", "stub square", "b.in"]);
    let stderr = project.fail(&["test", "-c", "stub square", "c"]);
    assert!(stderr.contains("test case c not found"), "{stderr}");
    let stderr = project.fail(&["test", "-c", "stub square", "--diff", "a"]);
    assert!(stderr.contains("- 2\n+ 1"), "{stderr}");
}

/// Returns what a diff highlights in the first deleted and the first inserted line.
fn highlights(expected: &str, output: &str) -> [String; 2] {
    let project = Project::new(&[("test/a.in", output), ("test/a.out", expected)]);
    let output = project
        .command_in(&project.work(), &["test", "-c", "stub cat", "--diff"])
        .env("CLICOLOR_FORCE", "1")
        .output()
        .unwrap();
    let stderr = stderr(&output);
    ["- ", "+ "].map(|sign| {
        let lines = stderr.lines().map(|line| {
            let parts = line.split("\x1b[0m");
            let parts = parts.filter_map(|part| part.strip_prefix("\x1b[")?.split_once('m'));
            parts.collect::<Vec<_>>()
        });
        let mut lines = lines.filter(|parts| parts.first().is_some_and(|(_, text)| *text == sign));
        let line = lines.next().unwrap();
        let changed = line.iter().filter(|(color, _)| *color != line[0].0);
        changed.map(|(_, text)| *text).collect::<Vec<_>>().join("|")
    })
}

#[test]
fn diffs_highlight_words() {
    for (expected, output, highlighted) in [
        ("3 40 5\n", "3 -29 5\n", ["40", "-29"]),
        ("0.12 f(bar, 1)\n", "0.13 f(baz, 1)\n", ["12|bar", "13|baz"]),
        ("1 2\n", "1 2 \n", ["", " "]),
        // Half of the line matches.
        ("a;\n", "b;\n", ["a", "b"]),
        ("1 2 3\n", "4 5 6\n", ["", ""]),
    ] {
        assert_eq!(highlights(expected, output), highlighted, "{output:?}");
    }
}

#[test]
fn falls_back_to_tests_directory() {
    let project = Project::new(&[("tests/a.in", "1\n"), ("tests/a.out", "1\n")]);
    project.succeed(&["test", "-c", "stub cat"]);
    project.write("test/a.in", "1\n");
    project.write("test/a.out", "2\n");
    project.fail(&["test", "-c", "stub cat"]);
}

#[test]
fn compares_loosely() {
    let project = project();
    let args = ["test", "-c", "stub write ' ' multiply 2"];
    project.fail(&args);
    project.succeed(&[&args[..], &["-S"]].concat());
    project.succeed(&[&args[..], &["-N"]].concat());
    project.succeed(&[&args[..], &["-e", "0.1"]].concat());
    project.succeed(&[&args[..], &["--judge-command", "stub exit 0"]].concat());
    project.write(&format!("test/checker{EXE_SUFFIX}"), "");
    project.fail(&[&args[..], &["--judge-command", "stub exit 1"]].concat());
}

#[test]
fn generates_cases() {
    let project = project();
    let generator = ["generate-input", "stub print {seed}", "-j", "2"];
    let reference = ["-c", "stub multiply 2"];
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
    project.succeed(&["test", "-c", "stub multiply 2"]);

    // Doubling and squaring give the same result only for 0 and 2.
    let hack = [&generator[..], &reference, &["--hack", "stub square"]].concat();
    project.succeed(&hack);
    let input: u32 = project.read("test/hack-000.in").trim().parse().unwrap();
    assert!(![0, 2].contains(&input));
    let correct = ["--hack", "stub multiply 2", "--attempts", "5"];
    let stderr = project.fail(&[&generator[..], &reference, &correct].concat());
    assert!(stderr.contains("0 of 1 cases in 5 attempts"), "{stderr}");
}

#[test]
fn interactive_judge() {
    let project = project();
    project.succeed(&[
        "test-reactive",
        "stub print 21 expect 42",
        "-c",
        "stub multiply 2",
    ]);
    project.fail(&["t/i", "stub print 21 expect 42", "-c", "stub square"]);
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
    let project = Project::new(&[("test/unrelated", "")]);
    let stderr = project.fail(&["download", url]);
    assert!(stderr.contains("use `tj listen`"), "{stderr}");
    project.write("test/a.in", "");
    let stderr = project.fail(&["download", url]);
    assert!(stderr.contains("already has test cases"), "{stderr}");
    let stderr = Project::new(&[]).fail(&["new", "https://codeforces.com/gym/100001"]);
    assert!(stderr.contains("use `tj listen`"), "{stderr}");
}

#[test]
fn atcoder_has_no_system_cases() {
    let url = "https://atcoder.jp/contests/abc300/tasks/abc300_a";
    let stderr = Project::new(&[]).fail(&["download", "--system", url]);
    assert!(stderr.contains("no longer publishes"), "{stderr}");
}

#[test]
fn library_checker_needs_its_repository() {
    let project = Project::new(&[]);
    // The stub fails, as it doesn't know the arguments of Git.
    project.copy_stub(&format!("bin/git{EXE_SUFFIX}"));
    let url = "https://judge.yosupo.jp/problem/aplusb";
    let stderr = project.fail(&["download", url]);
    assert!(stderr.contains("git clone"), "{stderr}");
}

#[test]
fn git_of_the_package_is_the_fallback() {
    let project = Project::new(&[]);
    let packaged = format!("package/packaged-git{EXE_SUFFIX}");
    project.copy_stub(&packaged);
    let run = |path: &Path| {
        let args = ["download", "https://judge.yosupo.jp/problem/aplusb"];
        let mut command = project.command_in(&project.work(), &args);
        command
            .env("PATH", path)
            .env("TJ_GIT", project.path(&packaged));
        stderr(&command.output().unwrap())
    };
    let output = run(&project.path("empty"));
    assert!(output.contains("packaged-git"), "{output}");
    project.copy_stub(&format!("bin/git{EXE_SUFFIX}"));
    let output = run(&project.path("bin"));
    assert!(output.contains("clone"), "{output}");
    assert!(!output.contains("packaged-git"), "{output}");
}

#[test]
fn runs_what_compilers_create_by_default() {
    let project = project();
    project.copy_stub(if cfg!(windows) {
        "work/a.exe"
    } else {
        "work/a.out"
    });
    project.succeed(&["test"]);
}

#[test]
fn uses_downloaded_checker() {
    let project = project();
    project.fail(&["test", "-c", "stub print x"]);
    project.copy_stub(&format!("work/test/checker{EXE_SUFFIX}"));
    project.succeed(&["test", "-c", "stub print x"]);
}

#[test]
fn stops_programs_when_interrupted() {
    let project = project();
    let steps = "stub copy test/a.in started sleep 2 copy test/a.in leaked";
    let mut tj = project
        .command_in(&project.work(), &["test", "-c", steps, "a"])
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !project.path("work/started").exists() {
        assert!(start.elapsed() < Duration::from_secs(30));
        thread::sleep(Duration::from_millis(10));
    }
    if cfg!(windows) {
        // There is no safe way to send Ctrl-C, but any end of the process closes its jobs.
        tj.kill().unwrap();
    } else {
        let kill = format!("kill -INT {}", tj.id());
        let status = Command::new("sh").args(["-c", &kill]).status().unwrap();
        assert!(status.success());
    }
    assert!(!tj.wait().unwrap().success());
    thread::sleep(Duration::from_secs(3));
    assert!(!project.path("work/leaked").exists());
}
