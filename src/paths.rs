//! Every fixed path that `tj` reads or writes.
//!
//! README lists the public constants with their docstrings, so keep each of them on one line.

use std::{env, path::PathBuf};

use thiserror::Error;

/// Settings for contests and submission
pub const SETTINGS: &str = "~/.config/tj/config.toml";
/// Templates, each in a directory with its name
pub const TEMPLATES: &str = "~/.config/tj/templates";
/// Saved credentials
pub const SESSION: &str = "~/.local/share/tj/session.json";
/// Clone of the Library Checker problems, to generate test cases
pub const LIBRARY_CHECKER: &str = "~/.cache/tj/library-checker-problems";
/// Settings of `tj verify`
pub const VERIFY_CONFIG: &str = ".verify-helper/config.toml";
/// Created by `tj verify` to ignore its cache
pub const VERIFY_GITIGNORE: &str = ".verify-helper/.gitignore";
/// Test cases and temporary builds of `tj verify`
pub const VERIFY_CACHE: &str = ".verify-helper/cache";
/// Records of the files that passed
pub const VERIFY_RECORDS: &str = ".verify-helper/cache/verified";
/// Tasks of a contest, in the contest directory
pub const PROJECT_FILE: &str = "contest.acc.json";
/// Definition of a template, in the directory of the template
pub const TEMPLATE_FILE: &str = "template.json";
/// Test cases by default
pub const TEST_DIR: &str = "test";
/// Test cases in the task directories of a contest by default
pub const CONTEST_TEST_DIR: &str = "tests";

const CONFIG_DIR: &str = "~/.config/tj";

const XDG_BASES: [(&str, &str); 3] = [
    ("~/.config/", "XDG_CONFIG_HOME"),
    ("~/.local/share/", "XDG_DATA_HOME"),
    ("~/.cache/", "XDG_CACHE_HOME"),
];

/// The home directory is not known, so `~` has no meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[error("the home directory is unknown")]
pub struct UnknownHome;

/// Returns the directory of the settings and the templates.
///
/// # Errors
///
/// Fails if the home directory is unknown.
pub fn config_dir() -> Result<PathBuf, UnknownHome> {
    resolve(CONFIG_DIR)
}

/// Expands `~` in one of the constants, or replaces its base directory with the XDG variable for it.
///
/// Variables with relative paths are ignored.
///
/// # Errors
///
/// Fails if the home directory is unknown.
pub fn resolve(path: &str) -> Result<PathBuf, UnknownHome> {
    for (base, variable) in XDG_BASES {
        if let Some(rest) = path.strip_prefix(base)
            && let Some(dir) = env::var_os(variable).map(PathBuf::from)
            && dir.is_absolute()
        {
            return Ok(dir.join(rest));
        }
    }
    match path.strip_prefix("~/") {
        Some(rest) => Ok(env::home_dir().ok_or(UnknownHome)?.join(rest)),
        None => Ok(path.into()),
    }
}
