use console::Key;

use super::{View, line};
use crate::judge::atcoder::{Account, Standings};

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

/// Lists what is on a screen with two rows per page, by the first word that is not a number.
fn users(view: &View) -> Vec<String> {
    let screen = view.draw("title", &standings(), &account(), (6, 200));
    let row = |line: &String| {
        let name = ["first", "friend", "third", "me"]
            .into_iter()
            .find(|name| line.contains(&format!(" {name} ")));
        name.unwrap().to_owned()
    };
    screen[2..screen.len() - 1].iter().map(row).collect()
}

#[test]
fn formats_row() {
    let standings = standings();
    let line = line(&standings, &standings.rows[3]);
    let words: Vec<_> = line.split_whitespace().collect();
    assert_eq!(
        words,
        ["4", "me", "300.50", "10:05+1", "1:23", "10:05+1", "-2?"]
    );
}

#[test]
fn turns_pages() {
    let mut view = View {
        only_favorites: false,
        page: 0,
    };
    let mut press = |key| {
        view.press(&key, &standings(), &account(), 2);
        users(&view)
    };
    // The user's own row is always on top.
    let first = ["me", "first", "friend"];
    let second = ["me", "third", "me"];
    assert_eq!(press(Key::ArrowLeft), first);
    assert_eq!(press(Key::ArrowRight), second);
    assert_eq!(press(Key::ArrowRight), second);
    assert_eq!(press(Key::Home), first);
    assert_eq!(press(Key::Char('m')), second);
    assert_eq!(press(Key::Char('f')), ["me", "friend", "me"]);
    assert_eq!(press(Key::Char('f')), first);
    assert_eq!(press(Key::End), second);
    assert_eq!(press(Key::PageUp), first);
}

#[test]
fn fits_screen() {
    let view = View {
        only_favorites: false,
        page: 9,
    };
    let mut standings = standings();
    let screen = view.draw("title", &standings, &account(), (5, 12));
    assert_eq!(screen.len(), 5);
    assert_eq!(screen[0], "page 4/4 of ");
    standings.rows.clear();
    let screen = view.draw("title", &standings, &account(), (5, 80));
    assert_eq!(screen[0], "page 1/1 of 0 users, title");
    assert!(screen[2].contains("not in the standings"));
}
