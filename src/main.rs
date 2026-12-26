use std::process::ExitCode;

use clap::Parser;
use tj::cli::Cli;

fn main() -> anyhow::Result<ExitCode> {
    Ok(if Cli::parse().run()? {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
