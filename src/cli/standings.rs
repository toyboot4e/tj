use std::{
    io::{self, IsTerminal as _},
    panic::resume_unwind,
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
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
        atcoder::{self, Account, Predictor, Row, Score, Standings},
    },
    style,
};

/// How often to look at the clock and the size of the window.
const TICK: Duration = Duration::from_millis(100);
/// How long to highlight that the standings are new.
const HIGHLIGHT: Duration = Duration::from_secs(3);

/// The lines around the rows: the title, the header, the user's own row and the keys.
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
    /// The standings are being downloaded.
    Start,
    Update(Result<Standings, atcoder::Error>),
    /// The standings won't be updated anymore.
    Stop,
}

/// The part of the standings to show.
struct View {
    only_favorites: bool,
    /// The index of the first row on the screen.
    top: usize,
}

/// Where the standings come from.
struct Source<'a> {
    client: &'a Client,
    contest: &'a str,
    predictor: Option<Predictor>,
    /// Why there is no predictor, if it should be there.
    problem: Option<String>,
}

/// How the standings are kept up to date.
struct Status {
    phase: Phase,
    updated: Instant,
    /// Why the last update failed.
    error: Option<String>,
}

enum Phase {
    /// Since when it waits for the next update.
    Waiting(Instant),
    Updating,
    Stopped,
}

impl ShowStandings {
    pub(super) fn run(self, client: &Client) -> Result<(), Error> {
        let contest = atcoder_contest(self.contest)?.ok_or(Error::NoContest)?;
        let mut account = atcoder::account(client).map_err(judge::Error::from)?;
        account.favorites.extend(self.users);
        // The predictions come from another server, so they can overlap.
        let (standings, predictor) = thread::scope(|scope| {
            let predictor = scope.spawn(|| atcoder::predictor(client, &contest));
            (atcoder::standings(client, &contest), predictor.join())
        });
        let mut standings = standings.map_err(judge::Error::from)?;
        let predictor = predictor.unwrap_or_else(|panic| resume_unwind(panic));
        let (predictor, problem) = match predictor {
            Ok(predictor) => (predictor, None),
            Err(e) => (None, Some(format!("no performances: {}", Chain(&e)))),
        };
        if let Some(predictor) = &predictor {
            predictor.predict(&mut standings);
        }
        let view = View {
            only_favorites: self.favorites,
            top: 0,
        };
        if self.once || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
            if let Some(problem) = problem {
                eprintln!("{problem}");
            }
            println!("{}", header(&standings, false));
            for row in view.rows(&standings, &account) {
                println!("{}", line(&standings, row, false));
            }
            return Ok(());
        }
        let source = Source {
            client,
            contest: &contest,
            predictor,
            problem,
        };
        follow(&source, &account, standings, view).map_err(Error::Terminal)
    }
}

/// Shows the standings and keeps them up to date until the user quits.
fn follow(
    source: &Source<'_>,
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
                if sender.send(Event::Start).is_err() {
                    return;
                }
                let update = source.standings();
                is_final = update.as_ref().is_ok_and(|standings| standings.is_final);
                if sender.send(Event::Update(update)).is_err() {
                    return;
                }
            }
            let _ = sender.send(Event::Stop);
        });

        let mut status = Status::new(Instant::now());
        let mut screen = Screen::default();
        let mut result = Ok(());
        loop {
            let (height, width) = term.size();
            let size = (height.into(), width.into());
            // The keys have to be read until the last one even if drawing fails.
            if result.is_ok() {
                let mut title = status.title(source.contest, Instant::now());
                if let Some(problem) = &source.problem {
                    title.text = format!("{}, {problem}", title.text);
                }
                let lines = view.draw(&title, &standings, account, size);
                result = screen.show(&term, size, lines);
            }
            match events.recv_timeout(TICK) {
                Ok(Event::Key(key)) if is_quit(&key) => break,
                Ok(Event::Key(key)) => {
                    view.press(&key, &standings, account, page_size(size.0));
                }
                Ok(Event::Start) => status.phase = Phase::Updating,
                Ok(Event::Update(Ok(update))) => {
                    standings = update;
                    status = Status::new(Instant::now());
                }
                Ok(Event::Update(Err(e))) => {
                    status.phase = Phase::Waiting(Instant::now());
                    status.error = Some(Chain(&e).to_string());
                }
                Ok(Event::Stop) => status.phase = Phase::Stopped,
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        drop(quit);
        println!();
        result
    })
}

const CTRL_B: char = '\x02';
const CTRL_D: char = '\x04';
const CTRL_F: char = '\x06';
const CTRL_U: char = '\x15';

