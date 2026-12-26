use std::process::ExitCode;

use clap::Parser;
use tj::cli::{Cli, finish};

fn main() -> ExitCode {
    finish(&Cli::parse().run())
}
