use super::*;
use crate::cli::screen::Action;

fn wrapped(line: &str, width: usize) -> Vec<String> {
    let mut lines = vec![];
    wrap(line, width, &mut lines);
    lines
}

#[test]
fn wraps_lines() {
    assert_eq!(wrapped("abcde", 4), ["abcd", "e"]);
    assert_eq!(wrapped("", 4), [""]);
    assert_eq!(wrapped("あいう", 4), ["あい", "う"]);
    // A character that is wider than the window must not loop forever.
    assert_eq!(wrapped("あい", 1), ["あ", "い"]);
}

#[test]
fn keeps_colors_of_wrapped_lines() {
    assert_eq!(
        wrapped("a\x1b[1m\x1b[31mbcd\x1b[0me", 2),
        ["a\x1b[1m\x1b[31mb\x1b[0m", "\x1b[1m\x1b[31mcd\x1b[0m", "e"]
    );
    let link = style::link("https://example.com", "abc");
    assert_eq!(wrapped(&link, 2), ["\x1b[4mab\x1b[0m", "\x1b[4mc\x1b[0m"]);
}

#[test]
fn drops_codes_that_move_the_cursor() {
    assert_eq!(wrapped("a\x1b[2J\x1b[3Ab", 4), ["ab"]);
}

#[test]
fn clicks_near_the_bar_scroll() {
    let list = List {
        names: vec!["a"],
        label_width: 0,
        selected: 0,
    };
    let frame = Frame {
        title: String::new(),
        headline: String::new(),
        keys: &[],
    };
    let mut columns = Columns {
        lines: vec![String::new(); 100],
        ..Columns::default()
    };
    let screen = columns.draw((13, 40), &list, |_| String::new(), &frame);
    let line = console::strip_ansi_codes(&screen[2]).into_owned();
    let bar = line.chars().position(|c| c == '┃').unwrap();
    let mut click = |column| {
        let action = Action::Press;
        columns.handle(Mouse {
            action,
            column,
            row: 11,
        })
    };
    assert!(!click(bar - 2));
    assert!(click(bar - 1));
    assert!(click(bar + 1));
    assert!(!click(bar + 2));
}
