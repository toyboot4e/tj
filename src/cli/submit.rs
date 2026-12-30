use std::{
    collections::BTreeMap,
    io::{self, IsTerminal as _},
    path::{Path, PathBuf},
};

use clap::Args;
use dialoguer::theme::ColorfulTheme;

use super::{
    Error,
    account::renew_shareoj,
    cases::test_dir,
    contest::Settings,
    current_dir,
    watch::{show, watch, watch_atcoder},
};
use crate::{
    case::{DEFAULT_FORMAT, Format},
    config::Config,
    desktop::{Browser, Clipboard},
    error::Chain,
    etiquette::POLL_TIMEOUT,
    files,
    http::Client,
    judge::{self, Problem, atcoder, codeforces, shareoj, yukicoder},
    language::Language,
    parallel, process, project,
    runner::{self, Runner},
    style,
};

/// What the names of languages on AtCoder contain, by the extension of files.
const ATCODER_LANGUAGES: &[(&str, &str)] = &[
    ("cc", "C++"),
    ("cpp", "C++"),
    ("go", "Go "),
    ("hs", "Haskell"),
    ("java", "OpenJDK"),
    ("nim", "Nim"),
    ("py", "Python"),
    ("rb", "Ruby"),
    ("rs", "Rust"),
];

/// What replaces some of [`ATCODER_LANGUAGES`] on ShareOJ.
const SHAREOJ_LANGUAGES: &[(&str, &str)] = &[("java", "Java (")];

#[derive(Debug, Args)]
pub(super) struct Submit {
    /// Source file [default: from the template of the task]
    file: Option<PathBuf>,

    /// Problem [default: the task of the file, or that of the current directory]
    #[arg(short, long)]
    url: Option<String>,

    /// Language ID or a part of its name, for AtCoder, yukicoder and ShareOJ
    #[arg(short, long)]
    language: Option<String>,

    /// Don't wait for the verdict on AtCoder, Codeforces or ShareOJ
    #[arg(long)]
    no_watch: bool,

    /// Build the file like `tj verify`, and submit it without confirmation if it passes the test cases
    /// of the task
    #[arg(short, long)]
    test: bool,

    /// Command to run the solution for `--test`, instead of building the file
    #[arg(short, long, requires = "test")]
    command: Option<String>,

    /// Don't ask for confirmation
    #[arg(short, long)]
    yes: bool,
}

impl Submit {
    pub(super) fn run(self, client: &mut Client) -> Result<bool, Error> {
        let (url, file) = match (self.url, self.file) {
            (Some(url), Some(file)) => (url, file),
            (url, file) => {
                let (root, _, task) = file
                    .as_deref()
                    .and_then(project::task_of)
                    .map_or_else(project::current_task, Ok)
                    .map_err(Error::NothingToSubmit)?;
                let file = file
                    .or_else(|| {
                        let directory = task.directory.as_ref()?;
                        Some(root.join(&directory.path).join(directory.submit.as_ref()?))
                    })
                    .ok_or(Error::NoFile)?;
                (url.unwrap_or(task.url), file)
            }
        };
        let problem = Problem::from_url(&url)?;
        let code = files::read(&file)?;
        if code.is_empty() {
            return Err(Error::EmptyFile(file));
        }
        if self.test && !test(&file, self.command.as_deref())? {
            eprintln!("{} not submitted", style::BAD);
            return Ok(false);
        }
        let is_confirmed = self.yes || self.test;

        match &problem {
            Problem::Yukicoder(problem) => {
                if client.session().yukicoder.is_none() {
                    return Err(Error::NoKey);
                }
                let language = find_language(
                    yukicoder::languages(client)?,
                    self.language.as_deref().unwrap_or_default(),
                )?;
                eprintln!(
                    "submit {} as {} ({}) to:\n{}",
                    file.display(),
                    language.name,
                    language.ver,
                    style::url(&url)
                );
                if !is_confirmed && !confirm()? {
                    return Ok(false);
                }
                let response = problem
                    .submit(client, &language.id, &code)
                    .map_err(judge::Error::from)?;
                println!("{response}");
            }
            Problem::AtCoder(problem) => {
                let options = Options {
                    language: self.language,
                    is_confirmed,
                    is_watched: !self.no_watch,
                };
                return submit_to_atcoder(client, problem, &file, &code, options);
            }
            Problem::Codeforces(problem) => {
                let handle = Settings::load()?.codeforces_handle;
                let Some(handle) = handle.filter(|_| !self.no_watch) else {
                    hand_over(&problem.submit_url(), &file, &code)?;
                    return Ok(true);
                };
                let latest = codeforces::submissions(client, &handle)
                    .map_err(judge::Error::from)?
                    .first()
                    .map_or(0, |submission| submission.id);
                hand_over(&problem.submit_url(), &file, &code)?;
                eprintln!("waiting for a submission by {handle}");
                return watch(client, &handle, Some((problem, latest)));
            }
            Problem::Aoj(problem) => hand_over(&problem.url(), &file, &code)?,
            Problem::LibraryChecker(problem) => hand_over(&problem.url(), &file, &code)?,
            Problem::ShareOj(problem) => {
                let options = Options {
                    language: self.language,
                    is_confirmed,
                    is_watched: !self.no_watch,
                };
                return submit_to_shareoj(client, problem, &file, &code, options);
            }
        }
        Ok(true)
    }
}

