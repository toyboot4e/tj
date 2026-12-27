//! Lists the submissions to a contest of AtCoder while the latest one is judged.

use std::io::{self, IsTerminal as _};

use console::{Alignment, Term, measure_text_width, pad_str, truncate_str};

use super::{Error, show};
use crate::{
    etiquette::POLL_TIMEOUT,
    http::Client,
    judge::{
        self,
        atcoder::{self, Submission},
    },
    style,
};

/// The least width of a progress bar.
const BAR: usize = 14;

/// Shows the submissions until the latest one has its verdict, and returns whether it is accepted.
/// Shows only the latest one unless stdout is a terminal.
pub(in crate::cli) fn watch_atcoder(client: &Client, contest: &str) -> Result<bool, Error> {
    let wait = |show: &mut dyn FnMut(&[Submission]) -> io::Result<()>| {
        atcoder::wait_for_verdict(client, contest, POLL_TIMEOUT, show).map_err(judge::Error::from)
    };
    if !io::stdout().is_terminal() {
        let mut shown = String::new();
        let latest = wait(&mut |submissions| {
            let status = submissions[0].to_string();
            if !submissions[0].is_judged() && status != shown {
                eprintln!("{status}");
                shown = status;
            }
            Ok(())
        })?;
        return Ok(show(&latest, latest.is_accepted()));
    }
    let term = Term::stdout();
    let mut shown = vec![];
    let latest = wait(&mut |submissions| {
        let (height, width) = term.size();
        let lines = table(submissions, (height.into(), width.into()));
        if lines != shown {
            term.clear_last_lines(shown.len())?;
            term.write_line(&lines.join("\n"))?;
            shown = lines;
        }
        Ok(())
    })?;
    Ok(latest.is_accepted())
}

/// Returns a line for each submission that fits in a window with a height and a width, with the latest
/// one at the end.
fn table(submissions: &[Submission], (height, width): (usize, usize)) -> Vec<String> {
    // The cursor is below the lines.
    let count = submissions.len().min(height.saturating_sub(1).max(1));
    let submissions = &submissions[..count];
    let column = |cell: fn(&Submission) -> &str| {
        let widths = submissions.iter().map(|s| measure_text_width(cell(s)));
        widths.max().unwrap_or(0)
    };
    let status = column(Submission::status);
    let task = column(Submission::task);
    let (time, memory) = (column(Submission::time), column(Submission::memory));
    let is_judging = submissions.iter().any(|s| s.progress().is_some());
    let usage = (time + 2 + memory).max(if is_judging { BAR } else { 0 });
    let date = submissions[0].submitted_at().split(' ').next();
    let is_one_day = submissions
        .iter()
        .all(|s| s.submitted_at().split(' ').next() == date);
    let lines = submissions.iter().rev().map(|submission| {
        let at = submission.submitted_at();
        // Such as `2025-04-24 19:15:34+0900`.
        let at = at.split('+').next().unwrap_or(at);
        let at = if is_one_day {
            at.split(' ').next_back().unwrap_or(at)
        } else {
            at
        };
        let end = submission.progress().map_or_else(
            || {
                let time = pad(submission.time(), time, Alignment::Right);
                let memory = pad(submission.memory(), memory, Alignment::Right);
                pad(&format!("{time}  {memory}"), usage, Alignment::Left)
            },
            |progress| bar(progress, usage, submission),
        );
        let cells = [
            colored(
                submission,
                &pad(submission.status(), status, Alignment::Right),
            ),
            at.to_owned(),
            pad(submission.task(), task, Alignment::Left),
            end,
            style::dim(submission.language()),
        ];
        truncate_str(&cells.join("  "), width, "…").into_owned()
    });
    lines.collect()
}

fn pad(text: &str, width: usize, alignment: Alignment) -> String {
    pad_str(text, width, alignment, None).into_owned()
}

/// Colors a text like the verdict on AtCoder, which can be known before the last test case.
fn colored(submission: &Submission, text: &str) -> String {
    match submission.verdict() {
        Some("AC") => style::paint("1;32", text),
        Some(_) => style::paint("1;33", text),
        None => style::bold(text),
    }
}

fn bar((done, all): (usize, usize), width: usize, submission: &Submission) -> String {
    let filled = (width * done / all.max(1)).min(width);
    let rest = style::dim(&"─".repeat(width - filled));
    colored(submission, &"━".repeat(filled)) + &rest
}

#[cfg(test)]
mod tests;
