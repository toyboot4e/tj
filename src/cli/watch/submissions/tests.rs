use std::sync::atomic::{AtomicUsize, Ordering};

use console::strip_ansi_codes;

use super::*;
use crate::session::Session;

fn row(time: &str, task: &str, end: &str) -> String {
    format!(
        "<tr><td><time>{time}+0900</time></td><td><a href='/contests/abc300/tasks/x'>{task}</a></td>\
         <td><a href='?f.Language=1'>Rust</a></td><td class='submission-score'>0</td>{end}</tr>"
    )
}

fn judged(verdict: &str, usage: &str) -> String {
    format!("<td><span class='label'>{verdict}</span></td>{usage}")
}

fn judging(status: &str) -> String {
    format!("<td class='waiting-judge'><span class='label'>{status}</span></td>")
}

fn submissions(rows: &[String]) -> Vec<Submission> {
    let page = format!("<table><tbody>{}</tbody></table>", rows.concat());
    atcoder::parse_submissions(&page).unwrap()
}

fn lines(submissions: &[Submission], size: (usize, usize)) -> Vec<String> {
    let lines = table(submissions, size).into_iter();
    lines
        .map(|line| strip_ansi_codes(&line).into_owned())
        .collect()
}

#[test]
fn lists_latest_last() {
    let submissions = submissions(&[
        row("2026-12-27 21:14:05", "C - Socks", &judging("12/31 WA")),
        row("2026-12-27 21:10:00", "C - 靴下", &judged("CE", "")),
        row(
            "2026-12-27 21:06:40",
            "B - Tires",
            &judged("AC", "<td>1 ms</td><td>2000 KB</td>"),
        ),
    ]);
    assert_eq!(
        lines(&submissions, (24, 80)),
        [
            "      AC  21:06:40  B - Tires  1 ms  2000 KB   Rust",
            "      CE  21:10:00  C - 靴下                   Rust",
            "12/31 WA  21:14:05  C - Socks  ━━━━━─────────  Rust",
        ]
    );
    // The latest ones stay in small windows.
    assert_eq!(lines(&submissions, (3, 80)).len(), 2);
    let small = lines(&submissions, (1, 12));
    assert_eq!(small, ["12/31 WA  2…"]);
}

#[test]
fn shows_dates_of_different_days() {
    let submissions = submissions(&[
        row("2026-12-28 00:00:01", "A", &judging("WJ")),
        row("2026-12-27 23:59:59", "A", &judged("WA", "")),
    ]);
    let lines = lines(&submissions, (24, 80));
    assert!(
        lines[0].starts_with("WA  2026-12-27 23:59:59  A"),
        "{lines:?}"
    );
    assert!(
        lines[1].starts_with("WJ  2026-12-28 00:00:01  A"),
        "{lines:?}"
    );
}

#[test]
fn latest_decides_result() {
    for (verdicts, expected) in [(["AC", "WA"], true), (["WA", "AC"], false)] {
        let rows = verdicts.map(|verdict| row("2026-12-27 21:00:00", "A", &judged(verdict, "")));
        let page = format!("<table><tbody>{}</tbody></table>", rows.concat());
        let session = Session {
            atcoder: Some("x".into()),
            yukicoder: None,
            shareoj: None,
        };
        let count = AtomicUsize::new(0);
        let client = Client::fake(session, move |_| {
            assert_eq!(count.fetch_add(1, Ordering::Relaxed), 0);
            Some(page.clone())
        });
        assert_eq!(watch_atcoder(&client, "abc300").unwrap(), expected);
    }
}
