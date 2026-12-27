//! Switches the terminal to a screen without a cursor, which leaves the usual one as it was. Also lets
//! it report the mouse and hides what the user types, except on Windows.

use std::io;

use console::{Key, Term};

#[cfg(unix)]
mod modes {
    use std::{
        io::{self, Write as _},
        sync::{Mutex, PoisonError},
    };

    use rustix::termios::{LocalModes, OptionalActions, Termios, tcgetattr, tcsetattr};

    /// Reports presses, releases and drags on the other screen, with coordinates of any size.
    ///
    /// The last one asks for every key as a sequence with its text, as Shift+Space is the same as Space
    /// otherwise. Terminals without the keyboard protocol of Kitty ignore it.
    const ENABLE: &str = "\x1b[?1049h\x1b[?25l\x1b[?1002h\x1b[?1006h\x1b[>25u";
    const DISABLE: &str = "\x1b[<u\x1b[?1006l\x1b[?1002l\x1b[?25h\x1b[?1049l";

    /// The modes to restore, and whether a view fills the terminal. This is global, as an interrupt has to
    /// restore them too.
    static SAVED: Mutex<Option<(Termios, bool)>> = Mutex::new(None);

    pub(super) fn enable(is_view: bool) -> io::Result<()> {
        let saved = tcgetattr(io::stdin())?;
        // Without this, input that arrives between two reads would show on the screen.
        let mut modes = saved.clone();
        modes
            .local_modes
            .remove(LocalModes::ECHO | LocalModes::ICANON);
        *SAVED.lock().unwrap_or_else(PoisonError::into_inner) = Some((saved, is_view));
        tcsetattr(io::stdin(), OptionalActions::Drain, &modes)?;
        if is_view { write(ENABLE) } else { Ok(()) }
    }

    pub(super) fn disable() {
        let saved = SAVED.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some((saved, is_view)) = saved {
            // There is nothing left to do if the terminal is gone.
            if is_view {
                let _ = write(DISABLE);
            }
            // The shell must not get the input that nobody has read.
            let _ = tcsetattr(io::stdin(), OptionalActions::Flush, &saved);
        }
    }

    fn write(text: &str) -> io::Result<()> {
        let mut stdout = io::stdout().lock();
        stdout.write_all(text.as_bytes())?;
        stdout.flush()
    }
}

#[cfg(not(unix))]
mod modes {
    use std::{
        io,
        sync::atomic::{AtomicBool, Ordering},
    };

    use console::Term;

    /// Whether to go back to the usual screen. This is global, as an interrupt has to do it too.
    static IS_VIEW: AtomicBool = AtomicBool::new(false);

    pub(super) fn enable(is_view: bool) -> io::Result<()> {
        if is_view {
            IS_VIEW.store(true, Ordering::Relaxed);
            let term = Term::stdout();
            term.write_str("\x1b[?1049h")?;
            term.hide_cursor()?;
        }
        Ok(())
    }

    pub(super) fn disable() {
        if IS_VIEW.swap(false, Ordering::Relaxed) {
            // There is nothing left to do if the terminal is gone.
            let term = Term::stdout();
            let _ = term.show_cursor();
            let _ = term.write_str("\x1b[?1049l");
        }
    }
}

/// Hides what the user types until this is dropped.
pub(in crate::cli) struct Capture(());

impl Capture {
    /// Also switches to another screen, where the terminal reports the mouse.
    pub(in crate::cli) fn new() -> io::Result<Self> {
        Self::with(true)
    }

    pub(super) fn keys() -> io::Result<Self> {
        Self::with(false)
    }

    fn with(is_view: bool) -> io::Result<Self> {
        // This also cleans up if only a part of it works.
        let capture = Self(());
        modes::enable(is_view)?;
        Ok(capture)
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        release();
    }
}

/// Restores the terminal if there is a [`Capture`], before exiting without dropping it.
pub(in crate::cli) fn release() {
    modes::disable();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::cli) enum Action {
    /// The left button is pressed.
    Press,
    /// The mouse moves with the left button.
    Drag,
    Release,
    WheelUp,
    WheelDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::cli) struct Mouse {
    pub(in crate::cli) action: Action,
    /// The position counts from zero.
    pub(in crate::cli) row: usize,
    pub(in crate::cli) column: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(in crate::cli) enum Input {
    Key(Key),
    Mouse(Mouse),
}

/// Reads until there is a key or something that the mouse does.
#[cfg(unix)]
pub(super) fn read(_: &Term) -> io::Result<Input> {
    read_with(super::keys::read)
}

/// Reads until there is a key.
#[cfg(not(unix))]
pub(super) fn read(term: &Term) -> io::Result<Input> {
    read_with(|| term.read_key())
}

/// Reports such as `\x1b[<0;35;10M` are unknown sequences. If a part of one arrives late, it comes as
/// single keys.
pub(super) fn read_with(mut read_key: impl FnMut() -> io::Result<Key>) -> io::Result<Input> {
    loop {
        let start = match read_key()? {
            Key::UnknownEscSeq(start) if start.starts_with(&['[', '<']) => start,
            key => return Ok(Input::Key(key)),
        };
        let mut report: String = start[2..].iter().collect();
        while !report.ends_with(['M', 'm']) {
            match read_key()? {
                Key::Char(c) => report.push(c),
                key => return Ok(Input::Key(key)),
            }
        }
        if let Some(mouse) = parse(&report) {
            return Ok(Input::Mouse(mouse));
        }
    }
}

/// Parses the button, the column and the row, or returns `None` for buttons that do nothing here.
fn parse(report: &str) -> Option<Mouse> {
    const MODIFIERS: usize = 4 | 8 | 16;
    let is_release = report.ends_with('m');
    let mut numbers = report[..report.len() - 1].split(';').map(str::parse);
    let mut number = || numbers.next()?.ok();
    let (button, column, row): (usize, usize, usize) = (number()?, number()?, number()?);
    let action = match (button & !MODIFIERS, is_release) {
        (0, false) => Action::Press,
        (0, true) => Action::Release,
        (32, false) => Action::Drag,
        (64, false) => Action::WheelUp,
        (65, false) => Action::WheelDown,
        _ => return None,
    };
    Some(Mouse {
        action,
        row: row.checked_sub(1)?,
        column: column.checked_sub(1)?,
    })
}