/// Returns whether a solution passes the test cases in the directory of its task.
fn test(file: &Path, command: Option<&str>) -> Result<bool, Error> {
    let task = project::task_of(file).map_or_else(project::current_task, Ok);
    let (dir, title) = if let Ok((root, project, task)) = task
        && let Some(directory) = task.directory
    {
        let dir = root.join(directory.path);
        let dir = directory
            .testdir
            .map_or_else(|| test_dir(&dir), |testdir| dir.join(testdir));
        (dir, format!("{} {}", project.contest.id, task.label))
    } else {
        (test_dir(Path::new("")), file.display().to_string())
    };
    let (cases, checker) = runner::load(&dir, &Format::new(DEFAULT_FORMAT)?)?;
    // This has to stay until the tests end.
    let build = files::temporary_dir()?;
    let command = match command {
        Some(command) => process::split(command)?,
        None => compile(file, build.path())?,
    };
    let runner = Runner {
        title,
        command,
        checker: checker.map(|path| vec![path.display().to_string()]),
        jobs: parallel::timed_jobs(),
        ..Runner::default()
    };
    Ok(runner.run(&cases)?)
}

/// Builds a file and returns the command to run it.
fn compile(file: &Path, dir: &Path) -> Result<Vec<String>, Error> {
    let basedir = current_dir()?;
    let language = Language::detect(&Config::load(None)?, file)?;
    let targets = language.targets(file, &basedir)?;
    let target = targets.first().ok_or(Error::NoTarget)?;
    if let Some(command) = target.compile_command(file, &basedir, dir)? {
        process::run(&command)?;
    }
    Ok(target.execute_command(file, &basedir, dir)?)
}

struct Options {
    /// A language ID or a part of its name.
    language: Option<String>,
    is_confirmed: bool,
    is_watched: bool,
}

