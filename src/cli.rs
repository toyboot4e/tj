use std::{
    env, io,
    num::ParseFloatError,
    path::PathBuf,
    process::ExitCode,
    time::{Duration, SystemTime, TryFromFloatSecsError},
};

use clap::{
    Args, Parser, Subcommand,
    builder::styling::{AnsiColor, Styles},
};
use thiserror::Error;

use crate::{
    case, companion, config, desktop,
    error::Chain,
    files,
    http::{self, Client},
    judge, language,
    paths::UnknownHome,
    process::{self, kill_children_on_interrupt, raise_stack_limit},
    project, runner,
    session::{self, Session},
    style,
};

mod account;
mod cases;
mod columns;
mod contest;
mod demo;
mod doctor;
mod history;
mod languages;
mod results;
mod screen;
mod standings;
mod submit;
mod verify;
mod watch;

/// Why a command cannot finish.
#[derive(Debug, Error)]
pub enum Error {
    #[error("the current directory is unknown")]
    CurrentDir(#[source] io::Error),
    #[error("failed to read the answer")]
    Prompt(#[from] dialoguer::Error),
    #[error("failed to ask: choose tasks with --choice")]
    ChooseTasks(#[source] dialoguer::Error),
    #[error("failed to read stdin")]
    Stdin(#[source] io::Error),
    #[error("--split-index {index} must be less than --split-size {size}")]
    SplitIndex { size: u64, index: u64 },
    #[error("--google is only for shareoj")]
    GoogleElsewhere,
    #[error("nothing is given")]
    NoSecret,
    #[error("{} already has test cases", .0.display())]
    HasCases(PathBuf),
    #[error("test case {0} not found")]
    CaseNotFound(String),
    #[error("failed to parse {}", path.display())]
    Settings {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    #[error("{} already exists", .0.display())]
    Exists(PathBuf),
    #[error("task {id} not found in {contest}")]
    TaskNotFound { id: String, contest: String },
    #[error("invalid task: {0}")]
    InvalidTask(String),
    #[error("give both a file and --url outside contest directories")]
    NothingToSubmit(#[source] project::Error),
    #[error("give a file, as the template doesn't tell which one to submit")]
    NoFile,
    #[error("{} is empty", .0.display())]
    EmptyFile(PathBuf),
    #[error("run `tj login yukicoder` first")]
    NoKey,
    #[error("{} is not UTF-8", .0.display())]
    NotUtf8(PathBuf),
    #[error("the file is ignored, so there is nothing to test")]
    NoTarget,
    #[error("choose one language with --language")]
    AmbiguousLanguage,
    #[error("give a handle, or set codeforces_handle in config.toml")]
    NoHandle,
    #[error("failed to use the terminal")]
    Terminal(#[source] io::Error),
    #[error("give a contest of AtCoder with --contest")]
    NoContest,
    #[error(transparent)]
    Desktop(#[from] desktop::Error),
    #[error(transparent)]
    Language(#[from] language::Error),
    #[error(transparent)]
    UnknownHome(#[from] UnknownHome),
    #[error(transparent)]
    Case(#[from] case::Error),
    #[error(transparent)]
    Companion(#[from] companion::Error),
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    File(#[from] files::Error),
    #[error(transparent)]
    Http(#[from] http::Error),
    #[error(transparent)]
    Judge(#[from] judge::Error),
    #[error(transparent)]
    Process(#[from] process::Error),
    #[error(transparent)]
    Project(#[from] project::Error),
    #[error(transparent)]
    Runner(#[from] runner::Error),
    #[error(transparent)]
    Session(#[from] session::Error),
    #[error(transparent)]
    Verify(#[from] crate::verify::Error),
}

#[derive(Debug, Error)]
enum SecondsError {
    #[error(transparent)]
    Number(#[from] ParseFloatError),
    #[error(transparent)]
    Range(#[from] TryFromFloatSecsError),
}

const HELP_STYLES: Styles = Styles::styled()
    .literal(AnsiColor::Cyan.on_default().bold())
    .placeholder(AnsiColor::Cyan.on_default())
    .context(AnsiColor::Magenta.on_default());

#[derive(Debug, Parser)]
#[command(version, about, styles = HELP_STYLES)]
pub struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show what other commands look like, without running them
    Demo(demo::Demo),
    /// Check your logins, settings, contest directory, programs and orphaned processes
    Doctor,

    /// Save a session cookie (AtCoder), an API key (yukicoder) or a login (ShareOJ)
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

    /// Wait for the verdict on the latest submission to AtCoder or Codeforces
    #[command(visible_alias = "w")]
    Watch(watch::Watch),
    /// Follow the standings of a contest of AtCoder, with your favorite users
    Standings(standings::ShowStandings),
    /// Show what a user solved on AtCoder, day by day
    History(history::History),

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
    /// Show how `tj verify` runs each language, and which changes make it run files again
    Languages(languages::Languages),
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
    pub fn run(self) -> Result<bool, Error> {
        self.run_with(|| Ok(Client::new(Session::load()?)), SystemTime::now())
    }

    /// Does the same as [`Cli::run`] with another client and time.
    ///
    /// # Errors
    ///
    /// Fails like [`Cli::run`], or if the client is needed but cannot be created.
    pub fn run_with(
        self,
        client: impl Fn() -> Result<Client, Error>,
        now: SystemTime,
    ) -> Result<bool, Error> {
        raise_stack_limit();
        kill_children_on_interrupt(screen::release)?;
        match self.command {
            Command::Download(args) => args.run(&client()?).map(|()| true),
            Command::Listen(args) => args.run().map(|()| true),
            Command::Test(args) => args.run(),
            Command::TestReactive(args) => args.run(),
            Command::GenerateInput(args) => args.run(),
            Command::GenerateOutput(args) => args.run().map(|()| true),
            Command::Submit(args) => args.run(&mut client()?),
            Command::Watch(args) => args.run(&client()?),
            Command::Standings(args) => args.run(&client()?).map(|()| true),
            Command::History(args) => args.run(&client()?, now).map(|()| true),
            Command::Login(args) => args.run(client()?),
            Command::Logout(args) => args.run().map(|()| true),
            Command::Session => account::show_session(&mut client()?),
            Command::New(args) => args.run(&client()?).map(|()| true),
            Command::Add(args) => args.run(&client()?).map(|()| true),
            Command::Contest(args) => args.run(&client()?).map(|()| true),
            Command::Task(args) => args.run(&client()?).map(|()| true),
            Command::Tasks(args) => args.run(&client()?).map(|()| true),
            Command::Url(args) => args.run().map(|()| true),
            Command::Format(args) => args.run(&client()?).map(|()| true),
            Command::ConfigDir => Ok(contest::show_config_dir().map(|()| true)?),
            Command::Templates => contest::show_templates().map(|()| true),
            Command::Verify(args) => args.run(&client()?),
            Command::Languages(args) => {
                args.run();
                Ok(true)
            }
            Command::Doctor => Ok(doctor::run(client)),
            Command::Demo(args) => args.run().map(|()| true),
        }
    }
}

/// Shows the error if there is one, and returns the exit status.
pub fn finish(result: &Result<bool, Error>) -> ExitCode {
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!(
                "{} {}",
                style::error(),
                style::code_stderr(&Chain(e).to_string())
            );
            ExitCode::FAILURE
        }
    }
}

fn parse_seconds(s: &str) -> Result<Duration, SecondsError> {
    Ok(Duration::try_from_secs_f64(s.parse()?)?)
}

fn current_dir() -> Result<PathBuf, Error> {
    env::current_dir().map_err(Error::CurrentDir)
}
