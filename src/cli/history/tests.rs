use insta::assert_snapshot;

use super::*;

fn submission(epoch_second: i64, contest: &str, problem: &str, result: &str) -> PastSubmission {
    PastSubmission {
        id: 0,
        epoch_second,
        problem_id: problem.to_owned(),
        contest_id: contest.to_owned(),
        result: result.to_owned(),
    }
}

#[test]
fn groups_by_day_and_week() {
    // The start of 2026-06-20 in Japan, a Saturday.
    let saturday = 1_781_881_200;
    let submissions = [
        submission(saturday, "abc463", "abc463_b", "AC"),
        submission(saturday, "abc463", "abc463_c", "WA"),
        submission(saturday + 1, "abc463", "abc463_a", "AC"),
        submission(saturday + 2, "abc463", "abc463_a", "AC"),
        submission(saturday + DAY - 1, "abc100", "arc099_a", "AC"),
        submission(saturday + DAY, "abc463", "abc463_a", "AC"),
        submission(saturday - 1, "APG4b", "APG4b_a", "AC"),
    ];
    let solved = solved(&submissions);
    let plain = table(&solved, false);
    assert_snapshot!(plain, @"
    ╭──────────────────┬────┬─────────────────────────╮
    │ Date             │ AC │ Problems                │
    ├──────────────────┼────┼─────────────────────────┤
    │ 2026-06-19 (Fri) │  1 │ APG4bA                  │
    │ 2026-06-20 (Sat) │  3 │ abc100A abc463A abc463B │
    │ week total       │  4 │ ▇▇▇▇                    │
    ├──────────────────┼────┼─────────────────────────┤
    │ 2026-06-21 (Sun) │  1 │ abc463A                 │
    │ week total       │  1 │ ▇                       │
    ╰──────────────────┴────┴─────────────────────────╯
    ");

    let linked = table(&solved, true);
    assert_eq!(console::strip_ansi_codes(&linked), plain);
    // The contest of the submission counts, not the one in the ID of the problem.
    let link = "\x1b]8;;https://atcoder.jp/contests/abc100/tasks/arc099_a\x1b\\\x1b[4mabc100A\x1b[0m\x1b]8;;\x1b\\";
    assert!(linked.contains(link), "{linked:?}");
}

#[test]
fn malformed_ids_have_no_links() {
    let submissions = [submission(0, "abc300", "abc300_a\x07", "AC")];
    assert!(!table(&solved(&submissions), true).contains("]8;"));
}

#[test]
fn dates() {
    for (day, expected) in [
        (0, "1970-01-01 (Thu)"),
        (11_016, "2000-02-29 (Tue)"),
        (11_017, "2000-03-01 (Wed)"),
        (20_818, "2026-12-31 (Thu)"),
        (20_819, "2027-01-01 (Fri)"),
        (47_540, "2100-02-28 (Sun)"),
        (47_541, "2100-03-01 (Mon)"),
    ] {
        // Days start in Japan, nine hours before UTC.
        let submissions = [submission(
            day * 86_400 - 9 * 3600,
            "abc300",
            "abc300_a",
            "AC",
        )];
        let table = table(&solved(&submissions), false);
        assert!(table.contains(&format!("│ {expected} │")), "{day}: {table}");
    }
}
