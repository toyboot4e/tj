//! Checks that `tj` leaves no process behind, however it ends.

use std::{
    fs::{self, File, Permissions},
    os::unix::fs::PermissionsExt as _,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use rustix::{
    process::{Pid, Signal, kill_process, test_kill_process},
    pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt},
};

use crate::project::Project;

/// Programs that write their PIDs to files, and don't end by themselves in time.
const STUCK: &str = "sh -c 'echo $$ > solution; exec sleep 60'";
const STUCK_JUDGE: &str = "sh -c 'echo $$ > judge; exec sleep 60'";

fn wait_until(what: &str, is_done: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_done() {
        assert!(start.elapsed() < Duration::from_secs(20), "{what}");
        thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_pid(path: &Path) -> Pid {
    let read = || fs::read_to_string(path).ok()?.trim().parse().ok();
    wait_until("the program has not started", || read().is_some());
    Pid::from_raw(read().unwrap()).unwrap()
}

fn wait_for_end(pid: Pid) {
    wait_until("the program still runs", || test_kill_process(pid).is_err());
}

fn start(command: &mut Command) -> Child {
    command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap()
}

/// Sends a signal to `tj` alone, and checks that the programs that it runs end.
fn check_signal(args: &[&str], programs: &[&str], signal: Signal) {
    let project = Project::new(&[("test/a.in", "")]);
    check_signal_in(&project, args, programs, signal);
}

fn check_signal_in(project: &Project, args: &[&str], programs: &[&str], signal: Signal) {
    let mut tj = start(&mut project.command_in(&project.work(), args));
    let pids: Vec<_> = programs
        .iter()
        .map(|name| wait_for_pid(&project.work().join(name)))
        .collect();
    // The program can be this far before `tj` has noted its PID.
    thread::sleep(Duration::from_millis(200));
    kill_process(Pid::from_child(&tj), signal).unwrap();
    tj.wait().unwrap();
    for pid in pids {
        wait_for_end(pid);
    }
}

#[test]
fn solutions_end_with_tj() {
    for signal in [Signal::TERM, Signal::KILL] {
        check_signal(&["test", "-c", STUCK], &["solution"], signal);
    }
}

#[test]
fn interactive_programs_end_with_tj() {
    let args = ["test-reactive", "-c", STUCK, STUCK_JUDGE];
    for signal in [Signal::TERM, Signal::KILL] {
        check_signal(&args, &["solution", "judge"], signal);
    }
}

#[test]
fn compilers_end_with_tj() {
    for jobs in ["1", "2"] {
        let project = Project::new(&[]);
        let url = project.cache_problem();
        let config = "[languages.x]\nexecute = 'true'\n\
                      compile = \"sh -c 'echo $$ > compiler; sleep 60; :'\"\n";
        project.write(".verify-helper/config.toml", config);
        project.write(
            "a.test.x",
            &format!("# verification-helper: PROBLEM {url}\n"),
        );
        let args = ["verify", "-j", jobs];
        check_signal_in(&project, &args, &["compiler"], Signal::KILL);
    }
}

#[test]
fn git_cleans_up_when_tj_ends() {
    for signal in [Signal::TERM, Signal::KILL] {
        let project = Project::new(&[]);
        let git = project.path("bin/git");
        fs::create_dir_all(git.parent().unwrap()).unwrap();
        let script = "#!/bin/sh\nsleep 60 &\n\
                      trap 'kill $!; echo > cleaned; exit 1' TERM\necho $$ > git\nwait\n";
        fs::write(&git, script).unwrap();
        fs::set_permissions(&git, Permissions::from_mode(0o755)).unwrap();
        let args = ["download", "https://judge.yosupo.jp/problem/aplusb"];
        check_signal_in(&project, &args, &["git"], signal);
        assert!(project.work().join("cleaned").exists());
    }
}

#[test]
fn ends_with_parent() {
    let project = Project::new(&[("test/a.in", "")]);
    let mut shell = project.program_in(&project.work(), "sh".as_ref());
    shell.args(["-c", "\"$@\" & echo $! > tj; wait", "sh"]);
    let command = project.command_in(&project.work(), &["test", "-c", STUCK]);
    let mut shell = start(shell.arg(command.get_program()).args(command.get_args()));
    let solution = wait_for_pid(&project.work().join("solution"));
    let tj = wait_for_pid(&project.work().join("tj"));
    shell.kill().unwrap();
    shell.wait().unwrap();
    wait_for_end(solution);
    wait_for_end(tj);
}

/// Restoring the terminal waits until its output is read.
#[test]
fn interrupt_does_not_wait_for_terminal() {
    let project = Project::new(&[("test/a.in", "")]);
    let terminal = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
    grantpt(&terminal).unwrap();
    unlockpt(&terminal).unwrap();
    let path = ptsname(&terminal, vec![]).unwrap();
    let side = File::options()
        .read(true)
        .write(true)
        .open(path.to_str().unwrap())
        .unwrap();
    let mut tj = project
        .command_in(&project.work(), &["test", "-i", "-c", STUCK])
        .stdin(side.try_clone().unwrap())
        .stdout(side.try_clone().unwrap())
        .stderr(side)
        .spawn()
        .unwrap();
    let solution = wait_for_pid(&project.work().join("solution"));
    kill_process(Pid::from_child(&tj), Signal::TERM).unwrap();
    wait_for_end(solution);
    let start = Instant::now();
    while tj.try_wait().unwrap().is_none() && start.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(20));
    }
    let has_ended = tj.try_wait().unwrap().is_some();
    // Otherwise it would outlive this test.
    let _ = tj.kill();
    assert!(has_ended);
    drop(terminal);
}
