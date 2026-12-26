use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context, Result};
use clap::Args;

use super::parse_seconds;
use crate::{config::Config, http::Client, paths, verify};

#[derive(Debug, Args)]
pub(super) struct Verify {
    /// Verification files [default: all of them]
    paths: Vec<PathBuf>,

    #[arg(long, help = format!("Path to the config file [default: {}]", paths::VERIFY_CONFIG))]
    config_file: Option<PathBuf>,

    /// Number of files and test cases to run in parallel
    #[arg(short, long, default_value_t = 1)]
    jobs: usize,

    /// Stop starting new files after this many seconds, and fail if any are left
    #[arg(long, value_parser = parse_seconds)]
    timeout: Option<Duration>,

    /// Verify files even if nothing has changed since they passed
    #[arg(short, long)]
    force: bool,

    /// Time limit per test case in seconds
    #[arg(long, value_parser = parse_seconds, default_value = "60")]
    tle: Duration,
}

impl Verify {
    pub(super) fn run(self, client: &Client) -> Result<bool> {
        let config = Config::load(self.config_file.as_deref())?;
        write_gitignore()?;
        let paths = if self.paths.is_empty() {
            verify::find_files(&config, Path::new("."))?
        } else {
            self.paths
        };
        let options = verify::Options {
            tle: self.tle,
            jobs: self.jobs,
            timeout: self.timeout,
            force: self.force,
        };
        let summary = verify::run(&config, client, paths, options)?;
        summary.show();
        Ok(summary.succeeded())
    }
}

fn write_gitignore() -> Result<()> {
    let path = Path::new(paths::VERIFY_GITIGNORE);
    if !path.exists() {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, ".gitignore\ncache/\n").context("failed to write .gitignore")?;
    }
    Ok(())
}
