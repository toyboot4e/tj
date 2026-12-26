use super::*;

fn sh(script: &str, limit: Option<Duration>) -> Execution {
    let argv = ["sh", "-c", script].map(str::to_owned);
    execute(&argv, Stdio::null(), limit).unwrap()
}

#[test]
fn captures_output_and_status() {
    let execution = sh("echo hello; exit 3", None);
    assert_eq!(execution.stdout, b"hello\n");
    assert_eq!(execution.status.code(), Some(3));
    assert!(!execution.succeeded());
    assert!(!execution.timed_out);
    assert!(execution.memory > 0);
    assert!(sh("true", Some(Duration::from_secs(60))).succeeded());
}

#[test]
fn time_limit_kills_grandchildren() {
    let start = Instant::now();
    let execution = sh("echo x; sleep 30; echo y", Some(Duration::from_millis(200)));
    assert!(execution.timed_out);
    assert!(!execution.succeeded());
    assert_eq!(execution.stdout, b"x\n");
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn leftover_children_do_not_block() {
    let start = Instant::now();
    assert!(sh("sleep 30 & echo x", None).succeeded());
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn missing_program() {
    assert!(execute(&["/no/such/program".into()], Stdio::null(), None).is_err());
    assert!(execute(&[], Stdio::null(), None).is_err());
}

#[test]
fn interaction() {
    let sh = |script: &str| ["sh", "-c", script].map(str::to_owned);
    let judge = "echo 21; read -r x; [ \"$x\" = 42 ]";
    let (solution, verdict) = interact(&sh("read -r x; echo $((x * 2))"), &sh(judge)).unwrap();
    assert!(solution.success() && verdict.success());
    let (_, verdict) = interact(&sh("read -r x; echo $((x * 3))"), &sh(judge)).unwrap();
    assert!(!verdict.success());
    assert!(interact(&sh("read -r x"), &["/no/such/program".into()]).is_err());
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
