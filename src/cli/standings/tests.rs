use std::time::{Duration, Instant};

use console::Key;
use insta::assert_snapshot;

use super::{
    CTRL_B, CTRL_D, CTRL_E, CTRL_F, CTRL_Q, CTRL_U, CTRL_Y, Cells, Layout, Phase, ScrollBar,
    Status, Table, Title, View, mark_rank, paint, rating_color,
};
use crate::{
    cli::screen::{Action, Mouse},
    judge::atcoder::{Account, Standings},
};

fn text(cells: &Cells) -> String {
    cells.iter().map(|(text, _)| text.as_str()).collect()
}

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
fn formats_row() {
    let standings = standings();
    for (is_compact, expected) in [
        (
            false,
            ["4", "me", "300.50", "10:05+1", "1:23", "10:05+1", "-2?"],
        ),
        (true, ["4", "me", "300.50", "10:05+1", "✓", "+1", "-2?"]),
    ] {
        let line = text(&Layout::new(&standings, is_compact).cells(&standings, &standings.rows[3]));
        assert_eq!(
            line.replace('│', " ")
                .split_whitespace()
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn shows_performances() {
    let mut standings = standings();
    assert!(
        !Layout::new(&standings, false)
            .header(&standings)
            .contains("perf")
    );
    standings.rows[3].performance = Some(987);
    for is_compact in [false, true] {
        let header = Layout::new(&standings, is_compact).header(&standings);
        let end = header.find("perf").unwrap() + 4;
        assert!(
            text(&Layout::new(&standings, is_compact).cells(&standings, &standings.rows[3]))[..end]
                .ends_with(" 987")
        );
        // The columns stay aligned for users without one.
        let blank =
            text(&Layout::new(&standings, is_compact).cells(&standings, &standings.rows[0]));
        assert_eq!(blank.chars().count(), header.chars().count());
    }
}

#[test]
fn rating_colors() {
    // The lowest rating of each color on AtCoder.
    let limits = [-1, 0, 1, 400, 800, 1200, 1600, 2000, 2400, 2800];
    for pair in limits.windows(2) {
        assert_ne!(rating_color(pair[0]), rating_color(pair[1]), "{pair:?}");
        assert_eq!(rating_color(pair[0]), rating_color(pair[1] - 1), "{pair:?}");
    }
    assert_eq!(rating_color(0), "");
    assert_eq!(rating_color(4000), rating_color(2800));
}

#[test]
fn painting_keeps_text() {
    let standings = standings();
    let mut cells = Layout::new(&standings, false).cells(&standings, &standings.rows[3]);
    let plain = text(&cells);
    for code in ["", "1"] {
        let painted = paint(&cells, code);
        assert_eq!(console::strip_ansi_codes(&painted), plain);
    }
    mark_rank(&mut cells, "★", "33");
    assert_eq!(text(&cells), plain.replacen(' ', "★", 1));
    // A rank that fills its column stays.
    cells[0].0 = "12345 ".into();
    mark_rank(&mut cells, "★", "33");
    assert!(text(&cells).starts_with("12345 "));
}

#[test]
fn scrolls() {
    let mut view = View {
        only_favorites: false,
        top: 0,
        bar: ScrollBar::default(),
    };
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
    let mut view = View {
        only_favorites: false,
        top: 9,
        bar: ScrollBar::default(),
    };
    let mut standings = standings();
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
    standings.rows = vec![row; 30];
    let mut view = View {
        only_favorites: false,
        top: 0,
        bar: ScrollBar::default(),
    };
    view.press(&Key::Char(CTRL_D), &standings, &account(), 10);
    assert_eq!(view.top, 5);
}

#[test]
fn uses_the_whole_window() {
    let mut view = View {
        only_favorites: false,
        top: 0,
        bar: ScrollBar::default(),
    };
    let standings = standings();
    let table = Layout::new(&standings, false)
        .header(&standings)
        .chars()
        .count();
    for (width, is_compact) in [(table + 3, false), (table + 2, true)] {
        let screen = draw(&mut view, &standings, (6, width));
        assert_eq!(screen[2].contains('✓'), is_compact, "{width}");
    }

    // The bar is the right border, and its neighbors count too.
    draw(&mut view, &standings, (7, 200));
    for (column, is_hit) in [(table + 1, true), (table + 3, true), (table + 4, false)] {
        let mouse = Mouse {
            action: Action::Press,
            row: 5,
            column,
        };
        assert_eq!(view.bar.handle(mouse).is_some(), is_hit, "{column}");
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
}
