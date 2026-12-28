use std::{fs, path::Path, time::Duration};

use console::measure_text_width;
use insta::assert_snapshot;

use super::*;
use crate::{
    case::{Case, DEFAULT_FORMAT, Format},
    cli::screen::{CTRL_B, CTRL_D, CTRL_E, CTRL_F, CTRL_Q, CTRL_U, CTRL_Y},
    testing::{fix_usage, selected, stub, text},
};

/// Creates cases with the inputs, all of which expect `1`.
fn cases(dir: &Path, inputs: &[&str]) -> Vec<CaseFiles> {
    let format = Format::new(DEFAULT_FORMAT).unwrap();
    for (name, input) in ('a'..).zip(inputs) {
        let case = Case {
            name: name.into(),
            input: (*input).into(),
            output: "1\n".into(),
        };
        format.write(dir, &case).unwrap();
    }
    format.find(dir).unwrap()
}

fn finish(view: &mut View<'_>, i: usize) {
    let mut state = State::run(view.runner, &view.cases[i]);
    if let State::Done(outcome) = &mut state {
        fix_usage(&mut outcome.execution);
    }
    view.update(i, state);
}

fn draw(view: &mut View<'_>, size: (usize, usize)) -> Vec<String> {
    let lines = view.draw(size);
    let plain = lines.iter().map(|line| strip_ansi_codes(line).into_owned());
    plain.collect()
}

fn runner(command: Vec<String>) -> Runner {
    Runner {
        title: "stub".into(),
        command,
        time_limit: Some(Duration::from_secs(60)),
        ..Runner::default()
    }
}

