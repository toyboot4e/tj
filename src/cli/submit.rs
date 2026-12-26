use std::{
    env, fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail, ensure};
use clap::Args;

use super::{contest::Settings, watch::watch};
use crate::{
    http::Client,
    judge::{Problem, codeforces, yukicoder},
    process::which,
    project,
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

#[derive(Debug, Args)]
pub(super) struct Submit {
    /// Source file [default: from the template of the task]
    file: Option<PathBuf>,

    /// Problem [default: the task of the current directory]
    #[arg(short, long)]
    url: Option<String>,

    /// Language ID or a part of its name, for yukicoder
    #[arg(short, long)]
    language: Option<String>,

    /// Don't wait for the verdict on Codeforces
    #[arg(long)]
    no_watch: bool,

    /// Don't ask for confirmation
    #[arg(short, long)]
    yes: bool,
}

impl Submit {
    pub(super) fn run(self, client: &Client) -> Result<bool> {
        let (url, file) = match (self.url, self.file) {
            (Some(url), Some(file)) => (url, file),
            (url, file) => {
                let (root, _, task) = project::current_task()
                    .context("give both a file and --url outside contest directories")?;
                let file = file
                    .or_else(|| {
                        let directory = task.directory.as_ref()?;
                        Some(root.join(&directory.path).join(directory.submit.as_ref()?))
                    })
                    .context("give a file, as the template doesn't tell which one to submit")?;
                (url.unwrap_or(task.url), file)
            }
        };
        let problem = Problem::from_url(&url)?;
        let code = fs::read(&file).with_context(|| format!("failed to read {}", file.display()))?;
        ensure!(!code.is_empty(), "{} is empty", file.display());

        match &problem {
            Problem::Yukicoder(problem) => {
                ensure!(
                    client.session().yukicoder.is_some(),
                    "run `tj login yukicoder` first"
                );
                let language = find_language(
                    yukicoder::languages(client)?,
                    self.language.as_deref().unwrap_or_default(),
                )?;
                eprintln!(
                    "submit {} to {url} as {} ({})",
                    file.display(),
                    language.name,
                    language.ver
                );
                if !self.yes && !confirm()? {
                    return Ok(false);
                }
                println!("{}", problem.submit(client, &language.id, &code)?);
            }
            // These judges accept submissions only from browsers.
            Problem::AtCoder(problem) => hand_over(&problem.submit_url(), &file, &code)?,
            Problem::Codeforces(problem) => {
                let handle = Settings::load()?.codeforces_handle;
                let Some(handle) = handle.filter(|_| !self.no_watch) else {
                    hand_over(&problem.submit_url(), &file, &code)?;
                    return Ok(true);
                };
                let latest = codeforces::submissions(client, &handle)?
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

fn find_language(languages: Vec<yukicoder::Language>, query: &str) -> Result<yukicoder::Language> {
    let query = query.to_lowercase();
    let mut matches: Vec<_> = languages
        .into_iter()
        .filter(|l| l.id == query || l.name.to_lowercase().contains(&query))
        .collect();
    if let Some(i) = matches.iter().position(|l| l.id == query) {
        return Ok(matches.swap_remove(i));
    }
    if matches.len() == 1 {
        return Ok(matches.remove(0));
    }
    for language in &matches {
        eprintln!("{}\t{} ({})", language.id, language.name, language.ver);
    }
    bail!("choose one language with --language");
}

fn confirm() -> Result<bool> {
    Ok(dialoguer::Confirm::new()
        .with_prompt("Submit?")
        .default(false)
        .interact()?)
}

/// Copies the code and opens the page to paste it.
fn hand_over(url: &str, file: &Path, code: &[u8]) -> Result<()> {
    if copy(code)? {
        eprintln!("copied {} to the clipboard", file.display());
    } else {
        eprintln!("warning: no clipboard command found, so copy the code yourself");
    }
    println!("{url}");
    let opener = match env::var("BROWSER") {
        Ok(browser) => Some(vec![browser]).filter(|argv| !argv[0].is_empty()),
        Err(_) => find_command(OPENERS),
    };
    if let Some([program, args @ ..]) = opener.as_deref() {
        let status = Command::new(program)
            .args(args)
            .arg(url)
            .status()
            .with_context(|| format!("failed to run {program}"))?;
        ensure!(status.success(), "{program} failed: {status}");
    }
    Ok(())
}

fn copy(content: &[u8]) -> Result<bool> {
    let command = find_command(CLIPBOARDS);
    let Some([program, args @ ..]) = command.as_deref() else {
        return Ok(false);
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .context("stdin is not captured")?
        .write_all(content)?;
    Ok(child.wait()?.success())
}

/// Finds the first command that is installed.
fn find_command(commands: &[&[&str]]) -> Option<Vec<String>> {
    let command = commands.iter().find(|c| which(c[0]).is_some())?;
    Some(command.iter().map(|&word| word.to_owned()).collect())
}

#[cfg(test)]
mod tests;
