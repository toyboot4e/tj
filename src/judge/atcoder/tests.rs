use std::sync::atomic::{AtomicBool, Ordering};

use super::*;
use crate::session::Session;

/// Creates a client that gets the page at any URL.
fn serve(html: &str) -> Client {
    let html = html.to_owned();
    Client::fake(session(), move |_| Some(html.clone()))
}

fn problem() -> Problem {
    Problem {
        contest: "abc300".into(),
        task: "abc300_a".into(),
    }
}

fn samples(statement: &str) -> Vec<(String, String)> {
    let page = format!("<div id='task-statement'>{statement}</div>");
    let cases = problem().samples(&serve(&page)).unwrap();
    cases
        .into_iter()
        .map(|c| {
            (
                String::from_utf8(c.input).unwrap(),
                String::from_utf8(c.output).unwrap(),
            )
        })
        .collect()
}

fn pair(input: &str, output: &str) -> (String, String) {
    (input.into(), output.into())
}

#[test]
fn current_layout() {
    let part = |title: &str, content: &str| {
        format!("<div class='part'><section><h3>{title}</h3><pre>{content}</pre></section></div>")
    };
    let statement = [
        "<span class='lang'><span class='lang-ja'>",
        &part("入力", "<var>N</var>"),
        &part("入力例 1", "1 2\r\n3\r\n"),
        &part("出力例 1", "4\r\n"),
        &part("入力例 2", "1 &lt; 2"),
        &part("出力例 2", "Yes"),
        "</span><span class='lang-en'>",
        &part("Input", "<var>N</var>"),
        &part("Sample Input 1", "1 2\r\n3\r\n"),
        &part("Sample Output 1", "4\r\n"),
        "</span></span>",
    ]
    .concat();
    assert_eq!(
        samples(&statement),
        [pair("1 2\n3\n", "4\n"), pair("1 < 2\n", "Yes\n")]
    );
}

#[test]
fn old_layouts() {
    let section = "<h3>入力例 1</h3><section><pre>1</pre><p>note</p><pre>x</pre></section>\
                   <h3>出力例 1</h3><section><pre>2</pre></section>";
    assert_eq!(samples(section), [pair("1\n", "2\n")]);

    let literal = "<p>入力例 1:</p><pre class='literal-block'>1</pre>\
                   <p>入力例 1 に対する出力例:</p><pre class='literal-block'>2</pre>\
                   <p>入力例</p><pre>x</pre>";
    assert_eq!(samples(literal), [pair("1\n", "2\n")]);
}

#[test]
fn no_samples() {
    for page in [
        "<div id='task-statement'><pre>1</pre></div>",
        "<h3>Sample Input 1</h3><pre>1</pre>",
    ] {
        assert!(problem().samples(&serve(page)).is_err(), "{page}");
    }
}

#[test]
fn contest_pages() {
    let client = serve("<title>AtCoder Beginner Contest 300 - AtCoder</title>");
    let title = contest(&client, "abc300").unwrap().title;
    assert_eq!(title, "AtCoder Beginner Contest 300");
    let row = |href: &str| {
        format!(
            "<div id='main-div'><table><tbody><tr>\
             <td><a href='{href}'>A</a></td><td><a href='{href}'>N-choice question</a></td>\
             <td>2 sec</td></tr></tbody></table></div>"
        )
    };
    let tasks = |href: &str| tasks(&serve(&row(href)), "abc300");
    assert_eq!(
        tasks("/contests/abc300/tasks/abc300_a").unwrap(),
        [Task {
            id: "abc300_a".into(),
            label: "A".into(),
            title: "N-choice question".into(),
            url: "https://atcoder.jp/contests/abc300/tasks/abc300_a".into(),
        }]
    );
    assert!(tasks("/contests/abc300/tasks/..").is_err());
}

fn submissions_page(status: &str) -> String {
    let row = |task: &str, status: &str| {
        format!(
            "<tr><td class='no-break'><time>2025-04-24 19:15:34+0900</time></td>\
             <td><a href='/contests/abc300/tasks/abc300_a'>{task}</a></td>\
             <td><a href='/users/me'>me</a></td>\
             <td><a href='/contests/abc300/submissions/me?f.Language=5055'>Python</a></td>\
             <td class='text-right submission-score' data-id='1'>0</td>\
             <td class='text-right'>265 Byte</td>{status}\
             <td><a href='/contests/abc300/submissions/1'>Detail</a></td></tr>"
        )
    };
    let rows = row("A - New", status) + &row("B - Old", JUDGED);
    format!("<table><tbody>{rows}</tbody></table>")
}

const JUDGED: &str = "<td class='text-center'><span class='label label-success'>AC</span></td>\
                      <td class='text-right'>10 ms</td><td class='text-right'>8932 KB</td>";

