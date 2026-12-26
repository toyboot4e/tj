use std::{collections::HashMap, fmt};

use regex::Regex;
use serde::Deserialize;

use super::{Error, contest_url, get_private};
use crate::http::{self, Client};

/// The place of a user in the standings of a contest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    user: String,
    rank: u32,
    participants: usize,
    total: Score,
    /// The label and the result of each task that the user tried.
    tasks: Vec<(String, Score)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Score {
    /// A hundred times the points.
    #[serde(rename = "Score")]
    points: i64,
    /// Nanoseconds from the start of the contest.
    elapsed: i64,
    /// Wrong submissions before the accepted one.
    penalty: u32,
    /// Wrong submissions to a task that is not solved. The total lacks it.
    #[serde(default)]
    failure: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Response {
    task_info: Vec<TaskInfo>,
    standings_data: Vec<Row>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct TaskInfo {
    assignment: String,
    task_screen_name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    rank: u32,
    user_screen_name: String,
    task_results: HashMap<String, Score>,
    total_result: Score,
}

impl fmt::Display for Score {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.points == 0 {
            return write!(f, "0 points ({} wrong)", self.failure.max(self.penalty));
        }
        let seconds = self.elapsed / 1_000_000_000;
        write!(f, "{}", self.points / 100)?;
        if self.points % 100 != 0 {
            write!(f, ".{:02}", (self.points % 100).abs())?;
        }
        write!(f, " points, {}:{:02}", seconds / 60, seconds % 60)?;
        if self.penalty > 0 {
            write!(f, " ({} wrong)", self.penalty)?;
        }
        Ok(())
    }
}

impl fmt::Display for Standing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            user,
            rank,
            participants,
            total,
            tasks,
        } = self;
        writeln!(f, "{user}: rank {rank} of {participants}, {total}")?;
        for (label, score) in tasks {
            writeln!(f, "{label}: {score}")?;
        }
        Ok(())
    }
}

/// Gets the place of a user in a contest, or of the owner of the session without a user.
///
/// # Errors
///
/// Fails without a login, if the standings are not available, or if the user is not in them.
pub fn standing(client: &Client, contest: &str, user: Option<&str>) -> Result<Standing, Error> {
    let url = format!("{}/standings", contest_url(contest));
    let user = match user {
        Some(user) => user.to_owned(),
        None => parse_user(&String::from_utf8_lossy(&get_private(client, &url)?))
            .ok_or(Error::UnknownUser)?,
    };
    let url = format!("{url}/json");
    let response = serde_json::from_slice(&get_private(client, &url)?)
        .map_err(|source| http::Error::Unexpected { url, source })?;
    find(response, &user).ok_or(Error::NotInStandings(user))
}

/// Finds the name of the owner of the session in a script of a page.
fn parse_user(html: &str) -> Option<String> {
    let pattern = Regex::new(r#"\buserScreenName\s*=\s*"(\w+)""#).ok()?;
    Some(pattern.captures(html)?[1].to_owned())
}

fn find(response: Response, user: &str) -> Option<Standing> {
    let participants = response.standings_data.len();
    let row = response
        .standings_data
        .into_iter()
        .find(|row| row.user_screen_name.eq_ignore_ascii_case(user))?;
    let tasks = response.task_info.into_iter().filter_map(|task| {
        let score = row.task_results.get(&task.task_screen_name)?;
        Some((task.assignment, *score))
    });
    Some(Standing {
        tasks: tasks.collect(),
        user: row.user_screen_name,
        rank: row.rank,
        participants,
        total: row.total_result,
    })
}

#[cfg(test)]
mod tests;
