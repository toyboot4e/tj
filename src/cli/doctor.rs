use std::{fmt::Display, path::Path};

use console::style;

use super::{
    Error,
    account::is_logged_in_to_shareoj,
    contest::{Settings, templates_dir},
    current_dir,
};
use crate::{
    config::Config,
    desktop::{Browser, Clipboard},
    error::Chain,
    http::Client,
    judge::{Problem, atcoder, yukicoder},
    paths,
    process::{git, orphans, which},
    project::{self, Project, Task, Template, check_format},
    style::{BAD, GOOD, NOTE, code},
};

#[derive(Default)]
struct Report {
    has_problem: bool,
}

impl Report {
    fn problem(&mut self, text: impl Display) {
        self.has_problem = true;
        show(BAD, text);
    }
}

fn show(emoji: &str, text: impl Display) {
    let text = code(&text.to_string(), console::colors_enabled());
    println!("  {emoji} {text}");
}

fn section(title: &str) {
    println!("{}", style(title).bold());
}

fn good(text: impl Display) {
    show(GOOD, text);
}

/// Shows what only some commands need.
fn note(text: impl Display) {
    show(NOTE, text);
}

/// Checks the setup of the user, and returns whether nothing is broken.
pub(super) fn run(client: impl FnOnce() -> Result<Client, Error>) -> bool {
    let mut report = Report::default();
    section("Accounts");
    match client() {
        Ok(mut client) => check_accounts(&mut report, &mut client),
        Err(e) => report.problem(Chain(&e)),
    }
    section("Settings");
    check_settings(&mut report);
    section("Current directory");
    check_directory(&mut report);
    section("Programs");
    check_programs();
    check_processes(&mut report);
    !report.has_problem
}

fn check_accounts(report: &mut Report, client: &mut Client) {
    if client.session().atcoder.is_some() {
        let rejected = "AtCoder: REVEL_SESSION is no longer valid. Run `tj login` again";
        check_login(report, "AtCoder", atcoder::is_logged_in(client), rejected);
    } else {
        note("AtCoder: not logged in (running contests and `tj watch` need `tj login`)");
    }
    if client.session().yukicoder.is_some() {
        let rejected = "yukicoder: the API key doesn't work. Run `tj login yukicoder` again, or \
                        update $YUKICODER_TOKEN if it is set";
        let result = yukicoder::is_logged_in(client);
        check_login(report, "yukicoder", result, rejected);
    } else {
        note("yukicoder: no API key (submission and system test cases need `tj login yukicoder`)");
    }
    if client.session().shareoj.is_some() {
        let rejected = "ShareOJ: the login is no longer valid. Run `tj login shareoj` again";
        let result = is_logged_in_to_shareoj(client);
        check_login(report, "ShareOJ", result, rejected);
    } else {
        note("ShareOJ: not logged in (submission without the browser needs `tj login shareoj`)");
    }
}

fn check_login<E: std::error::Error + 'static>(
    report: &mut Report,
    name: &str,
    result: Result<bool, E>,
    rejected: &str,
) {
    match result {
        Ok(true) => good(format_args!("{name}: logged in")),
        Ok(false) => report.problem(rejected),
        Err(e) => report.problem(format_args!("{name}: {}", Chain(&e))),
    }
}

fn check_settings(report: &mut Report) {
    let settings = Settings::load().and_then(|settings| {
        let path = paths::resolve(paths::SETTINGS)?;
        if path.exists() {
            good(path.display());
        } else {
            note(format_args!(
                "{} doesn't exist, so the defaults apply",
                path.display()
            ));
        }
        Ok(settings)
    });
    let settings = settings.unwrap_or_else(|e| {
        report.problem(Chain(&e));
        Settings::default()
    });
    for (key, format, has_task) in settings.formats() {
        if let Err(e) = check_format(format, has_task) {
            report.problem(format_args!("{key}: {}", Chain(&e)));
        }
    }
    match &settings.codeforces_handle {
        Some(handle) => good(format_args!("codeforces_handle: {handle}")),
        None => note("codeforces_handle isn't set (`tj watch` needs it or a handle)"),
    }
    section("Templates");
    if let Err(e) = check_templates(report, settings.default_template()) {
        report.problem(Chain(&e));
    }
}

