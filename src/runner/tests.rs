use regex::Regex;

use super::*;
use crate::case::{Case, DEFAULT_FORMAT};

fn sh(script: &str) -> Vec<String> {
    ["sh", "-c", script].map(str::to_owned).to_vec()
}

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
    let (verdict, _, report) = runner.run_case(&cases[0]).unwrap();
    assert_eq!(runner.run(&cases).unwrap(), verdict == Verdict::Accepted);
    // Reports are colored when the tests run in a terminal.
    let color = Regex::new(r"\x1b\[\d+m").unwrap();
    (verdict, color.replace_all(&report, "").into_owned())
}

#[test]
fn verdicts() {
    let runner = |script| Runner {
        command: sh(script),
        ..Runner::default()
    };
    let check = |runner: &Runner| verdict(runner, "21\n", Some("42\n")).0;

    assert_eq!(check(&runner("read x; echo $((x * 2))")), Verdict::Accepted);
    assert_eq!(check(&runner("echo 41")), Verdict::WrongAnswer);
    assert_eq!(check(&runner("echo 42; exit 1")), Verdict::RuntimeError);
    let slow = Runner {
        time_limit: Some(Duration::from_millis(100)),
        ..runner("echo 42; sleep 30")
    };
    assert_eq!(check(&slow), Verdict::TimeLimitExceeded);
    let heavy = Runner {
        memory_limit: Some(0),
        ..runner("echo 42")
    };
    assert_eq!(check(&heavy), Verdict::MemoryLimitExceeded);
    let light = Runner {
        memory_limit: Some(1000),
        ..runner("echo 42")
    };
    assert_eq!(check(&light), Verdict::Accepted);
}

#[test]
fn checker_decides() {
    let runner = |script| Runner {
        command: sh("echo 1"),
        checker: Some([sh(script), vec!["checker".into()]].concat()),
        ..Runner::default()
    };
    let script = r#"echo judged; [ "$(cat "$1" "$2" "$3" | tr -d '\n')" = 312 ]"#;
    let (accepted, _) = verdict(&runner(script), "3\n", Some("2\n"));
    assert_eq!(accepted, Verdict::Accepted);
    let (wrong, report) = verdict(&runner(script), "4\n", Some("2\n"));
    assert_eq!(wrong, Verdict::WrongAnswer);
    assert!(report.contains("judged"), "{report}");
}

#[test]
fn reports() {
    let mut runner = Runner {
        command: sh("echo wrong"),
        ..Runner::default()
    };
    let (_, report) = verdict(&runner, "question\n", Some("right\n"));
    for word in ["WA a", "question", "wrong", "right"] {
        assert!(report.contains(word), "{report}");
    }
    runner.display = Display::Diff;
    let (_, report) = verdict(&runner, "question\n", Some("right\n"));
    assert!(report.contains("-right\n+wrong"), "{report}");
    runner.silent = true;
    let (_, report) = verdict(&runner, "question\n", Some("right\n"));
    assert_eq!(report.lines().count(), 1);

    runner.silent = false;
    let (status, report) = verdict(&runner, "question\n", None);
    assert_eq!(status, Verdict::Accepted);
    assert!(report.contains("output:\nwrong"), "{report}");
}

#[test]
fn no_cases() {
    assert!(Runner::default().run(&[]).is_err());
}

#[test]
fn shortens() {
    let lines = |n: usize| (0..n).fold(String::new(), |text, i| text + &i.to_string() + "\n");
    assert_eq!(shorten(&lines(30)), lines(30));
    let short = shorten(&lines(100));
    assert_eq!(short.lines().count(), 31);
    assert!(short.contains("19\n... (70 lines)\n90\n"), "{short}");
    assert_eq!(
        shorten(&"あ".repeat(201)),
        format!("{}...\n", "あ".repeat(200))
    );
}
