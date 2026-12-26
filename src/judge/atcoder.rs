use anyhow::{Context, Result, ensure};
use scraper::{ElementRef, Html, Selector};
use serde::{Deserialize, Serialize};
use url::Url;

use crate::{
    case::{Case, pair_samples},
    http::Client,
};

const ORIGIN: &str = "https://atcoder.jp";

/// A problem on [AtCoder](https://atcoder.jp).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub contest: String,
    pub task: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contest {
    pub id: String,
    pub title: String,
    pub url: String,
}

/// A row of the task list of a contest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub label: String,
    pub title: String,
    pub url: String,
}

impl Problem {
    pub(super) fn from_path(path: &[&str]) -> Option<Self> {
        match path {
            ["contests", contest, "tasks", task] if is_id(contest) && is_id(task) => Some(Self {
                contest: (*contest).to_owned(),
                task: (*task).to_owned(),
            }),
            _ => None,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("{}/tasks/{}", contest_url(&self.contest), self.task)
    }

    #[must_use]
    pub fn submit_url(&self) -> String {
        format!(
            "{}/submit?taskScreenName={}",
            contest_url(&self.contest),
            self.task
        )
    }

    pub(super) fn samples(&self, client: &Client) -> Result<Vec<Case>> {
        let html = client
            .get_text(&self.url())
            .context("failed to get the problem; running contests need `tj login`")?;
        parse_samples(&html)
    }
}

/// Returns the URL of a contest.
///
/// ```
/// use tj::judge::atcoder::contest_url;
/// assert_eq!(contest_url("abc300"), "https://atcoder.jp/contests/abc300");
/// ```
#[must_use]
pub fn contest_url(id: &str) -> String {
    format!("{ORIGIN}/contests/{id}")
}

/// Gets a contest without its tasks.
///
/// # Errors
///
/// Fails if the ID is invalid or the page is not available.
pub fn contest(client: &Client, id: &str) -> Result<Contest> {
    ensure!(is_id(id), "invalid contest ID: {id}");
    let url = contest_url(id);
    let html = client
        .get_text(&url)
        .with_context(|| format!("contest {id} not found"))?;
    Ok(Contest {
        id: id.to_owned(),
        title: parse_title(&html)?,
        url,
    })
}

/// Lists the tasks of a contest.
///
/// # Errors
///
/// Fails if the ID is invalid, or if the tasks are not visible, such as without a login during a
/// contest.
pub fn tasks(client: &Client, contest: &str) -> Result<Vec<Task>> {
    ensure!(is_id(contest), "invalid contest ID: {contest}");
    let html = client
        .get_text(&format!("{}/tasks", contest_url(contest)))
        .context("failed to get the tasks; running contests need `tj login`")?;
    let tasks = parse_tasks(&html)?;
    ensure!(!tasks.is_empty(), "contest {contest} has no tasks");
    Ok(tasks)
}

/// Tells whether the saved session works.
///
/// # Errors
///
/// Fails if AtCoder cannot be reached.
pub fn is_logged_in(client: &Client) -> Result<bool> {
    // This page redirects to the login page without a session.
    let url = Url::parse(&format!("{}/submit", contest_url("abc001")))?;
    Ok(client.get_once(&url)?.status == 200)
}

#[must_use]
pub fn is_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

fn parse_title(html: &str) -> Result<String> {
    let html = Html::parse_document(html);
    let title = html
        .select(&selector("title")?)
        .next()
        .map(text)
        .context("the page has no title")?;
    let title = title.trim();
    Ok(title.strip_suffix(" - AtCoder").unwrap_or(title).to_owned())
}

fn parse_tasks(html: &str) -> Result<Vec<Task>> {
    let html = Html::parse_document(html);
    let link = selector("td a")?;
    let mut tasks = vec![];
    for row in html.select(&selector("#main-div table > tbody > tr")?) {
        let mut links = row.select(&link);
        let (Some(label), Some(title)) = (links.next(), links.next()) else {
            continue;
        };
        let path = label.attr("href").context("a task has no link")?;
        let id = path.rsplit('/').next().unwrap_or_default();
        ensure!(is_id(id), "invalid task ID: {id}");
        tasks.push(Task {
            id: id.to_owned(),
            label: text(label).trim().to_owned(),
            title: text(title).trim().to_owned(),
            url: format!("{ORIGIN}{path}"),
        });
    }
    Ok(tasks)
}

fn parse_samples(html: &str) -> Result<Vec<Case>> {
    let html = Html::parse_document(html);
    let mut first_language = None;
    let mut blocks = vec![];
    for pre in html.select(&selector("#task-statement pre")?) {
        let Some(title) = sample_title(pre) else {
            continue;
        };
        // The statement repeats the samples in each language.
        let language = language(pre);
        if *first_language.get_or_insert(language) == language {
            blocks.push((title, text(pre)));
        }
    }
    let cases = pair_samples(blocks)?;
    ensure!(!cases.is_empty(), "no samples found in the statement");
    Ok(cases)
}

fn sample_title(pre: ElementRef<'_>) -> Option<String> {
    let (header, name) = if let Some(previous) = previous_element(pre) {
        // Very old statements have `p + pre.literal-block`.
        let is_literal = pre.value().classes().any(|c| c == "literal-block");
        let name = previous.value().name();
        (previous, if is_literal && name == "p" { "p" } else { "h3" })
    } else {
        // Old statements have `h3 + section > pre:first-child`.
        let section = pre.parent().and_then(ElementRef::wrap)?;
        (section.value().name() == "section")
            .then(|| previous_element(section))
            .flatten()
            .map(|header| (header, "h3"))?
    };
    let title = text(header);
    let is_sample = ["入力例", "出力例", "Sample Input", "Sample Output"]
        .iter()
        .any(|s| title.contains(s));
    (header.value().name() == name && is_sample).then_some(title)
}

fn language(element: ElementRef<'_>) -> Option<&str> {
    element
        .ancestors()
        .filter_map(ElementRef::wrap)
        .flat_map(|e| e.value().classes())
        .find(|class| class.starts_with("lang-"))
}

pub(super) fn previous_element(element: ElementRef<'_>) -> Option<ElementRef<'_>> {
    element.prev_siblings().find_map(ElementRef::wrap)
}

pub(super) fn text(element: ElementRef<'_>) -> String {
    element.text().collect()
}

pub(super) fn selector(css: &str) -> Result<Selector> {
    Selector::parse(css)
        .ok()
        .with_context(|| format!("invalid selector: {css}"))
}

#[cfg(test)]
mod tests;
