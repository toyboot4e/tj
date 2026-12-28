use std::time::Duration;

use console::strip_ansi_codes;
use insta::assert_snapshot;
use regex::Regex;

use super::*;
use crate::{
    case::{Case, DEFAULT_FORMAT, Format},
    cli::screen::Action,
    testing::{fix_usage, stub, text},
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
    run_in(
        tempfile::tempdir().unwrap().path(),
        view,
        file,
        title,
        inputs,
    )
}

/// Does the same as [`run`], but keeps the test cases in a new directory, as texts are read when they
/// are shown.
fn run_in(dir: &Path, view: &mut View<'_>, file: usize, title: &str, inputs: &[&str]) -> bool {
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
    let cases = cases(dir, inputs);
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

/// Returns the row with the cursor, with the file before a test case, without the results.
fn selected(view: &mut View<'_>) -> String {
    let screen = draw(view, (30, 100));
    let mut file = String::new();
    for row in &screen[2..] {
        let cell = row.split(['│', '┃']).nth(1).unwrap();
        let name = cell.split_whitespace().last().unwrap();
        let is_file = Path::new(name).extension().is_some_and(|ext| ext == "x");
        if is_file {
            name.clone_into(&mut file);
        }
        if cell.contains('❯') {
            return if is_file {
                file
            } else {
                format!("{file} {name}")
            };
        }
    }
    unreachable!("{screen:?}");
}

fn wheel_down(view: &mut View<'_>) {
    view.handle(Mouse {
        action: Action::WheelDown,
        row: 5,
        column: 5,
    });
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
        (char('N'), "b.x a.in"),
        (char('n'), "b.x c.in"),
        // This file failed without test cases.
        (char('n'), "c.x"),
        (char('n'), "c.x"),
        (char('l'), "c.x"),
        (char('N'), "b.x c.in"),
        (char('K'), "b.x"),
        (char('K'), "a.x"),
        (char('K'), "a.x"),
        // The first press opens the file, and the second one goes into it.
        (char('l'), "a.x"),
        (Key::ArrowRight, "a.x a.in"),
        (char('j'), "a.x b.in"),
        (char('j'), "b.x"),
        (char('k'), "a.x b.in"),
        (char('h'), "a.x"),
        (char('j'), "b.x"),
        (char('j'), "b.x a.in"),
        (char('J'), "c.x"),
        (char('J'), "d.x"),
        (char('J'), "d.x"),
        (char('g'), "a.x"),
        (char('G'), "d.x"),
        (char('x'), "d.x"),
        (char('k'), "c.x"),
        (char('k'), "b.x c.in"),
        (Key::ArrowLeft, "b.x"),
        (char('j'), "c.x"),
    ] {
        view.press(&key, 5);
        assert_eq!(selected(&mut view), expected, "{key:?}");
    }
}

#[test]
fn keeps_what_the_user_looks_at() {
    let paths = paths(&["a.x", "b.x"]);
    let mut view = View::new(&paths);
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let input: Vec<_> = (0..50).map(|i| format!("print {i}")).collect();
    let input = input.join("\n");
    run_in(dirs[1].path(), &mut view, 1, "b.x", &[input.as_str(); 2]);
    let first_line = |view: &mut View<'_>| {
        let screen = draw(view, (10, 100));
        assert!(screen.iter().any(|line| line.ends_with('┃')), "{screen:?}");
        text(&screen)[0].to_owned()
    };
    assert_eq!(first_line(&mut view), "── input");
    wheel_down(&mut view);
    assert_eq!(first_line(&mut view), "print 2");
    run_in(dirs[0].path(), &mut view, 0, "a.x", &["print 2"]);
    assert_eq!(selected(&mut view), "b.x a.in");
    assert_eq!(first_line(&mut view), "print 2");

    view.press(&Key::Char('d'), 7);
    assert_eq!(first_line(&mut view), "print 2");
    let screen = draw(&mut view, (100, 100)).join("\n");
    assert!(screen.contains(" d outputs "), "{screen}");
    assert!(screen.contains("── diff "), "{screen}");
    // Another test case starts from its top.
    for key in ['j', 'n'] {
        view.press(&Key::Char(key), 7);
        assert_eq!(selected(&mut view), "b.x b.in");
        assert_eq!(first_line(&mut view), "── input");
        view.press(&Key::Char('k'), 7);
        first_line(&mut view);
        wheel_down(&mut view);
        assert_eq!(first_line(&mut view), "print 2");
    }
}

