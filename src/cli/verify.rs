use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use clap::Args;

use super::{Error, parse_seconds};
use crate::{config::Config, files, http::Client, paths, verify};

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
    pub(super) fn run(self, client: &Client) -> Result<bool, Error> {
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

fn write_gitignore() -> Result<(), files::Error> {
    let path = Path::new(paths::VERIFY_GITIGNORE);
    if !path.exists() {
        files::write(path, ".gitignore\ncache/\n")?;
    }
    Ok(())
}