fn check_templates(report: &mut Report, default: Option<&str>) -> Result<(), Error> {
    let dir = templates_dir()?;
    let mut names = Template::candidates(&dir)?;
    if names.is_empty() && default.is_none() {
        note(format_args!("no templates in {}", dir.display()));
    } else if dir.is_dir() {
        good(dir.display());
    }
    if let Some(default) = default
        && !names.iter().any(|name| name == default)
    {
        names.push(default.to_owned());
    }
    for name in names {
        let suffix = if default == Some(&name) {
            " (default)"
        } else {
            ""
        };
        let errors =
            Template::load(&dir, &name).map_or_else(|e| vec![e], |template| template.check());
        if errors.is_empty() {
            good(format_args!("{name}{suffix}"));
        }
        for e in errors {
            report.problem(format_args!("{name}{suffix}: {}", Chain(&e)));
        }
    }
    Ok(())
}

fn check_directory(report: &mut Report) {
    match current_dir().and_then(|dir| Ok(Project::find(&dir)?)) {
        Ok((root, project)) => check_project(report, &root, &project),
        Err(Error::Project(project::Error::NotFound(_))) => note(format_args!(
            "not in a contest directory (no {} found)",
            paths::PROJECT_FILE
        )),
        Err(e) => report.problem(Chain(&e)),
    }
    if Path::new(paths::VERIFY_CONFIG).exists() {
        match Config::load(None) {
            Ok(_) => good(paths::VERIFY_CONFIG),
            Err(e) => report.problem(Chain(&e)),
        }
    }
}

fn check_project(report: &mut Report, root: &Path, project: &Project) {
    let added = project.tasks.iter().filter(|t| t.directory.is_some());
    good(format_args!(
        "contest {} in {}, with {} of {} tasks added",
        project.contest.id,
        root.display(),
        added.count(),
        project.tasks.len()
    ));
    for task in &project.tasks {
        check_task(report, root, task);
    }
}

fn check_task(report: &mut Report, root: &Path, task: &Task) {
    if let Err(e) = Problem::from_url(&task.url) {
        report.problem(format_args!("{}: {}", task.id, Chain(&e)));
    }
    let Some(directory) = &task.directory else {
        return;
    };
    let dir = root.join(&directory.path);
    if !dir.is_dir() {
        report.problem(format_args!("{}: {} is missing", task.id, dir.display()));
        return;
    }
    // Interactive tasks have no samples, and the user may not have written the solution yet.
    for path in [&directory.testdir, &directory.submit]
        .into_iter()
        .flatten()
    {
        let path = dir.join(path);
        if !path.exists() {
            note(format_args!("{}: {} is missing", task.id, path.display()));
        }
    }
}

fn check_programs() {
    let compilers: Vec<_> = ["g++", "clang++"]
        .into_iter()
        .filter(|name| which(name).is_some())
        .collect();
    if compilers.is_empty() {
        note("no g++ or clang++ (`tj verify` needs one for C++ by default)");
    } else {
        good(format_args!(
            "C++: {} (for `tj verify`)",
            compilers.join(", ")
        ));
    }
    if git().is_some() {
        good("git: installed (for Library Checker)");
    } else {
        note("no git (the test cases of Library Checker need it)");
    }
    match Clipboard::find() {
        Some(clipboard) => good(format_args!(
            "clipboard: {} (for `tj submit`)",
            clipboard.name()
        )),
        None => note("no clipboard command (`tj submit` can't copy the code)"),
    }
    match Browser::find() {
        Some(browser) => good(format_args!(
            "browser: {} (for `tj submit`)",
            browser.name()
        )),
        None => note("no command to open the browser (`tj submit` only shows the URL)"),
    }
}

fn check_processes(report: &mut Report) {
    section("Processes");
    let Some(orphans) = orphans() else {
        note("can't look for orphaned `tj` on this system");
        return;
    };
    if orphans.is_empty() {
        good("no orphaned `tj`");
    }
    for orphan in orphans {
        let pid = orphan.pid;
        let advice = if cfg!(windows) {
            format!("Run `taskkill /F /PID {pid}`")
        } else {
            format!("Run `kill {pid}`, or `kill -9 {pid}` if it stays")
        };
        report.problem(format_args!(
            "orphaned for up to {}: {}. {advice}",
            orphan.elapsed, orphan.command
        ));
    }
}

#[cfg(test)]
mod tests;
