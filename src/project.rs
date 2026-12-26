//! Contest directories in the layout of `atcoder-cli`.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

use crate::{
    case::FORBIDDEN_IN_NAMES,
    judge::{
        Problem,
        atcoder::{self, Contest},
    },
    paths::{PROJECT_FILE, TEMPLATE_FILE},
    process,
};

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
    /// Finds the project that contains the directory.
    ///
    /// # Errors
    ///
    /// Fails if no parent directory has a project, or if its file is malformed.
    pub fn find(dir: &Path) -> Result<(PathBuf, Self)> {
        let root = dir
            .ancestors()
            .find(|dir| dir.join(PROJECT_FILE).is_file())
            .with_context(|| format!("{PROJECT_FILE} not found in {} or above", dir.display()))?;
        let path = root.join(PROJECT_FILE);
        let project = serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| format!("failed to parse {}", path.display()))?;
        Ok((root.to_owned(), project))
    }

    /// Writes `contest.acc.json` to the directory.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn save(&self, root: &Path) -> Result<()> {
        let json = serde_json::to_string_pretty(self)?;
        fs::write(root.join(PROJECT_FILE), json + "\n")
            .with_context(|| format!("failed to write {PROJECT_FILE}"))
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
/// # anyhow::Ok(())
/// ```
///
/// # Errors
///
/// Fails if the format has unknown placeholders, or ones for a task without a task.
pub fn format_name(
    format: &str,
    contest: &Contest,
    task: Option<(usize, &Task)>,
) -> Result<String> {
    let placeholder = Regex::new(r"\{([a-zA-Z0-9]+)\}")?;
    let mut unknown = None;
    let name = placeholder.replace_all(format, |captures: &Captures<'_>| {
        value(&captures[1], contest, task).unwrap_or_else(|| {
            unknown = Some(captures[0].to_owned());
            String::new()
        })
    });
    match unknown {
        Some(placeholder) => bail!("unknown placeholder {placeholder} in `{format}`"),
        None => Ok(name.into_owned()),
    }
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
    pub fn load(templates: &Path, name: &str) -> Result<Self> {
        let dir = templates.join(name);
        let path = dir.join(TEMPLATE_FILE);
        let text = fs::read(&path)
            .with_context(|| format!("template {name} not found: {}", path.display()))?;
        let spec = serde_json::from_slice(&text)
            .with_context(|| format!("failed to parse {}", path.display()))?;
        Ok(Self { dir, spec })
    }

    /// Lists the names of the templates.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be read. Without the directory, there are no templates.
    pub fn list(templates: &Path) -> Result<Vec<String>> {
        let entries = match fs::read_dir(templates) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(e.into()),
        };
        let mut names = vec![];
        for entry in entries {
            let entry = entry?;
            if entry.path().join(TEMPLATE_FILE).is_file() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort();
        Ok(names)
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
    pub fn install_contest(&self, contest: &Contest, root: &Path) -> Result<()> {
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

    /// Copies files for a task. Programs never overwrite existing files, but static files do.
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
    ) -> Result<()> {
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
        format: impl Fn(&str) -> Result<String>,
    ) -> Result<()> {
        let (source, target) = match file {
            FileSpec::Same(name) => (name, name.clone()),
            FileSpec::Renamed(source, target) => (source, format(target)?),
        };
        copy_all(&self.dir.join(source), &dir.join(target), overwrite)
            .with_context(|| format!("failed to copy {source}"))
    }

    fn run(&self, command: Option<&str>, dir: &Path, variables: &[(&str, String)]) -> Result<()> {
        let Some(command) = command else {
            return Ok(());
        };
        eprintln!("$ {command}");
        let status = process::shell(command)
            .current_dir(dir)
            .env("TEMPLATE_DIR", &self.dir)
            .envs(variables.iter().map(|(key, value)| (key, value)))
            .status()?;
        ensure!(status.success(), "the template command failed: {status}");
        Ok(())
    }
}

fn copy_all(source: &Path, target: &Path, overwrite: bool) -> io::Result<()> {
    if source.is_dir() {
        fs::create_dir_all(target)?;
        for entry in fs::read_dir(source)? {
            let entry = entry?;
            copy_all(&entry.path(), &target.join(entry.file_name()), overwrite)?;
        }
    } else if overwrite || !target.exists() {
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(source, target)?;
    } else {
        eprintln!("skip: {} already exists", target.display());
    }
    Ok(())
}

/// Finds the project and the task for the current directory.
///
/// # Errors
///
/// Fails if the current directory is not in the directory of a task.
pub fn current_task() -> Result<(PathBuf, Project, Task)> {
    let dir = env::current_dir()?;
    let (root, project) = Project::find(&dir)?;
    let task = project
        .task_at(&root, &dir)
        .context("this isn't the directory of a task")?
        .clone();
    Ok((root, project, task))
}

#[cfg(test)]
mod tests;
