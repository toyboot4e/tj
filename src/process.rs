use std::{
    env,
    io::Read,
    os::unix::process::{CommandExt, ExitStatusExt},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::{
        Mutex, PoisonError,
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use rustix::process::{Pid, Resource, Rlimit, Signal, getrlimit, kill_process_group, setrlimit};
use wait4::Wait4;

const OUTPUT_LIMIT: u64 = 1 << 30;

/// Process groups to kill when the user interrupts us, as they don't get the signal themselves.
static RUNNING: Mutex<Vec<Pid>> = Mutex::new(Vec::new());

/// The result of running a program on a test case.
#[derive(Debug)]
pub struct Execution {
    pub status: ExitStatus,
    pub timed_out: bool,
    pub elapsed: Duration,
    /// Peak memory usage in bytes.
    pub memory: u64,
    pub stdout: Vec<u8>,
}

impl Execution {
    #[must_use]
    pub fn succeeded(&self) -> bool {
        !self.timed_out && self.status.success()
    }
}

/// Runs a command to completion, failing on a non-zero exit status.
pub fn run(argv: &[String]) -> Result<()> {
    eprintln!("$ {}", join(argv)?);
    let status = command(argv)?
        .stdin(Stdio::null())
        .status()
        .with_context(|| format!("failed to run {}", argv[0]))?;
    ensure!(status.success(), "{} failed: {status}", argv[0]);
    Ok(())
}

/// Does the same as [`run`], but passes the command and what it prints to `log`.
pub fn run_logged(argv: &[String], log: &(dyn Fn(&str) + Sync)) -> Result<()> {
    log(&format!("$ {}\n", join(argv)?));
    let output = command(argv)?
        .stdin(Stdio::null())
        .output()
        .with_context(|| format!("failed to run {}", argv[0]))?;
    log(&String::from_utf8_lossy(&output.stdout));
    log(&String::from_utf8_lossy(&output.stderr));
    ensure!(
        output.status.success(),
        "{} failed: {}",
        argv[0],
        output.status
    );
    Ok(())
}

pub fn output(argv: &[String]) -> Result<String> {
    let output = command(argv)?
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output()
        .with_context(|| format!("failed to run {}", argv[0]))?;
    ensure!(
        output.status.success(),
        "{} failed: {}",
        join(argv)?,
        output.status
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs a command with its output captured, killing it and its children after the time limit.
pub fn execute(argv: &[String], stdin: Stdio, limit: Option<Duration>) -> Result<Execution> {
    let start = Instant::now();
    let mut child = command(argv)?
        .stdin(stdin)
        .stdout(Stdio::piped())
        .process_group(0)
        .spawn()
        .with_context(|| format!("failed to run {}", argv[0]))?;
    let stdout = child.stdout.take().context("stdout is not captured")?;
    let group = Group::new(&child);

    let (done, is_done) = mpsc::channel::<()>();
    thread::scope(|scope| {
        let reader = scope.spawn(move || {
            let mut buffer = vec![];
            stdout
                .take(OUTPUT_LIMIT)
                .read_to_end(&mut buffer)
                .map(|_| buffer)
        });
        let watchdog = scope.spawn({
            let group = &group;
            move || {
                let expired = limit.is_some_and(|limit| {
                    is_done.recv_timeout(limit) == Err(RecvTimeoutError::Timeout)
                });
                if expired {
                    group.kill();
                }
                expired
            }
        });

        let usage = child.wait4();
        let elapsed = start.elapsed();
        drop(done);
        let timed_out = watchdog.join().map_err(|_| anyhow!("watchdog panicked"))?;
        // Leftover children would keep the pipe open.
        group.kill();
        let stdout = reader.join().map_err(|_| anyhow!("reader panicked"))??;
        let usage = usage?;
        Ok(Execution {
            status: usage.status,
            timed_out: timed_out && usage.status.signal().is_some(),
            elapsed,
            memory: usage.rusage.maxrss,
            stdout,
        })
    })
}

/// Connects two programs to each other and returns their exit statuses.
pub fn interact(solution: &[String], judge: &[String]) -> Result<(ExitStatus, ExitStatus)> {
    let (solution_stdin, judge_stdout) = std::io::pipe()?;
    let (judge_stdin, solution_stdout) = std::io::pipe()?;
    let mut solution_process = command(solution)?
        .stdin(solution_stdin)
        .stdout(solution_stdout)
        .spawn()
        .with_context(|| format!("failed to run {}", solution[0]))?;
    let judge_process = command(judge)?
        .stdin(judge_stdin)
        .stdout(judge_stdout)
        .spawn()
        .with_context(|| format!("failed to run {}", judge[0]));
    let mut judge_process = match judge_process {
        Ok(process) => process,
        Err(e) => {
            solution_process.kill()?;
            solution_process.wait()?;
            return Err(e);
        }
    };
    Ok((solution_process.wait()?, judge_process.wait()?))
}

pub fn split(command: &str) -> Result<Vec<String>> {
    let argv = shlex::split(command).with_context(|| format!("unbalanced quotes: {command}"))?;
    ensure!(!argv.is_empty(), "empty command");
    Ok(argv)
}

pub fn join(argv: &[String]) -> Result<String> {
    Ok(shlex::try_join(argv.iter().map(String::as_str))?)
}

#[must_use]
pub fn which(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| is_executable(path))
}

/// Solutions inherit the limit, and deep recursion is common in them.
pub fn raise_stack_limit() {
    let maximum = getrlimit(Resource::Stack).maximum;
    let limit = Rlimit {
        current: maximum,
        maximum,
    };
    if let Err(e) = setrlimit(Resource::Stack, limit) {
        eprintln!("warning: failed to raise the stack size limit: {e}");
    }
}

/// Makes Ctrl-C stop the programs under test too.
pub fn kill_children_on_interrupt() -> Result<()> {
    ctrlc::set_handler(|| {
        for &group in &*RUNNING.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = kill_process_group(group, Signal::KILL);
        }
        std::process::exit(130);
    })
    .context("failed to handle interrupts")
}

struct Group(Pid);

impl Group {
    fn new(child: &Child) -> Self {
        let pid = Pid::from_child(child);
        RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(pid);
        Self(pid)
    }

    fn kill(&self) {
        // This fails if every process in the group is gone, which is fine.
        let _ = kill_process_group(self.0, Signal::KILL);
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|&pid| pid != self.0);
    }
}

fn command(argv: &[String]) -> Result<Command> {
    let [program, rest @ ..] = argv else {
        bail!("empty command");
    };
    let mut command = Command::new(program);
    command.args(rest);
    Ok(command)
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests;
