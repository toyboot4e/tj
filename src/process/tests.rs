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
    let find = |path: &Path| which(path.to_str().unwrap());
    assert_eq!(find(dir.path()), None);
    let file = dir.path().join("a");
    std::fs::write(&file, "").unwrap();
    assert_eq!(find(&file), None);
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
    let command = if cfg!(windows) {
        "env A=1 B=x=y cmd /c 'echo %A% %B% C=2'"
    } else {
        "env A=1 B=x=y sh -c 'echo $A $B C=2'"
    };
    let printed = output(&split(command).unwrap()).unwrap();
    assert_eq!(printed.trim_end(), "1 x=y C=2");
    assert_eq!(output(&stub("write B=1")).unwrap(), "B=1");
}

#[cfg(unix)]
#[test]
fn leaves_other_uses_of_env_alone() {
    let output = |command: &str| output(&split(command).unwrap()).unwrap();
    // `-i` clears `PATH`, and the default one lacks `env` in the sandbox of Nix.
    let env = which("env").unwrap();
    let command = format!("env -i A=1 '{}'", env.display());
    assert_eq!(output(&command), "A=1\n");
    assert!(output("env A=1").lines().any(|line| line == "A=1"));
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
fn is_no_orphan_itself() {
    let list = "10 1 ?? 00:03 tj test\n11 1 ?? 00:01 tj doctor\n";
    let orphans = platform::find_orphans(list, 11);
    let pids: Vec<_> = orphans.iter().map(|orphan| orphan.pid).collect();
    assert_eq!(pids, [10]);
}
