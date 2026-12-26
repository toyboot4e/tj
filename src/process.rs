use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail, ensure};

/// Runs a command to completion, failing on a non-zero exit status.
pub fn run(argv: &[String]) -> Result<()> {
    run_with_secrets(argv, &[])
}

/// Like [`run`], but appends arguments that must not be logged.
pub fn run_with_secrets(argv: &[String], secrets: &[String]) -> Result<()> {
    let masked = if secrets.is_empty() { "" } else { " ***" };
    eprintln!("$ {}{masked}", join(argv)?);
    let status = command(argv)?
        .args(secrets)
        .status()
        .with_context(|| format!("failed to run {}", argv[0]))?;
    ensure!(status.success(), "{} failed: {status}", argv[0]);
    Ok(())
}

pub fn output(argv: &[String]) -> Result<String> {
    let output = command(argv)?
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

pub fn join(argv: &[String]) -> Result<String> {
    Ok(shlex::try_join(argv.iter().map(String::as_str))?)
}

#[must_use]
pub fn which(name: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|path| is_executable(path))
}

fn command(argv: &[String]) -> Result<Command> {
    let [program, rest @ ..] = argv else {
        bail!("empty command");
    };
    let mut command = Command::new(program);
    command.args(rest).stdin(Stdio::null());
    Ok(command)
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}
