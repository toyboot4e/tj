use std::{
    fs::{self, File},
    process::Stdio,
    thread,
    time::{Duration, Instant},
};

use crate::project::{Project, stderr};

fn project(url: &str) -> Project {
    let content =
        format!(r#"{{"contest": {{"id": "x", "title": "X", "url": "{url}"}}, "tasks": []}}"#);
    Project::new(&[("contest.acc.json", &content)])
}

#[test]
fn chooses_judge() {
    let empty = Project::new(&[]);
    let atcoder = project("https://atcoder.jp/contests/abc300");
    let codeforces = project("https://codeforces.com/contest/1900");
    for (project, args, message) in [
        (&empty, &["watch"][..], "give a handle"),
        (&codeforces, &["watch"], "give a handle"),
        (&atcoder, &["watch"], "tj login"),
        (&empty, &["watch", "-c", "abc300"], "tj login"),
        (&empty, &["watch", "-c", "1900"], "unsupported contest"),
        (&empty, &["watch", "-c", "abc300", "me"], "cannot be used"),
        (&empty, &["history"], "tj login"),
        (&empty, &["history", "me", "--days", "0"], "invalid value"),
        (&empty, &["history", "../me"], "invalid user name"),
        (&empty, &["standings"], "--contest"),
        (&codeforces, &["standings"], "--contest"),
        (&atcoder, &["standings"], "tj login"),
        (&empty, &["standings", "-c", "abc300", "me"], "tj login"),
        (&empty, &["standings", "-c", "1900"], "unsupported contest"),
    ] {
        let stderr = project.fail(args);
        assert!(stderr.contains(message), "{args:?}: {stderr}");
    }
}

#[test]
fn history_starts_with_a_day_in_japan() {
    // The noon of 2026-06-20 and the start of the day before.
    let (now, start) = (1_781_924_400, 1_781_794_800);
    let submission = |id: u32, time: i64| {
        format!(
            r#"{{"id": {id}, "epoch_second": {time}, "problem_id": "abc300_{id}",
                "contest_id": "abc300", "result": "AC"}}"#
        )
    };
    let page = format!("[{},{}]", submission(1, start - 1), submission(2, start));
    let url = "https://kenkoooo.com/atcoder/atcoder-api/v3/user/submissions";
    let project = Project::new(&[]);
    let output = project
        .offline(&["history", "me", "--days", "2"], &[(url, &page)])
        .env("TJ_NOW", now.to_string())
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let table = String::from_utf8(output.stdout).unwrap();
    assert!(table.contains("2026-06-19 (Fri)"), "{table}");
    assert!(
        table.contains("abc3002") && !table.contains("abc3001"),
        "{table}"
    );
}

#[test]
fn shows_progress_while_waiting() {
    let project = Project::new(&[
        (
            "../home/.local/share/tj/session.json",
            r#"{"atcoder": "x"}"#,
        ),
        ("log", ""),
    ]);
    let atcoder = "<table><tbody><tr><td><time>2025-04-24 19:15:34+0900</time></td>\
        <td><a href='/contests/abc300/tasks/abc300_a'>A - New</a></td><td><a>me</a></td>\
        <td><a href='?f.Language=1'>Python</a></td><td class='submission-score' data-id='1'>0</td><td>265 Byte</td>\
        <td colspan='3' class='waiting-judge'><span class='label'>2/7</span></td></tr></tbody></table>";
    let codeforces = r#"{"status": "OK", "result": [{"id": 1, "contestId": 1900,
        "problem": {"index": "A", "name": "Water"}, "programmingLanguage": "C++20",
        "testset": "TESTS", "passedTestCount": 2, "timeConsumedMillis": 0,
        "memoryConsumedBytes": 0}]}"#;
    for (args, url, page, progress) in [
        (
            &["watch", "-c", "abc300"][..],
            "https://atcoder.jp/contests/abc300/submissions/me",
            atcoder,
            "A - New (Python): 2/7",
        ),
        (
            &["watch", "me"],
            "https://codeforces.com/api/user.status",
            codeforces,
            "1900A Water (C++20): judging on test 3",
        ),
    ] {
        let log = project.work().join("log");
        let mut tj = project
            .offline(args, &[(url, page)])
            // On a terminal, as in Nix builds, it would draw a table there instead.
            .stdout(Stdio::null())
            .stderr(File::create(&log).unwrap())
            .spawn()
            .unwrap();
        let start = Instant::now();
        let is_shown = loop {
            if fs::read_to_string(&log).unwrap().contains(progress) {
                break true;
            }
            if start.elapsed() > Duration::from_secs(20) || tj.try_wait().unwrap().is_some() {
                break false;
            }
            thread::sleep(Duration::from_millis(10));
        };
        // It would wait for the verdict for long.
        let _ = tj.kill();
        tj.wait().unwrap();
        assert!(is_shown, "{args:?}: {}", fs::read_to_string(&log).unwrap());
    }
}