/// Submits to a running contest and waits for the verdict, or leaves it to the browser.
fn submit_to_atcoder(
    client: &Client,
    problem: &atcoder::Problem,
    file: &Path,
    code: &[u8],
    options: Options,
) -> Result<bool, Error> {
    let Some(form) = atcoder_form(client, problem) else {
        hand_over(&problem.submit_url(), file, code)?;
        return Ok(true);
    };
    let text = str::from_utf8(code).map_err(|_| Error::NotUtf8(file.to_owned()))?;
    let language = atcoder_language(&form, file, options.language)?;
    eprintln!(
        "submit {} as {} to:\n{}",
        file.display(),
        language.name,
        style::url(&problem.url())
    );
    if !options.is_confirmed && !confirm()? {
        return Ok(false);
    }
    match problem.submit(client, &form, &language, text) {
        Ok(()) => {}
        Err(e @ atcoder::Error::Refused) => {
            eprintln!("{} {}", style::warning(), Chain(&e));
            hand_over(&problem.submit_url(), file, code)?;
            return Ok(true);
        }
        Err(e) => {
            eprintln!(
                "{} AtCoder may have got it, so look before you submit again:\n{}",
                style::warning(),
                style::url(&atcoder::submissions_url(&problem.contest))
            );
            return Err(judge::Error::from(e).into());
        }
    }
    eprintln!("🚀 submitted");
    if options.is_watched {
        return watch_atcoder(client, &problem.contest);
    }
    Ok(true)
}

/// Submits and waits for the verdict, or leaves it to the browser without a login.
fn submit_to_shareoj(
    client: &mut Client,
    problem: &shareoj::Problem,
    file: &Path,
    code: &[u8],
    options: Options,
) -> Result<bool, Error> {
    if !renew_shareoj(client)? {
        if client.session().shareoj.is_some() {
            let text = "the login to ShareOJ is no longer valid. Run `tj login shareoj` again";
            eprintln!("{} {}", style::warning(), style::code_stderr(text));
        }
        hand_over(&problem.url(), file, code)?;
        return Ok(true);
    }
    let text = str::from_utf8(code).map_err(|_| Error::NotUtf8(file.to_owned()))?;
    let target = problem.target(client).map_err(judge::Error::from)?;
    let language = shareoj_language(shareoj::languages(client)?, file, options.language)?;
    eprintln!(
        "submit {} as {} to:\n{}",
        file.display(),
        language.name,
        style::url(&problem.url())
    );
    if !options.is_confirmed && !confirm()? {
        return Ok(false);
    }
    let submission = target.submit(client, &language.id, text).map_err(|e| {
        if !matches!(e, shareoj::Error::Refused { .. }) {
            eprintln!(
                "{} ShareOJ may have got it, so look before you submit again:\n{}",
                style::warning(),
                style::url(&problem.url())
            );
        }
        judge::Error::from(e)
    })?;
    eprintln!("🚀 submitted:\n{}", style::url(&submission.url()));
    if !options.is_watched {
        return Ok(true);
    }
    let submission =
        shareoj::wait_for_verdict(client, submission, POLL_TIMEOUT).map_err(judge::Error::from)?;
    Ok(show(&submission, submission.is_accepted()))
}

/// Returns the form if `tj` can submit by itself, and otherwise tells why not.
fn atcoder_form(client: &Client, problem: &atcoder::Problem) -> Option<atcoder::Form> {
    // Nothing changes for those who never log in.
    client.session().atcoder.as_ref()?;
    match problem.submission_page(client) {
        Ok(atcoder::Page::Form(form)) => Some(form),
        Ok(atcoder::Page::Captcha) => {
            eprintln!(
                "{} AtCoder asks for a CAPTCHA now, so submit in the browser",
                style::NOTE
            );
            None
        }
        Err(e) => {
            eprintln!(
                "{} {}",
                style::warning(),
                style::code_stderr(&Chain(&e).to_string())
            );
            None
        }
    }
}

/// Finds the language from the option, the settings or the extension, in this order. Asks if there are
/// several.
fn atcoder_language(
    form: &atcoder::Form,
    file: &Path,
    option: Option<String>,
) -> Result<atcoder::Language, Error> {
    let query = match option {
        Some(query) => query,
        None => query_for(file, Settings::load()?.atcoder_languages, &[]),
    };
    choose_language(
        form.languages.clone(),
        &query,
        |l| (&l.id, &l.name),
        "atcoder_languages",
    )
}

