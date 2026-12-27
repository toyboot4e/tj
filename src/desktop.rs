//! The clipboard and the browser of the user, through the commands that each platform has.
//!
//! Commands keep the clipboard on Linux after `tj` exits, while a library would need a process for it.

use std::{
    env,
    io::{self, Write as _},
    process::{Command, ExitStatus, Stdio},
};

use thiserror::Error;

use crate::process::which;

#[derive(Debug, Error)]
pub enum Error {
    #[error("failed to run {program}")]
    Start { program: String, source: io::Error },
    #[error("{program} failed: {status}")]
    Failed { program: String, status: ExitStatus },
}

/// A command that works if it is installed and the session has the variable that it needs, if any.
struct Candidate {
    argv: &'static [&'static str],
    variable: Option<&'static str>,
}

const WAYLAND: Option<&str> = Some("WAYLAND_DISPLAY");
const X11: Option<&str> = Some("DISPLAY");

/// Commands that copy stdin. The first one that works is used, so Wayland comes before X11, which most
/// of its sessions have too.
const CLIPBOARDS: &[Candidate] = &[
    Candidate {
        argv: &["pbcopy"],
        variable: None,
    },
    Candidate {
        argv: &["wl-copy"],
        variable: WAYLAND,
    },
    Candidate {
        argv: &["xclip", "-selection", "clipboard"],
        variable: X11,
    },
    Candidate {
        argv: &["xsel", "--clipboard", "--input"],
        variable: X11,
    },
    // `clip.exe` garbles UTF-8.
    Candidate {
        argv: &[
            "powershell.exe",
            "-NoProfile",
            "-Command",
            "Set-Clipboard ([IO.StreamReader]::new([Console]::OpenStandardInput()).ReadToEnd())",
        ],
        variable: None,
    },
];

/// Commands that open a URL in the browser.
const OPENERS: &[Candidate] = &[
    Candidate {
        argv: &["open"],
        variable: None,
    },
    Candidate {
        argv: &["xdg-open"],
        variable: None,
    },
    Candidate {
        argv: &["rundll32.exe", "url.dll,FileProtocolHandler"],
        variable: None,
    },
];

/// The command that copies to the clipboard.
pub struct Clipboard(&'static [&'static str]);

impl Clipboard {
    /// Returns `None` if no command works here.
    #[must_use]
    pub fn find() -> Option<Self> {
        find(CLIPBOARDS).map(Self)
    }

    /// Returns the name of the command.
    #[must_use]
    pub const fn name(&self) -> &str {
        self.0[0]
    }

    /// Replaces the content of the clipboard.
    ///
    /// # Errors
    ///
    /// Fails if the command cannot be started or fails.
    pub fn copy(&self, content: &[u8]) -> Result<(), Error> {
        let run = || {
            // On Linux, a process stays to keep the content, and must not keep the output of `tj` open.
            let mut child = Command::new(self.name())
                .args(&self.0[1..])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            if let Some(mut stdin) = child.stdin.take()
                && let Err(e) = stdin.write_all(content)
                && e.kind() != io::ErrorKind::BrokenPipe
            {
                return Err(e);
            }
            child.wait()
        };
        check(self.name(), run())
    }
}

/// The command that opens the browser.
pub struct Browser(Vec<String>);

impl Browser {
    /// Takes the command from `$BROWSER` if it is set, where an empty one means none. Returns `None` if
    /// there is none.
    #[must_use]
    pub fn find() -> Option<Self> {
        env::var("BROWSER").map_or_else(
            |_| {
                let argv = find(OPENERS)?;
                Some(Self(argv.iter().map(|&word| word.to_owned()).collect()))
            },
            |browser| (!browser.is_empty()).then(|| Self(vec![browser])),
        )
    }

    /// Returns the name of the default browser, or that of the command if the system doesn't tell.
    #[must_use]
    pub fn name(&self) -> String {
        default_browser(&self.0[0]).unwrap_or_else(|| self.0[0].clone())
    }

    /// Opens a URL.
    ///
    /// # Errors
    ///
    /// Fails if the command cannot be started or fails.
    pub fn open(&self, url: &str) -> Result<(), Error> {
        let mut command = Command::new(&self.0[0]);
        check(&self.0[0], command.args(&self.0[1..]).arg(url).status())
    }
}

/// Returns the name of the browser that a command opens, if the system tells.
fn default_browser(opener: &str) -> Option<String> {
    const SCRIPT: &str = "ObjC.import('AppKit'); $.NSWorkspace.sharedWorkspace\
        .URLForApplicationToOpenURL($.NSURL.URLWithString('https://atcoder.jp')).path.js";
    let argv: &[&str] = match opener {
        "open" => &["osascript", "-l", "JavaScript", "-e", SCRIPT],
        "xdg-open" => &["xdg-settings", "get", "default-web-browser"],
        _ => return None,
    };
    let output = Command::new(argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    // Such as `/Applications/Firefox.app` or `firefox.desktop`.
    let text = String::from_utf8(output.stdout).ok()?;
    let name = text.trim().rsplit('/').next()?;
    let name = name
        .strip_suffix(".app")
        .or_else(|| name.strip_suffix(".desktop"))?;
    (!name.is_empty()).then(|| name.to_owned())
}

fn find(candidates: &[Candidate]) -> Option<&'static [&'static str]> {
    choose(
        candidates,
        |name| which(name).is_some(),
        |variable| env::var_os(variable).is_some_and(|value| !value.is_empty()),
    )
}

fn choose(
    candidates: &[Candidate],
    is_installed: impl Fn(&str) -> bool,
    is_set: impl Fn(&str) -> bool,
) -> Option<&'static [&'static str]> {
    let candidate = candidates.iter().find(|candidate| {
        candidate.variable.is_none_or(&is_set) && is_installed(candidate.argv[0])
    })?;
    Some(candidate.argv)
}

fn check(program: &str, status: io::Result<ExitStatus>) -> Result<(), Error> {
    let program = program.to_owned();
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(Error::Failed { program, status }),
        Err(source) => Err(Error::Start { program, source }),
    }
}

#[cfg(test)]
mod tests;
