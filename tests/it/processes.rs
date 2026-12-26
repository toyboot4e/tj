//! Checks on every system that `tj` stops what it runs, however it ends.

use std::{
    env::consts::EXE_SUFFIX,
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::{
    doctor::without_other_doctors,
    project::{Project, example},
};

const LIMIT: Duration = Duration::from_secs(20);

fn wait_until(what: &str, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < LIMIT, "{what}");
        thread::sleep(Duration::from_millis(50));
    }
}

fn wait_for_pid(path: &Path) -> u32 {
    let read = || fs::read_to_string(path).ok()?.trim().parse().ok();
    wait_until("the program has not started", || read().is_some());
    read().unwrap()
}

fn is_running(pid: u32) -> bool {
    let (program, args) = if cfg!(windows) {
        (
            "tasklist",
            vec!["/NH".to_owned(), "/FI".to_owned(), format!("PID eq {pid}")],
        )
    } else {
        ("kill", vec!["-0".to_owned(), pid.to_string()])
    };
    let output = Command::new(program).args(args).output().unwrap();
    if cfg!(windows) {
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        text.split_whitespace().any(|word| word == pid.to_string())
    } else {
        output.status.success()
    }
}

fn wait_for_end(pid: u32) {
    wait_until("the program still runs", || !is_running(pid));
}

fn start(command: &mut Command) -> Child {
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// Kills `tj`, and checks that the programs that it runs end.
fn check_kill(args: &[&str], programs: &[&str]) {
    let project = Project::new(&[("test/a.in", "")]);
    let mut tj = start(&mut project.command_in(&project.work(), args));
    let pids: Vec<_> = programs
        .iter()
        .map(|name| wait_for_pid(&project.work().join(name)))
        .collect();
    // The programs can be this far before `tj` controls them.
    thread::sleep(Duration::from_millis(500));
    tj.kill().unwrap();
    tj.wait().unwrap();
    for pid in pids {
        wait_for_end(pid);
    }
}

#[test]
fn solutions_end_with_killed_tj() {
    check_kill(
        &["test", "-c", "stub save-pid solution sleep 60"],
        &["solution"],
    );
}

#[test]
fn interactive_programs_end_with_killed_tj() {
    let solution = "stub save-pid solution sleep 60";
    let judge = "stub save-pid judge sleep 60";
    check_kill(
        &["test-reactive", "-c", solution, judge],
        &["solution", "judge"],
    );
}

#[test]
fn tj_ends_with_parent() {
    let project = Project::new(&[("test/a.in", "")]);
    let command = "stub save-pid solution sleep 60";
    let tj = project.command_in(&project.work(), &["test", "-c", command]);
    let mut parent = project.program_in(&project.work(), example("stub").as_ref());
    parent.arg("host").arg(tj.get_program()).args(tj.get_args());
    let mut parent = start(&mut parent);
    let solution = wait_for_pid(&project.work().join("solution"));
    // `tj` needs a moment to find its parent on Windows.
    thread::sleep(Duration::from_secs(2));
    parent.kill().unwrap();
    parent.wait().unwrap();
    // `tj` kills it.
    wait_for_end(solution);
}

#[test]
fn doctor_finds_real_orphan() {
    let _guard = without_other_doctors();
    let project = Project::new(&[]);
    // A real `tj` would end with its parent.
    let name = format!("orphan/tj{EXE_SUFFIX}");
    project.copy_stub(&name);
    let orphan = project.path(&name);
    let mut parent = project.program_in(&project.work(), example("stub").as_ref());
    parent.arg("abandon").arg(orphan);
    if cfg!(unix) {
        parent.arg("leave-terminal");
    }
    parent.args(["save-pid", "pid", "sleep", "30"]);
    assert!(start(&mut parent).wait().unwrap().success());
    let pid = wait_for_pid(&project.work().join("pid"));

    let output = project.run(&["doctor"]);
    let text = String::from_utf8(output.stdout).unwrap();
    let (program, args) = if cfg!(windows) {
        (
            "taskkill",
            vec!["/F".to_owned(), "/PID".to_owned(), pid.to_string()],
        )
    } else {
        ("kill", vec![pid.to_string()])
    };
    assert!(
        Command::new(program)
            .args(&args)
            .output()
            .unwrap()
            .status
            .success()
    );
    // The sandbox of Nix has no `ps`.
    if text.contains("can't look for orphaned") && std::env::var_os("NIX_BUILD_TOP").is_some() {
        return;
    }
    let advice = format!("`{program} {}`", args.join(" "));
    assert!(text.contains(&advice.replace('`', "")), "{text}");
    assert!(!output.status.success());
}
