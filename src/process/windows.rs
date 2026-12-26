use std::{
    io,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::Path,
    process::{Child, Command},
    sync::{Mutex, PoisonError},
};

use win32job::{ExtendedLimitInfo, Job};

/// A program along with every process it starts, which die when the job is closed.
pub(super) struct Group(Mutex<Option<Job>>);

impl Group {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        let job = Job::create_with_limit_info(ExtendedLimitInfo::new().limit_kill_on_job_close())
            .map_err(io::Error::other)?;
        let mut child = command.spawn()?;
        if let Err(e) = job.assign_process(child.as_raw_handle() as isize) {
            // A process that has already exited cannot join a job, which is fine.
            if child.try_wait()?.is_none() {
                child.kill()?;
                child.wait()?;
                return Err(io::Error::other(e));
            }
        }
        Ok((child, Self(Mutex::new(Some(job)))))
    }

    /// Starts a program that can use the terminal. It outlives us, as there is no way to ask it to
    /// stop, and killing `git` would leave its lock files.
    pub(super) fn spawn_attached(command: &mut Command) -> io::Result<(Child, Self)> {
        Ok((command.spawn()?, Self(Mutex::new(None))))
    }

    pub(super) fn kill(&self) {
        drop(self.0.lock().unwrap_or_else(PoisonError::into_inner).take());
    }

    /// Windows closes the jobs when we exit.
    pub(super) fn kill_all_and_exit(code: i32, cleanup: impl FnOnce()) -> ! {
        cleanup();
        std::process::exit(code)
    }
}

/// Does nothing, as Windows doesn't tell when the parent exits.
pub(super) fn when_orphaned(_exit: impl FnOnce() + Send + 'static) {}

/// Does nothing, as the size is a property of each executable here.
pub const fn raise_stack_limit() {}

/// Returns a command that runs a script in the shell of the system.
#[must_use]
pub fn shell(script: &str) -> Command {
    let mut command = Command::new("cmd");
    // `cmd` has quoting rules of its own: with `/S`, it strips only the outermost quotes.
    command.raw_arg(format!("/D /S /C \"{script}\""));
    command
}

pub(super) fn is_executable(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}
