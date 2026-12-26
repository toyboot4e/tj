//! Contest directories in the layout of `atcoder-cli`.

use std::{
    env, io,
    path::{self, Path, PathBuf},
};

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;

use crate::{
    case::FORBIDDEN_IN_NAMES,
    files,
    judge::{
        Problem,
        atcoder::{self, Contest},
    },
    paths::{PROJECT_FILE, TEMPLATE_FILE},
    process, style,
};

#[derive(Debug, Error)]
pub enum Error {
    #[error("{PROJECT_FILE} not found in {} or above", .0.display())]
    NotFound(PathBuf),
    #[error("failed to parse {}", path.display())]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("failed to encode the project")]
    Encode(#[source] serde_json::Error),
    #[error(transparent)]
    Pattern(#[from] regex::Error),
    #[error("unknown placeholder {placeholder} in `{format}`")]
    UnknownPlaceholder { placeholder: String, format: String },
    #[error("template {name} not found")]
    TemplateNotFound { name: String, source: files::Error },
    #[error("{} is missing", .0.display())]
    MissingFile(PathBuf),
    #[error("failed to start the template command")]
    Start(#[source] io::Error),
    #[error("the template command failed: {0}")]
    Failed(process::ExitStatus),
    #[error("the current directory is unknown")]
    CurrentDir(#[source] io::Error),
    #[error("this isn't the directory of a task")]
    NotTask,
    #[error(transparent)]
    File(#[from] files::Error),
}

/// The content of `contest.acc.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub contest: Contest,
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub label: String,
    pub title: String,
    pub url: String,
    /// `None` until the directory is created.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directory: Option<Directory>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Directory {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub submit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub testdir: Option<String>,
}

impl From<atcoder::Task> for Task {
    fn from(task: atcoder::Task) -> Self {
        Self {
            id: task.id,
            label: task.label,
            title: task.title,
            url: task.url,
            directory: None,
        }
    }
}

impl Project {
    /// Finds the project that contains the directory, and returns it with its root directory.
    ///
    /// # Errors
    ///
    /// Fails if neither the directory nor its parents have a project, or if its file is malformed.
    pub fn find(dir: &Path) -> Result<(PathBuf, Self), Error> {
        let root = dir
            .ancestors()
            .find(|dir| dir.join(PROJECT_FILE).is_file())
            .ok_or_else(|| Error::NotFound(dir.to_owned()))?;
        let path = root.join(PROJECT_FILE);
        let project = parse(&path, &files::read(&path)?)?;
        Ok((root.to_owned(), project))
    }

    /// Writes `contest.acc.json` to the directory.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn save(&self, root: &Path) -> Result<(), Error> {
        let json = serde_json::to_string_pretty(self).map_err(Error::Encode)?;
        Ok(files::write(&root.join(PROJECT_FILE), json + "\n")?)
    }

    /// Finds the added task for a problem.
    #[must_use]
    pub fn task_for(&self, problem: &Problem) -> Option<(&Task, &Directory)> {
        self.tasks.iter().find_map(|task| {
            let is_same = Problem::from_url(&task.url).is_ok_and(|p| p == *problem);
            Some((task, task.directory.as_ref().filter(|_| is_same)?))
        })
    }

    /// Finds the task whose directory contains the path.
    #[must_use]
    pub fn task_at(&self, root: &Path, path: &Path) -> Option<&Task> {
        self.tasks.iter().find(|task| {
            task.directory
                .as_ref()
                .is_some_and(|dir| path.starts_with(root.join(&dir.path)))
        })
    }
}

/// Fills in a format string such as `{ContestID}-{tasklabel}`.
///
/// ```
/// use tj::{judge::atcoder::Contest, project::format_name};
///
/// let contest = Contest {
///     id: "abc300".into(),
///     title: "AtCoder Beginner Contest 300".into(),
///     url: "https://atcoder.jp/contests/abc300".into(),
/// };
/// assert_eq!(format_name("{CONTESTID}/{TailNumberOfContestID}", &contest, None)?, "ABC300/300");
/// # Ok::<_, tj::project::Error>(())
/// ```
///
/// # Errors
///
/// Fails if the format has unknown placeholders, or ones for a task without a task.
pub fn format_name(
    format: &str,
    contest: &Contest,
    task: Option<(usize, &Task)>,
) -> Result<String, Error> {
    let placeholder = Regex::new(r"\{([a-zA-Z0-9]+)\}")?;
    let mut unknown = None;
    let name = placeholder.replace_all(format, |captures: &Captures<'_>| {
        value(&captures[1], contest, task).unwrap_or_else(|| {
            unknown = Some(captures[0].to_owned());
            String::new()
        })
    });
    if let Some(placeholder) = unknown {
        return Err(Error::UnknownPlaceholder {
            placeholder,
            format: format.to_owned(),
        });
    }
    Ok(name.into_owned())
}

/// Checks a format string without a real contest. Only formats with `has_task` can name the task.
///
/// # Errors
///
/// Fails if [`format_name`] would.
pub fn check_format(format: &str, has_task: bool) -> Result<(), Error> {
    let contest = Contest {
        id: "abc300".to_owned(),
        title: "AtCoder Beginner Contest 300".to_owned(),
        url: atcoder::contest_url("abc300"),
    };
    let task = Task {
        id: "abc300_a".to_owned(),
        label: "A".to_owned(),
        title: "N-choice question".to_owned(),
        url: format!("{}/tasks/abc300_a", contest.url),
        directory: None,
    };
    format_name(format, &contest, has_task.then_some((0, &task))).map(|_| ())
}

fn value(name: &str, contest: &Contest, task: Option<(usize, &Task)>) -> Option<String> {
    // Titles come from the network and may contain anything.
    let title = |s: &str| s.replace(FORBIDDEN_IN_NAMES, "_");
    let contest_value = match name {
        "ContestID" => contest.id.clone(),
        "CONTESTID" => contest.id.to_uppercase(),
        "TailNumberOfContestID" => {
            let head = contest.id.trim_end_matches(|c: char| c.is_ascii_digit());
            contest.id[head.len()..].to_owned()
        }
        "ContestTitle" => title(&contest.title),
        _ => {
            let (index, task) = task?;
            return Some(match name {
                "TaskID" => task.id.clone(),
                "TASKID" => task.id.to_uppercase(),
                "TaskLabel" => title(&task.label),
                "tasklabel" => title(&task.label.to_lowercase()),
                "TASKLABEL" => title(&task.label.to_uppercase()),
                "TaskTitle" => title(&task.title),
                "index0" => index.to_string(),
                "index1" => (index + 1).to_string(),
                "alphabet" => alphabet(index).to_lowercase(),
                "ALPHABET" => alphabet(index),
                _ => return None,
            });
        }
    };
    Some(contest_value)
}

/// Converts 0, 1, ..., 25, 26, ... to A, B, ..., Z, AA, ...
fn alphabet(index: usize) -> String {
    let mut letters = vec![];
    let mut rest = Some(index);
    while let Some(n) = rest {
        letters.extend(('A'..='Z').nth(n % 26));
        rest = (n / 26).checked_sub(1);
    }
    letters.iter().rev().collect()
}

/// A template directory with a `template.json` in the format of `atcoder-cli`.
#[derive(Debug)]
pub struct Template {
    dir: PathBuf,
    spec: Spec,
}

#[derive(Debug, Deserialize)]
struct Spec {
    contest: Option<ContestSpec>,
    task: TaskSpec,
}

#[derive(Debug, Deserialize)]
struct ContestSpec {
    #[serde(default, rename = "static")]
    static_files: Vec<FileSpec>,
    cmd: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TaskSpec {
    submit: Option<String>,
    #[serde(default)]
    program: Vec<FileSpec>,
    #[serde(default, rename = "static")]
    static_files: Vec<FileSpec>,
    cmd: Option<String>,
    testdir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum FileSpec {
    Same(String),
    Renamed(String, String),
}

impl Template {
    /// Loads a template by its name.
    ///
    /// # Errors
    ///
    /// Fails if there is no such template or its `template.json` is malformed.
    pub fn load(templates: &Path, name: &str) -> Result<Self, Error> {
        let dir = templates.join(name);
        let path = dir.join(TEMPLATE_FILE);
        let json = files::read(&path).map_err(|source| Error::TemplateNotFound {
            name: name.to_owned(),
            source,
        })?;
        let spec = parse(&path, &json)?;
        Ok(Self { dir, spec })
    }

    /// Lists the names of the templates.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be read. Without the directory, there are no templates.
    pub fn list(templates: &Path) -> Result<Vec<String>, files::Error> {
        let mut names = Self::candidates(templates)?;
        names.retain(|name| templates.join(name).join(TEMPLATE_FILE).is_file());
        Ok(names)
    }

    /// Does the same as [`Template::list`], but includes directories without `template.json` and
    /// broken links, unless they are hidden.
    ///
    /// # Errors
    ///
    /// Fails if [`Template::list`] would.
    pub fn candidates(templates: &Path) -> Result<Vec<String>, files::Error> {
        if matches!(templates.try_exists(), Ok(false)) {
            return Ok(vec![]);
        }
        let mut names: Vec<_> = files::entries(templates)?
            .iter()
            .filter(|entry| {
                let path = entry.path();
                let is_hidden = entry.file_name().to_string_lossy().starts_with('.');
                path.join(TEMPLATE_FILE).is_file() || !is_hidden && !path.is_file()
            })
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        Ok(names)
    }

    /// Checks that the files of the template exist and its format strings are valid. Returns an
    /// error for each that is wrong.
    #[must_use]
    pub fn check(&self) -> Vec<Error> {
        let task = &self.spec.task;
        let formats = [&task.submit, &task.testdir].into_iter().flatten();
        let mut errors: Vec<_> = formats
            .filter_map(|format| check_format(format, true).err())
            .collect();
        let contest = self.spec.contest.iter().flat_map(|c| &c.static_files);
        let files = task.program.iter().chain(&task.static_files);
        let files = files.map(|file| (file, true));
        for (file, has_task) in contest.map(|file| (file, false)).chain(files) {
            let source = match file {
                FileSpec::Same(name) => name,
                FileSpec::Renamed(source, target) => {
                    errors.extend(check_format(target, has_task).err());
                    source
                }
            };
            let source = self.dir.join(source);
            if !source.exists() {
                errors.push(Error::MissingFile(source));
            }
        }
        errors
    }

    #[must_use]
    pub fn test_dir(&self) -> Option<&str> {
        self.spec.task.testdir.as_deref()
    }

    #[must_use]
    pub fn submit(&self) -> Option<&str> {
        self.spec.task.submit.as_deref()
    }

    /// Copies files for a contest and runs the command of the template.
    ///
    /// # Errors
    ///
    /// Fails if a file cannot be copied or the command fails.
    pub fn install_contest(&self, contest: &Contest, root: &Path) -> Result<(), Error> {
        let Some(spec) = &self.spec.contest else {
            return Ok(());
        };
        for file in &spec.static_files {
            self.copy(file, root, true, |name| format_name(name, contest, None))?;
        }
        self.run(
            spec.cmd.as_deref(),
            root,
            &[
                ("CONTEST_DIR", root.display().to_string()),
                ("CONTEST_ID", contest.id.clone()),
            ],
        )
    }

    /// Copies files for a task and runs the command of the template. Programs never overwrite
    /// existing files, but static files do.
    ///
    /// # Errors
    ///
    /// Fails if a file cannot be copied or the command of the template fails.
    pub fn install_task(
        &self,
        contest: &Contest,
        (index, task): (usize, &Task),
        root: &Path,
        dir: &Path,
    ) -> Result<(), Error> {
        let spec = &self.spec.task;
        let format = |name: &str| format_name(name, contest, Some((index, task)));
        for file in &spec.program {
            self.copy(file, dir, false, format)?;
        }
        for file in &spec.static_files {
            self.copy(file, dir, true, format)?;
        }
        self.run(
            spec.cmd.as_deref(),
            dir,
            &[
                ("TASK_DIR", dir.display().to_string()),
                ("TASK_ID", task.id.clone()),
                ("TASK_INDEX", index.to_string()),
                ("CONTEST_DIR", root.display().to_string()),
                ("CONTEST_ID", contest.id.clone()),
            ],
        )
    }

    fn copy(
        &self,
        file: &FileSpec,
        dir: &Path,
        overwrite: bool,
        format: impl Fn(&str) -> Result<String, Error>,
    ) -> Result<(), Error> {
        let (source, target) = match file {
            FileSpec::Same(name) => (name, name.clone()),
            FileSpec::Renamed(source, target) => (source, format(target)?),
        };
        Ok(copy_all(
            &self.dir.join(source),
            &dir.join(target),
            overwrite,
        )?)
    }

    fn run(
        &self,
        command: Option<&str>,
        dir: &Path,
        variables: &[(&str, String)],
    ) -> Result<(), Error> {
        let Some(command) = command else {
            return Ok(());
        };
        eprintln!("{}", style::dim(&format!("$ {command}")));
        let mut shell = process::shell(command);
        shell
            .current_dir(dir)
            .env("TEMPLATE_DIR", &self.dir)
            .envs(variables.iter().map(|(key, value)| (key, value)));
        let status = process::wait_attached(&mut shell).map_err(Error::Start)?;
        if status.success() {
            Ok(())
        } else {
            Err(Error::Failed(status))
        }
    }
}

fn copy_all(source: &Path, target: &Path, overwrite: bool) -> Result<(), files::Error> {
    if source.is_dir() {
        files::create_dir(target)?;
        for entry in files::entries(source)? {
            copy_all(&entry.path(), &target.join(entry.file_name()), overwrite)?;
        }
    } else if overwrite || !target.exists() {
        files::create_parent(target)?;
        files::copy(source, target)?;
    } else {
        eprintln!("{} skip: {} already exists", style::NOTE, target.display());
    }
    Ok(())
}

fn parse<T: DeserializeOwned>(path: &Path, json: &[u8]) -> Result<T, Error> {
    serde_json::from_slice(json).map_err(|source| Error::Parse {
        path: path.to_owned(),
        source,
    })
}

/// Finds the project and the task for the current directory.
///
/// # Errors
///
/// Fails if the current directory is not in the directory of a task.
pub fn current_task() -> Result<(PathBuf, Project, Task), Error> {
    let dir = env::current_dir().map_err(Error::CurrentDir)?;
    task_in(&dir)
}

/// Finds the project and the task for a file, or `None` if it is not in the directory of a task.
#[must_use]
pub fn task_of(file: &Path) -> Option<(PathBuf, Project, Task)> {
    // The file itself can be a link to somewhere else.
    let dir = dunce::canonicalize(path::absolute(file).ok()?.parent()?).ok()?;
    task_in(&dir).ok()
}

fn task_in(dir: &Path) -> Result<(PathBuf, Project, Task), Error> {
    let (root, project) = Project::find(dir)?;
    let task = project.task_at(&root, dir).ok_or(Error::NotTask)?.clone();
    Ok((root, project, task))
}

#[cfg(test)]
mod tests;