#[test]
fn verdicts() {
    let waiting = |label: &str| {
        format!(
            "<td colspan='3' class='text-center waiting-judge' data-id='1'>\
             <span class='label label-default'>{label}</span></td>"
        )
    };
    let wrong = JUDGED.replace("AC", "WA");
    let compile_error = "<td colspan='3'><span class='label label-warning'>CE</span></td>";
    let progress = Some((2, 7));
    for (status, verdict, progress, expected) in [
        (JUDGED, Some("AC"), None, "AC (10 ms, 8932 KB)"),
        (&wrong, Some("WA"), None, "WA (10 ms, 8932 KB)"),
        (compile_error, Some("CE"), None, "CE"),
        (&waiting("WJ"), None, None, "WJ"),
        (&waiting("2/7"), None, progress, "2/7"),
        (&waiting("2/7 WA"), Some("WA"), progress, "2/7 WA"),
        (&waiting("AC"), None, None, "AC"),
    ] {
        let page = submissions_page(status);
        let mut shown = vec![];
        let result = wait_for_verdict(&serve(&page), "abc300", Duration::ZERO, |submissions| {
            shown = submissions.to_vec();
            Ok(())
        });
        let submission = &shown[0];
        assert_eq!(shown[1].task(), "B - Old");
        assert_eq!(result.is_ok(), submission.is_judged(), "{expected}");
        assert_eq!(submission.is_judged(), !status.contains("waiting-judge"));
        assert_eq!(submission.is_accepted(), status == JUDGED, "{expected}");
        assert_eq!(submission.verdict(), verdict, "{expected}");
        assert_eq!(submission.progress(), progress, "{expected}");
        assert_eq!(
            submission.to_string(),
            format!("A - New (Python): {expected}")
        );
    }
}

#[test]
fn no_submissions() {
    let filters = "<table><tbody><tr><td>Task</td></tr></tbody></table>";
    let wait = |page: &str| wait_for_verdict(&serve(page), "abc300", Duration::ZERO, |_| Ok(()));
    assert!(matches!(wait(filters), Err(Error::NoSubmissions(_))));
    let broken = "<table><tbody><tr><td class='submission-score'>0</td></tr></tbody></table>";
    assert!(matches!(
        wait(broken),
        Err(Error::MalformedSubmission("time"))
    ));
}

fn session() -> Session {
    Session {
        atcoder: Some("x".into()),
        yukicoder: None,
        shareoj: None,
    }
}

#[test]
fn downloads() {
    let client = Client::fake(Session::default(), |url| {
        let page = match url {
            "https://atcoder.jp/contests/abc300" => "<title>ABC 300 - AtCoder</title>",
            "https://atcoder.jp/contests/abc300/tasks" => {
                "<div id='main-div'><table><tbody><tr><td><a href='/x/abc300_a'>A</a></td>\
                 <td><a href='/x/abc300_a'>Choice</a></td></tr></tbody></table></div>"
            }
            "https://atcoder.jp/contests/empty/tasks" => "",
            "https://atcoder.jp/contests/abc300/tasks/abc300_a" => {
                "<div id='task-statement'><h3>Sample Input 1</h3><pre>1</pre>\
                 <h3>Sample Output 1</h3><pre>2</pre></div>"
            }
            _ => return None,
        };
        Some(page.to_owned())
    });
    assert_eq!(contest(&client, "abc300").unwrap().title, "ABC 300");
    assert!(matches!(
        contest(&client, "../x"),
        Err(Error::InvalidContest(_))
    ));
    assert_eq!(tasks(&client, "abc300").unwrap()[0].id, "abc300_a");
    assert!(matches!(tasks(&client, "empty"), Err(Error::NoTasks(_))));
    assert!(matches!(
        tasks(&client, "../x"),
        Err(Error::InvalidContest(_))
    ));
    let samples = problem().samples(&client).unwrap();
    assert_eq!(
        (&*samples[0].input, &*samples[0].output),
        (&b"1\n"[..], &b"2\n"[..])
    );
}

#[test]
fn login_shows_the_page_to_submit() {
    let is_logged_in = |page: Option<&'static str>| {
        let client = Client::fake(session(), move |url| {
            assert_eq!(url, "https://atcoder.jp/contests/abc001/submit");
            page.map(str::to_owned)
        });
        is_logged_in(&client).unwrap()
    };
    assert!(is_logged_in(Some("")));
    assert!(!is_logged_in(None));
}

#[test]
fn gives_up_waiting() {
    let waiting = submissions_page(
        "<td colspan='3' class='waiting-judge'><span class='label'>WJ</span></td>",
    );
    let judged = submissions_page(JUDGED);
    let is_first = AtomicBool::new(true);
    let client = Client::fake(session(), move |_| {
        let page = if is_first.swap(false, Ordering::SeqCst) {
            &waiting
        } else {
            &judged
        };
        Some(page.clone())
    });
    let wait = || wait_for_verdict(&client, "abc300", Duration::ZERO, |_| Ok(()));
    assert!(matches!(wait(), Err(Error::TimedOut)));
    assert!(wait().unwrap().is_accepted());
}