const fn is_quit(key: &Key) -> bool {
    matches!(key, Key::Char('q') | Key::Escape | Key::CtrlC)
}

fn page_size(height: usize) -> usize {
    height.saturating_sub(EXTRA_LINES).max(1)
}

impl Source<'_> {
    fn standings(&self) -> Result<Standings, atcoder::Error> {
        let mut standings = atcoder::standings(self.client, self.contest)?;
        if let Some(predictor) = &self.predictor {
            predictor.predict(&mut standings);
        }
        Ok(standings)
    }
}

impl Status {
    const fn new(now: Instant) -> Self {
        Self {
            phase: Phase::Waiting(now),
            updated: now,
            error: None,
        }
    }

    /// Describes the last and the next update.
    fn title(&self, contest: &str, now: Instant) -> Title {
        let age = now - self.updated;
        let next = match self.phase {
            Phase::Waiting(since) => {
                let rest = ATCODER_STANDINGS_INTERVAL.saturating_sub(now - since);
                format!("next in {}s", rest.as_secs_f64().ceil())
            }
            Phase::Updating => "updating...".to_owned(),
            Phase::Stopped => "no more updates".to_owned(),
        };
        let error = self.error.as_ref();
        let error = error.map_or_else(String::new, |error| format!(", failed: {error}"));
        let text = format!("{contest}: updated {}s ago, {next}{error}", age.as_secs());
        let paint = if matches!(self.phase, Phase::Updating) {
            style::bold
        } else if self.error.is_some() {
            style::red
        } else if age < HIGHLIGHT {
            style::green
        } else {
            str::to_owned
        };
        Title { text, paint }
    }
}

struct Title {
    text: String,
    paint: fn(&str) -> String,
}

/// What the terminal shows.
#[derive(Default)]
struct Screen {
    size: (usize, usize),
    lines: Vec<String>,
}

impl Screen {
    /// Writes only the lines that changed, as clearing everything flickers.
    fn show(&mut self, term: &Term, size: (usize, usize), lines: Vec<String>) -> io::Result<()> {
        // The terminal moves lines around when its size changes.
        if self.size != size {
            term.clear_screen()?;
            self.lines.clear();
            self.size = size;
        }
        let changes: Vec<_> = lines
            .iter()
            .enumerate()
            .filter(|&(i, line)| self.lines.get(i) != Some(line))
            .map(|(i, line)| format!("\x1b[{};1H\x1b[2K{line}", i + 1))
            .collect();
        if !changes.is_empty() {
            term.write_str(&format!("{}\x1b[{};1H", changes.concat(), lines.len()))?;
        }
        self.lines = lines;
        Ok(())
    }
}

impl View {
    fn rows<'a>(&self, standings: &'a Standings, account: &Account) -> Vec<&'a Row> {
        let rows = standings.rows.iter();
        rows.filter(|row| !self.only_favorites || is_mine(row, account) || is_fav(row, account))
            .collect()
    }

    fn press(&mut self, key: &Key, standings: &Standings, account: &Account, page: usize) {
        let rows = self.rows(standings, account);
        let last = rows.len().saturating_sub(page);
        let half = (page / 2).max(1);
        // The window can grow and the number of rows can shrink.
        let top = self.top.min(last);
        self.top = match key {
            Key::ArrowDown
            | Key::ArrowRight
            | Key::PageDown
            | Key::Char('j' | 'l' | ' ' | CTRL_F) => top + page,
            Key::ArrowUp | Key::ArrowLeft | Key::PageUp | Key::Char('k' | 'h' | CTRL_B) => {
                top.saturating_sub(page)
            }
            Key::Char(CTRL_D) => top + half,
            Key::Char(CTRL_U) => top.saturating_sub(half),
            Key::Home | Key::Char('g') => 0,
            Key::End | Key::Char('G') => last,
            Key::Char('m') => rows
                .iter()
                .position(|row| is_mine(row, account))
                .map_or(top, |index| index.saturating_sub(half)),
            Key::Char('f') => {
                self.only_favorites = !self.only_favorites;
                self.top = 0;
                return;
            }
            _ => top,
        }
        .min(last);
    }

    /// Returns the lines of the screen, whose size is the height and the width.
    fn draw(
        &self,
        title: &Title,
        standings: &Standings,
        account: &Account,
        (height, width): (usize, usize),
    ) -> Vec<String> {
        let rows = self.rows(standings, account);
        let page = page_size(height);
        let top = self.top.min(rows.len().saturating_sub(page));
        let end = (top + page).min(rows.len());
        // The scroll bar follows the table, after a space.
        let max_width = width.saturating_sub(2);
        let is_compact = header(standings, false).chars().count() > max_width;
        let table_width = max_width.min(header(standings, is_compact).chars().count());
        let paint = |row: &Row| {
            let text = fit(&line(standings, row, is_compact), table_width);
            if is_mine(row, account) {
                style::green(&text)
            } else if is_fav(row, account) && !self.only_favorites {
                style::bold(&text)
            } else {
                text
            }
        };

        let mine = standings.rows.iter().find(|row| is_mine(row, account));
        let mut lines = vec![
            (title.paint)(&fit(&title.text, width)),
            fit(&header(standings, is_compact), width),
            mine.map_or_else(|| fit("you are not in the standings yet", width), paint),
        ];
        let bar = scroll_bar(top, page, rows.len());
        lines.extend((0..page).map(|i| {
            let row = rows.get(top + i);
            let text = row.map_or_else(|| fit("", table_width), |row| paint(row));
            format!("{text} {}", bar[i])
        }));
        let first = (top + 1).min(end);
        lines.push(fit(
            &format!(
                "{first}-{end} of {}  j/k: page  ^D/^U: half  g/G: ends  m: me  f: favorites  \
                 q: quit",
                rows.len()
            ),
            width,
        ));
        lines.truncate(height);
        lines
    }
}

