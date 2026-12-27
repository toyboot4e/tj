//! Reads keys like `console`, which can't tell Ctrl+E from End.

use std::io;

use console::Key;
use rustix::{
    io::{Errno, ioctl_fionread, read as read_bytes},
    process::{Signal, getpid, kill_process},
    termios::{OptionalActions, tcgetattr, tcsetattr},
};

const CTRL_A: char = '\x01';
const CTRL_C: char = '\x03';

/// Waits for a key. Ctrl+C interrupts this process.
pub(super) fn read() -> io::Result<Key> {
    let saved = tcgetattr(io::stdin())?;
    let mut raw = saved.clone();
    raw.make_raw();
    tcsetattr(io::stdin(), OptionalActions::Drain, &raw)?;
    let key = decode(|waits| {
        if !waits && ioctl_fionread(io::stdin())? == 0 {
            return Ok(None);
        }
        let mut byte = [0];
        loop {
            match read_bytes(io::stdin(), &mut byte) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(_) => return Ok(Some(byte[0])),
                Err(Errno::INTR) => {}
                Err(e) => return Err(e.into()),
            }
        }
    });
    tcsetattr(io::stdin(), OptionalActions::Drain, &saved)?;
    let key = key?;
    if key == Key::CtrlC {
        kill_process(getpid(), Signal::INT)?;
    }
    Ok(key)
}

/// Decodes a key from bytes. `next` either waits for a byte, or returns `None` if there is none yet.
///
/// No view has a use for characters outside of ASCII, so their bytes come one by one.
fn decode(mut next: impl FnMut(bool) -> io::Result<Option<u8>>) -> io::Result<Key> {
    let Some(first) = next(true)? else {
        return Err(io::ErrorKind::UnexpectedEof.into());
    };
    if first != b'\x1b' {
        return Ok(single(first.into()));
    }
    let mut sequence = String::new();
    while let Some(byte) = next(!sequence.is_empty())? {
        sequence.push(byte.into());
        let is_last = sequence.len() > 1 && matches!(byte, b'@'..=b'~');
        if is_last || !sequence.starts_with('[') {
            break;
        }
    }
    if sequence.is_empty() {
        return Ok(Key::Escape);
    }
    Ok(parse(&sequence).unwrap_or_else(|| Key::UnknownEscSeq(sequence.chars().collect())))
}

const fn single(c: char) -> Key {
    match c {
        '\x1b' => Key::Escape,
        '\n' | '\r' => Key::Enter,
        '\t' => Key::Tab,
        CTRL_A => Key::Home,
        CTRL_C => Key::CtrlC,
        _ => Key::Char(c),
    }
}

/// Parses a sequence without its escape character, such as `[A`, `[5~` or `[106;1;106u`.
fn parse(sequence: &str) -> Option<Key> {
    let sequence = sequence.strip_prefix('[')?;
    let last = sequence.chars().next_back()?;
    let mut parameters = sequence[..sequence.len() - last.len_utf8()].split(';');
    Some(match (last, parameters.next()?) {
        ('A', _) => Key::ArrowUp,
        ('B', _) => Key::ArrowDown,
        ('C', _) => Key::ArrowRight,
        ('D', _) => Key::ArrowLeft,
        ('H', _) | ('~', "1" | "7") => Key::Home,
        ('F', _) | ('~', "4" | "8") => Key::End,
        ('~', "5") => Key::PageUp,
        ('~', "6") => Key::PageDown,
        ('u', code) => return kitty(code, parameters.next(), parameters.next()),
        _ => return None,
    })
}

/// Returns a key of the [protocol of Kitty](https://sw.kovidgoyal.net/kitty/keyboard-protocol/).
fn kitty(code: &str, modifiers: Option<&str>, text: Option<&str>) -> Option<Key> {
    const SHIFT: u32 = 1;
    const CTRL: u32 = 4;
    // Caps Lock and Num Lock matter only for the text.
    const LOCKS: u32 = 64 | 128;
    let number = |text: &str| text.split(':').next()?.parse::<u32>().ok();
    let code = char::from_u32(number(code)?)?;
    let modifiers = match modifiers {
        None | Some("") => 0,
        Some(modifiers) => number(modifiers)?.checked_sub(1)? & !LOCKS,
    };
    match (modifiers, code) {
        (SHIFT, ' ') => Some(Key::PageUp),
        (0 | SHIFT, _) => match text {
            Some(text) => Some(Key::Char(char::from_u32(number(text)?)?)),
            // The others are keys such as Shift itself.
            None => code.is_ascii().then(|| single(code)),
        },
        (CTRL, 'a'..='z') => Some(single(char::from(u8::try_from(code).ok()? & 0x1f))),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
