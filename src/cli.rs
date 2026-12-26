use std::{path::PathBuf, time::Duration};

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

use crate::{
    http::Client,
    process::{kill_children_on_interrupt, raise_stack_limit},
    session::Session,
};

mod account;
mod cases;
mod contest;
mod submit;
mod verify;
mod watch;

#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Download the test cases of a problem
    #[command(visible_aliases = ["d", "dl"])]
    Download(cases::Download),
    /// Receive samples from the Competitive Companion browser extension
    Listen(cases::Listen),
    /// Run a solution against test cases
    #[command(visible_alias = "t")]
    Test(cases::Test),
    /// Connect a solution to an interactive judge
    #[command(visible_alias = "t/i", alias = "t/r", alias = "test-interactive")]
    TestReactive(cases::TestReactive),
    /// Generate random inputs, or look for one that breaks a solution
    #[command(visible_alias = "g/i")]
    GenerateInput(cases::GenerateInput),
    /// Generate the missing outputs with a reference solution
    #[command(visible_alias = "g/o")]
    GenerateOutput(cases::GenerateOutput),
    /// Submit a solution
    #[command(visible_alias = "s")]
    Submit(submit::Submit),

    /// Wait for the verdict on the latest submission to Codeforces
    #[command(visible_alias = "w")]
    Watch(watch::Watch),

    /// Save a session cookie (AtCoder) or an API key (yukicoder)
    Login(account::Login),
    /// Delete saved credentials
    Logout(account::Logout),
    /// Check whether the saved credentials work
    Session,

    /// Create a directory for a contest of AtCoder or Codeforces
    #[command(visible_alias = "n")]
    New(contest::New),
    /// Add tasks to the current contest directory
    #[command(visible_alias = "a")]
    Add(contest::Add),
    /// Show a contest
    Contest(contest::ShowContest),
    /// Show a task
    Task(contest::ShowTask),
    /// List the tasks of a contest
    Tasks(contest::ShowTasks),
    /// Show the URL of a contest or a task
    Url(contest::ShowUrl),
    /// Fill in a format string with a contest and a task
    Format(contest::ShowFormat),
    /// Show the directory with config.toml and templates
    ConfigDir,
    /// List the templates
    Templates,

    /// Verify a library with its `*.test.*` files
    #[command(visible_aliases = ["run", "all"])]
    Verify(verify::Verify),
}

/// Where test cases are.
#[derive(Debug, Args)]
struct CaseArgs {
    /// Directory of test cases [default: `test` or `tests`]
    #[arg(short, long)]
    directory: Option<PathBuf>,

    /// File name format, with %s for the name and %e for `in` or `out`
    #[arg(short, long, default_value = crate::case::DEFAULT_FORMAT)]
    format: String,
}

impl Cli {
    /// Runs the command and returns whether it succeeded.
    ///
    /// # Errors
    ///
    /// Fails if the command cannot finish. A wrong answer is `false` instead.
    pub fn run(self) -> Result<bool> {
        raise_stack_limit();
        kill_children_on_interrupt()?;
        let client = || anyhow::Ok(Client::new(Session::load()?));
        match self.command {
            Command::Download(args) => args.run(&client()?).map(|()| true),
            Command::Listen(args) => args.run().map(|()| true),
            Command::Test(args) => args.run(),
            Command::TestReactive(args) => args.run(),
            Command::GenerateInput(args) => args.run(),
            Command::GenerateOutput(args) => args.run().map(|()| true),
            Command::Submit(args) => args.run(&client()?),
            Command::Watch(args) => args.run(&client()?),
            Command::Login(args) => args.run(),
            Command::Logout(args) => args.run().map(|()| true),
            Command::Session => account::show_session(&client()?),
            Command::New(args) => args.run(&client()?).map(|()| true),
            Command::Add(args) => args.run(&client()?).map(|()| true),
            Command::Contest(args) => args.run(&client()?).map(|()| true),
            Command::Task(args) => args.run(&client()?).map(|()| true),
            Command::Tasks(args) => args.run(&client()?).map(|()| true),
            Command::Url(args) => args.run().map(|()| true),
            Command::Format(args) => args.run(&client()?).map(|()| true),
            Command::ConfigDir => contest::show_config_dir().map(|()| true),
            Command::Templates => contest::show_templates().map(|()| true),
            Command::Verify(args) => args.run(&client()?),
        }
    }
}

fn parse_seconds(s: &str) -> Result<Duration> {
    Ok(Duration::try_from_secs_f64(s.parse()?)?)
}
