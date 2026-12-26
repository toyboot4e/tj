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
    http::Client,
    judge::{ContestId, Kind, Problem, atcoder, codeforces},
    paths,
    project::{self, Directory, Project, Task, Template, format_name},
};

/// The content of `config.toml` in the config directory.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Settings {
    contest_dirname_format: String,
    task_dirname_format: String,
    test_dirname_format: String,
    task_choice: Choice,
    template: Option<String>,
    pub(super) codeforces_handle: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            contest_dirname_format: "{ContestID}".to_owned(),
            task_dirname_format: "{tasklabel}".to_owned(),
            test_dirname_format: paths::CONTEST_TEST_DIR.to_owned(),
            task_choice: Choice::Inquire,
            template: None,
            codeforces_handle: None,
        }
    }
}

impl Settings {
    pub(super) fn load() -> Result<Self> {
        let path = paths::resolve(paths::SETTINGS)?;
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
    /// Contest ID or URL, such as abc300 or 1900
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
        let (contest, tasks) = ContestId::parse(&self.contest)?.fetch(client)?;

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
        if project.contest.url.starts_with("https://codeforces.com/") && !self.no_tests {
            eprintln!(
                "to get samples, run `tj listen` in {} and click Competitive Companion on the \
                 contest page",
                root.display()
            );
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
        let problem = Problem::from_url(&task.url)?;
        // `listen` fills these in.
        let has_samples = !matches!(problem, Problem::Codeforces(_));
        if let Some(test_dir) = test_dir.as_ref().filter(|_| has_samples) {
            let result = problem.download(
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
            Some(id) => ContestId::parse(&id)?.info(client)?,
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
            (Some(contest), Some(id)) => {
                let tasks = ContestId::parse(&contest)?.fetch(client)?.1;
                find_task(tasks, &contest, &id)?.1
            }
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
            Some(id) => ContestId::parse(&id)?
                .fetch(client)?
                .1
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
        let contest = ContestId::parse(&self.contest)?;
        let url = match (contest, self.task) {
            (contest, None) => contest.url(),
            (ContestId::AtCoder(contest), Some(task)) => {
                ensure!(atcoder::is_id(&task), "invalid task ID");
                atcoder::Problem { contest, task }.url()
            }
            (ContestId::Codeforces(contest), Some(index)) => {
                ensure!(atcoder::is_id(&index), "invalid problem index");
                codeforces::Problem { contest, index }.url()
            }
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
        let id = ContestId::parse(&self.contest)?;
        let (contest, task) = match self.task {
            Some(task) => {
                let (contest, tasks) = id.fetch(client)?;
                (contest, Some(find_task(tasks, &self.contest, &task)?))
            }
            None => (id.info(client)?, None),
        };
        let task = task.as_ref().map(|(index, task)| (*index, task));
        println!("{}", format_name(&self.format, &contest, task)?);
        Ok(())
    }
}

fn find_task(tasks: Vec<atcoder::Task>, contest: &str, id: &str) -> Result<(usize, Task)> {
    match tasks
        .into_iter()
        .enumerate()
        .find(|(_, t)| t.id == id || t.label == id)
    {
        Some((index, task)) => Ok((index, task.into())),
        None => bail!("task {id} not found in {contest}"),
    }
}

fn templates_dir() -> Result<PathBuf> {
    paths::resolve(paths::TEMPLATES)
}

pub(super) fn show_config_dir() -> Result<()> {
    println!("{}", paths::config_dir()?.display());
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
