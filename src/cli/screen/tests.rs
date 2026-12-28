use super::*;

#[test]
fn scroll_bars() {
    let bar = |top, page, rows| {
        let mut bar = ScrollBar::default();
        bar.update((0, 0), top, page, rows);
        bar.draw().into_iter().collect::<String>()
    };
    assert_eq!(bar(0, 4, 4), "││││");
    assert_eq!(bar(0, 4, 8), "┃┃││");
    assert_eq!(bar(2, 4, 8), "│┃┃│");
    assert_eq!(bar(4, 4, 8), "││┃┃");
    assert_eq!(bar(0, 4, 9999), "┃│││");
    assert_eq!(bar(9995, 4, 9999), "│││┃");
}

#[test]
fn stars_fit_in_a_line() {
    assert_eq!(stars("key", 0, 40), "key: ");
    assert_eq!(stars("key", 34, 40), format!("key: {}", "*".repeat(34)));
    let long = stars("key", 35, 40);
    assert_eq!(long, format!("key: {}... (35 characters)", "*".repeat(15)));
    assert_eq!(long.len(), 39);
}

#[test]
fn fits_wide_characters() {
    assert_eq!(fit("ab", 3), "ab ");
    assert_eq!(fit("abcd", 3), "abc");
    assert_eq!(fit("あい", 4), "あい");
    assert_eq!(fit("あい", 3), "あ ");
}

#[test]
fn titles_keep_the_width_of_borders() {
    let title = |width: usize, text: &str| {
        let titled = titled(&"─".repeat(width), text);
        console::strip_ansi_codes(&titled).into_owned()
    };
    assert_eq!(title(10, "ab"), "── ab ────");
    assert_eq!(title(10, "あいう"), "── あ… ───");
    assert_eq!(title(10, ""), "──────────");
    for width in 0..12 {
        assert_eq!(measure_text_width(&title(width, "abcdef")), width);
    }
}

/// A text with a scroll bar in column 9 from row 2.
struct Text {
    bar: ScrollBar,
    top: usize,
    page: usize,
    rows: usize,
}

impl Text {
    fn new(top: usize, page: usize, rows: usize) -> Self {
        let mut text = Self {
            bar: ScrollBar::default(),
            top,
            page,
            rows,
        };
        text.draw();
        text
    }

    /// Draws the bar for the current top.
    fn draw(&mut self) -> Vec<char> {
        self.bar.update((2, 9), self.top, self.page, self.rows);
        self.bar.draw()
    }

    /// Applies an action in a column and a row, and returns the top.
    fn act(&mut self, action: Action, column: usize, row: usize) -> usize {
        let mouse = Mouse {
            action,
            row,
            column,
        };
        self.top = self.bar.handle(mouse).unwrap_or(self.top);
        self.draw();
        self.top
    }
}

/// Returns a text whose bar has a thumb of 2 in 10 lines.
fn text(top: usize) -> Text {
    Text::new(top, 10, 50)
}

#[test]
fn clicks_jump() {
    let mut text = text(0);
    // The thumb is centered on the click.
    assert_eq!(text.act(Action::Press, 9, 7), 20);
    assert_eq!(text.draw()[4..6], ['┃', '┃']);
    // The thumb is there already.
    assert_eq!(text.act(Action::Press, 9, 6), 20);
    assert_eq!(text.act(Action::Press, 10, 11), 40);
    assert_eq!(text.act(Action::Press, 8, 2), 0);
    for (column, row) in [(7, 7), (11, 7), (9, 1), (9, 12)] {
        assert_eq!(text.act(Action::Press, column, row), 0);
        assert_eq!(text.act(Action::Drag, column, 7), 0);
    }
}

#[test]
fn drags() {
    let mut text = text(1);
    assert_eq!(text.act(Action::Drag, 9, 7), 1);
    // Holding the second line of the thumb doesn't move it.
    assert_eq!(text.act(Action::Press, 9, 3), 1);
    assert_eq!(text.act(Action::Drag, 9, 3), 1);
    assert_eq!(text.act(Action::Drag, 9, 4), 5);
    // The mouse can leave the bar.
    assert_eq!(text.act(Action::Drag, 50, 99), 40);
    assert_eq!(text.act(Action::Drag, 0, 0), 0);
    text.act(Action::Release, 0, 0);
    assert_eq!(text.act(Action::Drag, 9, 7), 0);
}

#[test]
fn wheel_scrolls() {
    let mut text = text(38);
    assert_eq!(text.act(Action::WheelDown, 0, 0), 40);
    assert_eq!(text.act(Action::WheelUp, 0, 0), 37);
    let mut text = self::text(2);
    assert_eq!(text.act(Action::WheelUp, 0, 0), 0);
    assert_eq!(text.act(Action::WheelDown, 0, 0), 3);
}

#[test]
fn mouse_moves_thumb_where_it_points() {
    for page in 1..12 {
        for rows in 0..60 {
            let mut text = Text::new(0, page, rows);
            for row in 0..page {
                let top = text.act(Action::Press, 9, row + 2);
                assert!(top <= rows.saturating_sub(page));
                let is_bar = rows >= 2 * page && page > 1;
                assert!(!is_bar || text.draw()[row] == '┃', "{page} {rows} {row}");
            }
        }
    }
}

#[test]
fn reads_mouse() {
    // `console` splits the reports like this.
    let read = |text: &str| {
        let mut chars = text.chars();
        let mut keys = vec![Key::UnknownEscSeq(chars.by_ref().take(3).collect())];
        keys.extend(chars.map(Key::Char));
        let mut keys = keys.into_iter();
        mouse::read_with(|| {
            keys.next()
                .ok_or_else(|| io::ErrorKind::UnexpectedEof.into())
        })
        .ok()
    };
    let at = |action, column, row| {
        Some(Input::Mouse(Mouse {
            action,
            row,
            column,
        }))
    };
    assert_eq!(read("[<0;35;10M"), at(Action::Press, 34, 9));
    assert_eq!(read("[<0;35;10m"), at(Action::Release, 34, 9));
    assert_eq!(read("[<32;300;1M"), at(Action::Drag, 299, 0));
    assert_eq!(read("[<64;1;1M"), at(Action::WheelUp, 0, 0));
    // Shift, Alt and Control change nothing.
    assert_eq!(read("[<68;1;1M"), at(Action::WheelUp, 0, 0));
    assert_eq!(read("[<72;1;1M"), at(Action::WheelUp, 0, 0));
    assert_eq!(read("[<81;1;1M"), at(Action::WheelDown, 0, 0));
    // The right button and broken reports are skipped, along with the letters in them.
    assert_eq!(read("[<2;1;1Mq"), Some(Input::Key(Key::Char('q'))));
    assert_eq!(read("[<0;0;0Mq"), Some(Input::Key(Key::Char('q'))));
    assert_eq!(read("[<0;qMj"), Some(Input::Key(Key::Char('j'))));
    let unknown = Key::UnknownEscSeq(vec!['[', '9', '9']);
    assert_eq!(read("[99"), Some(Input::Key(unknown)));
}
