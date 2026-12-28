use std::time::{Duration, Instant};

use console::Key;
use insta::assert_snapshot;

use super::{
    CTRL_B, CTRL_D, CTRL_E, CTRL_F, CTRL_Q, CTRL_U, CTRL_Y, Phase, Status, Table, Title, View,
};
use crate::{
    cli::screen::{Action, Mouse},
    judge::atcoder::{Account, Row, Standings},
};

const STANDINGS: &str = r#"{"Fixed": false, "TaskInfo": [
    {"Assignment": "A", "TaskName": "First", "TaskScreenName": "x_a"},
    {"Assignment": "B", "TaskName": "Second", "TaskScreenName": "x_b"},
    {"Assignment": "C", "TaskName": "Third", "TaskScreenName": "x_c"}],
  "StandingsData": [
    {"Rank": 1, "UserScreenName": "first", "TaskResults": {},
     "TotalResult": {"Penalty": 0, "Score": 0, "Elapsed": 0}},
    {"Rank": 2, "UserScreenName": "friend", "TaskResults": {},
     "TotalResult": {"Penalty": 0, "Score": 0, "Elapsed": 0}},
    {"Rank": 3, "UserScreenName": "third", "TaskResults": {},
     "TotalResult": {"Penalty": 0, "Score": 0, "Elapsed": 0}},
    {"Rank": 4, "UserScreenName": "me", "TaskResults": {
       "x_c": {"Failure": 2, "Penalty": 0, "Score": 0, "Elapsed": 0, "Pending": true},
       "x_b": {"Failure": 0, "Penalty": 1, "Score": 20050, "Elapsed": 605000000000},
       "x_a": {"Failure": 0, "Penalty": 0, "Score": 10000, "Elapsed": 83000000000}},
     "TotalResult": {"Penalty": 1, "Score": 30050, "Elapsed": 605000000000}}]}"#;

fn standings() -> Standings {
    serde_json::from_str(STANDINGS).unwrap()
}

fn account() -> Account {
    Account {
        user: "me".into(),
        favorites: ["friend".into(), "absent".into()].into(),
    }
}

fn draw(view: &mut View, standings: &Standings, size: (usize, usize)) -> Vec<String> {
    let title = Title {
        text: "title".into(),
        paint: str::to_owned,
    };
    view.draw(&title, standings, &account(), size)
}

/// Lists the users in the rows of a screen, without the user's own row on top.
fn users(view: &mut View, page: usize) -> Vec<&'static str> {
    let screen = draw(view, &standings(), (page + 5, 200));
    let name = |line: &String| {
        let line = console::strip_ansi_codes(line);
        let mut names = ["first", "friend", "third", "me"].into_iter();
        names
            .find(|name| line.contains(&format!(" {name} ")))
            .unwrap()
    };
    assert_eq!(name(&screen[2]), "me");
    screen[4..screen.len() - 1].iter().map(name).collect()
}

#[test]
fn scrolls() {
    let mut view = View::new(false);
    let mut press = |key| {
        view.press(&key, &standings(), &account(), 2);
        users(&mut view, 2)
    };
    let first = ["first", "friend"];
    let middle = ["friend", "third"];
    let last = ["third", "me"];
    for (key, expected) in [
        (Key::ArrowUp, first),
        (Key::ArrowDown, last),
        (Key::Char('j'), last),
        (Key::Char('k'), first),
        (Key::Char(CTRL_D), middle),
        (Key::Char('j'), last),
        (Key::Char(CTRL_U), middle),
        (Key::Char(CTRL_U), first),
        (Key::Char(CTRL_F), last),
        (Key::Char(CTRL_B), first),
        (Key::Char(CTRL_E), middle),
        (Key::Char(CTRL_Y), first),
        (Key::Char(CTRL_E), middle),
        (Key::Char(CTRL_Q), first),
        (Key::Char('m'), last),
        (Key::Home, first),
        (Key::End, last),
        (Key::Char('f'), ["friend", "me"]),
        (Key::Char('f'), first),
    ] {
        assert_eq!(press(key.clone()), expected, "{key:?}");
    }
}

#[test]
fn fits_window() {
    let mut view = View::new(false);
    let mut standings = standings();
    view.press(&Key::End, &standings, &account(), 1);
    for size in [(1, 1), (3, 5), (5, 12), (6, 60), (30, 200)] {
        let screen = draw(&mut view, &standings, size);
        assert_eq!(screen.len(), size.0);
        let fits = |line: &String| console::strip_ansi_codes(line).chars().count() <= size.1.max(2);
        assert!(screen.iter().all(fits), "{size:?}: {screen:?}");
    }
    assert!(draw(&mut view, &standings, (6, 60))[2].contains("✓"));
    let wide = &draw(&mut view, &standings, (6, 80))[2];
    assert!(console::strip_ansi_codes(wide).contains(" 1:23 "));
    // The scroll bar is next to the table, even in a wide window.
    let screen = draw(&mut view, &standings, (7, 200));
    assert!(
        console::strip_ansi_codes(&screen[5]).ends_with(" ┃"),
        "{screen:?}"
    );
    let table = console::strip_ansi_codes(&screen[1])
        .trim_end()
        .chars()
        .count();
    let row = console::strip_ansi_codes(&screen[5]);
    assert_eq!(row.chars().count(), table);
    standings.rows.clear();
    let screen = draw(&mut view, &standings, (6, 80));
    assert!(screen[2].contains("not in the standings"));
    assert!(console::strip_ansi_codes(&screen[5]).starts_with("╰─ 0-0 of 0 "));
}

