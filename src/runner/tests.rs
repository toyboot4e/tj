use std::{fs, sync::Mutex};

use insta::assert_snapshot;
use regex::Regex;

use super::*;
use crate::{
    case::{Case, DEFAULT_FORMAT},
    testing::stub,
};

/// Runs a test case, and returns its verdict and the report without colors and measurements.
fn verdict(runner: &Runner, input: &str, output: Option<&str>) -> (Verdict, String) {
    let dir = tempfile::tempdir().unwrap();
    let format = Format::new(DEFAULT_FORMAT).unwrap();
    let case = Case {
        name: "a".into(),
        input: input.into(),
        output: output.unwrap_or_default().into(),
    };
    format.write(dir.path(), &case).unwrap();
    if output.is_none() {
        fs::remove_file(dir.path().join("a.out")).unwrap();
    }
    let (cases, _) = load(dir.path(), &format).unwrap();
    let verdict = runner.run_case(&cases[0]).unwrap().verdict;

    let log = Mutex::new(String::new());
    let write = |text: &str| log.lock().unwrap().push_str(text);
    let is_accepted = runner.run_in(&cases, &Slots::new(1), &write).unwrap();
    assert_eq!(is_accepted, verdict == Verdict::Accepted);
    let log = log.into_inner().unwrap();
    // Reports are colored when the tests run in a terminal.
    let color = Regex::new(r"\x1b\[[\d;]+m").unwrap();
    let log = color.replace_all(&log, "");
    let usage = Regex::new(r"\d+\.\d{3} s · \d+ MB").unwrap();
    let log = usage.replace_all(&log, "[usage]");
    let (report, _) = log.split_once("━━").unwrap();
    (verdict, report.to_owned())
}

/// Returns the text of a section of a report.
fn section(report: &str, title: &str) -> String {
    let (_, rest) = report.split_once(&format!("── {title}\n")).unwrap();
    rest.split("── ").next().unwrap().to_owned()
}

/// Returns the lines from 0 to 99, or fewer.
fn lines(count: usize) -> String {
    (0..count).fold(String::new(), |text, i| text + &i.to_string() + "\n")
}

#[test]
fn verdicts() {
    let runner = |steps| Runner {
        command: stub(steps),
        ..Runner::default()
    };
    let check = |runner: &Runner| verdict(runner, "21\n", Some("42\n")).0;

    assert_eq!(check(&runner("multiply 2")), Verdict::Accepted);
    assert_eq!(check(&runner("print 41")), Verdict::WrongAnswer);
    assert_eq!(check(&runner("print 42 exit 1")), Verdict::RuntimeError);
    let slow = Runner {
        time_limit: Some(Duration::from_millis(100)),
        ..runner("print 42 sleep 30")
    };
    assert_eq!(check(&slow), Verdict::TimeLimitExceeded);
    let heavy = Runner {
        memory_limit: Some(0),
        ..runner("print 42")
    };
    assert_eq!(check(&heavy), Verdict::MemoryLimitExceeded);
    let light = Runner {
        memory_limit: Some(1000),
        ..runner("print 42")
    };
    assert_eq!(check(&light), Verdict::Accepted);
}

#[test]
fn checker_decides() {
    let runner = Runner {
        command: stub("print 1"),
        checker: Some(stub("check 312")),
        ..Runner::default()
    };
    let (accepted, _) = verdict(&runner, "3\n", Some("2\n"));
    assert_eq!(accepted, Verdict::Accepted);
    let (wrong, report) = verdict(&runner, "4\n", Some("2\n"));
    assert_eq!(wrong, Verdict::WrongAnswer);
    assert!(report.contains("judged"), "{report}");
}

