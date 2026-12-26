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
