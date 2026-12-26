use std::{
    env::{self, consts::EXE_SUFFIX},
    io::{self, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};
#[cfg(not(target_os = "wasi"))]
use std::{
    io::{PipeReader, PipeWriter, Read},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Instant,
};

use thiserror::Error;
#[cfg(not(target_os = "wasi"))]
use wait4::Wait4;

pub use platform::{Command, ExitStatus, Stdio, raise_stack_limit, shell};
use platform::{Group, Output};

use crate::style;

#[cfg_attr(unix, path = "process/unix.rs")]
#[cfg_attr(windows, path = "process/windows.rs")]
#[cfg_attr(target_os = "wasi", path = "process/wasi.rs")]
mod platform;

/// How long to wait for the terminal before exiting, as it blocks when nobody reads from it.
#[cfg(not(target_os = "wasi"))]
const CLEANUP_LIMIT: Duration = Duration::from_secs(1);
#[cfg(not(target_os = "wasi"))]
const OUTPUT_LIMIT: u64 = 1 << 30;
/// How much of stderr to keep. Programs can print more, which is dropped.
#[cfg(not(target_os = "wasi"))]
const ERROR_LIMIT: u64 = 1 << 26;

#[derive(Debug, Error)]
pub enum Error {
    #[error("empty command")]
    Empty,
    #[error("unbalanced quotes: {0}")]
    UnbalancedQuotes(String),
    #[error("failed to quote the command")]
    Quote(#[from] shlex::QuoteError),
    #[error("failed to run {program}")]
    Start { program: String, source: io::Error },
    #[error("lost control of {program}")]
    Lost { program: String, source: io::Error },
    #[error("{command} failed: {status}")]
    Failed { command: String, status: ExitStatus },
    #[error("failed to connect the programs")]
    Pipe(#[source] io::Error),
    #[error("a thread that watches {0} panicked")]
    Panicked(String),
    #[cfg(not(target_os = "wasi"))]
    #[error("failed to handle interrupts")]
    Interrupt(#[from] ctrlc::Error),
}

impl Error {
    fn start(argv: &[String]) -> impl FnOnce(io::Error) -> Self {
        |source| Self::Start {
            program: argv[0].clone(),
            source,
        }
    }

    fn lost(argv: &[String]) -> impl FnOnce(io::Error) -> Self {
        |source| Self::Lost {
            program: argv[0].clone(),
            source,
        }
    }
}

/// The result of running a program on a test case.
#[derive(Debug)]
pub struct Execution {
    pub status: ExitStatus,
    pub timed_out: bool,
    pub elapsed: Duration,
    /// Peak memory usage in bytes.
    pub memory: u64,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Execution {
    #[must_use]
    pub fn succeeded(&self) -> bool {
        !self.timed_out && self.status.success()
    }
}

/// Shows a command on stderr and runs it.
///
/// # Errors
///
/// Fails if the command cannot be started or exits with a non-zero status.
pub fn run(argv: &[String]) -> Result<(), Error> {
    eprintln!("{}", style::dim(&format!("$ {}", join(argv)?)));
    let (mut child, _group) =
        Group::spawn(command(argv)?.stdin(Stdio::null())).map_err(Error::start(argv))?;
    let status = child.wait().map_err(Error::lost(argv))?;
    check(status, || Ok(argv[0].clone()))
}

/// Does the same as [`run`] for a program that may ask for a password.
///
/// # Errors
///
/// Fails if the command cannot be started or exits with a non-zero status.
pub fn run_attached(argv: &[String]) -> Result<(), Error> {
    eprintln!("{}", style::dim(&format!("$ {}", join(argv)?)));
    let status = wait_attached(command(argv)?.stdin(Stdio::null())).map_err(Error::start(argv))?;
    check(status, || Ok(argv[0].clone()))
}

/// Runs a command that can use the terminal, and waits for it. When we end first, it is asked to
/// stop instead of killed, as it can have files to clean up.
///
/// # Errors
///
/// Fails if the command cannot be started.
pub fn wait_attached(command: &mut Command) -> io::Result<ExitStatus> {
    let (mut child, _group) = Group::spawn_attached(command)?;
    child.wait()
}

/// Does the same as [`run`], but passes the command and what it prints to `log`.
///
/// # Errors
///
/// Fails if the command cannot be started or exits with a non-zero status.
pub fn run_logged(argv: &[String], log: &(dyn Fn(&str) + Sync)) -> Result<(), Error> {
    log(&format!("{}\n", style::dim(&format!("$ {}", join(argv)?))));
    let output = wait_with_output(argv, command(argv)?.stderr(Stdio::piped()))?;
    log(&String::from_utf8_lossy(&output.stdout));
    log(&String::from_utf8_lossy(&output.stderr));
    check(output.status, || Ok(argv[0].clone()))
}

/// Runs a command and returns what it prints to stdout.
///
/// # Errors
///
/// Fails if the command cannot be started or exits with a non-zero status.
pub fn output(argv: &[String]) -> Result<String, Error> {
    let output = wait_with_output(argv, &mut command(argv)?)?;
    check(output.status, || join(argv))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn wait_with_output(argv: &[String], command: &mut Command) -> Result<Output, Error> {
    command.stdin(Stdio::null()).stdout(Stdio::piped());
    let (child, _group) = Group::spawn(command).map_err(Error::start(argv))?;
    child.wait_with_output().map_err(Error::lost(argv))
}

/// Runs a command and captures its output. Kills it after the time limit, and in any case the
/// processes that it leaves behind.
///
/// # Errors
///
/// Fails if the command cannot be started. The exit status and the time limit are in the result.
pub fn execute(argv: &[String], stdin: Stdio, limit: Option<Duration>) -> Result<Execution, Error> {
    let mut command = command(argv)?;
    command.stdin(stdin);
    run_with_limit(argv, command, limit)
}

#[cfg(target_os = "wasi")]
fn run_with_limit(
    argv: &[String],
    mut command: Command,
    limit: Option<Duration>,
) -> Result<Execution, Error> {
    command.execute(limit).map_err(Error::start(argv))
}

#[cfg(not(target_os = "wasi"))]
fn run_with_limit(
    argv: &[String],
    mut command: Command,
    limit: Option<Duration>,
) -> Result<Execution, Error> {
    let start = Instant::now();
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let (mut child, group) = Group::spawn(&mut command).map_err(Error::start(argv))?;
    drop(command);
    let mut stdout = child.stdout.take();
    let mut stderr = child.stderr.take();

    let (done, is_done) = mpsc::channel::<()>();
    thread::scope(|scope| {
        let reader = scope.spawn(move || {
            let mut buffer = vec![];
            if let Some(stdout) = &mut stdout {
                stdout.take(OUTPUT_LIMIT).read_to_end(&mut buffer)?;
            }
            Ok(buffer)
        });
        let error_reader = scope.spawn(move || {
            let mut buffer = vec![];
            if let Some(stderr) = &mut stderr {
                stderr.take(ERROR_LIMIT).read_to_end(&mut buffer)?;
                // Closing the pipe instead would kill the program.
                io::copy(stderr, &mut io::sink())?;
            }
            Ok(buffer)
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
        let timed_out = watchdog
            .join()
            .map_err(|_| Error::Panicked(argv[0].clone()))?;
        // Leftover children would keep the pipes open.
        group.kill();
        let stdout = reader
            .join()
            .map_err(|_| Error::Panicked(argv[0].clone()))?
            .map_err(Error::lost(argv))?;
        let stderr = error_reader
            .join()
            .map_err(|_| Error::Panicked(argv[0].clone()))?
            .map_err(Error::lost(argv))?;
        let usage = usage.map_err(Error::lost(argv))?;
        Ok(Execution {
            status: usage.status,
            timed_out,
            elapsed,
            memory: usage.rusage.maxrss,
            stdout,
            stderr,
        })
    })
}

/// Does the same as [`execute`], but returns only what the program prints to stdout, and shows its
/// stderr when it ends.
///
/// # Errors
///
/// Fails if the command cannot be started, exits with a non-zero status or takes too long.
pub fn capture(argv: &[String], stdin: Stdio, limit: Option<Duration>) -> Result<Vec<u8>, Error> {
    let execution = execute(argv, stdin, limit)?;
    // There is nowhere to report that stderr is closed.
    let _ = io::stderr().write_all(&execution.stderr);
    if !execution.succeeded() {
        return Err(Error::Failed {
            command: join(argv)?,
            status: execution.status,
        });
    }
    Ok(execution.stdout)
}

/// Connects two programs to each other and returns their exit statuses.
///
/// # Errors
///
/// Fails if one of the programs cannot be started.
#[cfg(not(target_os = "wasi"))]
pub fn interact(solution: &[String], judge: &[String]) -> Result<(ExitStatus, ExitStatus), Error> {
    let (solution_stdin, judge_stdout) = io::pipe().map_err(Error::Pipe)?;
    let (judge_stdin, solution_stdout) = io::pipe().map_err(Error::Pipe)?;
    let start = |argv: &[String], stdin: PipeReader, stdout: PipeWriter| {
        Group::spawn(command(argv)?.stdin(stdin).stdout(stdout)).map_err(Error::start(argv))
    };
    let (mut solution_process, solution_group) = start(solution, solution_stdin, solution_stdout)?;
    let (mut judge_process, judge_group) = match start(judge, judge_stdin, judge_stdout) {
        Ok(started) => started,
        Err(e) => {
            solution_group.kill();
            solution_process.wait().map_err(Error::lost(solution))?;
            return Err(e);
        }
    };
    let solution_status = solution_process.wait().map_err(Error::lost(solution))?;
    // Leftover children would keep the pipes to the judge open.
    solution_group.kill();
    let judge_status = judge_process.wait().map_err(Error::lost(judge))?;
    judge_group.kill();
    Ok((solution_status, judge_status))
}

/// Fails, as only one program can run at a time.
///
/// # Errors
///
/// Always fails.
#[cfg(target_os = "wasi")]
pub fn interact(solution: &[String], _judge: &[String]) -> Result<(ExitStatus, ExitStatus), Error> {
    Err(Error::start(solution)(io::ErrorKind::Unsupported.into()))
}

/// Splits a command like a shell does, except that `#` starts no comment, and that `\` separates
/// paths on Windows.
///
/// # Errors
///
/// Fails if the command is empty or a quote is not closed.
pub fn split(command: &str) -> Result<Vec<String>, Error> {
    match shlex::split(&escape(command, cfg!(windows))) {
        None => Err(Error::UnbalancedQuotes(command.to_owned())),
        Some(argv) if argv.is_empty() => Err(Error::Empty),
        Some(argv) => Ok(argv),
    }
}

/// Quotes words as one shell command, to show it.
///
/// # Errors
///
/// Fails if a word contains a NUL character.
pub fn join(argv: &[String]) -> Result<String, Error> {
    Ok(shlex::try_join(argv.iter().map(String::as_str))?)
}

#[must_use]
pub fn which(name: &str) -> Option<PathBuf> {
    platform::split_paths(&env::var_os("PATH")?)
        .flat_map(|dir| [dir.join(name), dir.join(format!("{name}{EXE_SUFFIX}"))])
        .find(|path| platform::is_executable(path))
}

/// Returns the command for Git: `git` if it is in `$PATH`, or else `$TJ_GIT`, which the Nix package
/// sets.
///
/// The package leaves `$PATH` alone, as programs under test inherit it, and some build tools such as
/// Cabal start over when it changes.
#[must_use]
pub fn git() -> Option<String> {
    if which("git").is_some() {
        return Some("git".to_owned());
    }
    let path = env::var("TJ_GIT").ok()?;
    platform::is_executable(Path::new(&path)).then_some(path)
}

/// A `tj` that runs on without the terminal and the process that started it.
#[derive(Debug, PartialEq, Eq)]
pub struct Orphan {
    pub pid: u32,
    /// How long it has been running, such as `02:10:26`.
    pub elapsed: String,
    pub command: String,
}

/// Finds the orphans of the user, or returns `None` if the system cannot list processes.
#[must_use]
pub fn orphans() -> Option<Vec<Orphan>> {
    platform::orphans()
}

/// Makes Ctrl-C and the end of the process that started us stop the programs under test too, before
/// `cleanup`.
///
/// # Errors
///
/// Fails if there is a handler already.
#[cfg_attr(
    target_os = "wasi",
    expect(clippy::unnecessary_wraps, reason = "it can fail on other systems")
)]
pub fn kill_children_on_interrupt(cleanup: fn()) -> Result<(), Error> {
    // The host stops us along with the programs.
    #[cfg(target_os = "wasi")]
    let _ = cleanup;
    #[cfg(not(target_os = "wasi"))]
    stop_on_interrupt(cleanup)?;
    Ok(())
}

#[cfg(not(target_os = "wasi"))]
fn stop_on_interrupt(cleanup: fn()) -> Result<(), Error> {
    let exit = move || {
        Group::kill_all_and_exit(130, || {
            let (done, is_done) = mpsc::channel();
            thread::spawn(move || {
                cleanup();
                let _ = done.send(());
            });
            let _ = is_done.recv_timeout(CLEANUP_LIMIT);
        })
    };
    ctrlc::set_handler(exit)?;
    platform::when_orphaned(exit);
    Ok(())
}

/// Stops the programs that still run, and exits.
pub fn kill_children_and_exit(code: i32) -> ! {
    Group::kill_all_and_exit(code, || {})
}

fn check(status: ExitStatus, command: impl FnOnce() -> Result<String, Error>) -> Result<(), Error> {
    if status.success() {
        Ok(())
    } else {
        Err(Error::Failed {
            command: command()?,
            status,
        })
    }
}

fn command(argv: &[String]) -> Result<Command, Error> {
    let (variables, argv) = split_env(argv);
    let [program, rest @ ..] = argv else {
        return Err(Error::Empty);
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

/// Makes `shlex` take `#` literally instead of as a comment, and backslashes too if they separate
/// paths.
fn escape(command: &str, has_literal_backslashes: bool) -> String {
    let mut quote = None;
    let mut result = String::with_capacity(command.len());
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        if c == '\\' && quote != Some('\'') {
            result.push(c);
            if has_literal_backslashes {
                result.push(c);
            } else {
                result.extend(chars.next());
            }
            continue;
        }
        match quote {
            None if matches!(c, '\'' | '"') => quote = Some(c),
            None if c == '#' => result.push('\\'),
            Some(q) if q == c => quote = None,
            _ => {}
        }
        result.push(c);
    }
    result
}

#[cfg(test)]
mod tests;
