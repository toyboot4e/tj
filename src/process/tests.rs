use super::*;
use crate::testing::stub;

fn run_stub(steps: &str, limit: Option<Duration>) -> Execution {
    execute(&stub(steps), Stdio::null(), limit).unwrap()
}

#[test]
fn captures_output_and_status() {
    let execution = run_stub("write hello exit 3", None);
    assert_eq!(execution.stdout, b"hello");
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
    let path = which("sh").unwrap();
    assert!(path.is_absolute() && path.ends_with("sh"));
    assert_eq!(which("no-such-program"), None);

    let dir = tempfile::tempdir().unwrap();
    assert!(!is_executable(dir.path()));
    let file = dir.path().join("a");
    std::fs::write(&file, "").unwrap();
    assert!(!is_executable(&file));
}

#[test]
fn quotes_arguments() {
    let argv = ["a b", "c", "'"].map(str::to_owned);
    let joined = join(&argv).unwrap();
    assert_eq!(split(&joined).unwrap(), argv);
    assert!(split("a 'b").is_err());
    assert!(split(" ").is_err());
}
