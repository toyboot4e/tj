//! Lets the terminal report the mouse. On Windows, this does nothing.

use std::io;

use console::{Key, Term};

#[cfg(unix)]
mod modes {
    use std::{
        io::{self, Write as _},
        sync::{Mutex, PoisonError},
    };

    use rustix::termios::{LocalModes, OptionalActions, Termios, tcgetattr, tcsetattr};

    /// Reports of presses, releases and drags, with coordinates of any size.
    const ENABLE: &str = "\x1b[?1002h\x1b[?1006h";
    const DISABLE: &str = "\x1b[?1006l\x1b[?1002l";

    /// The modes to restore. This is global, as an interrupt has to restore them too.
    static SAVED: Mutex<Option<Termios>> = Mutex::new(None);

    pub(super) fn enable() -> io::Result<()> {
        let saved = tcgetattr(io::stdin())?;
        // Without this, reports that arrive between two reads would show on the screen.
        let mut modes = saved.clone();
        modes
            .local_modes
            .remove(LocalModes::ECHO | LocalModes::ICANON);
        *SAVED.lock().unwrap_or_else(PoisonError::into_inner) = Some(saved);
        tcsetattr(io::stdin(), OptionalActions::Drain, &modes)?;
        write(ENABLE)
    }

    pub(super) fn disable() {
        let saved = SAVED.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(saved) = saved {
            // There is nothing left to do if the terminal is gone.
            let _ = write(DISABLE);
            // The shell must not get the reports that nobody has read.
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
    use std::io;

    #[expect(clippy::unnecessary_wraps, reason = "it can fail on other systems")]
    pub(super) const fn enable() -> io::Result<()> {
        Ok(())
    }

    #[expect(
        clippy::missing_const_for_fn,
        reason = "it cannot be const on other systems"
    )]
    pub(super) fn disable() {}
}

/// Makes the terminal report the mouse until this is dropped.
pub(in crate::cli) struct Capture(());

impl Capture {
    pub(in crate::cli) fn new() -> io::Result<Self> {
        // This also cleans up if only a part of it works.
        let capture = Self(());
        modes::enable()?;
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
pub(super) fn read(term: &Term) -> io::Result<Input> {
    read_with(|| term.read_key())
}

/// `console` doesn't know reports such as `\x1b[<0;35;10M`: it returns the start as an unknown
/// sequence, and the rest as single keys.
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
