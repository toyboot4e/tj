use console::{measure_text_width, strip_ansi_codes};

use super::*;
use crate::testing::{selected, text};

fn draw(view: &mut View, size: (usize, usize)) -> Vec<String> {
    let lines = view.draw(size);
    let plain = lines.iter().map(|line| strip_ansi_codes(line).into_owned());
    plain.collect()
}

#[test]
fn moves_between_recordings() {
    let mut view = View::default();
    let screen = draw(&mut view, (20, 120));
    assert!(screen[2].starts_with("│ ❯ login "), "{screen:?}");
    assert!(
        screen[1].contains("┬── Save a session cookie"),
        "{screen:?}"
    );
    assert!(screen[2].contains("│ $ "), "{screen:?}");

    let first = text(&screen)[0].to_owned();
    let mut press = |key| {
        view.press(&key, 5);
        let screen = draw(&mut view, (10, 120));
        (selected(&screen).to_owned(), text(&screen)[0].to_owned())
    };
    let scrolled = press(Key::Char(' '));
    assert_eq!(scrolled.0, "login");
    assert_ne!(scrolled.1, first);
    assert_eq!(press(Key::Char('x')), scrolled);
    let (name, line) = press(Key::Char('j'));
    assert_eq!(name, "doctor");
    assert!(line.starts_with("$ "), "{line}");
    let last = press(Key::Char('G'));
    assert_ne!(last.0, "doctor");
    assert_eq!(press(Key::Char('j')), last);
    assert_eq!(press(Key::Char('g')).0, "login");
}

#[test]
fn fits_window() {
    let mut view = View::default();
    let mut previous = String::new();
    loop {
        let screen = draw(&mut view, (30, 120));
        let name = selected(&screen);
        if name == previous {
            break;
        }
        name.clone_into(&mut previous);
        for size in [(1, 1), (6, 60), (30, 120)] {
            let screen = view.draw(size);
            assert_eq!(screen.len(), size.0);
            let fits = |line: &String| measure_text_width(line) <= size.1;
            assert!(screen.iter().all(fits), "{size:?}: {screen:?}");
        }
        view.press(&Key::Char('j'), 5);
    }
}
