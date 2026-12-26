use crate::project::Project;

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
