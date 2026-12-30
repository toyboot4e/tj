use std::{env::consts::EXE_SUFFIX, fs, process::Output};

use crate::project::{Project, stderr};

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
    copy_stubs(&project);
    project
}

fn copy_stubs(project: &Project) {
    for name in ["pbcopy", "browser"] {
        project.copy_stub(&format!("bin/{name}{EXE_SUFFIX}"));
    }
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

    let settings = "codeforces_handle = 'me'\n";
    project.write("../home/.config/tj/config.toml", settings);
    let args = ["main.cpp", "-u", url, "--no-watch"];
    assert!(submit(&project, &args).status.success());

    for url in [
        "https://judge.yosupo.jp/problem/aplusb",
        "https://www.share-oj.net/problems/0000000000000000000010",
    ] {
        assert!(submit(&project, &["main.cpp", "-u", url]).status.success());
        assert_eq!(read("opened"), url);
    }
}

#[test]
fn takes_task_from_file() {
    let project = Project::new(&[
        ("contest.acc.json", &two_tasks()),
        ("a/main.cpp", "a\n"),
        ("b/main.cpp", "b\n"),
        ("shared.cpp", "shared\n"),
    ]);
    copy_stubs(&project);
    for (dir, file, code, task) in [
        ("", "a/main.cpp", "a\n", "abc300_a"),
        ("b", "../a/main.cpp", "a\n", "abc300_a"),
        ("b", "main.cpp", "b\n", "abc300_b"),
        ("b", "../shared.cpp", "shared\n", "abc300_b"),
    ] {
        let output = project
            .command_in(&project.work().join(dir), &["submit", file])
            .env("BROWSER", "browser")
            .output()
            .unwrap();
        assert!(output.status.success(), "{}", stderr(&output));
        let read = |name: &str| fs::read_to_string(project.path("home").join(name)).unwrap();
        assert_eq!(read("clipboard"), code);
        assert!(read("opened").ends_with(task), "{dir} {file}");
    }
}

fn two_tasks() -> String {
    let (start, task) = PROJECT.split_once("[\n").unwrap();
    let task = task.trim_end_matches("]}");
    let other = task
        .replace("abc300_a", "abc300_b")
        .replace(r#""path": "a""#, r#""path": "b""#);
    format!("{start}[{task}, {other}]}}")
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
    let output = project
        .command_in(&project.work(), &["submit", "a/main.cpp", "-u", url, "-y"])
        .env("YUKICODER_TOKEN", "")
        .output()
        .unwrap();
    assert!(stderr(&output).contains("login yukicoder"));
    assert!(!project.path("home/opened").exists());
}

#[test]
fn tests_before_submitting() {
    let project = project();
    let opened = project.path("home/opened");
    // Without test cases, nothing shows that the solution works.
    let output = submit(&project, &["--test", "-c", "stub multiply 2"]);
    assert!(stderr(&output).contains("failed to read"), "{output:?}");

    project.write("a/tests/a.in", "21\n");
    project.write("a/tests/a.out", "42\n");
    let settings =
        "[languages.steps]\ncompile = 'stub warn building'\nexecute = 'stub run {path}'\n";
    project.write("a/.verify-helper/config.toml", settings);
    project.write("a/wrong.steps", "multiply 3\n");
    project.write("a/right.steps", "multiply 2\n");
    for args in [
        &["-t", "-c", "stub multiply 3"][..],
        &["wrong.steps", "--test"],
        &["right.steps", "--test", "-c", "stub multiply 3"],
    ] {
        let output = submit(&project, args);
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(stderr(&output).contains("not submitted"), "{output:?}");
    }
    assert!(!opened.exists());

    let output = submit(&project, &["right.steps", "--test"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("building"), "{output:?}");
    assert!(opened.exists());

    project.write("a/none", "x\n");
    let output = submit(&project, &["none", "--test"]);
    assert!(stderr(&output).contains("no extension"), "{output:?}");
}

const ATCODER_TASK: &str = "https://atcoder.jp/contests/abc300/tasks/abc300_a";
const ATCODER_FORM: (&str, &str) = (
    "https://atcoder.jp/contests/abc300/submit",
    "<input name='csrf_token' value='t'><div id='select-lang'>\
     <div id='select-lang-abc300_a'><select><option value='1'>C++ (GCC)</option>\
     <option value='2'>Rust (rustc)</option><option value='3'>Text</option></select></div></div>",
);

/// Submits a file to AtCoder without the network or questions.
fn submit_to_atcoder(project: &Project, args: &[&str], form: (&str, &str)) -> Output {
    let session = r#"{"atcoder": "x", "yukicoder": null}"#;
    project.write("../home/.local/share/tj/session.json", session);
    let args = [&["submit", "-u", ATCODER_TASK, "-y", "--no-watch"], args].concat();
    project.offline(&args, &[form]).output().unwrap()
}

#[test]
fn chooses_language_by_extension() {
    let project = project();
    let options: Vec<_> = [
        "C23 (GCC 14.2.0)",
        "C++23 (GCC 15.2.0)",
        "Java24 (OpenJDK 24.0.2)",
        "JavaScript (Deno 2.4.5)",
        "Go 1.18 (gccgo 15.2.0)",
        "Python (Django)",
        "Rust (rustc 1.89.0)",
    ]
    .iter()
    .enumerate()
    .map(|(i, name)| format!("<option value='{i}'>{name}</option>"))
    .collect();
    let options = options.concat();
    let form = format!(
        "<input name='csrf_token' value='t'><div id='select-lang'>\
         <div id='select-lang-abc300_a'><select>{options}</select></div></div>"
    );
    for (file, language) in [
        ("main.cpp", "C++23 (GCC 15.2.0)"),
        ("main.rs", "Rust (rustc 1.89.0)"),
        ("Main.java", "Java24 (OpenJDK 24.0.2)"),
        ("main.go", "Go 1.18 (gccgo 15.2.0)"),
    ] {
        project.write(&format!("a/{file}"), "code\n");
        let file = format!("a/{file}");
        let output = submit_to_atcoder(&project, &[&file], (ATCODER_FORM.0, &form));
        let stderr = stderr(&output);
        assert!(output.status.success(), "{stderr}");
        assert!(stderr.contains(&format!(" as {language} to:")), "{stderr}");
    }
}

#[test]
fn lists_ambiguous_languages_without_a_terminal() {
    let project = project();
    let output = submit_to_atcoder(&project, &["a/main.cpp", "-l", "("], ATCODER_FORM);
    let stderr = stderr(&output);
    assert!(!output.status.success(), "{stderr}");
    let languages = "1\tC++ (GCC)\n2\tRust (rustc)\n";
    assert!(stderr.starts_with(languages), "{stderr}");
    assert!(!stderr.contains("submitted"), "{stderr}");
}
