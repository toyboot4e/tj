use std::{
    io::{self, IsTerminal as _},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Instant,
};

use clap::Args;
use console::{Key, Term};

use super::{Error, watch::atcoder_contest};
use crate::{
    error::Chain,
    etiquette::{ATCODER_STANDINGS_INTERVAL, ATCODER_STANDINGS_TIMEOUT},
    http::Client,
    judge::{
        self,
        atcoder::{self, Account, Row, Score, Standings},
    },
    style,
};

/// The lines around the page: the title, the header, the user's own row and the keys.
const EXTRA_LINES: usize = 4;

#[derive(Debug, Args)]
pub(super) struct ShowStandings {
    /// Users to treat like your favorites on AtCoder
    users: Vec<String>,

    /// Contest ID or URL on AtCoder [default: the contest of the current directory]
    #[arg(short, long)]
    contest: Option<String>,

    /// Show only you and your favorites at first
    #[arg(short, long)]
    favorites: bool,

    /// Print the standings once, without keeping them up to date
    #[arg(long)]
    once: bool,
}

enum Event {
    Key(Key),
    Update(Result<Standings, atcoder::Error>),
    /// The standings won't be updated anymore.
    Stop,
}

/// The part of the standings to show.
struct View {
    only_favorites: bool,
    page: usize,
}

impl ShowStandings {
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let contest = atcoder_contest(self.contest)?.ok_or(Error::NoContest)?;
        let mut account = atcoder::account(client).map_err(judge::Error::from)?;
        account.favorites.extend(self.users);
        let standings = atcoder::standings(client, &contest).map_err(judge::Error::from)?;
        let view = View {
            only_favorites: self.favorites,
            page: 0,
        };
        if self.once || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
            println!("{}", header(&standings));
            for row in view.rows(&standings, &account) {
                println!("{}", line(&standings, row));
            }
            return Ok(());
        }
        follow(client, &contest, &account, standings, view).map_err(Error::Terminal)
    }
}

/// Shows the standings and keeps them up to date until the user quits.
fn follow(
    client: &Client,
    contest: &str,
    account: &Account,
    mut standings: Standings,
    mut view: View,
) -> io::Result<()> {
    let term = Term::stdout();
    let (sender, events) = mpsc::channel();
    let (quit, quitting) = mpsc::channel::<()>();
    thread::scope(|scope| {
        let keys = sender.clone();
        scope.spawn(move || {
            // Reading a key changes the mode of the terminal, so this must not outlive the view.
            let term = Term::stdout();
            loop {
                let key = term.read_key().unwrap_or(Key::Escape);
                let is_last = is_quit(&key);
                if keys.send(Event::Key(key)).is_err() || is_last {
                    break;
                }
            }
        });
        let is_final = standings.is_final;
        scope.spawn(move || {
            let start = Instant::now();
            let mut is_final = is_final;
            while !is_final && start.elapsed() < ATCODER_STANDINGS_TIMEOUT {
                if quitting.recv_timeout(ATCODER_STANDINGS_INTERVAL)
                    != Err(RecvTimeoutError::Timeout)
                {
                    return;
                }
                let update = atcoder::standings(client, contest);
                is_final = update.as_ref().is_ok_and(|standings| standings.is_final);
                if sender.send(Event::Update(update)).is_err() {
                    return;
                }
            }
            let _ = sender.send(Event::Stop);
        });

        let mut status = format!("updated every {ATCODER_STANDINGS_INTERVAL:?}");
        let mut result = Ok(());
        loop {
            // The keys have to be read until the last one even if drawing fails.
            if result.is_ok() {
                let (height, width) = term.size();
                let size = (height.into(), width.into());
                let title = format!("{contest}: {status}");
                let screen = view.draw(&title, &standings, account, size);
                result = term
                    .clear_screen()
                    .and_then(|()| term.write_str(&screen.join("\n")));
            }
            match events.recv() {
                Ok(Event::Key(key)) if is_quit(&key) => break,
                Ok(Event::Key(key)) => {
                    let page_size = page_size(term.size().0.into());
                    view.press(&key, &standings, account, page_size);
                }
                Ok(Event::Update(Ok(update))) => {
                    standings = update;
                    status = format!("updated every {ATCODER_STANDINGS_INTERVAL:?}");
                }
                Ok(Event::Update(Err(e))) => status = format!("failed to update: {}", Chain(&e)),
                Ok(Event::Stop) => "no more updates".clone_into(&mut status),
                Err(_) => break,
            }
        }
        drop(quit);
        println!();
        result
    })
}

const fn is_quit(key: &Key) -> bool {
    matches!(key, Key::Char('q') | Key::Escape | Key::CtrlC)
}

