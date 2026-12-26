use std::collections::{HashMap, HashSet};

use scraper::Html;
use serde::Deserialize;

#[cfg(doc)]
use super::Predictor;
use super::{Error, ORIGIN, contest_url, get_private, is_id, selector};
use crate::http::{self, Client};

/// The standings of a contest, the best user first.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Standings {
    /// Whether the standings are final.
    #[serde(default, rename = "Fixed")]
    pub is_final: bool,
    #[serde(rename = "TaskInfo")]
    pub tasks: Vec<Task>,
    #[serde(rename = "StandingsData")]
    pub rows: Vec<Row>,
}

impl Standings {
    /// Returns the rating that a user had when the contest took place.
    #[must_use]
    pub fn rating_then(&self, row: &Row) -> i32 {
        let old = row.old_rating.filter(|_| self.is_final);
        old.unwrap_or(row.rating)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Task {
    #[serde(rename = "Assignment")]
    pub label: String,
    #[serde(rename = "TaskScreenName")]
    pub id: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Row {
    #[serde(rename = "Rank")]
    pub rank: u32,
    #[serde(rename = "UserScreenName")]
    pub user: String,
    /// The current rating, 0 without a rated contest, or -1 for administrators.
    #[serde(default, rename = "Rating")]
    pub rating: i32,
    /// The rating before the contest, which is known once the standings are final.
    #[serde(default, rename = "OldRating")]
    pub old_rating: Option<i32>,
    /// Whether the contest counts for the rating of the user.
    #[serde(default, rename = "IsRated")]
    pub is_rated: bool,
    /// The performance if the contest ended now, once [`Predictor::predict`] fills it in.
    #[serde(skip)]
    pub performance: Option<i32>,
    /// The results of the tasks that the user tried, by the ID of the task.
    #[serde(rename = "TaskResults")]
    pub tasks: HashMap<String, Score>,
    #[serde(rename = "TotalResult")]
    pub total: Score,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Score {
    /// A hundred times the points.
    #[serde(rename = "Score")]
    pub points: i64,
    /// Nanoseconds from the start of the contest.
    pub elapsed: i64,
    /// Wrong submissions before the accepted one.
    pub penalty: u32,
    /// Wrong submissions to a task that is not solved. The total lacks it.
    #[serde(default)]
    pub failure: u32,
    #[serde(default, rename = "Count")]
    pub submissions: u32,
    /// Whether a submission waits for its verdict. The total lacks it.
    #[serde(default, rename = "Pending")]
    pub is_pending: bool,
}

/// The owner of the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub user: String,
    pub favorites: HashSet<String>,
}

/// Gets the standings of a contest.
///
/// # Errors
///
/// Fails if the ID is invalid, without a login, or if the standings are not available.
pub fn standings(client: &Client, contest: &str) -> Result<Standings, Error> {
    if !is_id(contest) {
        return Err(Error::InvalidContest(contest.to_owned()));
    }
    let url = format!("{}/standings/json", contest_url(contest));
    let mut standings: Standings = serde_json::from_slice(&get_private(client, &url)?)
        .map_err(|source| http::Error::Unexpected { url, source })?;
    // Deleted users have no name.
    standings.rows.retain(|row| !row.user.is_empty());
    Ok(standings)
}

/// Gets the name and the favorite users of the owner of the session.
///
/// # Errors
///
/// Fails without a login, or if the page is not available or has an unknown form.
pub fn account(client: &Client) -> Result<Account, Error> {
    let html = get_private(client, &format!("{ORIGIN}/settings/fav"))?;
    parse_account(&String::from_utf8_lossy(&html))
}

fn parse_account(html: &str) -> Result<Account, Error> {
    let html = Html::parse_document(html);
    let user = html
        .select(&selector("#user-nav-tabs a")?)
        .find_map(|link| link.attr("href")?.strip_prefix("/users/"))
        .ok_or(Error::MalformedFavorites)?;
    let favorites = html
        .select(&selector("script")?)
        .find_map(|script| {
            let script = script.text().collect::<String>();
            let (_, json) = script.split_once("var favs = ")?;
            // More code follows the list.
            let mut json = serde_json::Deserializer::from_str(json);
            // The list is `null` without favorites.
            let favorites = Option::<HashSet<String>>::deserialize(&mut json).ok()?;
            Some(favorites.unwrap_or_default())
        })
        .ok_or(Error::MalformedFavorites)?;
    Ok(Account {
        user: user.to_owned(),
        favorites,
    })
}

#[cfg(test)]
mod tests;
