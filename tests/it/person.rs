//! Lets a person take part in a test, with the real browser, clipboard and credentials.

#![expect(
    clippy::redundant_pub_crate,
    reason = "`unreachable_pub` refuses a plain `pub` here"
)]

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use dialoguer::{Confirm, Input};

use crate::project::Project;

pub(super) fn ask(prompt: &str) -> String {
    Input::new().with_prompt(prompt).interact_text().unwrap()
}

/// Asks again until the file exists, as a typo would waste time during a contest.
pub(super) fn ask_file(prompt: &str) -> String {
    let path: String = Input::new()
        .with_prompt(prompt)
        .validate_with(|path: &String| {
            let is_file = Path::new(path).is_file();
            is_file.then_some(()).ok_or("no such file")
        })
        .interact_text()
        .unwrap();
    let path = Path::new(&path).canonicalize().unwrap();
    path.to_str().unwrap().to_owned()
}

/// Shows what to do and waits until it is done.
pub(super) fn wait_for(instruction: &str) {
    let _: String = Input::new()
        .with_prompt(format!("{instruction}, then press Enter"))
        .allow_empty(true)
        .interact_text()
        .unwrap();
}

#[track_caller]
pub(super) fn confirm(question: &str) {
    let answer = Confirm::new().with_prompt(question).interact().unwrap();
    assert!(answer, "answered no: {question}");
}

/// Prepares a command on the terminal with the saved credentials, but without the user's settings.
pub(super) fn command(project: &Project, dir: &Path, args: &[&str]) -> Command {
    let mut command = isolated_command(project, dir, args);
    command.env("XDG_DATA_HOME", data_home());
    if let Some(token) = env::var_os("YUKICODER_TOKEN") {
        command.env("YUKICODER_TOKEN", token);
    }
    command
}

/// Prepares a command on the terminal that neither sees nor changes the saved credentials.
pub(super) fn isolated_command(project: &Project, dir: &Path, args: &[&str]) -> Command {
    let mut command = project.command_in(dir, args);
    // Browsers and clipboards may need the real home directory.
    for name in ["HOME", "USERPROFILE"] {
        match env::var_os(name) {
            Some(home) => command.env(name, home),
            None => command.env_remove(name),
        };
    }
    command
        .env("XDG_CONFIG_HOME", project.path("home/.config"))
        .env("XDG_DATA_HOME", project.path("home/.local/share"))
        .env("XDG_CACHE_HOME", project.path("home/.cache"))
        .stdin(Stdio::inherit())
        .stderr(Stdio::inherit());
    command
}

/// Runs a command that must succeed, and returns what it printed.
#[track_caller]
pub(super) fn succeed(mut command: Command) -> String {
    let output = command.output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    eprint!("{stdout}");
    assert!(output.status.success(), "{command:?} failed");
    stdout
}

/// Runs a command that shows a verdict, which may be a rejection, and returns the verdict.
#[track_caller]
pub(super) fn verdict(mut command: Command) -> String {
    let output = command.output().unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    eprint!("{stdout}");
    let line = stdout.lines().last().unwrap_or_default();
    assert!(line.contains("): "), "{command:?} showed no verdict");
    line.to_owned()
}

fn data_home() -> PathBuf {
    env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .unwrap_or_else(|| env::home_dir().unwrap().join(".local/share"))
}
