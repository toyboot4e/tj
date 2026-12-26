//! Stands in for solutions, judges and other programs in tests, as Windows has no `sh`.
//!
//! The arguments are steps to take in order, such as `print 1 exit 2`.

use std::{
    collections::VecDeque,
    env,
    error::Error,
    fs,
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
    thread,
    time::Duration,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<ExitCode> {
    let executable = env::current_exe()?;
    let mut steps: VecDeque<_> = env::args().skip(1).collect();
    // Copies of this program under these names replace the clipboard and other programs.
    match executable.file_stem().and_then(|name| name.to_str()) {
        Some("pbcopy") => steps.push_front("save-stdin".into()),
        Some("browser") => steps.push_front("save-url".into()),
        // This is `a.out` or `a.exe`.
        Some("a") => steps.extend(["multiply".into(), "2".into()]),
        // The processes of the computer must not affect tests.
        Some("ps") => steps = ["print-processes".into()].into(),
        // These tell the default browser.
        Some("osascript" | "xdg-settings") => steps = ["print-browser".into()].into(),
        Some("checker") => steps = ["exit".into(), "0".into()].into(),
        _ => {}
    }

    while let Some(step) = steps.pop_front() {
        let mut argument = || {
            steps
                .pop_front()
                .ok_or_else(|| format!("{step} needs an argument"))
        };
        match step.as_str() {
            "print" => println!("{}", argument()?),
            "warn" => eprintln!("{}", argument()?),
            "write" => print!("{}", argument()?),
            "cat" => print!("{}", read_stdin()?),
            "multiply" => println!("{}", read_number()? * argument()?.parse::<i64>()?),
            "square" => println!("{}", read_number()?.pow(2)),
            "cube" => println!("{}", read_number()?.pow(3)),
            "add" => {
                let numbers = read_stdin()?;
                let numbers = numbers.split_whitespace().map(str::parse::<i64>);
                println!("{}", numbers.sum::<std::result::Result<i64, _>>()?);
            }
            "expect" => {
                if read_line()? != argument()? {
                    return Ok(ExitCode::FAILURE);
                }
            }
            "expect-end" => {
                if !read_stdin()?.is_empty() {
                    return Ok(ExitCode::FAILURE);
                }
            }
            "sleep" => {
                io::stdout().flush()?;
                thread::sleep(Duration::from_secs(argument()?.parse()?));
            }
            // Leaves a child behind that keeps the output open.
            "spawn-sleep" => {
                Command::new(&executable)
                    .args(["sleep", &argument()?])
                    .stdin(Stdio::null())
                    .spawn()?;
            }
            "save-pid" => fs::write(argument()?, std::process::id().to_string())?,
            // Runs the rest of the steps as a command, and waits for it.
            "host" => {
                command(&steps)?.status()?;
                steps.clear();
            }
            // Does the same without waiting, so that the command becomes an orphan.
            "abandon" => {
                command(&steps)?.spawn()?;
                steps.clear();
            }
            #[cfg(unix)]
            "leave-terminal" => {
                rustix::process::setsid()?;
            }
            "exit" => return Ok(ExitCode::from(argument()?.parse::<u8>()?)),
            // Compares the next argument with the words of the remaining files, joined without spaces.
            "check" => {
                println!("judged");
                let expected = argument()?;
                let mut actual = String::new();
                for file in steps {
                    actual.extend(fs::read_to_string(file)?.split_whitespace());
                }
                return Ok(ExitCode::from(u8::from(actual != expected)));
            }
            "copy" => {
                let source = argument()?;
                fs::copy(source, argument()?)?;
            }
            // Takes steps from a file with `#` comments.
            "run" => {
                let script = fs::read_to_string(argument()?)?;
                let words = script
                    .lines()
                    .filter(|line| !line.starts_with('#'))
                    .flat_map(str::split_whitespace);
                steps = words.map(str::to_owned).chain(steps).collect();
            }
            "run-stdin" => {
                let script = read_stdin()?;
                let words = script.split_whitespace().map(str::to_owned);
                steps = words.chain(steps).collect();
            }
            "print-processes" => print!("{}", fs::read_to_string(home()?.join("processes"))?),
            "print-browser" => print!("{}", fs::read_to_string(home()?.join("browser"))?),
            "save-stdin" => fs::write(home()?.join("clipboard"), read_stdin()?)?,
            "save-url" => fs::write(home()?.join("opened"), argument()?)?,
            _ => return Err(format!("unknown step: {step}").into()),
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn command(argv: &VecDeque<String>) -> Result<Command> {
    let program = argv.front().ok_or("no command")?;
    let mut command = Command::new(program);
    command
        .args(argv.iter().skip(1))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(command)
}

fn home() -> Result<PathBuf> {
    let home = env::var_os("HOME").ok_or("$HOME is not set")?;
    Ok(Path::new(&home).to_owned())
}

fn read_line() -> Result<String> {
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    Ok(line.trim_end().to_owned())
}

fn read_number() -> Result<i64> {
    Ok(read_line()?.parse()?)
}

fn read_stdin() -> Result<String> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    Ok(text)
}