#[test]
fn shows_progress_and_the_first_failure() {
    let dir = tempfile::tempdir().unwrap();
    let cases = cases(dir.path(), &["print 1", "warn why print 2", "exit 1"]);
    let runner = runner(stub("run-stdin"));
    let mut view = View::new(&runner, &cases);
    view.update(0, State::Running);
    assert_snapshot!(draw(&mut view, (11, 80)).join("\n"), @"
    0/3 finished, 0 failed
    ╭────────────┬── a.in is running ──────────────────────────────────────────────╮
    │ ❯ WJ  a.in │                                                                 │
    │   WJ  b.in │                                                                 │
    │   WJ  c.in │                                                                 │
    │            │                                                                 │
    │            │                                                                 │
    │            │                                                                 │
    │            │                                                                 │
    │            │                                                                 │
    ╰─ j/k case  n/N failure  d diff  q quit  space/^B page  ^D/^U half  g/G ends ─╯
    ");

    finish(&mut view, 2);
    assert_eq!(selected(&draw(&mut view, (11, 80))), "c.in");
    finish(&mut view, 1);
    assert_snapshot!(draw(&mut view, (11, 80)).join("\n"), @"
    2/3 finished, 2 failed
    ╭────────────┬── ❌ WA b.in  0.012 s · 3 MB ───────────────────────────────────╮
    │   WJ  a.in │ ── input                                                        │
    │ ❯ WA  b.in │ warn why print 2                                                │
    │   RE  c.in │ ── output                                                       │
    │            │ 2                                                               │
    │            │ ── expected                                                     │
    │            │ 1                                                               │
    │            │ ── stderr                                                       │
    │            │ why                                                             │
    ╰─ j/k case  n/N failure  d diff  q quit  space/^B page  ^D/^U half  g/G ends ─╯
    ");
    assert!(!view.is_finished());

    finish(&mut view, 0);
    assert_snapshot!(draw(&mut view, (11, 80))[0], @"━━ WA  AC × 1, WA × 1, RE × 1 · max 0.012 s · 3 MB · stub");
    assert!(view.is_finished());
    assert!(!view.result().unwrap());
}

#[test]
fn moves_between_cases() {
    let dir = tempfile::tempdir().unwrap();
    let inputs = ["print 1", "print 2", "print 1", "print 2", "print 1"];
    let cases = cases(dir.path(), &inputs);
    let runner = runner(stub("run-stdin"));
    let mut view = View::new(&runner, &cases);
    (0..cases.len()).for_each(|i| finish(&mut view, i));
    draw(&mut view, (20, 80));
    for (key, expected) in [
        (Key::Char('N'), 1),
        (Key::Char('n'), 3),
        (Key::Char('n'), 3),
        (Key::Char('j'), 4),
        (Key::ArrowDown, 4),
        (Key::Char('N'), 3),
        (Key::Char('k'), 2),
        (Key::Char('g'), 0),
        (Key::ArrowUp, 0),
        (Key::Char('G'), 4),
        (Key::Home, 0),
        (Key::End, 4),
        (Key::Char('x'), 4),
    ] {
        view.press(&key, 5);
        let expected = ["a.in", "b.in", "c.in", "d.in", "e.in"][expected];
        assert_eq!(selected(&draw(&mut view, (20, 80))), expected, "{key:?}");
    }
    // The list scrolls to the chosen case.
    let screen = draw(&mut view, (4, 80));
    assert!(screen[2].starts_with("│ ❯ AC  e"), "{screen:?}");
}

#[test]
fn scrolls_text() {
    let dir = tempfile::tempdir().unwrap();
    let input: Vec<_> = (0..100).map(|i| i.to_string()).collect();
    let cases = cases(dir.path(), &[input.join("\n").as_str(); 2]);
    let runner = runner(stub("print 2"));
    let mut view = View::new(&runner, &cases);
    finish(&mut view, 0);
    // The title of the input comes before the line with 0.
    assert_eq!(text(&draw(&mut view, (13, 80)))[..2], ["── input", "0"]);
    for (key, expected) in [
        (Key::Char('x'), "── input"),
        (Key::Char(CTRL_U), "── input"),
        (Key::Char(' '), "9"),
        (Key::Char(CTRL_F), "19"),
        (Key::PageDown, "29"),
        (Key::Char(CTRL_D), "34"),
        (Key::Char(CTRL_U), "29"),
        (Key::Char(CTRL_B), "19"),
        (Key::PageUp, "9"),
        (Key::Char(CTRL_E), "10"),
        (Key::Char(CTRL_E), "11"),
        (Key::Char(CTRL_Y), "10"),
        (Key::Char(CTRL_Q), "9"),
    ] {
        view.press(&key, 10);
        let screen = draw(&mut view, (13, 80));
        assert_eq!(text(&screen)[0], expected, "{key:?}");
    }
    let screen = draw(&mut view, (13, 80));
    assert!(screen.iter().any(|line| line.ends_with(" ┃")));
    (0..20).for_each(|_| view.press(&Key::PageDown, 10));
    let end = [
        "95",
        "96",
        "97",
        "98",
        "99",
        "── output",
        "2",
        "── expected",
        "1",
    ];
    assert!(text(&draw(&mut view, (13, 80))).ends_with(&end));
    // Another case starts from its top, but keys that stay on a case don't scroll it.
    view.press(&Key::Char('k'), 10);
    assert!(text(&draw(&mut view, (13, 80))).ends_with(&end));
    finish(&mut view, 1);
    view.press(&Key::Char('j'), 10);
    assert_eq!(text(&draw(&mut view, (13, 80)))[..2], ["── input", "0"]);
}

#[test]
fn fits_window() {
    let dir = tempfile::tempdir().unwrap();
    let cases = cases(
        dir.path(),
        &["あ\tx\u{1b}[2Jy\u{7}い".repeat(50).as_str(), ""],
    );
    let runner = runner(stub("print 2"));
    let mut view = View::new(&runner, &cases);
    finish(&mut view, 0);
    for size in [(1, 1), (3, 5), (5, 12), (6, 60), (30, 200)] {
        let screen = view.draw(size);
        assert_eq!(screen.len(), size.0);
        let fits = |line: &String| measure_text_width(line) <= size.1;
        assert!(screen.iter().all(fits), "{size:?}: {screen:?}");
        let has_control = |line: &String| strip_ansi_codes(line).chars().any(char::is_control);
        assert!(!screen.iter().any(has_control), "{size:?}: {screen:?}");
    }
}

#[test]
fn shows_errors() {
    let dir = tempfile::tempdir().unwrap();
    let cases = cases(dir.path(), &[""]);
    let missing = runner(vec!["/no/such/program".into()]);
    let mut view = View::new(&missing, &cases);
    finish(&mut view, 0);
    let screen = draw(&mut view, (10, 80));
    assert_eq!(screen[0], "1/1 finished, 1 failed");
    assert!(screen[3].contains("failed to run /no/such"), "{screen:?}");
    assert!(view.result().is_err());

    let runner = runner(stub("print 1"));
    let mut view = View::new(&runner, &cases);
    finish(&mut view, 0);
    fs::remove_file(&cases[0].input).unwrap();
    let screen = draw(&mut view, (10, 80));
    assert!(screen[3].contains("failed to read"), "{screen:?}");
    assert!(view.result().unwrap());
    assert!(show(&runner, &[]).is_err());
}

#[test]
fn list_leaves_room_and_centers_the_chosen_case() {
    let dir = tempfile::tempdir().unwrap();
    let mut cases = cases(dir.path(), &[""; 20]);
    cases[0].file = "long".repeat(20);
    let runner = Runner::default();
    let mut view = View::new(&runner, &cases);
    (0..10).for_each(|_| view.press(&Key::Char('j'), 10));
    // Below the borders, five cases are above the chosen one and four below it. The list takes up to
    // half of the window.
    assert_snapshot!(draw(&mut view, (13, 80)).join("\n"), @"
    0/20 finished, 0 failed
    ╭──────────────────────────────────────────┬── k.in is waiting ────────────────╮
    │   WJ  f.in                               │                                   │
    │   WJ  g.in                               │                                   │
    │   WJ  h.in                               │                                   │
    │   WJ  i.in                               │                                   │
    │   WJ  j.in                               │                                   │
    │ ❯ WJ  k.in                               │                                   │
    │   WJ  l.in                               │                                   │
    │   WJ  m.in                               │                                   │
    │   WJ  n.in                               │                                   │
    │   WJ  o.in                               │                                   │
    ╰─ j/k case  n/N failure  d diff  q quit  space/^B page  ^D/^U half  g/G ends ─╯
    ");
}

#[test]
fn tells_if_text_is_cut() {
    let runner = runner(stub("cat"));
    for (output, is_cut) in [
        ("x".repeat(1 << 20), false),
        ("x".repeat((1 << 20) + 1), true),
        // The limit is in the middle of a character.
        ("あ".repeat(350_000), true),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let cases = cases(dir.path(), &[&output]);
        let mut view = View::new(&runner, &cases);
        finish(&mut view, 0);
        draw(&mut view, (10, 80));
        (0..10_000).for_each(|_| view.press(&Key::PageDown, 7));
        let screen = draw(&mut view, (10, 80));
        let mut end = text(&screen);
        assert_eq!(end.split_off(end.len() - 2), ["── expected", "1"]);
        let last = end.pop().unwrap();
        assert_eq!(last == "(the rest is not shown)", is_cut, "{last}");
        let is_whole = |line: &&str| output.contains(line);
        assert!(end.iter().all(is_whole), "{end:?}");
    }
}

#[test]
fn drops_colors_of_solutions() {
    let dir = tempfile::tempdir().unwrap();
    let cases = cases(dir.path(), &[""]);
    let runner = runner(stub("print \x1b[31mred\x1b[0m"));
    let mut view = View::new(&runner, &cases);
    finish(&mut view, 0);
    let screen = view.draw((10, 80));
    let line = screen.iter().find(|line| line.contains("red")).unwrap();
    assert!(!line.contains("\x1b[31m"), "{line:?}");
}

#[test]
fn toggles_diff() {
    let dir = tempfile::tempdir().unwrap();
    let cases = cases(dir.path(), &["print 2", "print 3"]);
    let mut runner = runner(stub("run-stdin"));
    for is_requested in [false, true] {
        if is_requested {
            runner.display = Display::Diff;
        }
        let mut view = View::new(&runner, &cases);
        finish(&mut view, 1);
        for is_diff in [is_requested, !is_requested, is_requested] {
            let screen = draw(&mut view, (20, 80)).join("\n");
            assert_eq!(screen.contains("── diff "), is_diff, "{screen}");
            assert_eq!(screen.contains("── expected "), !is_diff, "{screen}");
            let hint = if is_diff { " d outputs " } else { " d diff " };
            assert!(screen.contains(hint), "{screen}");
            view.press(&Key::Char('d'), 10);
        }
        // An earlier failure does not replace the case that the user looks at.
        finish(&mut view, 0);
        assert_eq!(selected(&draw(&mut view, (20, 80))), "b.in");
    }
}
