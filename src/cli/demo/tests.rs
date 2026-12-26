use console::{measure_text_width, strip_ansi_codes};

use super::*;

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

    view.press(&Key::Char(' '), 5);
    assert_eq!(view.columns.top, 5);
    view.press(&Key::Char('x'), 5);
    assert_eq!((view.selected, view.columns.top), (0, 5));
    view.press(&Key::Char('j'), 5);
    assert_eq!((view.selected, view.columns.top), (1, 0));
    let screen = draw(&mut view, (20, 120));
    assert!(screen[3].starts_with("│ ❯ doctor "), "{screen:?}");
    view.press(&Key::Char('G'), 5);
    assert_eq!(view.selected, RECORDINGS.len() - 1);
}

#[test]
fn fits_window() {
    let mut view = View::default();
    for selected in 0..RECORDINGS.len() {
        view.selected = selected;
        for size in [(1, 1), (6, 60), (30, 120)] {
            let screen = view.draw(size);
            assert_eq!(screen.len(), size.0);
            let fits = |line: &String| measure_text_width(line) <= size.1;
            assert!(screen.iter().all(fits), "{size:?}: {screen:?}");
        }
    }
}
