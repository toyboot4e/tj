//! Draws recordings as SVG windows, for README.

#![expect(
    clippy::redundant_pub_crate,
    reason = "`unreachable_pub` refuses a plain `pub` here"
)]

use std::{fmt::Write as _, mem};

use console::{AnsiCodeIterator, measure_text_width};
use tj::demo::{command, highlight, is_comment, replacing};

const COLUMN: usize = 9;
const LINE: usize = 20;
/// Longer lines wrap, as in a terminal.
const COLUMNS: usize = 60;
const MARGIN: usize = 20;
/// The first baseline, below the title bar.
const TOP: usize = 60;

/// Milliseconds before the first key, for each key, for each line of the output, and before the next
/// command.
const START: usize = 600;
const KEY: usize = 45;
const ROW: usize = 70;
const PAUSE: usize = 900;
/// Milliseconds for which a line stays before another replaces it.
const CHANGE: usize = 900;
/// Milliseconds after which every picture starts over, and the least for which it stays finished.
const CYCLE: usize = 14_000;
const HOLD: usize = 7_000;

/// A command of a recording to draw, with its output.
pub(super) struct Picture {
    /// The line of the recording from which to look for the command.
    pub(super) start: &'static str,
    /// The number of commands to draw, including those that follow.
    pub(super) commands: usize,
    pub(super) title: &'static str,
    /// The height of the window in lines. Longer output scrolls.
    pub(super) rows: usize,
    /// The milliseconds after which it first starts over. Until then, it is finished.
    pub(super) offset: usize,
}

#[expect(clippy::struct_excessive_bools, reason = "terminals have these flags")]
#[derive(Clone, Default)]
struct Style {
    color: Option<String>,
    background: Option<String>,
    is_bold: bool,
    is_underlined: bool,
    is_dim: bool,
    is_reversed: bool,
}

/// Text with the same style in one row of the window.
struct Span {
    column: usize,
    text: String,
    style: Style,
}

impl Style {
    /// Applies an escape sequence such as `\x1b[1;38;5;34m`.
    fn apply(&mut self, code: &str) {
        let Some(codes) = code
            .strip_prefix("\x1b[")
            .and_then(|code| code.strip_suffix('m'))
        else {
            return;
        };
        let mut codes = codes.split(';').map(|code| code.parse().unwrap_or(0));
        while let Some(code) = codes.next() {
            match code {
                0 => *self = Self::default(),
                1 => self.is_bold = true,
                2 => self.is_dim = true,
                4 => self.is_underlined = true,
                7 => self.is_reversed = true,
                31 => self.color = Some("#ff6b6b".to_owned()),
                32 => self.color = Some("#8ae234".to_owned()),
                33 => self.color = Some("#e5c07b".to_owned()),
                36 => self.color = Some("#6cb6ff".to_owned()),
                38 => self.color = codes.nth(1).map(palette),
                48 => self.background = codes.nth(1).map(palette),
                _ => unreachable!("no color for {code}"),
            }
        }
    }
}

/// Converts a color of the 256-color palette, except for the first 16, which terminals choose.
fn palette(color: usize) -> String {
    let level = |level: usize| if level == 0 { 0 } else { 55 + 40 * level };
    let (red, green, blue) = match color {
        16..=231 => {
            let color = color - 16;
            (level(color / 36), level(color / 6 % 6), level(color % 6))
        }
        232..=255 => {
            let gray = 8 + 10 * (color - 232);
            (gray, gray, gray)
        }
        _ => unreachable!("no color for {color}"),
    };
    format!("#{red:02x}{green:02x}{blue:02x}")
}

struct Row {
    number: usize,
    /// The name of its animation.
    name: String,
    /// When it appears.
    start: usize,
    /// When another row replaces it.
    end: Option<usize>,
    body: String,
}

impl Row {
    fn draw(&self, body: &mut String, keyframes: &mut String) {
        let name = &self.name;
        if self.start == 0 {
            body.push_str("<g>\n");
        } else {
            let start = percent(self.start);
            write!(
                keyframes,
                "@keyframes {name} {{ 0% {{ opacity: 0 }} {start} {{ opacity: 1 }} "
            )
            .unwrap();
            // Without animations, only the last one shows.
            let hidden = self.end.map_or("", |end| {
                write!(keyframes, "{} {{ opacity: 0 }} ", percent(end)).unwrap();
                "opacity:0;"
            });
            keyframes.push_str("}\n");
            writeln!(
                body,
                r#"<g class="loop" style="{hidden}animation-name:{name}">"#
            )
            .unwrap();
        }
        body.push_str(&self.body);
        body.push_str("</g>\n");
    }
}

