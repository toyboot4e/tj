use std::{
    array,
    collections::{BTreeMap, BTreeSet},
    io::{self, IsTerminal as _},
    path::{Path, PathBuf},
    sync::mpsc,
};

use clap::{Args, ValueEnum};
use console::{Alignment, measure_text_width, pad_str};
use dialoguer::theme::ColorfulTheme;
use serde::Deserialize;

use super::{Error, current_dir};
use crate::{
    case::{DEFAULT_FORMAT, Format},
    error::Chain,
    files,
    http::Client,
    judge::{self, ContestId, Fetched, Kind, Problem, atcoder, codeforces},
    parallel,
    paths::{self, UnknownHome},
    project::{self, Directory, Project, Task, Template, format_name},
    style,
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
    /// The language to submit files as, by their extension. It is an ID or a part of the name.
    pub(super) atcoder_languages: BTreeMap<String, String>,
    /// The same for ShareOJ.
    pub(super) shareoj_languages: BTreeMap<String, String>,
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
            atcoder_languages: BTreeMap::new(),
            shareoj_languages: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub(super) fn load() -> Result<Self, Error> {
        let path = paths::resolve(paths::SETTINGS)?;
        if !path.exists() {
            return Ok(Self::default());
        }
        toml::from_str(&files::read_to_string(&path)?).map_err(|e| Error::Settings {
            path,
            source: e.into(),
        })
    }

    /// Returns the name of the template to use by default.
    pub(super) fn default_template(&self) -> Option<&str> {
        self.template.as_deref().filter(|name| !name.is_empty())
    }

    /// Lists the settings that are format strings, with whether each can name the task.
    pub(super) fn formats(&self) -> [(&'static str, &str, bool); 3] {
        [
            (
                "contest_dirname_format",
                &self.contest_dirname_format,
                false,
            ),
            ("task_dirname_format", &self.task_dirname_format, true),
            ("test_dirname_format", &self.test_dirname_format, true),
        ]
    }
}

/// The samples of tasks, in the order of the tasks.
type Samples<'a> = mpsc::Receiver<Result<Fetched<'a>, judge::Error>>;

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
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let settings = Settings::load()?;
        let template = self.options.template(&settings)?;
        let (contest, tasks) = ContestId::parse(&self.contest)?.fetch(client)?;

        let format = self
            .contest_dirname_format
            .as_ref()
            .unwrap_or(&settings.contest_dirname_format);
        let root = current_dir()?.join(format_name(format, &contest, None)?);
        if !self.options.force && root.exists() {
            return Err(Error::Exists(root));
        }
        files::create_dir(&root)?;
        let mut project = Project {
            contest,
            tasks: tasks.into_iter().map(Into::into).collect(),
        };
        project.save(&root)?;
        eprintln!("📁 created {}", root.display());
        if let Some(template) = &template {
            template.install_contest(&project.contest, &root)?;
        }
        self.options
            .add(client, &settings, template.as_ref(), &root, &mut project)
    }
}

impl Add {
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let settings = Settings::load()?;
        let template = self.options.template(&settings)?;
        let (root, mut project) = Project::find(&current_dir()?)?;
        self.options
            .add(client, &settings, template.as_ref(), &root, &mut project)
    }
}

impl TaskOptions {
    fn template(&self, settings: &Settings) -> Result<Option<Template>, Error> {
        let name = self
            .template
            .as_ref()
            .or(settings.template.as_ref())
            .filter(|name| !self.no_template && !name.is_empty());
        name.map(|name| Ok(Template::load(&templates_dir()?, name)?))
            .transpose()
    }

    fn add(
        &self,
        client: &Client,
        settings: &Settings,
        template: Option<&Template>,
        root: &Path,
        project: &mut Project,
    ) -> Result<(), Error> {
        let choice = self.choice.unwrap_or(settings.task_choice);
        let chosen = choose(&project.tasks, choice, self.force)?
            .into_iter()
            .map(|index| Ok((index, Problem::from_url(&project.tasks[index].url)?)))
            .collect::<Result<Vec<_>, Error>>()?;
        let (sender, samples) = mpsc::channel();
        let download = || {
            for (_, problem) in chosen.iter().filter(|(_, p)| self.has_samples(p)) {
                // Nobody receives them once a task fails.
                if sender.send(problem.fetch(client, Kind::Sample)).is_err() {
                    break;
                }
            }
            drop(sender);
        };
        // The commands of templates run one by one, as they can use the terminal and share files.
        let ((), result) = parallel::join(download, || {
            let samples = samples;
            for (index, problem) in &chosen {
                let samples = self.has_samples(problem).then_some(&samples);
                let directory = self.create(samples, settings, template, root, project, *index)?;
                project.tasks[*index].directory = Some(directory);
                // Save every time, in case a later task fails.
                project.save(root)?;
            }
            Ok::<_, Error>(())
        });
        result?;
        if project.contest.url.starts_with("https://codeforces.com/") && !self.no_tests {
            let text = format!(
                "to get samples, run `tj listen` in {} and click Competitive Companion on the \
                 contest page",
                root.display()
            );
            eprintln!("{}", style::code_stderr(&text));
        }
        Ok(())
    }

    /// Tells whether to download samples. `tj listen` receives those of Codeforces instead.
    const fn has_samples(&self, problem: &Problem) -> bool {
        !self.no_tests && !matches!(problem, Problem::Codeforces(_))
    }

