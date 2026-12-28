use std::{
    io::{self, IsTerminal as _},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::{Duration, Instant},
};

use clap::Args;
use console::{Key, Term, strip_ansi_codes, truncate_str};

use super::{
    Error,
    screen::{
        CTRL_B, CTRL_D, CTRL_E, CTRL_F, CTRL_Q, CTRL_U, CTRL_Y, Capture, Input, Mouse, Screen,
        ScrollBar, TICK, fit, fit_keys, is_quit, paint_bar, read_inputs, titled,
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

/// How long to highlight that the standings are new.
const HIGHLIGHT: Duration = Duration::from_secs(3);

/// The lines around the rows: the borders with the title and the keys, the header, the user's own
/// row and a line.
const EXTRA_LINES: usize = 5;

const KEYS: [(&str, &str); 6] = [
    ("j/k", "page"),
    ("m", "me"),
    ("f", "favorites"),
    ("q", "quit"),
    ("g/G", "ends"),
    ("^D/^U", "half"),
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
        let view = View::new(self.favorites);
        if self.once || !io::stdout().is_terminal() || !io::stdin().is_terminal() {
            if let Some(problem) = problem {
                eprintln!("{problem}");
            }
            let width = Term::stdout().size_checked().map(|(_, width)| width.into());
            let table = Table::new(&standings, &account, width.unwrap_or(usize::MAX));
            for line in table.draw(&contest, &view.rows(&standings, &account)) {
                if console::colors_enabled() {
                    println!("{line}");
                } else {
                    println!("{}", strip_ansi_codes(&line));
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
    let capture = Capture::new()?;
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
                Ok(Event::Input(Input::Mouse(mouse))) => view.handle(mouse),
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
        // A request may still take a while to end.
        drop(capture);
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
    fn new(only_favorites: bool) -> Self {
        Self {
            only_favorites,
            top: 0,
            bar: ScrollBar::default(),
        }
    }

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
            Key::Char(CTRL_E) => top + 1,
            Key::Char(CTRL_Y | CTRL_Q) => top.saturating_sub(1),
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

    fn handle(&mut self, mouse: Mouse) {
        self.top = self.bar.handle(mouse).unwrap_or(self.top);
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
        let table = Table::new(standings, account, width);
        let mine = standings.rows.iter().find(|row| is_mine(row, account));
        let mine = mine.map_or_else(
            || " you are not in the standings yet".to_owned(),
            |row| table.row(row),
        );
        let mut lines = vec![
            titled(&table.line(TOP), &(title.paint)(&title.text)),
            table.framed(&style::dim(&table.header), '│'),
            table.framed(&mine, '│'),
            style::dim(&table.line(MIDDLE)),
        ];
        // The scroll bar is a part of the right border.
        let position = (lines.len(), table.width + 2);
        self.bar.update(position, top, page, rows.len());
        let bar = self.bar.draw();
        let blank: String = table
            .header
            .chars()
            .map(|c| if c == '│' { c } else { ' ' })
            .collect();
        lines.extend((0..page).map(|i| {
            let row = rows.get(top + i);
            let text = row.map_or_else(|| style::dim(&blank), |row| table.row(row));
            table.framed(&text, bar[i])
        }));
        let first = (top + 1).min(end);
        let position = format!("{first}-{end} of {}", rows.len());
        let keys = fit_keys(&KEYS, (table.width + 3).saturating_sub(position.len() + 8));
        lines.push(titled(&table.line(BOTTOM), &format!("{position}  {keys}")));
        lines.truncate(height);
        lines
            .iter()
            .map(|line| truncate_str(line, width, "").into_owned())
            .collect()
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

/// The characters at the start, between the columns and at the end of a line.
type Joints = [&'static str; 3];
const TOP: Joints = ["╭", "┬", "╮"];
const MIDDLE: Joints = ["├", "┼", "┤"];
const BOTTOM: Joints = ["╰", "┴", "╯"];

/// The parts of the framed table, which the live view and the plain output share.
struct Table<'a> {
    standings: &'a Standings,
    account: &'a Account,
    layout: Layout,
    header: String,
    /// The columns between the borders, without the space before the right one.
    width: usize,
}

impl<'a> Table<'a> {
    /// Leaves out the times of the tasks if they don't fit in the window.
    fn new(standings: &'a Standings, account: &'a Account, window: usize) -> Self {
        // The borders take three columns, with a space before the right one.
        let max_width = window.saturating_sub(3);
        let mut layout = Layout::new(standings, false);
        if layout.header(standings).chars().count() > max_width {
            layout.is_compact = true;
        }
        let header = layout.header(standings);
        Self {
            standings,
            account,
            layout,
            width: max_width.min(header.chars().count()),
            header,
        }
    }

    /// Draws the table with every row.
    fn draw(&self, title: &str, rows: &[&Row]) -> Vec<String> {
        let mut lines = vec![
            titled(&self.line(TOP), title),
            self.framed(&style::dim(&self.header), '│'),
            style::dim(&self.line(MIDDLE)),
        ];
        lines.extend(rows.iter().map(|row| self.framed(&self.row(row), '│')));
        lines.push(style::dim(&self.line(BOTTOM)));
        lines
    }

    fn framed(&self, text: &str, end: char) -> String {
        let text = fit(text, self.width);
        format!("{}{text} {}", style::dim("│"), paint_bar(end))
    }

    fn row(&self, row: &Row) -> String {
        let mut cells = self.layout.cells(self.standings, row);
        let mark = if is_mine(row, self.account) {
            Some(("❯", "36"))
        } else {
            is_fav(row, self.account).then_some(("★", "33"))
        };
        if let Some((symbol, color)) = mark {
            mark_rank(&mut cells, symbol, color);
        }
        paint(&cells, if mark.is_some() { "1" } else { "" })
    }

    /// Draws a line between the rows, which joins those between the columns.
    fn line(&self, [start, middle, end]: Joints) -> String {
        let columns = self.header.chars().take(self.width);
        let line = columns.map(|c| if c == '│' { middle } else { "─" });
        format!("{start}{}─{end}", line.collect::<String>())
    }
}

/// Which columns the table has. Lines separate the users, the totals and the tasks.
struct Layout {
    /// Leaves out the times of the tasks.
    is_compact: bool,
    user_width: usize,
    points_width: usize,
    has_performances: bool,
}

impl Layout {
    fn new(standings: &Standings, is_compact: bool) -> Self {
        let names = standings.rows.iter().map(|row| row.user.chars().count());
        let widths = standings.rows.iter().map(|row| points(row.total).len());
        Self {
            is_compact,
            user_width: names.max().unwrap_or_default().max("user".len()),
            points_width: widths.max().unwrap_or_default().max("points".len()),
            has_performances: standings.rows.iter().any(|row| row.performance.is_some()),
        }
    }

    const fn time_width(&self) -> usize {
        if self.is_compact { 9 } else { 10 }
    }

    const fn cell_width(&self) -> usize {
        if self.is_compact { 3 } else { 9 }
    }

    fn header(&self, standings: &Standings) -> String {
        let (user, points, time) = (self.user_width, self.points_width, self.time_width());
        let mut line = format!(
            "{:>5} {:user$} │ {:>points$} {:>time$}",
            "rank", "user", "points", "time"
        );
        if self.has_performances {
            line.push_str(" perf");
        }
        line.push_str(" │");
        let width = self.cell_width();
        let tasks = standings.tasks.iter();
        line.extend(tasks.map(|task| format!(" {:>width$}", task.label)));
        line
    }

    fn cells(&self, standings: &Standings, row: &Row) -> Cells {
        let plain = |text| (text, String::new());
        let separator = || (" │".to_owned(), "2".to_owned());
        let width = self.points_width;
        let mut cells = vec![
            plain(format!("{:>5} ", row.rank)),
            (
                row.user.clone(),
                rating_color(standings.rating_then(row)).to_owned(),
            ),
            plain(" ".repeat(self.user_width.saturating_sub(row.user.chars().count()))),
            separator(),
            plain(format!(" {:>width$} ", points(row.total))),
        ];
        let width = self.time_width();
        cells.extend(paint_result(&format!(
            "{:>width$}",
            result(row.total, false)
        )));
        if self.has_performances {
            let text = row.performance.map(|performance| performance.to_string());
            let color = row.performance.map_or("", rating_color);
            cells.push((
                format!(" {:>4}", text.unwrap_or_default()),
                color.to_owned(),
            ));
        }
        cells.push(separator());
        let width = self.cell_width();
        for task in &standings.tasks {
            let score = row.tasks.get(&task.id);
            let cell = score.map(|&score| result(score, self.is_compact));
            cells.extend(paint_result(&format!(
                " {:>width$}",
                cell.unwrap_or_default()
            )));
        }
        cells
    }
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
