use std::{
    io::{self, PipeWriter, Write as _},
    os::unix::{fs::PermissionsExt, process::CommandExt},
    path::Path,
    process::Child,
    sync::{LazyLock, Mutex, PoisonError},
    thread,
    time::Duration,
};

use rustix::process::{
    Pid, Resource, Rlimit, Signal, getppid, getrlimit, kill_process, kill_process_group, setrlimit,
};

use super::Orphan;
pub(super) use std::env::split_paths;
pub(super) use std::process::Output;
pub use std::process::{Command, ExitStatus, Stdio};

/// What to stop when we end, as it doesn't get our signals.
static RUNNING: Mutex<Vec<Target>> = Mutex::new(Vec::new());

static GUARD_PIPE: LazyLock<Option<PipeWriter>> = LazyLock::new(|| start_guard().ok());

/// How often to look whether our parent is still there.
const PARENT_INTERVAL: Duration = Duration::from_secs(1);

/// Reads the targets that start and end. Groups are negative, like for `kill`.
///
/// The `kill` of dash takes `--` only after `-s`.
const GUARD: &str = r#"
trap '' HUP INT TERM
targets=' '
while read -r sign target; do
    case $sign in
        +) targets="$targets$target " ;;
        -) targets="${targets%% $target *} ${targets#* $target }" ;;
    esac
done
for target in $targets; do
    case $target in
        -*) kill -s KILL -- "$target" ;;
        *) kill "$target" ;;
    esac
done
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// A program along with every process it starts.
    Group(Pid),
    /// A program in our own group, as the terminal suspends those of others that read from it.
    Attached(Pid),
}

impl Target {
    fn stop(self) {
        // This fails if every process is gone, which is fine.
        let _ = match self {
            Self::Group(pid) => kill_process_group(pid, Signal::KILL),
            Self::Attached(pid) => kill_process(pid, Signal::TERM),
        };
    }

    /// Tells the guard that this starts or ends.
    fn tell_guard(self, sign: char) {
        if let Some(mut pipe) = GUARD_PIPE.as_ref() {
            let target = match self {
                Self::Group(pid) => -pid.as_raw_nonzero().get(),
                Self::Attached(pid) => pid.as_raw_nonzero().get(),
            };
            // Without the guard, only a `SIGKILL` leaves programs behind.
            let _ = pipe.write_all(format!("{sign} {target}\n").as_bytes());
        }
    }
}

/// Programs that must not outlive us.
pub(super) struct Group(Target);

impl Group {
    pub(super) fn spawn(command: &mut Command) -> io::Result<(Child, Self)> {
        Self::spawn_as(command.process_group(0), Target::Group)
    }

    /// Starts a program that can use the terminal.
    pub(super) fn spawn_attached(command: &mut Command) -> io::Result<(Child, Self)> {
        Self::spawn_as(command, Target::Attached)
    }

    fn spawn_as(command: &mut Command, target: fn(Pid) -> Target) -> io::Result<(Child, Self)> {
        // The guard takes a while to start, so it must not be behind the program.
        LazyLock::force(&GUARD_PIPE);
        // Lock before spawning, so that an interrupt doesn't miss the new program.
        let mut running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        let child = command.spawn()?;
        let target = target(Pid::from_child(&child));
        running.push(target);
        target.tell_guard('+');
        drop(running);
        Ok((child, Self(target)))
    }

    pub(super) fn kill(&self) {
        self.0.stop();
    }

    #[expect(
        clippy::significant_drop_tightening,
        reason = "no thread may start another program before we exit"
    )]
    pub(super) fn kill_all_and_exit(code: i32, cleanup: impl FnOnce()) -> ! {
        let running = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        for target in &*running {
            target.stop();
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
            .retain(|&target| target != self.0);
        self.0.tell_guard('-');
    }
}

/// Starts a process that stops the remaining targets when its input ends, which happens however we
/// die.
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

/// Finds the orphans other than us.
pub(super) fn orphans() -> Option<Vec<Orphan>> {
    let own_pid = std::process::id();
    // BusyBox takes only the second form.
    [
        &["x", "-o", "pid=,ppid=,tty=,etime=,command="][..],
        &["-o", "pid,ppid,tty,etime,args"],
    ]
    .iter()
    .find_map(|args| {
        let output = Command::new("ps")
            .args(*args)
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let list = String::from_utf8_lossy(&output.stdout);
        output
            .status
            .success()
            .then(|| find_orphans(&list, own_pid))
    })
}

/// Finds the orphans other than `own_pid` in what `ps` prints.
pub(super) fn find_orphans(list: &str, own_pid: u32) -> Vec<Orphan> {
    let processes: Vec<_> = list
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid: u32 = words.next()?.parse().ok()?;
            let parent: u32 = words.next()?.parse().ok()?;
            let (tty, elapsed) = (words.next()?, words.next()?);
            Some((pid, parent, tty, elapsed, words.collect::<Vec<_>>()))
        })
        .collect();
    let is_named = |command: &[&str], name| {
        let program = command.first().and_then(|path| path.rsplit('/').next());
        program == Some(name)
    };
    // On Linux, the systemd of the user can adopt orphans instead of the first process.
    let adopts = |parent| {
        parent == 1
            || processes
                .iter()
                .any(|(pid, .., command)| *pid == parent && is_named(command, "systemd"))
    };
    processes
        .iter()
        .filter(|(pid, parent, tty, _, command)| {
            *pid != own_pid && tty.starts_with('?') && is_named(command, "tj") && adopts(*parent)
        })
        .map(|(pid, _, _, elapsed, command)| Orphan {
            pid: *pid,
            elapsed: (*elapsed).to_owned(),
            command: command.join(" "),
        })
        .collect()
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
