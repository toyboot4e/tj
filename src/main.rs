use std::process::ExitCode;

use clap::Parser;
use toy_verify::cli::Cli;

fn main() -> anyhow::Result<ExitCode> {
    Ok(if Cli::parse().run()? {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
