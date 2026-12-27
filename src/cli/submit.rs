use std::{
    env,
    io::{self, IsTerminal as _, Write as _},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use clap::Args;
use dialoguer::theme::ColorfulTheme;

use super::{
    Error,
    contest::Settings,
    watch::{show, watch},
};
use crate::{
    error::Chain,
    etiquette::POLL_TIMEOUT,
    files,
    http::Client,
    judge::{self, Problem, atcoder, codeforces, yukicoder},
    process::which,
    project, style,
};

/// Commands that copy stdin. WSL finds the ones of Windows too.
const CLIPBOARDS: &[&[&str]] = &[
    &["pbcopy"],
    &["wl-copy"],
    &["xclip", "-selection", "clipboard"],
    // `clip.exe` garbles UTF-8.
    &[
        "powershell.exe",
        "-NoProfile",
        "-Command",
        "Set-Clipboard ([IO.StreamReader]::new([Console]::OpenStandardInput()).ReadToEnd())",
    ],
];

/// Commands that open a URL in the browser.
const OPENERS: &[&[&str]] = &[
    &["open"],
    &["xdg-open"],
    &["rundll32.exe", "url.dll,FileProtocolHandler"],
];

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

#[derive(Debug, Args)]
pub(super) struct Submit {
    /// Source file [default: from the template of the task]
    file: Option<PathBuf>,

    /// Problem [default: the task of the file, or that of the current directory]
    #[arg(short, long)]
    url: Option<String>,

    /// Language ID or a part of its name, for AtCoder and yukicoder
    #[arg(short, long)]
    language: Option<String>,

    /// Don't wait for the verdict on AtCoder or Codeforces
    #[arg(long)]
    no_watch: bool,

    /// Don't ask for confirmation
    #[arg(short, long)]
    yes: bool,
}

impl Submit {
    pub(super) fn run(self, client: &Client) -> Result<bool, Error> {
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
                if !self.yes && !confirm()? {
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
                    is_confirmed: self.yes,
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
        }
        Ok(true)
    }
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
        let submission = atcoder::wait_for_verdict(client, &problem.contest, POLL_TIMEOUT)
            .map_err(judge::Error::from)?;
        return Ok(show(&submission, submission.is_accepted()));
    }
    Ok(true)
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
    let extension = file.extension().and_then(|extension| extension.to_str());
    let extension = extension.unwrap_or_default();
    let query = match option {
        Some(query) => query,
        None => Settings::load()?
            .atcoder_languages
            .remove(extension)
            .unwrap_or_else(|| {
                let known = ATCODER_LANGUAGES.iter().find(|(e, _)| *e == extension);
                known.map_or_else(String::new, |(_, name)| (*name).to_owned())
            }),
    };
    let mut matches = matching(form.languages.clone(), &query, |l| (&l.id, &l.name));
    if matches.len() == 1 {
        return Ok(matches.remove(0));
    }
    let names: Vec<_> = matches.iter().map(|l| l.name.as_str()).collect();
    if !names.is_empty() && io::stdin().is_terminal() && io::stderr().is_terminal() {
        let chosen = dialoguer::Select::with_theme(&ColorfulTheme::default())
            .with_prompt("Language (`atcoder_languages` in config.toml can choose it)")
            .items(&names)
            .default(0)
            .interact()?;
        return Ok(matches.swap_remove(chosen));
    }
    for language in &matches {
        eprintln!("{}\t{}", language.id, language.name);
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
    if copy(code)? {
        eprintln!("📋 copied {} to the clipboard", file.display());
    } else {
        eprintln!(
            "{} no clipboard command found, so copy the code yourself",
            style::warning()
        );
    }
    eprintln!("🚀 submit it at:");
    if console::colors_enabled() {
        println!("{}", style::link(url, url));
    } else {
        println!("{url}");
    }
    if let Some([program, args @ ..]) = opener().as_deref() {
        let status = Command::new(program)
            .args(args)
            .arg(url)
            .status()
            .map_err(|source| Error::Start {
                program: program.clone(),
                source,
            })?;
        if !status.success() {
            return Err(Error::Failed {
                program: program.clone(),
                status,
            });
        }
    }
    Ok(())
}

fn copy(content: &[u8]) -> Result<bool, Error> {
    let command = clipboard();
    let Some([program, args @ ..]) = command.as_deref() else {
        return Ok(false);
    };
    let run = || {
        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .spawn()?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(content)?;
        }
        child.wait()
    };
    let status = run().map_err(|source| Error::Start {
        program: program.clone(),
        source,
    })?;
    Ok(status.success())
}

/// Finds the command that copies stdin.
pub(super) fn clipboard() -> Option<Vec<String>> {
    find_command(CLIPBOARDS)
}

/// Finds the command that opens a URL. An empty `$BROWSER` means none.
pub(super) fn opener() -> Option<Vec<String>> {
    env::var("BROWSER").map_or_else(
        |_| find_command(OPENERS),
        |browser| (!browser.is_empty()).then(|| vec![browser]),
    )
}

/// Returns the name of the browser that a command of [`opener`] opens, if the system tells.
pub(super) fn browser_name(opener: &str) -> Option<String> {
    const SCRIPT: &str = "ObjC.import('AppKit'); $.NSWorkspace.sharedWorkspace\
        .URLForApplicationToOpenURL($.NSURL.URLWithString('https://atcoder.jp')).path.js";
    let argv: &[&str] = match opener {
        "open" => &["osascript", "-l", "JavaScript", "-e", SCRIPT],
        "xdg-open" => &["xdg-settings", "get", "default-web-browser"],
        _ => return None,
    };
    let output = Command::new(argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    // Such as `/Applications/Firefox.app` or `firefox.desktop`.
    let text = String::from_utf8(output.stdout).ok()?;
    let name = text.trim().rsplit('/').next()?;
    let name = name
        .strip_suffix(".app")
        .or_else(|| name.strip_suffix(".desktop"))?;
    (!name.is_empty()).then(|| name.to_owned())
}

/// Finds the first command that is installed.
fn find_command(commands: &[&[&str]]) -> Option<Vec<String>> {
    let command = commands.iter().find(|c| which(c[0]).is_some())?;
    Some(command.iter().map(|&word| word.to_owned()).collect())
}

#[cfg(test)]
mod tests;