/// Draws commands of a recording with their output, in a window of a fixed size.
///
/// The commands are typed, and then their output appears line by line. Without animations, the end is
/// there from the start.
pub(super) fn picture(recording: &str, options: &Picture) -> String {
    let lines = recording
        .lines()
        .skip_while(|line| *line != options.start)
        .filter(|line| !is_comment(line));
    let mut body = String::new();
    let mut keyframes = String::new();
    let mut commands = 0;
    let mut row = 0;
    let mut time = 0;
    // When each line that does not fit scrolls the window
    let mut scrolls = Vec::new();
    let mut drawn: Vec<Row> = Vec::new();
    // Empty lines at the end of the output only separate the commands.
    let mut empty = 0;
    for line in lines {
        let is_command = command(line).is_some();
        if is_command {
            if commands == options.commands {
                break;
            }
            commands += 1;
            empty = 0;
            time += if commands == 1 { 0 } else { PAUSE };
        } else if line.is_empty() {
            empty += 1;
            continue;
        }
        row += empty;
        let line = replacing(line).map_or(line, |(count, text)| {
            time += CHANGE;
            for old in drawn
                .iter_mut()
                .rev()
                .filter(|old| old.end.is_none())
                .take(count)
            {
                old.end = Some(time);
            }
            row -= count;
            text
        });
        let shown = highlight(line);
        let spans = wrap(shown.trim_end_matches('\n'));
        for spans in spans {
            time += if is_command { 0 } else { ROW * (empty + 1) };
            empty = 0;
            row += 1;
            while scrolls.len() + options.rows < row {
                scrolls.push(time);
            }
            let y = TOP + (row - 1) * LINE;
            let start = time;
            let mut body = String::new();
            for span in &spans {
                draw(&mut body, span, y);
            }
            if is_command {
                // The prompt is there before the first key.
                let keys = measure_text_width(line) - 2;
                assert!(keys + 2 < COLUMNS, "the command wraps: {line}");
                time += START;
                type_keys(&mut body, &mut keyframes, commands, keys, time, y);
                time += keys * KEY;
            }
            let before = drawn.iter().filter(|old| old.number == row).count();
            drawn.push(Row {
                number: row,
                name: format!("row{row}") + &"-next".repeat(before),
                start,
                end: None,
                body,
            });
        }
    }
    assert_eq!(
        commands, options.commands,
        "missing after {}",
        options.start
    );

    for row in &drawn {
        row.draw(&mut body, &mut keyframes);
    }
    assert!(time + HOLD <= CYCLE, "{} takes {time} ms", options.start);

    if !scrolls.is_empty() {
        keyframes.push_str("@keyframes scroll {\n0% { transform: none }\n");
        for (index, time) in scrolls.iter().enumerate() {
            let start = percent(*time);
            let shift = (index + 1) * LINE;
            writeln!(keyframes, "{start} {{ transform: translateY(-{shift}px) }}").unwrap();
        }
        let shift = scrolls.len() * LINE;
        writeln!(
            keyframes,
            "}}\n.scroll {{ transform: translateY(-{shift}px); animation-name: scroll }}"
        )
        .unwrap();
    }
    window(options, &keyframes, &body)
}

/// Returns when in the cycle a time is.
fn percent(time: usize) -> String {
    let percent = time * 100_000 / CYCLE;
    format!("{}.{:03}%", percent / 1000, percent % 1000)
}

/// Covers a command on the baseline `y`, and uncovers it key by key.
fn type_keys(
    body: &mut String,
    keyframes: &mut String,
    command: usize,
    keys: usize,
    time: usize,
    y: usize,
) {
    let x = MARGIN + 2 * COLUMN;
    let y = y - 15;
    let shift = keys * COLUMN;
    let width = shift + COLUMN;
    let start = percent(time);
    let end = time + keys * KEY;
    let (end, gone) = (percent(end), percent(end + 1));
    writeln!(
        keyframes,
        "@keyframes keys{command} {{
0% {{ opacity: 1; transform: none }}
{start} {{ opacity: 1; transform: none; animation-timing-function: steps({keys}) }}
{end} {{ opacity: 1; transform: translateX({shift}px) }}
{gone} {{ opacity: 0; transform: none }}
}}"
    )
    .unwrap();
    writeln!(
        body,
        r##"<g class="loop keys" style="animation-name:keys{command}">
<rect x="{x}" y="{y}" width="{width}" height="{LINE}" fill="#16181d"/>
<rect x="{x}" y="{y}" width="{COLUMN}" height="{LINE}" fill="#d8dbe2"/>
</g>"##
    )
    .unwrap();
}

