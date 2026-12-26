use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use clap::{Args, ValueEnum};
use serde::Deserialize;

use crate::{
    case::{DEFAULT_FORMAT, Format},
    dirs,
    http::Client,
    judge::{
        Kind, Problem,
        atcoder::{self, Contest},
    },
    project::{self, Directory, Project, Task, Template, format_name},
};

/// `config.toml` in the config directory.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Settings {
    contest_dirname_format: String,
    task_dirname_format: String,
    test_dirname_format: String,
    task_choice: Choice,
    template: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            contest_dirname_format: "{ContestID}".to_owned(),
            task_dirname_format: "{tasklabel}".to_owned(),
            test_dirname_format: "tests".to_owned(),
            task_choice: Choice::Inquire,
            template: None,
        }
    }
}

impl Settings {
    fn load() -> Result<Self> {
        let path = dirs::config()?.join("config.toml");
        if !path.exists() {
            return Ok(Self::default());
        }
        toml::from_str(&fs::read_to_string(&path)?)
            .with_context(|| format!("failed to parse {}", path.display()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
enum Choice {
    /// Ask which tasks to add
    Inquire,
    All,
    None,
    /// Tasks that aren't added yet
    Rest,
    /// The first task that isn't added yet
    Next,
}

#[derive(Debug, Args)]
struct TaskOptions {
    /// Tasks to add
    #[arg(short, long, value_enum)]
    choice: Option<Choice>,

    /// Add tasks even if their directories exist
    #[arg(short, long)]
    force: bool,

    /// Format of task directories, such as `{tasklabel}`
    #[arg(short, long)]
    task_dirname_format: Option<String>,

    /// Don't download samples
    #[arg(long)]
    no_tests: bool,

    /// Name of a template
    #[arg(long)]
    template: Option<String>,

    /// Don't use the default template
    #[arg(long, conflicts_with = "template")]
    no_template: bool,
}

#[derive(Debug, Args)]
pub(super) struct New {
    contest: String,

    /// Format of the contest directory, such as `{ContestID}`
    #[arg(short = 'd', long)]
    contest_dirname_format: Option<String>,

    #[command(flatten)]
    options: TaskOptions,
}

#[derive(Debug, Args)]
pub(super) struct Add {
    #[command(flatten)]
    options: TaskOptions,
}

impl New {
    pub(super) fn run(self, client: &Client) -> Result<()> {
        let settings = Settings::load()?;
        let template = self.options.template(&settings)?;
        let contest = atcoder::contest(client, &self.contest)?;
        let tasks = atcoder::tasks(client, &self.contest)?;

        let format = self
            .contest_dirname_format
            .as_ref()
            .unwrap_or(&settings.contest_dirname_format);
        let root = env::current_dir()?.join(format_name(format, &contest, None)?);
        ensure!(
            self.options.force || !root.exists(),
            "{} already exists",
            root.display()
        );
        fs::create_dir_all(&root)?;
        let mut project = Project {
            contest,
            tasks: tasks.into_iter().map(Into::into).collect(),
        };
        project.save(&root)?;
        eprintln!("created {}", root.display());
        if let Some(template) = &template {
            template.install_contest(&project.contest, &root)?;
        }
        self.options
            .add(client, &settings, template.as_ref(), &root, &mut project)
    }
}

impl Add {
    pub(super) fn run(self, client: &Client) -> Result<()> {
        let settings = Settings::load()?;
        let template = self.options.template(&settings)?;
        let (root, mut project) = Project::find(&env::current_dir()?)?;
        self.options
            .add(client, &settings, template.as_ref(), &root, &mut project)
    }
}

impl TaskOptions {
    fn template(&self, settings: &Settings) -> Result<Option<Template>> {
        let name = self
            .template
            .as_ref()
            .or(settings.template.as_ref())
            .filter(|name| !self.no_template && !name.is_empty());
        name.map(|name| Template::load(&templates_dir()?, name))
            .transpose()
    }

    fn add(
        &self,
        client: &Client,
        settings: &Settings,
        template: Option<&Template>,
        root: &Path,
        project: &mut Project,
    ) -> Result<()> {
        let choice = self.choice.unwrap_or(settings.task_choice);
        for index in choose(&project.tasks, choice, self.force)? {
            let directory = self.create(client, settings, template, root, project, index)?;
            project.tasks[index].directory = Some(directory);
            // Save every time, in case a later task fails.
            project.save(root)?;
        }
        Ok(())
    }

    fn create(
        &self,
        client: &Client,
        settings: &Settings,
        template: Option<&Template>,
        root: &Path,
        project: &Project,
        index: usize,
    ) -> Result<Directory> {
        let task = &project.tasks[index];
        let format = |format: &str| format_name(format, &project.contest, Some((index, task)));
        let path = format(
            self.task_dirname_format
                .as_ref()
                .unwrap_or(&settings.task_dirname_format),
        )?;
        let dir = root.join(&path);
        ensure!(
            self.force || !dir.exists(),
            "{} already exists",
            dir.display()
        );
        fs::create_dir_all(&dir)?;
        eprintln!("created {}", dir.display());

        let test_dir = template
            .and_then(Template::test_dir)
            .unwrap_or(&settings.test_dirname_format);
        let test_dir = (!self.no_tests).then(|| format(test_dir)).transpose()?;
        if let Some(test_dir) = &test_dir {
            let result = Problem::from_url(&task.url)?.download(
                client,
                Kind::Sample,
                &dir.join(test_dir),
                &Format::new(DEFAULT_FORMAT)?,
            );
            // Some tasks, such as interactive ones, have no samples.
            if let Err(e) = result {
                eprintln!("warning: {}: {e:#}", task.id);
            }
        }
        if let Some(template) = template {
            template.install_task(&project.contest, (index, task), root, &dir)?;
        }
        Ok(Directory {
            path,
            submit: template
                .and_then(Template::submit)
                .map(format)
                .transpose()?,
            testdir: test_dir,
        })
    }
}

fn choose(tasks: &[Task], choice: Choice, force: bool) -> Result<Vec<usize>> {
    let rest = || (0..tasks.len()).filter(|&i| tasks[i].directory.is_none());
    Ok(match choice {
        Choice::None => vec![],
        Choice::All if force => (0..tasks.len()).collect(),
        Choice::All | Choice::Rest => rest().collect(),
        Choice::Next => rest().take(1).collect(),
        Choice::Inquire => {
            let candidates: Vec<_> = if force {
                (0..tasks.len()).collect()
            } else {
                rest().collect()
            };
            let labels: Vec<_> = candidates
                .iter()
                .map(|&i| format!("{} {}", tasks[i].label, tasks[i].title))
                .collect();
            if labels.is_empty() {
                return Ok(vec![]);
            }
            let chosen: BTreeSet<_> = dialoguer::MultiSelect::new()
                .with_prompt("Tasks to add (space to select)")
                .items(&labels)
                .interact()
                .context("failed to ask; choose tasks with --choice")?
                .into_iter()
                .collect();
            chosen.into_iter().map(|i| candidates[i]).collect()
        }
    })
}

#[derive(Debug, Args)]
pub(super) struct ShowContest {
    /// Contest ID [default: the current contest]
    contest: Option<String>,
}

impl ShowContest {
    pub(super) fn run(self, client: &Client) -> Result<()> {
        let contest = match self.contest {
            Some(id) => atcoder::contest(client, &id)?,
            None => Project::find(&env::current_dir()?)?.1.contest,
        };
        println!("{}\t{}\t{}", contest.id, contest.title, contest.url);
        Ok(())
    }
}

#[derive(Debug, Args)]
pub(super) struct ShowTask {
    /// Contest ID [default: the current task]
    #[arg(requires = "task")]
    contest: Option<String>,
    task: Option<String>,
}

impl ShowTask {
    pub(super) fn run(self, client: &Client) -> Result<()> {
        let task = match (self.contest, self.task) {
            (Some(contest), Some(id)) => find_task(client, &contest, &id)?.1,
            _ => project::current_task()?.2,
        };
        show_task(&task);
        Ok(())
    }
}

#[derive(Debug, Args)]
pub(super) struct ShowTasks {
    /// Contest ID [default: the current contest]
    contest: Option<String>,
}

impl ShowTasks {
    pub(super) fn run(self, client: &Client) -> Result<()> {
        let tasks = match self.contest {
            Some(id) => atcoder::tasks(client, &id)?
                .into_iter()
                .map(Into::into)
                .collect(),
            None => Project::find(&env::current_dir()?)?.1.tasks,
        };
        tasks.iter().for_each(show_task);
        Ok(())
    }
}

fn show_task(task: &Task) {
    println!("{}\t{}\t{}\t{}", task.id, task.label, task.title, task.url);
}

#[derive(Debug, Args)]
pub(super) struct ShowUrl {
    contest: String,
    task: Option<String>,
}

impl ShowUrl {
    pub(super) fn run(self) -> Result<()> {
        ensure!(atcoder::is_id(&self.contest), "invalid contest ID");
        let url = match self.task {
            Some(task) => {
                ensure!(atcoder::is_id(&task), "invalid task ID");
                atcoder::Problem {
                    contest: self.contest,
                    task,
                }
                .url()
            }
            None => atcoder::contest_url(&self.contest),
        };
        println!("{url}");
        Ok(())
    }
}

#[derive(Debug, Args)]
pub(super) struct ShowFormat {
    /// Format string, such as `{ContestID}-{tasklabel}`
    format: String,
    contest: String,
    task: Option<String>,
}

impl ShowFormat {
    pub(super) fn run(self, client: &Client) -> Result<()> {
        let contest: Contest = atcoder::contest(client, &self.contest)?;
        let task = self
            .task
            .map(|id| find_task(client, &self.contest, &id))
            .transpose()?;
        let task = task.as_ref().map(|(index, task)| (*index, task));
        println!("{}", format_name(&self.format, &contest, task)?);
        Ok(())
    }
}

fn find_task(client: &Client, contest: &str, id: &str) -> Result<(usize, Task)> {
    let tasks = atcoder::tasks(client, contest)?;
    match tasks.into_iter().enumerate().find(|(_, t)| t.id == id) {
        Some((index, task)) => Ok((index, task.into())),
        None => bail!("task {id} not found in {contest}"),
    }
}

fn templates_dir() -> Result<PathBuf> {
    Ok(dirs::config()?.join("templates"))
}

pub(super) fn show_config_dir() -> Result<()> {
    println!("{}", dirs::config()?.display());
    Ok(())
}

pub(super) fn show_templates() -> Result<()> {
    for name in Template::list(&templates_dir()?)? {
        println!("{name}");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