/// Does the same as [`atcoder_language`] for ShareOJ.
fn shareoj_language(
    languages: Vec<shareoj::Language>,
    file: &Path,
    option: Option<String>,
) -> Result<shareoj::Language, Error> {
    let query = match option {
        Some(query) => query,
        None => query_for(file, Settings::load()?.shareoj_languages, SHAREOJ_LANGUAGES),
    };
    choose_language(languages, &query, |l| (&l.id, &l.name), "shareoj_languages")
}

/// Returns what the name of the language has to contain, from the settings or the extension.
fn query_for(
    file: &Path,
    mut settings: BTreeMap<String, String>,
    names: &[(&str, &str)],
) -> String {
    let extension = file.extension().and_then(|extension| extension.to_str());
    let extension = extension.unwrap_or_default();
    settings.remove(extension).unwrap_or_else(|| {
        let mut known = names.iter().chain(ATCODER_LANGUAGES);
        let known = known.find(|(e, _)| *e == extension);
        known.map_or_else(String::new, |(_, name)| (*name).to_owned())
    })
}

/// Returns the only match, or asks. `setting` can choose it instead.
fn choose_language<T>(
    languages: Vec<T>,
    query: &str,
    key: impl Fn(&T) -> (&str, &str),
    setting: &str,
) -> Result<T, Error> {
    let mut matches = matching(languages, query, &key);
    if matches.len() == 1 {
        return Ok(matches.remove(0));
    }
    let names: Vec<_> = matches.iter().map(|language| key(language).1).collect();
    if !names.is_empty() && io::stdin().is_terminal() && io::stderr().is_terminal() {
        let chosen = dialoguer::Select::with_theme(&ColorfulTheme::default())
            .with_prompt(format!(
                "Language (`{setting}` in config.toml can choose it)"
            ))
            .items(&names)
            .default(0)
            .interact()?;
        return Ok(matches.swap_remove(chosen));
    }
    for (id, name) in matches.iter().map(key) {
        eprintln!("{id}\t{name}");
    }
    Err(Error::AmbiguousLanguage)
}

/// Returns the language whose ID is the query, or else those whose names contain it.
fn matching<T>(languages: Vec<T>, query: &str, key: impl Fn(&T) -> (&str, &str)) -> Vec<T> {
    let query = query.to_lowercase();
    let mut matches: Vec<_> = languages
        .into_iter()
        .filter(|language| {
            let (id, name) = key(language);
            id == query || name.to_lowercase().contains(&query)
        })
        .collect();
    if let Some(i) = matches.iter().position(|language| key(language).0 == query) {
        return vec![matches.swap_remove(i)];
    }
    matches
}

fn find_language(
    languages: Vec<yukicoder::Language>,
    query: &str,
) -> Result<yukicoder::Language, Error> {
    let mut matches = matching(languages, query, |l| (&l.id, &l.name));
    if matches.len() == 1 {
        return Ok(matches.remove(0));
    }
    for language in &matches {
        eprintln!("{}\t{} ({})", language.id, language.name, language.ver);
    }
    Err(Error::AmbiguousLanguage)
}

fn confirm() -> Result<bool, Error> {
    Ok(dialoguer::Confirm::with_theme(&ColorfulTheme::default())
        .with_prompt("Submit?")
        .default(false)
        .interact()?)
}

/// Copies the code and opens the page to paste it.
fn hand_over(url: &str, file: &Path, code: &[u8]) -> Result<(), Error> {
    match Clipboard::find().map(|clipboard| clipboard.copy(code)) {
        Some(Ok(())) => eprintln!("📋 copied {} to the clipboard", file.display()),
        Some(Err(e)) => eprintln!(
            "{} {}, so copy the code yourself",
            style::warning(),
            Chain(&e)
        ),
        None => eprintln!(
            "{} no clipboard command found, so copy the code yourself",
            style::warning()
        ),
    }
    eprintln!("🚀 submit it at:");
    if console::colors_enabled() {
        println!("{}", style::link(url, url));
    } else {
        println!("{url}");
    }
    if let Some(browser) = Browser::find() {
        browser.open(url)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