#[test]
fn reports() {
    let mut runner = Runner {
        command: stub("print wrong"),
        ..Runner::default()
    };
    let (_, report) = verdict(&runner, "question\n", Some("right\n"));
    assert_snapshot!(report, @"
    ❌ WA a.in  [usage]
    ── input
    question
    ── output
    wrong
    ── expected
    right
    ");
    runner.display = Display::Diff;
    let (_, report) = verdict(&runner, "question\n", Some("right\n"));
    assert_snapshot!(report, @"
    ❌ WA a.in  [usage]
    ── input
    question
    ── diff  - expected  + output
    - right
    + wrong
    ");
    runner.silent = true;
    let (_, report) = verdict(&runner, "question\n", Some("right\n"));
    assert_snapshot!(report, @"❌ WA a.in  [usage]");

    runner.silent = false;
    let (status, report) = verdict(&runner, "question\n", None);
    assert_eq!(status, Verdict::Accepted);
    assert_snapshot!(report, @"
    ✅ AC a.in  [usage]
    ── input
    question
    ── output
    wrong
    ");
}

#[test]
fn reports_stderr_even_if_accepted() {
    let mut runner = Runner {
        command: stub("warn debug print 1"),
        ..Runner::default()
    };
    let (status, report) = verdict(&runner, "", Some("1\n"));
    assert_eq!(status, Verdict::Accepted);
    assert_snapshot!(report, @"
    ✅ AC a.in  [usage]
    ── stderr
    debug
    ");
    let (_, report) = verdict(&runner, "", Some("2\n"));
    assert_snapshot!(report, @"
    ❌ WA a.in  [usage]
    ── input

    ── output
    1
    ── expected
    2
    ── stderr
    debug
    ");
    runner.silent = true;
    let (_, report) = verdict(&runner, "", Some("1\n"));
    assert_snapshot!(report, @"✅ AC a.in  [usage]");
}

#[test]
fn reports_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let format = Format::new(DEFAULT_FORMAT).unwrap();
    // The first case takes the longest.
    for (name, steps) in [("a", "sleep 1 warn a"), ("b", "warn b"), ("c", "warn c")] {
        let case = Case {
            name: name.into(),
            input: steps.into(),
            output: vec![],
        };
        format.write(dir.path(), &case).unwrap();
    }
    let (cases, _) = load(dir.path(), &format).unwrap();
    let runner = Runner {
        command: stub("run-stdin"),
        jobs: 3,
        ..Runner::default()
    };
    let log = Mutex::new(String::new());
    let slots = Slots::new(3);
    let write = |text: &str| log.lock().unwrap().push_str(text);
    assert!(runner.run_in(&cases, &slots, &write).unwrap());
    let log = log.into_inner().unwrap();
    let errors: Vec<_> = log.lines().filter(|line| line.len() == 1).collect();
    assert_eq!(errors, ["a", "b", "c"], "{log}");
}

#[test]
fn shows_long_texts_in_full_only_if_asked() {
    let input = "x".repeat(201);
    for (display, is_full) in [(Display::Summary, false), (Display::All, true)] {
        let runner = Runner {
            command: stub("print wrong"),
            display,
            ..Runner::default()
        };
        let (_, report) = verdict(&runner, &input, Some("right\n"));
        assert_eq!(report.contains(&input), is_full, "{report}");
    }
}

#[test]
fn no_cases() {
    assert!(Runner::default().run(&[]).is_err());
}

#[test]
fn shortens() {
    let runner = Runner {
        command: stub("print 1"),
        ..Runner::default()
    };
    let shorten = |text: &str| section(&verdict(&runner, text, None).1, "input");
    assert_eq!(shorten(&lines(30)), lines(30));
    let short = shorten(&lines(100));
    assert_eq!(short.lines().count(), 31);
    assert!(short.contains("19\n... (70 lines)\n90\n"), "{short}");
    let line = "あ".repeat(200);
    assert_eq!(shorten(&line), format!("{line}\n"));
    assert_eq!(shorten(&format!("{line}い")), format!("{line}...\n"));
}

#[test]
fn shortens_around_the_mismatch() {
    // Without an exact comparison, no diff replaces the output.
    let runner = Runner {
        command: stub("cat"),
        comparator: Comparator {
            error: Some(0.1),
            ..Comparator::default()
        },
        ..Runner::default()
    };
    let at = |line: usize| {
        let mut expected: Vec<_> = (0..=line.max(99)).map(|i| i.to_string()).collect();
        expected[line] = "x".into();
        let expected = expected.join("\n") + "\n";
        section(&verdict(&runner, &lines(100), Some(&expected)).1, "output")
    };
    let start = at(19);
    assert!(start.contains("19\n... (70 lines)\n90\n"), "{start}");
    let middle = at(50);
    assert!(middle.starts_with("... (35 lines)\n35\n"), "{middle}");
    assert!(middle.ends_with("\n64\n... (35 lines)\n"), "{middle}");
    // The text can end before the mismatch.
    for line in [99, 100] {
        let end = at(line);
        assert!(end.starts_with("... (70 lines)\n70\n"), "{end}");
        assert!(end.ends_with("\n99\n"), "{end}");
    }

    let runner = Runner {
        comparator: Comparator::default(),
        ..runner
    };
    let line = "a".repeat(300) + "b" + &"c".repeat(300);
    let column = |column| {
        let expected = format!("{}x\n", &line[..column]);
        let input = format!("{line}\n");
        section(&verdict(&runner, &input, Some(&expected)).1, "output")
    };
    assert_eq!(column(199), format!("{}...\n", "a".repeat(200)));
    assert_eq!(column(200), format!("...{}...\n", "a".repeat(200)));
    let expected = format!("...{}b{}...\n", "a".repeat(100), "c".repeat(99));
    assert_eq!(column(300), expected);
}

#[test]
fn shows_helpful_diffs() {
    let exact = Comparator::default();
    let diff = |comparator, output: &str, expected: &str| {
        let runner = Runner {
            command: stub("cat"),
            comparator,
            ..Runner::default()
        };
        let (_, report) = verdict(&runner, output, Some(expected));
        let (_, diff) = report.split_once("── diff  - expected  + output\n")?;
        Some(diff.to_owned())
    };
    let found = diff(exact, "1\r\n2\r\n4\r\n", "1\n2\n3\n").unwrap();
    assert_eq!(found, "  1\n  2\n- 3\n+ 4\n");
    assert_eq!(diff(exact, "1\n2\n", "1\n2\n3\n"), None);
    assert_eq!(diff(exact, "1\n2\n3\n", "1\n2\n"), None);
    assert_eq!(diff(exact, "1\n5\n6\n", "1\n2\n3\n"), None);
    // The difference is in the part of a long line that is cut.
    let long = "x".repeat(200);
    let texts = [format!("1\n2\n{long}y\n"), format!("1\n2\n{long}z\n")];
    assert_eq!(diff(exact, &texts[0], &texts[1]), None);
    for comparator in [
        Comparator {
            error: Some(0.1),
            ..exact
        },
        Comparator {
            mode: Mode::IgnoreSpaces,
            ..exact
        },
    ] {
        assert_eq!(diff(comparator, "1\n2\n4\n", "1\n2\n3\n"), None);
    }
}

#[test]
fn reports_diffs_of_wrong_answers() {
    let expected = "1\n2\n3\n";
    let mut runner = Runner {
        command: stub("cat"),
        ..Runner::default()
    };
    let report = |runner: &Runner| verdict(runner, "1\n2\n4\n", Some(expected)).1;
    let has_diff = |report: &str| report.contains("── diff") && !report.contains("── output");
    assert!(has_diff(&report(&runner)));
    runner.checker = Some(stub("exit 1"));
    assert!(!has_diff(&report(&runner)));
    runner.checker = None;
    runner.display = Display::All;
    assert!(!has_diff(&report(&runner)));
}
