use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Duration,
};

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use rlimit::Resource;
use toy_verify::{config::Config, process, verify};

#[derive(Debug, Parser)]
#[command(version, about)]
struct Cli {
    /// Path to the config file [default: .verify-helper/config.toml]
    #[arg(long, global = true)]
    config_file: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Download test cases and run verification files against them
    Run(RunArgs),
}

#[derive(Debug, Args)]
struct RunArgs {
    /// Verification files [default: every `*.test.*` file]
    paths: Vec<PathBuf>,

    /// Number of test cases to run in parallel
    #[arg(short, long, default_value_t = 1)]
    jobs: usize,

    /// Stop starting new files after this many seconds, and fail if any are left
    #[arg(long, value_parser = parse_seconds)]
    timeout: Option<Duration>,

    /// Time limit per test case in seconds
    #[arg(long, default_value_t = 60.0)]
    tle: f64,
}

fn main() -> Result<ExitCode> {
    let cli = Cli::parse();
    let config = Config::load(cli.config_file.as_deref())?;
    match cli.command {
        Command::Run(args) => run(&config, args),
    }
}

fn run(config: &Config, args: RunArgs) -> Result<ExitCode> {
    process::which("oj").context("`oj` not found: install online-judge-tools")?;
    raise_stack_limit();
    write_gitignore()?;

    let paths = if args.paths.is_empty() {
        verify::find_files(config, Path::new("."))?
    } else {
        args.paths
    };
    let options = verify::Options {
        tle: args.tle,
        jobs: args.jobs,
        timeout: args.timeout,
    };
    let summary = verify::run(config, paths, options)?;
    summary.show();
    Ok(if summary.succeeded() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Solutions inherit the limit, and deep recursion is common in them.
fn raise_stack_limit() {
    if let Err(e) = Resource::STACK
        .get_hard()
        .and_then(|hard| Resource::STACK.set(hard, hard))
    {
        eprintln!("warning: failed to raise the stack size limit: {e}");
    }
}

fn write_gitignore() -> Result<()> {
    let path = Path::new(".verify-helper/.gitignore");
    if !path.exists() {
        fs::create_dir_all(".verify-helper")?;
        fs::write(path, ".gitignore\ncache/\n").context("failed to write .gitignore")?;
    }
    Ok(())
}

fn parse_seconds(s: &str) -> Result<Duration> {
    Ok(Duration::try_from_secs_f64(s.parse()?)?)
}
