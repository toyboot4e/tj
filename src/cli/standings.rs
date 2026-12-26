use std::{
    io::{self, IsTerminal as _},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use clap::Args;
use console::{Key, Term};

use super::{
    Error,
    screen::{
        CTRL_B, CTRL_D, CTRL_F, CTRL_U, Capture, Input, Screen, ScrollBar, TICK, fit, is_quit,
        paint_bar, read_inputs,
    },
    watch::atcoder_contest,
};
use crate::{
    error::Chain,
    etiquette::{ATCODER_STANDINGS_INTERVAL, ATCODER_STANDINGS_TIMEOUT},
    http::Client,
    judge::{
        self,
        atcoder::{self, Account, Predictor, Row, Score, Standings},
    },
    parallel, style,
};

/// The columns of a user name, which can have up to 16 characters on AtCoder.
const USER_WIDTH: usize = 16;

/// How long to highlight that the standings are new.
const HIGHLIGHT: Duration = Duration::from_secs(3);

/// The lines around the rows: the title, the header, the user's own row, a rule and the keys.
const EXTRA_LINES: usize = 5;

const KEYS: [(&str, &str); 6] = [
    ("j/k", "page"),
    ("^D/^U", "half"),
    ("g/G", "ends"),
    ("m", "me"),
    ("f", "favorites"),
    ("q", "quit"),
];

/// Texts with their codes for the terminal, which make up a row.
type Cells = Vec<(String, String)>;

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
    Input(Input),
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
    bar: ScrollBar,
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
        let (standings, predictor) = parallel::join(
            || atcoder::standings(client, &contest),
            || atcoder::predictor(client, &contest),
        );
        let mut standings = standings.map_err(judge::Error::from)?;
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
            bar: ScrollBar::default(),
        };
        if self.once || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
            if let Some(problem) = problem {
                eprintln!("{problem}");
            }
            println!("{}", header(&standings, false));
            for row in view.rows(&standings, &account) {
                let cells = cells(&standings, row, false);
                if console::colors_enabled() {
                    println!("{}", paint(&cells, ""));
                } else {
                    println!("{}", text(&cells));
                }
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
    let _capture = Capture::new()?;
    let (sender, events) = mpsc::channel();
    let (quit, quitting) = mpsc::channel::<()>();
    thread::scope(|scope| {
        let keys = sender.clone();
        scope.spawn(move || {
            read_inputs(|input| keys.send(Event::Input(input)).is_ok());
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
                    title.text = format!("{} · {problem}", title.text);
                }
                let lines = view.draw(&title, &standings, account, size);
                result = screen.show(&term, size, lines);
            }
            match events.recv_timeout(TICK) {
                Ok(Event::Input(Input::Key(key))) if is_quit(&key) => break,
                Ok(Event::Input(Input::Key(key))) => {
                    view.press(&key, &standings, account, page_size(size.0));
                }
                Ok(Event::Input(Input::Mouse(mouse))) => {
                    view.top = view.bar.handle(mouse).unwrap_or(view.top);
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
        let error = error.map_or_else(String::new, |error| format!(" · failed: {error}"));
        let text = format!(
            "● {contest} · updated {}s ago · {next}{error}",
            age.as_secs()
        );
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
        &mut self,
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
            let mut cells = cells(standings, row, is_compact);
            let is_mine = is_mine(row, account);
            let mark = if is_mine {
                Some(("❯", "36"))
            } else {
                is_fav(row, account).then_some(("★", "33"))
            };
            if let Some((symbol, color)) = mark {
                mark_rank(&mut cells, symbol, color);
            }
            fit(
                &paint(&cells, if mark.is_some() { "1" } else { "" }),
                table_width,
            )
        };

        let mine = standings.rows.iter().find(|row| is_mine(row, account));
        let mut lines = vec![
            (title.paint)(&fit(&title.text, width)),
            style::dim(&fit(&header(standings, is_compact), width)),
            mine.map_or_else(|| fit("you are not in the standings yet", width), paint),
        ];
        lines.push(style::dim(&"─".repeat(table_width)));
        let position = (lines.len(), table_width + 1);
        self.bar.update(position, top, page, rows.len());
        let bar = self.bar.draw();
        lines.extend((0..page).map(|i| {
            let row = rows.get(top + i);
            let text = row.map_or_else(|| fit("", table_width), |row| paint(row));
            format!("{text} {}", paint_bar(bar[i]))
        }));
        let first = (top + 1).min(end);
        lines.push(fit(
            &format!("{first}-{end} of {}  {}", rows.len(), style::keys(&KEYS)),
            width,
        ));
        lines.truncate(height);
        lines
    }
}

fn is_mine(row: &Row, account: &Account) -> bool {
    row.user == account.user
}

fn is_fav(row: &Row, account: &Account) -> bool {
    account.favorites.contains(&row.user)
}

/// Applies the codes of the cells after the one of the row.
fn paint(cells: &Cells, code: &str) -> String {
    let cells = cells.iter().map(|(text, own)| match (code, own.as_str()) {
        ("", _) => style::paint(own, text),
        (_, "") => style::paint(code, text),
        _ => style::paint(&format!("{code};{own}"), text),
    });
    cells.collect()
}

fn text(cells: &Cells) -> String {
    cells.iter().map(|(text, _)| text.as_str()).collect()
}

/// Puts a symbol before the rank, unless there is no space.
fn mark_rank(cells: &mut Cells, symbol: &str, color: &str) {
    if let Some(rest) = cells[0].0.strip_prefix(' ').map(str::to_owned) {
        cells[0].0 = rest;
        cells.insert(0, (symbol.to_owned(), color.to_owned()));
    }
}

/// Returns the code of the color that AtCoder gives to a rating, or an empty one for its black.
///
/// The shades are lighter than on AtCoder, whose blue and brown are hard to read on black.
const fn rating_color(rating: i32) -> &'static str {
    match rating {
        2800.. => "38;5;196",
        2400.. => "38;5;208",
        2000.. => "38;5;178",
        1600.. => "38;5;33",
        1200.. => "38;5;37",
        800.. => "38;5;34",
        400.. => "38;5;130",
        1.. => "38;5;244",
        -1 => "38;5;133",
        _ => "",
    }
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
        "{:>5} {:USER_WIDTH$} {:>8} {:>width$}",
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
fn cells(standings: &Standings, row: &Row, is_compact: bool) -> Cells {
    let plain = |text| (text, String::new());
    let mut cells = vec![
        plain(format!("{:>5} ", row.rank)),
        (
            row.user.clone(),
            rating_color(standings.rating_then(row)).to_owned(),
        ),
        plain(" ".repeat(USER_WIDTH.saturating_sub(row.user.chars().count()))),
        plain(format!(" {:>8} ", points(row.total))),
    ];
    let width = time_width(is_compact);
    cells.extend(paint_result(&format!(
        "{:>width$}",
        result(row.total, false)
    )));
    if has_performances(standings) {
        let text = row.performance.map(|performance| performance.to_string());
        let color = row.performance.map_or("", rating_color);
        cells.push((
            format!(" {:>4}", text.unwrap_or_default()),
            color.to_owned(),
        ));
    }
    let width = cell_width(is_compact);
    for task in &standings.tasks {
        let score = row.tasks.get(&task.id);
        let cell = score.map(|&score| result(score, is_compact));
        cells.extend(paint_result(&format!(
            " {:>width$}",
            cell.unwrap_or_default()
        )));
    }
    cells
}

/// Colors what [`result`] returns by whether it is solved and the wrong submissions.
fn paint_result(text: &str) -> Cells {
    const SOLVED: &str = "32";
    const PENALTY: &str = "33";
    const WRONG: &str = "31";
    if let Some((time, penalty)) = text.split_once('+') {
        return vec![
            (time.to_owned(), String::new()),
            (format!("+{penalty}"), PENALTY.to_owned()),
        ];
    }
    let color = if text.contains('✓') {
        SOLVED
    } else if text.contains('-') {
        WRONG
    } else {
        ""
    };
    vec![(text.to_owned(), color.to_owned())]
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
/// `?` means that a submission is judged. If it is compact, `✓` or `+1` replaces the time.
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
            (0, true) => "✓".to_owned(),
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