fn window(options: &Picture, keyframes: &str, body: &str) -> String {
    let width = COLUMNS * COLUMN + 2 * MARGIN;
    let height = TOP + options.rows * LINE;
    let title = options.title;
    let top = TOP - 15;
    // A negative delay starts in the middle of the cycle.
    let elapsed = (CYCLE - options.offset) % CYCLE;
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}" width="{width}" height="{height}" role="img">
<title>{title}</title>
<style>
.loop {{ animation: {CYCLE}ms step-end -{elapsed}ms infinite }}
.keys {{ opacity: 0 }}
{keyframes}@media (prefers-reduced-motion) {{ .loop {{ animation: none !important }} }}
</style>
<clipPath id="window"><rect x="2" y="{top}" width="{}" height="{}"/></clipPath>
<rect x="1" y="1" width="{}" height="{}" rx="10" fill="#16181d" stroke="#333842" stroke-width="2"/>
<circle cx="22" cy="21" r="6" fill="#ff5f57"/>
<circle cx="42" cy="21" r="6" fill="#febc2e"/>
<circle cx="62" cy="21" r="6" fill="#28c840"/>
<g clip-path="url(#window)" font-family="Menlo, Consolas, 'DejaVu Sans Mono', monospace" font-size="15" fill="#d8dbe2">
<g class="loop scroll">
{body}</g>
</g>
</svg>
"##,
        width - 4,
        options.rows * LINE,
        width - 2,
        height - 2,
    )
}

/// Splits a line with escape sequences into the rows that it takes.
fn wrap(line: &str) -> Vec<Vec<Span>> {
    let mut style = Style::default();
    let mut rows = vec![Vec::new()];
    let mut column = 0;
    for (text, is_code) in AnsiCodeIterator::new(line) {
        if is_code {
            style.apply(text);
            continue;
        }
        let mut span = Span {
            column,
            text: String::new(),
            style: style.clone(),
        };
        for c in text.chars() {
            let width = measure_text_width(c.encode_utf8(&mut [0; 4]));
            if column + width > COLUMNS {
                let next = Span {
                    column: 0,
                    text: String::new(),
                    style: style.clone(),
                };
                rows.last_mut().unwrap().push(mem::replace(&mut span, next));
                rows.push(Vec::new());
                column = 0;
            }
            span.text.push(c);
            column += width;
        }
        rows.last_mut().unwrap().push(span);
    }
    rows
}

fn draw(body: &mut String, span: &Span, y: usize) {
    let mut style = span.style.clone();
    if style.is_reversed {
        style.background = style.color.replace("#16181d".to_owned());
    }
    if let Some(background) = &style.background {
        let x = MARGIN + span.column * COLUMN;
        let width = measure_text_width(&span.text) * COLUMN;
        let top = y - 15;
        writeln!(
            body,
            r#"<rect x="{x}" y="{top}" width="{width}" height="{LINE}" fill="{background}"/>"#
        )
        .unwrap();
    }
    let mut attributes = String::new();
    if let Some(color) = &style.color {
        write!(attributes, r#" fill="{color}""#).unwrap();
    }
    if style.is_bold {
        attributes.push_str(r#" font-weight="bold""#);
    }
    if style.is_dim {
        attributes.push_str(r#" opacity="0.6""#);
    }
    if style.is_underlined {
        attributes.push_str(r#" text-decoration="underline""#);
    }
    let mut column = span.column;
    // Fonts differ in width, so each word is placed and stretched to its columns.
    for word in span.text.split_inclusive(' ') {
        let shown = word.trim_end();
        if !shown.is_empty() {
            let x = MARGIN + column * COLUMN;
            let width = measure_text_width(shown) * COLUMN;
            let shown = shown.replace('&', "&amp;").replace('<', "&lt;");
            writeln!(
                body,
                r#"<text x="{x}" y="{y}" textLength="{width}"{attributes}>{shown}</text>"#
            )
            .unwrap();
        }
        column += measure_text_width(word);
    }
}
