use super::*;
use crate::testing::stub;

fn run_stub(steps: &str, limit: Option<Duration>) -> Execution {
    execute(&stub(steps), Stdio::null(), limit).unwrap()
}

#[test]
fn captures_output_and_status() {
    let execution = run_stub("write hello warn careful exit 3", None);
    assert_eq!(execution.stdout, b"hello");
    assert_eq!(execution.stderr.trim_ascii_end(), b"careful");
    assert_eq!(execution.status.code(), Some(3));
    assert!(!execution.succeeded());
    assert!(!execution.timed_out);
    assert!(execution.memory > 0);
    assert!(run_stub("", Some(Duration::from_secs(60))).succeeded());
}

#[test]
fn time_limit_kills_grandchildren() {
    let start = Instant::now();
    let execution = run_stub(
        "write x spawn-sleep 30 sleep 30 write y",
        Some(Duration::from_secs(2)),
    );
    assert!(execution.timed_out);
    assert!(!execution.succeeded());
    assert_eq!(execution.stdout, b"x");
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn leftover_children_do_not_block() {
    let start = Instant::now();
    assert!(run_stub("spawn-sleep 30", None).succeeded());
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn missing_program() {
    assert!(execute(&["/no/such/program".into()], Stdio::null(), None).is_err());
    assert!(execute(&[], Stdio::null(), None).is_err());
}

#[test]
fn interaction() {
    let judge = stub("print 21 expect 42");
    let (solution, verdict) = interact(&stub("multiply 2"), &judge).unwrap();
    assert!(solution.success() && verdict.success());
    let (_, verdict) = interact(&stub("multiply 3"), &judge).unwrap();
    assert!(!verdict.success());
    assert!(interact(&stub("cat"), &["/no/such/program".into()]).is_err());
}

#[test]
fn finds_programs() {
    let shell = if cfg!(windows) { "cmd" } else { "sh" };
    let path = which(shell).unwrap();
    assert!(path.is_absolute() && path.file_stem().unwrap() == shell);
    assert_eq!(which("no-such-program"), None);

    let dir = tempfile::tempdir().unwrap();
    assert!(!platform::is_executable(dir.path()));
    let file = dir.path().join("a");
    std::fs::write(&file, "").unwrap();
    assert!(!platform::is_executable(&file));
}

#[test]
fn quotes_arguments() {
    let argv = ["a b", "c", "'"].map(str::to_owned);
    let joined = join(&argv).unwrap();
    assert_eq!(split(&joined).unwrap(), argv);
    assert_eq!(
        split(r##"#a b#c # '#d' "#e" \#f \ #g"##).unwrap(),
        if cfg!(windows) {
            vec!["#a", "b#c", "#", "#d", "#e", r"\#f", "\\", "#g"]
        } else {
            vec!["#a", "b#c", "#", "#d", "#e", "#f", " #g"]
        }
    );
    assert!(split("a 'b").is_err());
    assert!(split(" ").is_err());
}

#[test]
fn splits_windows_paths() {
    let split = |command: &str| shlex::split(&escape(command, true)).unwrap();
    assert_eq!(
        split(r#".\a.exe "C:\a b\c" 'd\e' "it's\f""#),
        [r".\a.exe", r"C:\a b\c", r"d\e", r"it's\f"]
    );
}

#[test]
fn takes_variables_from_env() {
    let check = |command: &str, variables: &[(&str, &str)], rest: &[&str]| {
        let argv = split(command).unwrap();
        let (actual, program) = split_env(&argv);
        assert_eq!(actual, variables);
        assert_eq!(program, rest);
    };
    check(
        "env A=1 B=x=y c D=2",
        &[("A", "1"), ("B", "x=y")],
        &["c", "D=2"],
    );
    check("env -i a", &[], &["env", "-i", "a"]);
    check("env A=1", &[], &["env", "A=1"]);
    check("a B=1", &[], &["a", "B=1"]);
}

#[test]
fn runs_shell() {
    let output = shell("echo a&& echo \"b c\"").output().unwrap();
    let words = String::from_utf8(output.stdout).unwrap();
    assert_eq!(words.replace('"', "").split_whitespace().count(), 3);
}

#[test]
fn failures_are_errors() {
    assert_eq!(output(&stub("write a")).unwrap(), "a");
    assert!(output(&stub("exit 1")).is_err());
    assert!(run(&stub("exit 1")).is_err());
    assert!(run_logged(&stub("exit 1"), &|_| {}).is_err());
}

#[cfg(unix)]
#[test]
fn orphans_have_neither_terminal_nor_parent() {
    let list = "
    1     0 ??       34-05:36:35 /sbin/launchd
  PID  PPID TT           ELAPSED COMMAND
  700     1 ?              10:00 /usr/lib/systemd/systemd --user
   10     1 ??          02:10:26 tj standings --contest abc300
   11   700 ?              00:03 /usr/bin/tj test -i
   12     1 ttys001        00:03 tj test
   13    12 ??             00:03 tj test
   14     1 ??             00:03 vim tj
   15     1 ??             00:01 tj doctor
";
    let orphans = platform::find_orphans(list, 15);
    let pids: Vec<_> = orphans.iter().map(|orphan| orphan.pid).collect();
    assert_eq!(pids, [10, 11]);
    assert_eq!(orphans[0].elapsed, "02:10:26");
    assert_eq!(orphans[0].command, "tj standings --contest abc300");
}
