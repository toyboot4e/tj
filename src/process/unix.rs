use std::{
    io::{self, PipeWriter, Write as _},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::Path,
    process::{Child, Command, Stdio},
    sync::{LazyLock, Mutex, PoisonError},
    thread,
    time::Duration,
};

use rustix::process::{
    Pid, Resource, Rlimit, Signal, getppid, getrlimit, kill_process_group, setrlimit,
};

/// Process groups to kill when the user interrupts us, as they don't get the signal themselves.
static RUNNING: Mutex<Vec<Pid>> = Mutex::new(Vec::new());

static GUARD_PIPE: LazyLock<Option<PipeWriter>> = LazyLock::new(|| start_guard().ok());

/// How often to look whether our parent is still there.
const PARENT_INTERVAL: Duration = Duration::from_secs(1);

/// Reads the groups that start and end.
const GUARD: &str = r#"
trap '' HUP INT TERM
groups=' '
while read -r sign group; do
    case $sign in
        +) groups="$groups$group " ;;
        -) groups="${groups%% $group *} ${groups#* $group }" ;;
    esac
done
for group in $groups; do kill -9 -- "-$group"; done
"#;

/// A program along with every process it starts.
pub(super) struct Group(Pid);

impl Group {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        // The guard takes a while to start, so it must not be behind the program.
        LazyLock::force(&GUARD_PIPE);
        // Lock before spawning, so that an interrupt doesn't miss the new group.
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        let child = command.process_group(0).spawn()?;
        let pid = Pid::from_child(&child);
        running.push(pid);
        tell_guard('+', pid);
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
    pub(super) fn kill_all_and_exit(code: i32, cleanup: impl FnOnce()) -> ! {
        let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        for &group in &*running {
            let _ = kill_process_group(group, Signal::KILL);
        }
        cleanup();
        std::process::exit(code)
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        RUNNING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|&pid| pid != self.0);
        tell_guard('-', self.0);
    }
}

/// Tells the guard that a process group starts or ends.
fn tell_guard(sign: char, group: Pid) {
    if let Some(mut pipe) = GUARD_PIPE.as_ref() {
        // Without the guard, only a `SIGKILL` leaves programs behind.
        let _ = pipe.write_all(format!("{sign} {}\n", group.as_raw_nonzero()).as_bytes());
    }
}

/// Starts a process that kills the remaining groups when its input ends, which happens however we die.
fn start_guard() -> io::Result<PipeWriter> {
    let (input, pipe) = io::pipe()?;
    shell(GUARD)
        .current_dir("/")
        .stdin(input)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()?;
    Ok(pipe)
}

/// Exits when our parent does, as nobody is left to see the result.
pub(super) fn when_orphaned(exit: impl FnOnce() + Send + 'static) {
    let parent = getppid();
    thread::spawn(move || {
        while getppid() == parent {
            thread::sleep(PARENT_INTERVAL);
        }
        exit();
    });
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
