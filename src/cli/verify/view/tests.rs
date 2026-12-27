use std::time::Duration;

use console::strip_ansi_codes;
use insta::assert_snapshot;
use regex::Regex;

use super::*;
use crate::{
    case::{Case, DEFAULT_FORMAT, Format},
    cli::screen::Action,
    testing::{fix_usage, stub},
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

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

fn with_fixed_usage(mut change: Change) -> Change {
    match &mut change {
        Change::FinishCase(_, state) => {
            if let State::Done(outcome) = &mut **state {
                fix_usage(&mut outcome.execution);
            }
        }
        Change::Log(text) => {
            let usage = Regex::new(r"\d+\.\d{3} s · \d+ MB").unwrap();
            *text = usage.replace_all(text, "0.012 s · 3 MB").into_owned();
        }
        _ => {}
    }
    change
}

/// Runs a solution on the inputs as a part of the file, and returns whether it is accepted.
fn run(view: &mut View<'_>, file: usize, title: &str, inputs: &[&str]) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let runner = Runner {
        title: title.into(),
        command: stub("run-stdin"),
        time_limit: Some(Duration::from_secs(60)),
        jobs: 2,
        ..Runner::default()
    };
    let (sender, events) = mpsc::channel();
    let reporter = Reporter(sender);
    reporter.start(file);
    let cases = cases(dir.path(), inputs);
    let result = reporter.run_cases(file, &runner, &cases, &Slots::new(2));
    drop(reporter);
    for event in events {
        if let Event::File(file, change) = event {
            view.update(file, with_fixed_usage(change));
        }
    }
    // Reads the texts while the files exist.
    draw(view, (30, 100));
    result.unwrap()
}

fn finish(view: &mut View<'_>, outcomes: &[Outcome]) {
    for (i, &outcome) in outcomes.iter().enumerate() {
        view.update(i, Change::Finish(outcome));
    }
}

fn draw(view: &mut View<'_>, size: (usize, usize)) -> Vec<String> {
    let lines = view.draw(size);
    let plain = lines.iter().map(|line| strip_ansi_codes(line).into_owned());
    plain.collect()
}

