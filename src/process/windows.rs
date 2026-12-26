use std::{
    io,
    os::windows::{io::AsRawHandle, process::CommandExt},
    path::Path,
    process::Child,
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};

use sysinfo::{Process, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind};
use win32job::{ExtendedLimitInfo, Job};

use super::Orphan;
pub(super) use std::env::split_paths;
pub(super) use std::process::Output;
pub use std::process::{Command, ExitStatus, Stdio};

/// How often to look whether our parent is still there.
const PARENT_INTERVAL: Duration = Duration::from_secs(1);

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

/// Exits when our parent does, as nobody is left to see the result.
pub(super) fn when_orphaned(exit: impl FnOnce() + Send + 'static) {
    thread::spawn(move || {
        let Ok(mut system) = System::new() else {
            return;
        };
        let own_pid = sysinfo::Pid::from_u32(std::process::id());
        // The start tells the parent from a later process with the same PID.
        let mut started = |pid| {
            system.refresh_processes_specifics(
                ProcessesToUpdate::Some(&[pid]),
                true,
                ProcessRefreshKind::nothing(),
            );
            let process = system.process(pid)?;
            Some((process.start_time(), process.parent()))
        };
        let Some((_, Some(parent))) = started(own_pid) else {
            return;
        };
        let Some((start, _)) = started(parent) else {
            return;
        };
        while started(parent).is_some_and(|(now, _)| now == start) {
            thread::sleep(PARENT_INTERVAL);
        }
        exit();
    });
}

/// Finds the orphans other than us.
pub(super) fn orphans() -> Option<Vec<Orphan>> {
    let own_pid = std::process::id();
    let system = System::new_with_specifics(
        RefreshKind::nothing()
            .with_processes(ProcessRefreshKind::nothing().with_cmd(UpdateKind::OnlyIfNotSet)),
    )
    .ok()?;
    let is_orphan = |process: &Process| {
        // A later process can have the PID of the parent.
        let parent = process.parent().and_then(|pid| system.process(pid));
        parent.is_none_or(|parent| parent.start_time() > process.start_time())
    };
    let orphans = system
        .processes()
        .values()
        .filter(|process| {
            process.pid().as_u32() != own_pid
                // Otherwise it has ended since it was listed.
                && process.start_time() != 0
                && process.name().eq_ignore_ascii_case("tj.exe")
                && is_orphan(process)
        })
        .map(|process| {
            let seconds = process.run_time();
            let words: Vec<_> = process.cmd().iter().map(|s| s.to_string_lossy()).collect();
            Orphan {
                pid: process.pid().as_u32(),
                elapsed: format!(
                    "{:02}:{:02}:{:02}",
                    seconds / 3600,
                    seconds / 60 % 60,
                    seconds % 60
                ),
                command: words.join(" "),
            }
        })
        .collect();
    Some(orphans)
}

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
