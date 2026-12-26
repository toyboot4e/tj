use std::collections::HashMap;

use serde::Deserialize;

use super::{Error, Standings};
use crate::http::Client;

const ORIGIN: &str = "https://data.ac-predictor.com";

/// The range where performances are looked for.
const RANGE: std::ops::RangeInclusive<i32> = -2048..=6144;

/// 2025-11-01 in UTC, when AtCoder [changed](https://atcoder.jp/posts/1591) what it assumes of new
/// users.
const NEWCOMERS_CHANGED: i64 = 1_761_955_200;

/// Predicts performances in a contest like [ac-predictor](https://greasyfork.org/scripts/369954).
#[derive(Debug, Clone)]
pub struct Predictor {
    /// The average performances of users before the contest.
    averages: HashMap<String, f64>,
    /// The average performance of users without a rated contest.
    newcomer: f64,
    /// The highest performance that the contest gives.
    cap: Option<i32>,
    is_heuristic: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Contest {
    #[serde(rename = "contestScreenName")]
    id: String,
    #[serde(rename = "contestType")]
    kind: String,
    /// Seconds since the Unix epoch.
    start_time: i64,
    /// The lowest and the highest rating that the contest counts for. Reversed if it is unrated.
    #[serde(rename = "ratedrange")]
    rated_range: (i32, i32),
}

/// Gets what is needed to predict performances in a contest from the server of ac-predictor, or
/// `None` if the contest is unrated or unknown there.
///
/// # Errors
///
/// Fails if the data is not available.
pub fn predictor(client: &Client, contest: &str) -> Result<Option<Predictor>, Error> {
    let contests: Vec<Contest> = client.get_json(&format!("{ORIGIN}/contest-details.json"))?;
    let is_rated = |c: &Contest| c.rated_range.0 <= c.rated_range.1;
    let Some(contest) = contests
        .into_iter()
        .find(|c| c.id == contest && is_rated(c))
    else {
        return Ok(None);
    };
    let url = format!("{ORIGIN}/aperfs/{}.json", contest.id);
    Ok(Some(Predictor::new(&contest, client.get_json(&url)?)))
}

impl Predictor {
    fn new(contest: &Contest, averages: HashMap<String, f64>) -> Self {
        let is_heuristic = contest.kind == "heuristic";
        let (low, high) = contest.rated_range;
        let newcomer = if is_heuristic {
            1000.0
        } else if low > 0 {
            0.0
        } else if contest.start_time > NEWCOMERS_CHANGED {
            1200.0
        } else {
            match high {
                1199 | 1999 => 800.0,
                2799 => 1000.0,
                _ => 1200.0,
            }
        };
        Self {
            averages,
            newcomer,
            cap: (!is_heuristic && high < 4000).then_some(high + 401),
            is_heuristic,
        }
    }

    /// Fills in the performances for the current ranks.
    ///
    /// Unrated users get that of the next rated user, and nobody after the last one gets any.
    pub fn predict(&self, standings: &mut Standings) {
        let rated = standings
            .rows
            .iter()
            .filter(|row| row.is_rated && (!self.is_heuristic || row.total.submissions > 0));
        let mut weights = vec![];
        let mut users_at = HashMap::<u32, u32>::new();
        for row in rated {
            let average = self.averages.get(&row.user).unwrap_or(&self.newcomer);
            weights.push(weight(*average));
            *users_at.entry(row.rank).or_default() += 1;
        }
        // Finding the boundary between two integers rounds to the nearest one.
        let ranks: Vec<_> = RANGE
            .map(|performance| expected_rank(&weights, f64::from(performance) + 0.5))
            .collect();

        let mut ahead = 0;
        let mut performances = vec![];
        let mut users_at: Vec<_> = users_at.into_iter().collect();
        users_at.sort_unstable();
        for (rank, users) in users_at {
            // Users with the same rank share the average of their places.
            let place = f64::from(ahead) + f64::from(users + 1) / 2.0;
            ahead += users;
            let index = ranks.partition_point(|&expected| expected >= place);
            let performance = RANGE.clone().nth(index).unwrap_or(*RANGE.end());
            let performance = self.cap.map_or(performance, |cap| performance.min(cap));
            performances.push((rank, positive(performance)));
        }
        for row in &mut standings.rows {
            let next = performances.partition_point(|&(rank, _)| rank < row.rank);
            row.performance = performances.get(next).map(|&(_, performance)| performance);
        }
    }
}

fn weight(performance: f64) -> f64 {
    6_f64.powf(performance / 400.0)
}

/// Returns the rank that a user with this performance would expect against others.
fn expected_rank(weights: &[f64], performance: f64) -> f64 {
    let own = weight(performance);
    weights.iter().map(|w| w / (w + own)).sum::<f64>() + 0.5
}

/// Maps performances below 400 to positive ones, as AtCoder shows them.
#[expect(clippy::cast_possible_truncation, reason = "it is in the range")]
fn positive(performance: i32) -> i32 {
    if performance >= 400 {
        return performance;
    }
    (400.0 * (f64::from(performance - 400) / 400.0).exp()).round() as i32
}

#[cfg(test)]
mod tests;