#[test]
fn shows_progress_and_the_first_failure() {
    let paths = paths(&["a.x", "b.x", "c.x"]);
    let mut view = View::new(&paths);
    assert_snapshot!(draw(&mut view, (10, 100)).join("\n"), @"
    0/3 files finished, 0 failed
    ╭───────────────┬── a.x is waiting ────────────────────────────────────────────────────────────────╮
    │ ❯   WJ  a.x   │                                                                                  │
    │     WJ  b.x   │                                                                                  │
    │     WJ  c.x   │                                                                                  │
    │               │                                                                                  │
    │               │                                                                                  │
    │               │                                                                                  │
    │               │                                                                                  │
    ╰─ j/k move  h/l fold  n/N failure  d diff  q quit  J/K file  space/^B page  ^D/^U half  g/G ends ─╯
    ");

    // What is running comes first until something fails.
    view.update(1, Change::Start);
    view.update(1, Change::Log("compiling\n".into()));
    view.message = "download: x".into();
    assert_snapshot!(draw(&mut view, (10, 100)).join("\n"), @"
    0/3 files finished, 0 failed · download: x
    ╭───────────────┬── b.x is running ────────────────────────────────────────────────────────────────╮
    │     WJ  a.x   │ compiling                                                                        │
    │ ❯   RUN b.x   │                                                                                  │
    │     WJ  c.x   │                                                                                  │
    │               │                                                                                  │
    │               │                                                                                  │
    │               │                                                                                  │
    │               │                                                                                  │
    ╰─ j/k move  h/l fold  n/N failure  d diff  q quit  J/K file  space/^B page  ^D/^U half  g/G ends ─╯
    ");

    assert!(!run(&mut view, 1, "b.x", &["print 1", "print 2"]));
    assert_eq!(view.selected(), (1, Some(1)));
    assert_snapshot!(draw(&mut view, (10, 100)).join("\n"), @"
    0/3 files finished, 1 failed · download: x
    ╭────────────────┬── ❌ WA b.in  0.012 s · 3 MB ───────────────────────────────────────────────────╮
    │     WJ  a.x    │ ── input                                                                        │
    │   ▾ RUN b.x    │ print 2                                                                         │
    │       AC  a.in │ ── output                                                                       │
    │ ❯     WA  b.in │ 2                                                                               │
    │     WJ  c.x    │ ── expected                                                                     │
    │                │ 1                                                                               │
    │                │                                                                                 │
    ╰─ j/k move  h/l fold  n/N failure  d diff  q quit  J/K file  space/^B page  ^D/^U half  g/G ends ─╯
    ");

    finish(&mut view, &[Outcome::Unchanged, Outcome::Failed]);
    assert!(!view.is_finished());
    let summary = view.summary();
    assert_eq!(summary.unchanged, [paths[0].clone()]);
    assert_eq!(summary.failed, [paths[1].clone()]);
    assert_eq!(summary.skipped, [paths[2].clone()]);
    view.update(2, Change::Finish(Outcome::Ignored));
    assert!(view.is_finished());
    assert_snapshot!(draw(&mut view, (10, 100)).join("\n"), @"
    1 verified (1 passed before), 1 failed, 1 ignored, 0 not run
    ╭────────────────┬── ❌ WA b.in  0.012 s · 3 MB ───────────────────────────────────────────────────╮
    │     AC  a.x    │ ── input                                                                        │
    │   ▾ WA  b.x    │ print 2                                                                         │
    │       AC  a.in │ ── output                                                                       │
    │ ❯     WA  b.in │ 2                                                                               │
    │     -   c.x    │ ── expected                                                                     │
    │                │ 1                                                                               │
    │                │                                                                                 │
    ╰─ j/k move  h/l fold  n/N failure  d diff  q quit  J/K file  space/^B page  ^D/^U half  g/G ends ─╯
    ");
}

#[test]
fn moves_in_the_tree() {
    let paths = paths(&["a.x", "b.x", "c.x", "d.x"]);
    let mut view = View::new(&paths);
    run(&mut view, 0, "a.x", &["print 1", "print 1"]);
    run(&mut view, 1, "b.x", &["print 2", "print 1", "print 2"]);
    let outcomes = [Outcome::Verified, Outcome::Failed, Outcome::CompileError];
    finish(&mut view, &outcomes);
    view.update(3, Change::Finish(Outcome::Unchanged));
    let char = Key::Char;
    for (key, expected) in [
        (char('N'), (1, Some(0))),
        (char('n'), (1, Some(2))),
        // This file failed without test cases.
        (char('n'), (2, None)),
        (char('n'), (2, None)),
        (char('l'), (2, None)),
        (char('N'), (1, Some(2))),
        (char('K'), (1, None)),
        (char('K'), (0, None)),
        (char('K'), (0, None)),
        // The first press opens the file, and the second one goes into it.
        (char('l'), (0, None)),
        (Key::ArrowRight, (0, Some(0))),
        (char('j'), (0, Some(1))),
        (char('j'), (1, None)),
        (char('k'), (0, Some(1))),
        (char('h'), (0, None)),
        (char('j'), (1, None)),
        (char('j'), (1, Some(0))),
        (char('J'), (2, None)),
        (char('J'), (3, None)),
        (char('J'), (3, None)),
        (char('g'), (0, None)),
        (char('G'), (3, None)),
        (char('x'), (3, None)),
        (char('k'), (2, None)),
        (char('k'), (1, Some(2))),
        (Key::ArrowLeft, (1, None)),
        (char('j'), (2, None)),
    ] {
        view.press(&key, 5);
        assert_eq!(view.selected(), expected, "{key:?}");
    }
}

#[test]
fn keeps_what_the_user_looks_at() {
    let paths = paths(&["a.x", "b.x"]);
    let mut view = View::new(&paths);
    let input = "print 2\n".repeat(50);
    run(&mut view, 1, "b.x", &[&input, "print 2"]);
    let screen = draw(&mut view, (10, 100));
    assert!(screen.iter().any(|line| line.ends_with('┃')), "{screen:?}");
    // The page starts below the title and a border.
    view.handle(Mouse {
        action: Action::WheelDown,
        row: 5,
        column: 5,
    });
    assert_eq!(view.columns.top, 3);
    run(&mut view, 0, "a.x", &["print 2"]);
    assert_eq!(view.selected(), (1, Some(0)));
    view.press(&Key::Char('d'), 7);
    assert_eq!(view.columns.top, 3);
    let key = view.key;
    let screen = draw(&mut view, (10, 100)).join("\n");
    assert!(screen.contains(" d outputs "), "{screen}");
    assert_ne!(view.key, key);
    // Another test case starts from its top.
    for key in ['j', 'n'] {
        view.chosen = Some((1, Some(0)));
        view.columns.top = 3;
        view.press(&Key::Char(key), 7);
        assert_eq!((view.selected(), view.columns.top), ((1, Some(1)), 0));
    }
}

#[test]
fn counts_finished_cases_of_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    view.chosen = Some((0, None));
    view.update(0, Change::Start);
    let runner = Runner {
        command: stub("run-stdin"),
        ..Runner::default()
    };
    let cases = cases(dir.path(), &["print 1", "print 1"]);
    let suite = Change::Suite(Box::new(runner.clone()), cases.clone());
    view.update(0, suite);
    let mut headlines = vec![draw(&mut view, (10, 100)).remove(1)];
    for (i, case) in cases.iter().enumerate() {
        view.update(0, Change::StartCase(i));
        let state = Box::new(State::run(&runner, case));
        view.update(0, Change::FinishCase(i, state));
        headlines.push(draw(&mut view, (10, 100)).remove(1));
    }
    view.update(0, Change::Finish(Outcome::Verified));
    headlines.push(draw(&mut view, (10, 100)).remove(1));
    let expected = [
        "┬── a.x is running · 0/2 cases ─",
        "┬── a.x is running · 1/2 cases ─",
        "┬── a.x is running · 2 cases ─",
        "┬── ✅ a.x passed · 2 cases ─",
    ];
    for (headline, expected) in headlines.iter().zip(expected) {
        assert!(headline.contains(expected), "{expected}: {headline}");
    }
}

#[test]
fn text_of_a_file_follows_its_test_cases() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(&["a.x"]);
    let runner = Runner {
        command: stub("run-stdin"),
        ..Runner::default()
    };
    let cases = cases(dir.path(), &["print 1"]);
    // Several things can happen before the screen is drawn again.
    for draws_between in [true, false] {
        let mut view = View::new(&paths);
        view.chosen = Some((0, None));
        let screen = draw(&mut view, (10, 100)).join("\n");
        assert!(!screen.contains("a.in"), "{screen}");
        let suite = Change::Suite(Box::new(runner.clone()), cases.clone());
        view.update(0, suite);
        if draws_between {
            let screen = draw(&mut view, (10, 100)).join("\n");
            assert!(screen.contains("│ WJ  a.in "), "{screen}");
        }
        let state = Box::new(State::run(&runner, &cases[0]));
        view.update(0, Change::FinishCase(0, state));
        let screen = draw(&mut view, (10, 100)).join("\n");
        assert!(screen.contains("│ AC  a.in "), "{screen}");
    }
}

#[test]
fn tells_environments_apart() {
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    assert!(run(&mut view, 0, "a.x, g++", &["print 1"]));
    assert!(!run(&mut view, 0, "a.x, clang++", &["print 1", "print 2"]));
    assert_eq!(view.selected(), (0, Some(2)));
    assert_snapshot!(draw(&mut view, (10, 100)).join("\n"), @"
    0/1 files finished, 1 failed
    ╭──────────────────────────┬── ❌ WA b.in · clang++  0.012 s · 3 MB ───────────────────────────────╮
    │   ▾ RUN a.x              │ ── input                                                              │
    │       AC  a.in · g++     │ print 2                                                               │
    │       AC  a.in · clang++ │ ── output                                                             │
    │ ❯     WA  b.in · clang++ │ 2                                                                     │
    │                          │ ── expected                                                           │
    │                          │ 1                                                                     │
    │                          │                                                                       │
    ╰─ j/k move  h/l fold  n/N failure  d diff  q quit  J/K file  space/^B page  ^D/^U half  g/G ends ─╯
    ");
    // The log sums up both.
    assert_snapshot!(strip_ansi_codes(&view.files[0].log), @"
    ━━ AC  AC × 1 · max 0.012 s · 3 MB · a.x, g++
    ━━ WA  AC × 1, WA × 1 · max 0.012 s · 3 MB · a.x, clang++
    ");
}

#[test]
fn shows_every_result_and_the_first_failure_of_a_file() {
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    view.update(0, Change::Log("compiling\n".into()));
    view.chosen = Some((0, None));
    run(&mut view, 0, "a.x", &["print 1", "print 2", "exit 3"]);
    assert_snapshot!(strip_ansi_codes(&view.columns.lines.join("\n")), @"
    compiling
    AC  a.in  0.012 s · 3 MB
    WA  b.in  0.012 s · 3 MB
    RE  c.in  0.012 s · 3 MB
    ━━ WA  AC × 1, WA × 1, RE × 1 · max 0.012 s · 3 MB · a.x

    ❌ WA b.in  0.012 s · 3 MB
    ── input
    print 2
    ── output
    2
    ── expected
    1
    ");

    let mut view = View::new(&paths);
    view.chosen = Some((0, None));
    view.press(&Key::Char('d'), 20);
    run(&mut view, 0, "a.x", &["print 2"]);
    assert_snapshot!(strip_ansi_codes(&view.columns.lines.join("\n")), @"
    WA  a.in  0.012 s · 3 MB
    ━━ WA  WA × 1 · max 0.012 s · 3 MB · a.x

    ❌ WA a.in  0.012 s · 3 MB
    ── input
    print 2
    ── diff  - expected  + output
    - 1
    + 2
    ");
}

#[test]
fn reports_errors() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    let (sender, events) = mpsc::channel();
    let reporter = Reporter(sender);
    let missing = Runner {
        command: vec!["/no/such/program".into()],
        ..Runner::default()
    };
    let slots = Slots::new(1);
    assert!(reporter.run_cases(0, &missing, &[], &slots).is_err());
    let cases = cases(dir.path(), &[""]);
    assert!(!reporter.run_cases(0, &missing, &cases, &slots).unwrap());
    drop(reporter);
    for event in events {
        if let Event::File(file, change) = event {
            view.update(file, change);
        }
    }
    let screen = draw(&mut view, (10, 100)).join("\n");
    assert!(screen.contains(" ERR a.in"), "{screen}");
    assert!(screen.contains("failed to run /no/such"), "{screen}");
}

#[test]
fn keeps_only_the_start_of_long_outputs() {
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    let long = format!("write {}", "x".repeat(SHORT_LIMIT + 1));
    run(&mut view, 0, "a.x", &[&long]);
    let stdout = |view: &View<'_>| match &view.files[0].cases[0].state {
        State::Done(outcome) => outcome.execution.stdout.len(),
        _ => 0,
    };
    // Failures are worth more, until they take too much memory.
    assert_eq!(stdout(&view), SHORT_LIMIT + 1);
    assert_eq!(view.kept, SHORT_LIMIT + 1);
    assert!(!view.files[0].cases[0].is_cut);

    // Short outputs of accepted solutions stay whole.
    let mut view = View::new(&paths);
    view.chosen = Some((0, Some(0)));
    run(&mut view, 0, "a.x", &["print 1"]);
    let lines = view.columns.lines.join("\n");
    assert!(!lines.contains("only the start"), "{lines}");

    for (length, is_cut) in [(SHORT_LIMIT, false), (SHORT_LIMIT + 1, true)] {
        let mut view = View::new(&paths);
        view.kept = TOTAL_LIMIT;
        let input = format!("write {}", "x".repeat(length));
        run(&mut view, 0, "a.x", &[&input]);
        assert_eq!(stdout(&view), SHORT_LIMIT);
        let lines = view.columns.lines.join("\n");
        let has_note = lines.contains("only the start of each output");
        assert_eq!(has_note, is_cut, "{length}: {lines}");
    }
}

#[test]
fn keeps_only_the_start_of_long_logs() {
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    let mut has_note = |text: String| {
        view.update(0, Change::Log(text));
        draw(&mut view, (10, 100));
        let last = view.columns.lines.last().unwrap();
        (last.contains("(the rest"), view.files[0].log.len())
    };
    assert_eq!(has_note("x".repeat(TEXT_LIMIT)), (false, TEXT_LIMIT));
    assert_eq!(has_note("x".into()), (true, TEXT_LIMIT + 1));
    assert_eq!(has_note("x".into()), (true, TEXT_LIMIT + 1));
}

#[test]
fn explains_files_without_output() {
    let paths = paths(&["a.x"]);
    for (outcome, headline, text) in [
        (Outcome::Unchanged, "✅ a.x passed before", "--force"),
        (Outcome::Skipped, "❌ a.x did not run", "time was up"),
        (Outcome::Ignored, "💡 a.x is ignored", ""),
        (Outcome::Verified, "✅ a.x passed", ""),
        (Outcome::Failed, "❌ a.x failed", ""),
        (Outcome::CompileError, "❌ CE a.x ", "CE  a.x"),
    ] {
        let mut view = View::new(&paths);
        finish(&mut view, &[outcome]);
        let screen = draw(&mut view, (10, 160));
        assert!(screen[1].contains(headline), "{screen:?}");
        assert!(screen[2].contains(text), "{screen:?}");
    }
}

#[test]
fn fits_window() {
    let paths = paths(&["long/あ/path/to/some.test.x", "b.x"]);
    let mut view = View::new(&paths);
    run(&mut view, 0, "", &["print あ\tい", "print 1"]);
    for size in [(1, 1), (3, 5), (5, 12), (6, 60), (30, 200)] {
        let screen = view.draw(size);
        assert_eq!(screen.len(), size.0);
        let fits = |line: &String| measure_text_width(line) <= size.1;
        assert!(screen.iter().all(fits), "{size:?}: {screen:?}");
    }
}

#[test]
fn names_of_files_take_up_to_half_of_the_window() {
    let paths = paths(&["library/data-structure/segment_tree.test.x"]);
    let mut view = View::new(&paths);
    let screen = draw(&mut view, (10, 60));
    let row = "│ ❯   WJ  …e/segment_tree.test.x │";
    assert!(screen[2].starts_with(row), "{screen:?}");
}

#[test]
fn cuts_the_start_of_paths() {
    assert_eq!(end_of("dir/a.x", 7), "dir/a.x");
    assert_eq!(end_of("dir/a.x", 6), "…r/a.x");
    assert_eq!(end_of("あい.x", 5), "…い.x");
    assert_eq!(end_of("abc", 1), "…");
    assert_eq!(end_of("abc", 0), "…");
}