    fn create(
        &self,
        samples: Option<&Samples<'_>>,
        settings: &Settings,
        template: Option<&Template>,
        root: &Path,
        project: &Project,
        index: usize,
    ) -> Result<Directory, Error> {
        let task = &project.tasks[index];
        let format = |format: &str| format_name(format, &project.contest, Some((index, task)));
        let path = format(
            self.task_dirname_format
                .as_ref()
                .unwrap_or(&settings.task_dirname_format),
        )?;
        let dir = root.join(&path);
        if !self.force && dir.exists() {
            return Err(Error::Exists(dir));
        }
        files::create_dir(&dir)?;
        eprintln!("📁 created {}", dir.display());

        let test_dir = template
            .and_then(Template::test_dir)
            .unwrap_or(&settings.test_dirname_format);
        let test_dir = (!self.no_tests).then(|| format(test_dir)).transpose()?;
        // The channel closes early only if the download panics, which `parallel::join` passes on.
        if let Some(test_dir) = &test_dir
            && let Some(Ok(fetched)) = samples.map(mpsc::Receiver::recv)
        {
            let format = Format::new(DEFAULT_FORMAT)?;
            let result = fetched.and_then(|cases| cases.save(&dir.join(test_dir), &format));
            // Some tasks, such as interactive ones, have no samples.
            if let Err(e) = result {
                eprintln!(
                    "{} {}: {}",
                    style::warning(),
                    task.id,
                    style::code_stderr(&Chain(&e).to_string())
                );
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

fn choose(tasks: &[Task], choice: Choice, force: bool) -> Result<Vec<usize>, Error> {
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
            let chosen: BTreeSet<_> = dialoguer::MultiSelect::with_theme(&ColorfulTheme::default())
                .with_prompt("Tasks to add (space to select)")
                .items(&labels)
                .interact()
                .map_err(Error::ChooseTasks)?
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
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let contest = match self.contest {
            Some(id) => ContestId::parse(&id)?.info(client)?,
            None => Project::find(&current_dir()?)?.1.contest,
        };
        show_table(&[[&contest.id, &contest.title, &contest.url]]);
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
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let task = match (self.contest, self.task) {
            (Some(contest), Some(id)) => {
                let tasks = ContestId::parse(&contest)?.fetch(client)?.1;
                find_task(tasks, &contest, &id)?.1
            }
            _ => project::current_task()?.2,
        };
        show_tasks(&[task]);
        Ok(())
    }
}

#[derive(Debug, Args)]
pub(super) struct ShowTasks {
    /// Contest ID [default: the current contest]
    contest: Option<String>,
}

impl ShowTasks {
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let tasks = match self.contest {
            Some(id) => ContestId::parse(&id)?
                .fetch(client)?
                .1
                .into_iter()
                .map(Into::into)
                .collect(),
            None => Project::find(&current_dir()?)?.1.tasks,
        };
        show_tasks(&tasks);
        Ok(())
    }
}

fn show_tasks(tasks: &[Task]) {
    let rows = tasks
        .iter()
        .map(|task| [&task.id, &task.label, &task.title, &task.url]);
    show_table(&rows.collect::<Vec<_>>());
}

/// Prints rows that end with a URL, in columns for people, or separated by tabs for programs.
fn show_table<const N: usize>(rows: &[[&String; N]]) {
    if !io::stdout().is_terminal() {
        for row in rows {
            println!("{}", row.map(String::as_str).join("\t"));
        }
        return;
    }
    let width = |column: usize| rows.iter().map(|row| measure_text_width(row[column])).max();
    let widths: [_; N] = array::from_fn(|column| width(column).unwrap_or_default());
    for row in rows {
        let cells = row
            .iter()
            .zip(widths)
            .enumerate()
            .map(|(i, (cell, width))| {
                if i + 1 < N {
                    let cell = pad_str(cell, width, Alignment::Left, None);
                    // The ID matters most.
                    if i == 0 {
                        console::style(cell).bold().to_string()
                    } else {
                        cell.into_owned()
                    }
                } else if console::colors_enabled() {
                    style::link(cell, cell)
                } else {
                    (*cell).clone()
                }
            });
        println!("{}", cells.collect::<Vec<_>>().join("  "));
    }
}

#[derive(Debug, Args)]
pub(super) struct ShowUrl {
    contest: String,
    task: Option<String>,
}

impl ShowUrl {
    pub(super) fn run(self) -> Result<(), Error> {
        let contest = ContestId::parse(&self.contest)?;
        let url = match (contest, self.task) {
            (contest, None) => contest.url(),
            (ContestId::AtCoder(contest), Some(task)) => {
                check_task(&task)?;
                atcoder::Problem { contest, task }.url()
            }
            (ContestId::Codeforces(contest), Some(index)) => {
                check_task(&index)?;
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
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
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

fn check_task(id: &str) -> Result<(), Error> {
    if atcoder::is_id(id) {
        Ok(())
    } else {
        Err(Error::InvalidTask(id.to_owned()))
    }
}

fn find_task(tasks: Vec<atcoder::Task>, contest: &str, id: &str) -> Result<(usize, Task), Error> {
    match tasks
        .into_iter()
        .enumerate()
        .find(|(_, t)| t.id == id || t.label == id)
    {
        Some((index, task)) => Ok((index, task.into())),
        None => Err(Error::TaskNotFound {
            id: id.to_owned(),
            contest: contest.to_owned(),
        }),
    }
}

pub(super) fn templates_dir() -> Result<PathBuf, UnknownHome> {
    paths::resolve(paths::TEMPLATES)
}

pub(super) fn show_config_dir() -> Result<(), UnknownHome> {
    println!("{}", paths::config_dir()?.display());
    Ok(())
}

pub(super) fn show_templates() -> Result<(), Error> {
    for name in Template::list(&templates_dir()?)? {
        println!("{name}");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