#[test]
fn counts_finished_cases_of_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    view.press(&Key::Char('g'), 7);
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
        view.press(&Key::Char('g'), 7);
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
    let dirs = [tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap()];
    let gcc = ["print 1"];
    assert!(run_in(dirs[0].path(), &mut view, 0, "a.x, g++", &gcc));
    let clang = ["print 1", "print 2"];
    assert!(!run_in(
        dirs[1].path(),
        &mut view,
        0,
        "a.x, clang++",
        &clang
    ));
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
    // The text of the file sums up both.
    view.press(&Key::Char('K'), 7);
    assert_snapshot!(text(&draw(&mut view, (30, 120))).join("\n"), @"
    AC  a.in  0.012 s · 3 MB
    ━━ AC  AC × 1 · max 0.012 s · 3 MB · a.x, g++
    AC  a.in  0.012 s · 3 MB
    WA  b.in  0.012 s · 3 MB
    ━━ WA  AC × 1, WA × 1 · max 0.012 s · 3 MB · a.x, clang++

    ❌ WA b.in · clang++  0.012 s · 3 MB
    ── input
    print 2
    ── output
    2
    ── expected
    1
    ");
}

#[test]
fn shows_every_result_and_the_first_failure_of_a_file() {
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    view.update(0, Change::Log("compiling\n".into()));
    view.press(&Key::Char('g'), 7);
    run(&mut view, 0, "a.x", &["print 1", "print 2", "exit 3"]);
    assert_snapshot!(text(&draw(&mut view, (30, 100))).join("\n"), @"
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
    view.press(&Key::Char('g'), 7);
    view.press(&Key::Char('d'), 20);
    run(&mut view, 0, "a.x", &["print 2"]);
    assert_snapshot!(text(&draw(&mut view, (30, 100))).join("\n"), @"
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
    let paths = paths(&["a.x", "b.x"]);
    // Returns how much of an output of the length is shown, and whether there is a note about it.
    let shown = |view: &mut View<'_>, length: usize| {
        let input = format!("write {}", "x".repeat(length));
        let dir = tempfile::tempdir().unwrap();
        run_in(dir.path(), view, 1, "b.x", &[&input]);
        let screen = draw(view, (100, 200));
        let text = text(&screen);
        let start = text.iter().position(|line| *line == "── output").unwrap();
        let output = text[start + 1..]
            .iter()
            .take_while(|line| !line.starts_with("── "));
        let has_note = text
            .iter()
            .any(|line| line.contains("only the start of each output"));
        (output.map(|line| line.len()).sum::<usize>(), has_note)
    };
    // Failures are worth more, until they take too much memory.
    assert_eq!(shown(&mut View::new(&paths), 4097), (4097, false));

    let dir = tempfile::tempdir().unwrap();
    let runner = Runner {
        command: stub("print 2"),
        ..Runner::default()
    };
    let cases = cases(dir.path(), &[""]);
    let full = || {
        let mut view = View::new(&paths);
        view.press(&Key::Char('J'), 7);
        let mut outcome = runner.run_case(&cases[0]).unwrap();
        outcome.execution.stdout = vec![0; 256 << 20];
        let suite = Change::Suite(Box::new(runner.clone()), cases.clone());
        view.update(0, suite);
        view.update(0, Change::FinishCase(0, Box::new(State::Done(outcome))));
        view
    };
    assert_eq!(shown(&mut full(), 4096), (4096, false));
    assert_eq!(shown(&mut full(), 4097), (4096, true));
}

#[test]
fn keeps_only_the_start_of_long_logs() {
    let paths = paths(&["a.x"]);
    let mut view = View::new(&paths);
    let mut has_note = |log: String| {
        view.update(0, Change::Log(log));
        draw(&mut view, (10, 100));
        (0..10_000).for_each(|_| view.press(&Key::PageDown, 7));
        let screen = draw(&mut view, (10, 100));
        *text(&screen).last().unwrap() == "(the rest is not shown)"
    };
    assert!(!has_note("x".repeat(1 << 20)));
    assert!(has_note("x".into()));
    assert!(has_note("x".into()));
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
    let screen = draw(&mut view, (10, 120));
    let row = "│ ❯   WJ  library/data-structure/segment_tree.test.x ";
    assert!(screen[2].starts_with(row), "{screen:?}");
}
