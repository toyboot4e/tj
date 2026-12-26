use std::{
    io,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::Path,
    process::{Child, Command},
    sync::{Mutex, PoisonError},
};

use rustix::process::{Pid, Resource, Rlimit, Signal, getrlimit, kill_process_group, setrlimit};

/// Process groups to kill when the user interrupts us, as they don't get the signal themselves.
static RUNNING: Mutex<Vec<Pid>> = Mutex::new(Vec::new());

/// A program along with every process it starts.
pub(super) struct Group(Pid);

impl Group {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        // Lock before spawning, so that an interrupt doesn't miss the new group.
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        let child = command.process_group(0).spawn()?;
        let pid = Pid::from_child(&child);
        running.push(pid);
        drop(running);
        Ok((child, Self(pid)))
    }

    pub(super) fn kill(&self) {
        // This fails if every process in the group is gone, which is fine.
        let _ = kill_process_group(self.0, Signal::KILL);
    }

    #[expect(
        clippy::significant_drop_tightening,
        reason = "no thread may start another program before we exit"
    )]
    pub(super) fn kill_all_and_exit(code: i32) -> ! {
        let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        for &group in &*running {
            let _ = kill_process_group(group, Signal::KILL);
        }
        std::process::exit(code)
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

/// Raises the limit that solutions inherit, as deep recursion is common in them.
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

/// Returns a command that runs a script in the shell of the system.
#[must_use]
pub fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", script]);
    command
}

pub(super) fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
