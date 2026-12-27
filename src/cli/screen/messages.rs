//! Keeps what is printed to stderr off the screen. On Windows, this does nothing.

use std::io;

#[cfg(unix)]
mod stderr {
    use std::{
        fs::File,
        io::{self, IsTerminal as _},
        os::{
            fd::{AsFd as _, OwnedFd},
            unix::fs::FileExt as _,
        },
    };

    use rustix::stdio::dup2_stderr;

    pub(super) struct Redirect {
        terminal: OwnedFd,
        file: File,
        /// How much of the file is read.
        end: u64,
    }

    impl Redirect {
        /// Returns `None` if stderr is not on the screen anyway.
        pub(super) fn new() -> io::Result<Option<Self>> {
            let stderr = io::stderr();
            if !stderr.is_terminal() {
                return Ok(None);
            }
            // `console` looks at stderr only once, and has to see the terminal.
            console::colors_enabled_stderr();
            let terminal = stderr.as_fd().try_clone_to_owned()?;
            let file = tempfile::tempfile()?;
            dup2_stderr(&file)?;
            Ok(Some(Self {
                terminal,
                file,
                end: 0,
            }))
        }

        /// Appends what is new. This leaves the position alone, as those who write share it.
        pub(super) fn read(&mut self, text: &mut Vec<u8>) -> io::Result<()> {
            let mut buffer = [0; 4096];
            loop {
                let count = self.file.read_at(&mut buffer, self.end)?;
                if count == 0 {
                    return Ok(());
                }
                text.extend_from_slice(&buffer[..count]);
                self.end += count as u64;
            }
        }
    }

    impl Drop for Redirect {
        fn drop(&mut self) {
            // There is nothing left to do if this fails.
            let _ = dup2_stderr(&self.terminal);
        }
    }
}

#[cfg(not(unix))]
mod stderr {
    use std::io;

    pub(super) struct Redirect;

    #[expect(clippy::unnecessary_wraps, reason = "these can fail on other systems")]
    impl Redirect {
        pub(super) const fn new() -> io::Result<Option<Self>> {
            Ok(None)
        }

        #[expect(clippy::unused_self, reason = "other systems need it")]
        pub(super) fn read(&self, text: &mut Vec<u8>) -> io::Result<()> {
            text.extend_from_slice(&[]);
            Ok(())
        }
    }
}

/// Collects what we and the programs that we start print to stderr, until this is dropped.
pub(in crate::cli) struct Messages {
    stderr: Option<stderr::Redirect>,
    text: Vec<u8>,
}

impl Messages {
    pub(in crate::cli) fn new() -> io::Result<Self> {
        Ok(Self {
            stderr: stderr::Redirect::new()?,
            text: vec![],
        })
    }

    /// Returns the last message so far, or an empty text.
    pub(in crate::cli) fn last(&mut self) -> io::Result<String> {
        self.read()?;
        let text = String::from_utf8_lossy(&self.text);
        let lines = text.lines().map(console::strip_ansi_codes);
        let mut lines = lines.map(|line| line.replace(char::is_control, " "));
        let last = lines.rfind(|line| !line.trim().is_empty());
        Ok(last.unwrap_or_default())
    }

    /// Stops collecting, and returns every message.
    pub(in crate::cli) fn finish(mut self) -> io::Result<String> {
        self.read()?;
        Ok(String::from_utf8_lossy(&self.text).into_owned())
    }

    fn read(&mut self) -> io::Result<()> {
        match &mut self.stderr {
            Some(stderr) => stderr.read(&mut self.text),
            None => Ok(()),
        }
    }
}
