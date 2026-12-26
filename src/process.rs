use std::{
    borrow::Cow,
    env::{self, consts::EXE_SUFFIX},
    io::Read,
    path::PathBuf,
    process::{Command, ExitStatus, Stdio},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow, bail, ensure};
use wait4::Wait4;

use platform::Group;
pub use platform::{raise_stack_limit, shell};

#[cfg_attr(unix, path = "process/unix.rs")]
#[cfg_attr(windows, path = "process/windows.rs")]
mod platform;

const OUTPUT_LIMIT: u64 = 1 << 30;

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
///
/// # Errors
///
/// Fails if the command cannot be started or exits with a non-zero status.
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
///
/// # Errors
///
/// Fails if the command cannot be started or exits with a non-zero status.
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

/// Runs a command and returns what it prints to stdout.
///
/// # Errors
///
/// Fails if the command cannot be started or exits with a non-zero status.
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
///
/// # Errors
///
/// Fails if the command cannot be started. The exit status and the time limit are in the result.
pub fn execute(argv: &[String], stdin: Stdio, limit: Option<Duration>) -> Result<Execution> {
    let start = Instant::now();
    let mut command = command(argv)?;
    command.stdin(stdin).stdout(Stdio::piped());
    let (mut child, group) =
        Group::spawn(&mut command).with_context(|| format!("failed to run {}", argv[0]))?;
    drop(command);
    let stdout = child.stdout.take().context("stdout is not captured")?;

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
            timed_out,
            elapsed,
            memory: usage.rusage.maxrss,
            stdout,
        })
    })
}

/// Connects two programs to each other and returns their exit statuses.
///
/// # Errors
///
/// Fails if one of the programs cannot be started.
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

/// Splits a command like a shell does, except that `\` separates paths on Windows.
///
/// # Errors
///
/// Fails if the command is empty or a quote is not closed.
pub fn split(command: &str) -> Result<Vec<String>> {
    let escaped = if cfg!(windows) {
        Cow::Owned(escape_backslashes(command))
    } else {
        Cow::Borrowed(command)
    };
    let argv = shlex::split(&escaped).with_context(|| format!("unbalanced quotes: {command}"))?;
    ensure!(!argv.is_empty(), "empty command");
    Ok(argv)
}

/// Quotes words as one shell command, to show it.
///
/// # Errors
///
/// Fails if a word contains a NUL character.
pub fn join(argv: &[String]) -> Result<String> {
    Ok(shlex::try_join(argv.iter().map(String::as_str))?)
}

#[must_use]
pub fn which(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .flat_map(|dir| [dir.join(name), dir.join(format!("{name}{EXE_SUFFIX}"))])
        .find(|path| platform::is_executable(path))
}

/// Makes Ctrl-C stop the programs under test too.
///
/// # Errors
///
/// Fails if there is a handler already.
pub fn kill_children_on_interrupt() -> Result<()> {
    ctrlc::set_handler(|| {
        Group::kill_all();
        std::process::exit(130);
    })
    .context("failed to handle interrupts")
}

fn command(argv: &[String]) -> Result<Command> {
    let (variables, argv) = split_env(argv);
    let [program, rest @ ..] = argv else {
        bail!("empty command");
    };
    let mut command = Command::new(program);
    command.args(rest).envs(variables);
    Ok(command)
}

/// Takes the variables out of `env NAME=value program`, as Windows has no `env`.
fn split_env(argv: &[String]) -> (Vec<(&str, &str)>, &[String]) {
    if let [env, rest @ ..] = argv
        && env == "env"
    {
        let variables: Vec<_> = rest.iter().map_while(|word| word.split_once('=')).collect();
        let program = &rest[variables.len()..];
        if !variables.is_empty() && !program.is_empty() {
            return (variables, program);
        }
    }
    (vec![], argv)
}

/// Doubles backslashes outside of single quotes, so that `shlex` takes them literally.
fn escape_backslashes(command: &str) -> String {
    let mut quote = None;
    let mut result = String::with_capacity(command.len());
    for c in command.chars() {
        match quote {
            None if matches!(c, '\'' | '"') => quote = Some(c),
            Some(q) if q == c => quote = None,
            _ => {}
        }
        if c == '\\' && quote != Some('\'') {
            result.push(c);
        }
        result.push(c);
    }
    result
}

#[cfg(test)]
mod tests;