/// Cuts or pads text to the width.
fn fit(text: &str, width: usize) -> String {
    let text: String = text.chars().take(width).collect();
    format!("{text:width$}")
}

/// Returns a character for each line of the page. It is blank if every row fits.
fn scroll_bar(top: usize, page: usize, rows: usize) -> Vec<char> {
    if rows <= page {
        return vec![' '; page];
    }
    let length = (page * page / rows).max(1);
    let start = top * (page - length) / (rows - page);
    (0..page)
        .map(|i| {
            if (start..start + length).contains(&i) {
                '█'
            } else {
                '│'
            }
        })
        .collect()
}

fn is_mine(row: &Row, account: &Account) -> bool {
    row.user == account.user
}

fn is_fav(row: &Row, account: &Account) -> bool {
    account.favorites.contains(&row.user)
}

/// Returns how wide the column of the total time is.
const fn time_width(is_compact: bool) -> usize {
    if is_compact { 9 } else { 10 }
}

/// Returns how wide the column of a task is.
const fn cell_width(is_compact: bool) -> usize {
    if is_compact { 3 } else { 9 }
}

fn has_performances(standings: &Standings) -> bool {
    standings.rows.iter().any(|row| row.performance.is_some())
}

fn header(standings: &Standings, is_compact: bool) -> String {
    let width = time_width(is_compact);
    let mut line = format!(
        "{:>5} {:16} {:>8} {:>width$}",
        "rank", "user", "points", "time"
    );
    if has_performances(standings) {
        line.push_str(" perf");
    }
    let width = cell_width(is_compact);
    let tasks = standings.tasks.iter();
    line.extend(tasks.map(|task| format!(" {:>width$}", task.label)));
    line
}

/// Formats a row, without the times of the tasks if it is compact.
fn line(standings: &Standings, row: &Row, is_compact: bool) -> String {
    let width = time_width(is_compact);
    let mut line = format!(
        "{:>5} {:16} {:>8} {:>width$}",
        row.rank,
        row.user,
        points(row.total),
        result(row.total, false)
    );
    line.extend(has_performances(standings).then(|| {
        let performance = row.performance.map(|performance| performance.to_string());
        format!(" {:>4}", performance.unwrap_or_default())
    }));
    let width = cell_width(is_compact);
    let cells = standings.tasks.iter().map(|task| {
        let score = row.tasks.get(&task.id);
        let cell = score.map(|&score| result(score, is_compact));
        format!(" {:>width$}", cell.unwrap_or_default())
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

/// Formats the time and the wrong submissions, such as `12:34+1`, or `-2` before solving the task.
/// `?` means that a submission is judged. If it is compact, `o` or `+1` replaces the time.
fn result(score: Score, is_compact: bool) -> String {
    let mut text = if score.points == 0 {
        match score.failure.max(score.penalty) {
            0 => String::new(),
            wrong => format!("-{wrong}"),
        }
    } else {
        let seconds = score.elapsed / 1_000_000_000;
        let time = format!("{}:{:02}", seconds / 60, seconds % 60);
        match (score.penalty, is_compact) {
            (0, false) => time,
            (0, true) => "o".to_owned(),
            (wrong, false) => format!("{time}+{wrong}"),
            (wrong, true) => format!("+{wrong}"),
        }
    };
    if score.is_pending {
        text.push('?');
    }
    text
}

#[cfg(test)]
mod tests;