fn page_size(height: usize) -> usize {
    height.saturating_sub(EXTRA_LINES).max(1)
}

impl View {
    fn rows<'a>(&self, standings: &'a Standings, account: &Account) -> Vec<&'a Row> {
        let rows = standings.rows.iter();
        rows.filter(|row| !self.only_favorites || is_mine(row, account) || is_fav(row, account))
            .collect()
    }

    fn press(&mut self, key: &Key, standings: &Standings, account: &Account, page_size: usize) {
        let rows = self.rows(standings, account);
        let last = rows.len().saturating_sub(1) / page_size;
        match key {
            Key::ArrowRight | Key::ArrowDown | Key::PageDown | Key::Char('n' | 'l' | 'j' | ' ') => {
                self.page = (self.page + 1).min(last);
            }
            Key::ArrowLeft | Key::ArrowUp | Key::PageUp | Key::Char('p' | 'h' | 'k') => {
                self.page = self.page.min(last).saturating_sub(1);
            }
            Key::Home | Key::Char('g') => self.page = 0,
            Key::End | Key::Char('G') => self.page = last,
            Key::Char('m') => {
                if let Some(index) = rows.iter().position(|row| is_mine(row, account)) {
                    self.page = index / page_size;
                }
            }
            Key::Char('f') => {
                self.only_favorites = !self.only_favorites;
                self.page = 0;
            }
            _ => {}
        }
    }

    /// Returns the lines of the screen, whose size is the height and the width.
    fn draw(
        &self,
        title: &str,
        standings: &Standings,
        account: &Account,
        (height, width): (usize, usize),
    ) -> Vec<String> {
        let rows = self.rows(standings, account);
        let pages: Vec<_> = rows.chunks(page_size(height)).collect();
        // The number of rows can shrink.
        let page = self.page.min(pages.len().saturating_sub(1));
        let cut = |line: &str| line.chars().take(width).collect::<String>();
        let paint = |row: &Row| {
            let text = cut(&line(standings, row));
            if is_mine(row, account) {
                style::green(&text)
            } else if is_fav(row, account) && !self.only_favorites {
                style::bold(&text)
            } else {
                text
            }
        };

        let mut lines = vec![
            cut(&format!(
                "page {}/{} of {} users, {title}",
                page + 1,
                pages.len().max(1),
                rows.len()
            )),
            cut(&header(standings)),
        ];
        let mine = standings.rows.iter().find(|row| is_mine(row, account));
        lines.push(mine.map_or_else(|| cut("you are not in the standings yet"), paint));
        lines.extend(
            pages
                .get(page)
                .into_iter()
                .flat_map(|rows| rows.iter().map(|row| paint(row))),
        );
        lines.push(cut("←/→ page  m: me  f: favorites  q: quit"));
        lines
    }
}

fn is_mine(row: &Row, account: &Account) -> bool {
    row.user == account.user
}

fn is_fav(row: &Row, account: &Account) -> bool {
    account.favorites.contains(&row.user)
}

fn header(standings: &Standings) -> String {
    let mut line = format!("{:>5} {:16} {:>8} {:>10}", "rank", "user", "points", "time");
    let cells = standings
        .tasks
        .iter()
        .map(|task| format!(" {:>9}", task.label));
    line.extend(cells);
    line
}

fn line(standings: &Standings, row: &Row) -> String {
    let mut line = format!(
        "{:>5} {:16} {:>8} {:>10}",
        row.rank,
        row.user,
        points(row.total),
        result(row.total)
    );
    let cells = standings.tasks.iter().map(|task| {
        let cell = row.tasks.get(&task.id).copied().map(result);
        format!(" {:>9}", cell.unwrap_or_default())
    });
    line.extend(cells);
    line
}

fn points(score: Score) -> String {
    let (whole, rest) = (score.points / 100, score.points % 100);
    if rest == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{:02}", rest.abs())
    }
}

/// Formats the time and the wrong submissions, such as `12:34+1`, `-2` before solving the task, or
/// with `?` while a submission is judged.
fn result(score: Score) -> String {
    let mut text = if score.points == 0 {
        let wrong = score.failure.max(score.penalty);
        if wrong > 0 {
            format!("-{wrong}")
        } else {
            String::new()
        }
    } else {
        let seconds = score.elapsed / 1_000_000_000;
        let time = format!("{}:{:02}", seconds / 60, seconds % 60);
        if score.penalty > 0 {
            format!("{time}+{}", score.penalty)
        } else {
            time
        }
    };
    if score.is_pending {
        text.push('?');
    }
    text
}

#[cfg(test)]
mod tests;
