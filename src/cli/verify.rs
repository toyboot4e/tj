use std::{
    env,
    io::{self, IsTerminal as _},
    iter,
    path::{Path, PathBuf},
    time::Duration,
};

use clap::{Args, value_parser};
use console::truncate_str;

use super::{Error, parse_seconds};
use crate::{
    config::Config,
    files,
    http::Client,
    parallel, paths, process,
    verify::{self, Printer, Split},
};

mod view;

/// How much of the command the summary shows.
const COMMAND_WIDTH: usize = 60;

#[derive(Debug, Args)]
pub(super) struct Verify {
    /// Verification files [default: all of them]
    paths: Vec<PathBuf>,

    #[arg(long, help = format!("Path to the config file [default: {}]", paths::VERIFY_CONFIG))]
    config_file: Option<PathBuf>,

    /// Number of files and test cases to run in parallel [default: half of the CPUs, up to 8]
    #[arg(short, long)]
    jobs: Option<usize>,

    /// Stop starting new files after this many seconds, and fail if any are left
    #[arg(long, value_parser = parse_seconds)]
    timeout: Option<Duration>,

    /// Verify files even if nothing has changed since they passed
    #[arg(short, long)]
    force: bool,

    /// Browse the files and their test cases while they run. Without a terminal, this does nothing
    #[arg(short, long, conflicts_with = "list_dependencies")]
    interactive: bool,

    /// Show which files make the verification files run again when they change, without running any
    #[arg(long)]
    list_dependencies: bool,

    /// Time limit per test case in seconds
    #[arg(long, value_parser = parse_seconds, default_value = "60")]
    tle: Duration,

    /// Split the files into this many parts, to verify them on several machines
    #[arg(long, value_name = "N", requires = "split_index", value_parser = value_parser!(u64).range(1..))]
    split_size: Option<u64>,

    /// Verify only this part of the files, from 0
    #[arg(long, value_name = "I", requires = "split_size")]
    split_index: Option<u64>,
}

impl Verify {
    pub(super) fn run(self, client: &Client) -> Result<bool, Error> {
        let config = Config::load(self.config_file.as_deref())?;
        let mut paths = if self.paths.is_empty() {
            verify::find_files(&config, Path::new("."))?
        } else {
            self.paths
        };
        if let Some((size, index)) = self.split_size.zip(self.split_index) {
            if index >= size {
                return Err(Error::SplitIndex { size, index });
            }
            let split = Split { size, index };
            paths.retain(|path| split.contains(path));
        }
        if self.list_dependencies {
            for path in verify::dependencies(&config, &paths)? {
                println!("{}", path.display());
            }
            return Ok(true);
        }
        write_gitignore()?;
        let options = verify::Options {
            tle: self.tle,
            jobs: self.jobs.unwrap_or_else(parallel::timed_jobs),
            timeout: self.timeout,
            force: self.force,
        };
        let args = env::args_os().skip(1);
        let args = args.map(|arg| arg.to_string_lossy().into_owned());
        let command: Vec<_> = iter::once("tj".to_owned()).chain(args).collect();
        let command = process::join(&command).unwrap_or_else(|_| "tj verify".to_owned());
        // Shells can expand a pattern to many files.
        let command = truncate_str(&command, COMMAND_WIDTH, "…");
        let is_interactive = self.interactive && !paths.is_empty();
        if is_interactive && io::stdout().is_terminal() && io::stdin().is_terminal() {
            return view::show(&config, client, &paths, options, &command);
        }
        let summary = verify::run(
            &config,
            client,
            paths.clone(),
            options,
            &Printer::new(&paths),
        )?;
        summary.show(&command);
        Ok(summary.succeeded())
    }
}

fn write_gitignore() -> Result<(), files::Error> {
    let path = Path::new(paths::VERIFY_GITIGNORE);
    if !path.exists() {
        files::write(path, ".gitignore\ncache/\n")?;
    }
    Ok(())
}
