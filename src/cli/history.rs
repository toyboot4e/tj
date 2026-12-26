use std::{
    collections::BTreeMap,
    time::{SystemTime, UNIX_EPOCH},
};

use clap::Args;
use console::{Alignment, measure_text_width, pad_str};

use super::Error;
use crate::{
    http::Client,
    judge::{
        self,
        atcoder::{self, PastSubmission},
    },
    paths, style,
};

const DAY: i64 = 24 * 60 * 60;
/// The offset of Japan, where the days of AtCoder start.
const JST: i64 = 9 * 60 * 60;
const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

#[derive(Debug, Args)]
pub(super) struct History {
    /// User on AtCoder [default: you, with a login]
    user: Option<String>,

    /// Number of days to show, including today
    #[arg(short, long, default_value_t = 28, value_parser = clap::value_parser!(u16).range(1..))]
    days: u16,
}

/// The labels and the URLs of the problems solved on each day, which is counted from the Unix epoch
/// in Japan.
type Solved = BTreeMap<i64, BTreeMap<String, Option<String>>>;

impl History {
    pub(super) fn run(self, client: &Client, now: SystemTime) -> Result<(), Error> {
        let user = match self.user {
            Some(user) => user,
            None => atcoder::account(client).map_err(judge::Error::from)?.user,
        };
        let now = now.duration_since(UNIX_EPOCH).unwrap_or_default();
        let today = day(now.as_secs().try_into().unwrap_or_default());
        let since = (today - i64::from(self.days) + 1) * DAY - JST;
        let cache = paths::resolve(paths::ATCODER_SUBMISSIONS)?;
        let submissions =
            atcoder::history(client, &user, since, &cache).map_err(judge::Error::from)?;
        let solved = solved(&submissions);
        if solved.is_empty() {
            eprintln!(
                "{user} solved nothing in the last {} days, or doesn't exist",
                self.days
            );
        } else {
            print!("{}", table(&solved, console::colors_enabled()));
        }
        Ok(())
    }
}

const fn day(epoch_second: i64) -> i64 {
    (epoch_second + JST).div_euclid(DAY)
}

fn solved(submissions: &[PastSubmission]) -> Solved {
    let mut solved = Solved::new();
    for submission in submissions.iter().filter(|s| s.result == "AC") {
        solved
            .entry(day(submission.epoch_second))
            .or_default()
            .insert(label(submission), url(submission));
    }
    solved
}

/// Returns a short name such as `abc300A`. The contest can differ from the one in the ID of the
/// problem, as contests share problems.
fn label(submission: &PastSubmission) -> String {
    let id = &submission.problem_id;
    let task = id.rsplit('_').next().unwrap_or(id);
    format!("{}{}", submission.contest_id, task.to_uppercase())
}

/// Returns the URL of the problem, unless an ID is malformed, as they come from another service.
fn url(submission: &PastSubmission) -> Option<String> {
    let PastSubmission {
        contest_id,
        problem_id,
        ..
    } = submission;
    (atcoder::is_id(contest_id) && atcoder::is_id(problem_id))
        .then(|| format!("{}/tasks/{problem_id}", atcoder::contest_url(contest_id)))
}

/// Draws a table with the total of each week, which starts on Sunday. The problems can be links.
fn table(solved: &Solved, has_links: bool) -> String {
    let mut weeks = BTreeMap::<i64, Vec<[String; 3]>>::new();
    let mut totals = BTreeMap::<i64, usize>::new();
    for (&day, problems) in solved {
        let week = (day - weekday(day)).div_euclid(7);
        let names: Vec<_> = problems
            .iter()
            .map(|(label, url)| match url {
                Some(url) if has_links => style::link(url, label),
                _ => label.clone(),
            })
            .collect();
        weeks.entry(week).or_default().push([
            date(day),
            problems.len().to_string(),
            names.join(" "),
        ]);
        *totals.entry(week).or_default() += problems.len();
    }
    let mut sections = vec![vec![["Date", "AC", "Problems"].map(str::to_owned)]];
    for (rows, total) in weeks.into_values().zip(totals.into_values()) {
        sections.push(rows);
        sections.push(vec![[
            "week total".to_owned(),
            total.to_string(),
            String::new(),
        ]]);
    }

    let width = |column: usize| {
        let cells = sections
            .iter()
            .flatten()
            .map(|row| measure_text_width(&row[column]));
        cells.max().unwrap_or_default()
    };
    let widths = [width(0), width(1), width(2)];
    let border = |left, middle, right| {
        let lines = widths.map(|width| "─".repeat(width + 2));
        format!("{left}{}{right}\n", lines.join(middle))
    };
    let sections: Vec<String> = sections
        .iter()
        .map(|rows| {
            let lines = rows.iter().map(|[date, count, problems]| {
                let [a, b, c] = widths;
                let problems = pad_str(problems, c, Alignment::Left, None);
                format!("│ {date:a$} │ {count:>b$} │ {problems} │\n")
            });
            lines.collect()
        })
        .collect();
    format!(
        "{}{}{}",
        border("┌", "┬", "┐"),
        sections.join(&border("├", "┼", "┤")),
        border("└", "┴", "┘")
    )
}

/// Returns the number of days since Sunday.
const fn weekday(day: i64) -> i64 {
    // The Unix epoch was a Thursday.
    (day + 4).rem_euclid(7)
}

/// Formats a day such as `2026-06-20 (Sat)`.
fn date(day: i64) -> String {
    let weekday = usize::try_from(weekday(day)).unwrap_or_default();
    // Years start in March here, so that leap days come last. An era has 400 years.
    let days = day + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day_of_month = day_of_year - (153 * month + 2) / 5 + 1;
    let (month, next_year) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = era * 400 + year_of_era + next_year;
    format!(
        "{year}-{month:02}-{day_of_month:02} ({})",
        WEEKDAYS[weekday]
    )
}

#[cfg(test)]
mod tests;
