//! Asks the host to run programs, as WASI has no processes. The page in `website` is such a host.
//!
//! The host provides [`DEVICE`]. We write the JSON of a [`Request`] in one line and then the input,
//! and read the JSON of a [`Response`] in one line, and then stdout and stderr. The program has ended
//! by then, as there are no threads either.

use std::{
    ffi::OsStr,
    fmt,
    fs::File,
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use super::{Execution, Orphan};

const DEVICE: &str = "/dev/spawn";

#[derive(Serialize)]
struct Request<'a> {
    argv: &'a [String],
    env: &'a [(String, String)],
    dir: PathBuf,
    /// The time limit in seconds.
    limit: Option<f64>,
}

#[derive(Deserialize)]
struct Response {
    /// Why the program did not start.
    error: Option<String>,
    status: i32,
    timed_out: bool,
    /// In seconds.
    elapsed: f64,
    memory: u64,
    /// The length of stdout in bytes.
    stdout: usize,
}

/// Does the same as [`std::process::ExitStatus`], which nobody can create here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExitStatus(i32);

impl ExitStatus {
    #[must_use]
    pub const fn success(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn code(self) -> Option<i32> {
        Some(self.0)
    }
}

impl fmt::Display for ExitStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "exit status: {}", self.0)
    }
}

/// The input of a program, or what happens to its output.
#[derive(Debug, Default)]
pub enum Stdio {
    #[default]
    Inherit,
    Null,
    Piped,
    File(File),
}

impl Stdio {
    #[must_use]
    pub const fn null() -> Self {
        Self::Null
    }

    #[must_use]
    pub const fn piped() -> Self {
        Self::Piped
    }
}

impl From<File> for Stdio {
    fn from(file: File) -> Self {
        Self::File(file)
    }
}

pub(super) struct Output {
    pub(super) status: ExitStatus,
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
}

/// The part of [`std::process::Command`] that we need.
#[derive(Debug, Default)]
pub struct Command {
    argv: Vec<String>,
    env: Vec<(String, String)>,
    dir: PathBuf,
    stdin: Stdio,
    stdout: Stdio,
    stderr: Stdio,
}

impl Command {
    pub(super) fn new(program: &str) -> Self {
        Self {
            argv: vec![program.to_owned()],
            ..Self::default()
        }
    }

    pub(super) fn args(&mut self, args: &[String]) -> &mut Self {
        self.argv.extend_from_slice(args);
        self
    }

    pub fn env(&mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> &mut Self {
        let text = |s: &OsStr| s.to_string_lossy().into_owned();
        self.env.push((text(key.as_ref()), text(value.as_ref())));
        self
    }

    pub fn envs(
        &mut self,
        variables: impl IntoIterator<Item = (impl AsRef<OsStr>, impl AsRef<OsStr>)>,
    ) -> &mut Self {
        for (key, value) in variables {
            self.env(key, value);
        }
        self
    }

    pub fn current_dir(&mut self, dir: impl AsRef<Path>) -> &mut Self {
        dir.as_ref().clone_into(&mut self.dir);
        self
    }

    pub(super) fn stdin(&mut self, stdin: Stdio) -> &mut Self {
        self.stdin = stdin;
        self
    }

    pub(super) fn stdout(&mut self, stdout: Stdio) -> &mut Self {
        self.stdout = stdout;
        self
    }

    pub(super) fn stderr(&mut self, stderr: Stdio) -> &mut Self {
        self.stderr = stderr;
        self
    }

    /// Runs the program until it ends.
    pub(super) fn execute(&mut self, limit: Option<Duration>) -> io::Result<Execution> {
        let request = Request {
            argv: &self.argv,
            env: &self.env,
            dir: std::env::current_dir()?.join(&self.dir),
            limit: limit.map(|limit| limit.as_secs_f64()),
        };
        let mut message = serde_json::to_vec(&request)?;
        message.push(b'\n');
        if let Stdio::File(file) = &mut self.stdin {
            file.read_to_end(&mut message)?;
        }
        let mut device = File::options().read(true).write(true).open(DEVICE)?;
        device.write_all(&message)?;
        let mut answer = vec![];
        device.read_to_end(&mut answer)?;

        let invalid = || io::Error::from(io::ErrorKind::InvalidData);
        let end = answer
            .iter()
            .position(|&b| b == b'\n')
            .ok_or_else(invalid)?;
        let response: Response = serde_json::from_slice(&answer[..end])?;
        if let Some(error) = response.error {
            return Err(io::Error::new(io::ErrorKind::NotFound, error));
        }
        let mut stdout = answer.split_off(end + 1);
        if response.stdout > stdout.len() {
            return Err(invalid());
        }
        let stderr = stdout.split_off(response.stdout);
        Ok(Execution {
            status: ExitStatus(response.status),
            timed_out: response.timed_out,
            elapsed: Duration::try_from_secs_f64(response.elapsed).map_err(io::Error::other)?,
            memory: response.memory,
            stdout,
            stderr,
        })
    }
}

/// A program that has ended already.
pub(super) struct Child(Output);

impl Child {
    #[expect(clippy::unnecessary_wraps, reason = "it can fail on other systems")]
    pub(super) const fn wait(&mut self) -> io::Result<ExitStatus> {
        Ok(self.0.status)
    }

    #[expect(clippy::unnecessary_wraps, reason = "it can fail on other systems")]
    pub(super) fn wait_with_output(self) -> io::Result<Output> {
        Ok(self.0)
    }
}

pub(super) struct Group;

impl Group {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let Execution {
            status,
            stdout,
            stderr,
            ..
        } = command.execute(None)?;
        if matches!(command.stdout, Stdio::Inherit) {
            io::stdout().write_all(&stdout)?;
        }
        if matches!(command.stderr, Stdio::Inherit) {
            io::stderr().write_all(&stderr)?;
        }
        let output = Output {
            status,
            stdout,
            stderr,
        };
        Ok((Child(output), Self))
    }

    pub(super) fn spawn_attached(command: &mut Command) -> io::Result<(Child, Self)> {
        Self::spawn(command)
    }

    pub(super) fn kill_all_and_exit(code: i32, cleanup: impl FnOnce()) -> ! {
        cleanup();
        std::process::exit(code)
    }
}

pub(super) const fn orphans() -> Option<Vec<Orphan>> {
    None
}

/// Does the same as [`std::env::split_paths`], which panics here.
pub(super) fn split_paths(paths: &OsStr) -> impl Iterator<Item = PathBuf> {
    let paths = paths.to_string_lossy().into_owned();
    paths
        .split(':')
        .map(PathBuf::from)
        .collect::<Vec<_>>()
        .into_iter()
}

/// Does nothing, as the host decides.
pub const fn raise_stack_limit() {}

/// Returns a command that runs a script in the shell of the host.
#[must_use]
pub fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(&["-c".to_owned(), script.to_owned()]);
    command
}

pub(super) fn is_executable(path: &Path) -> bool {
    path.is_file()
}