#[test]
fn shows_updates() {
    let start = Instant::now();
    let mut status = Status::new(start);
    let title = |status: &Status, seconds| {
        let now = start + Duration::from_secs(seconds);
        status.title("x", now).text
    };
    assert_eq!(title(&status, 0), "● x · updated 0s ago · next in 60s");
    assert_eq!(title(&status, 59), "● x · updated 59s ago · next in 1s");
    status.phase = Phase::Updating;
    assert_eq!(title(&status, 61), "● x · updated 61s ago · updating...");
    status.phase = Phase::Waiting(start + Duration::from_secs(62));
    status.error = Some("no network".into());
    assert_eq!(
        title(&status, 72),
        "● x · updated 72s ago · next in 50s · failed: no network"
    );
    status.phase = Phase::Stopped;
    status.error = None;
    assert_eq!(
        title(&status, 80),
        "● x · updated 80s ago · no more updates"
    );
}

#[test]
fn half_pages() {
    let mut standings = standings();
    let row = standings.rows[0].clone();
    standings.rows = (1..=30)
        .map(|rank| Row {
            rank,
            ..row.clone()
        })
        .collect();
    let mut view = View::new(false);
    view.press(&Key::Char(CTRL_D), &standings, &account(), 10);
    let screen = draw(&mut view, &standings, (15, 200));
    let first = console::strip_ansi_codes(&screen[4]).into_owned();
    assert!(first.starts_with("│    6 first "), "{first}");
}

#[test]
fn uses_the_whole_window() {
    let standings = standings();
    let screen = draw(&mut View::new(false), &standings, (6, 200));
    let table = console::strip_ansi_codes(&screen[1])
        .trim_end()
        .chars()
        .count();
    for (width, is_compact) in [(table, false), (table - 1, true)] {
        let screen = draw(&mut View::new(false), &standings, (6, width));
        assert_eq!(screen[2].contains('✓'), is_compact, "{width}");
    }

    // The bar is the right border, and its neighbors count too.
    for (column, is_hit) in [(table - 2, true), (table, true), (table + 1, false)] {
        let mut view = View::new(false);
        draw(&mut view, &standings, (7, 200));
        view.handle(Mouse {
            action: Action::Press,
            row: 5,
            column,
        });
        let is_moved = users(&mut view, 2) != ["first", "friend"];
        assert_eq!(is_moved, is_hit, "{column}");
    }
}

#[test]
fn draws_every_row_without_a_window() {
    let (standings, account) = (standings(), account());
    let rows: Vec<_> = standings.rows.iter().collect();
    let draw = |width| {
        let lines = Table::new(&standings, &account, width).draw("title", &rows);
        console::strip_ansi_codes(&lines.join("\n")).into_owned()
    };
    assert_snapshot!(draw(usize::MAX), @"
    ╭─ title ─────┬───────────────────┬───────────────────────────────╮
    │ rank user   │ points       time │         A         B         C │
    ├─────────────┼───────────────────┼───────────────────────────────┤
    │    1 first  │      0            │                               │
    │★   2 friend │      0            │                               │
    │    3 third  │      0            │                               │
    │❯   4 me     │ 300.50    10:05+1 │      1:23   10:05+1       -2? │
    ╰─────────────┴───────────────────┴───────────────────────────────╯
    ");
    assert_snapshot!(draw(60), @"
    ╭─ title ─────┬──────────────────┬─────────────╮
    │ rank user   │ points      time │   A   B   C │
    ├─────────────┼──────────────────┼─────────────┤
    │    1 first  │      0           │             │
    │★   2 friend │      0           │             │
    │    3 third  │      0           │             │
    │❯   4 me     │ 300.50   10:05+1 │   ✓  +1 -2? │
    ╰─────────────┴──────────────────┴─────────────╯
    ");

    // Users without a performance and ranks that fill their column keep the others aligned.
    let mut standings = standings.clone();
    standings.rows[1].rank = 12345;
    standings.rows[3].performance = Some(987);
    let rows: Vec<_> = standings.rows.iter().collect();
    let lines = Table::new(&standings, &account, 65).draw("title", &rows);
    assert_snapshot!(console::strip_ansi_codes(&lines.join("\n")), @"
    ╭─ title ─────┬───────────────────────┬─────────────╮
    │ rank user   │ points      time perf │   A   B   C │
    ├─────────────┼───────────────────────┼─────────────┤
    │    1 first  │      0                │             │
    │12345 friend │      0                │             │
    │    3 third  │      0                │             │
    │❯   4 me     │ 300.50   10:05+1  987 │   ✓  +1 -2? │
    ╰─────────────┴───────────────────────┴─────────────╯
    ");
}
