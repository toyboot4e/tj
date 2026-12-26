//! Every fixed path that `tj` reads or writes.
//!
//! README lists the public constants with their docstrings, so keep each of them on one line.

use std::{env, path::PathBuf};

use thiserror::Error;

/// Settings for contests and submission
pub const SETTINGS: &str = "$XDG_CONFIG_HOME/tj/config.toml";
/// Templates, each in a directory with its name
pub const TEMPLATES: &str = "$XDG_CONFIG_HOME/tj/templates";
/// Saved credentials
pub const SESSION: &str = "$XDG_DATA_HOME/tj/session.json";
/// Clone of the Library Checker problems, to generate test cases
pub const LIBRARY_CHECKER: &str = "$XDG_CACHE_HOME/tj/library-checker-problems";
/// Compiled checkers of Library Checker, which many problems share
pub const CHECKERS: &str = "$XDG_CACHE_HOME/tj/library-checker-checkers";
/// Latest submissions of users to AtCoder, for `tj history`
pub const ATCODER_SUBMISSIONS: &str = "$XDG_CACHE_HOME/tj/atcoder-submissions";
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

const CONFIG_DIR: &str = "$XDG_CONFIG_HOME/tj";

/// Base directories and their defaults in the home directory.
const XDG_DEFAULTS: [(&str, &str); 3] = [
    ("$XDG_CONFIG_HOME/", ".config"),
    ("$XDG_DATA_HOME/", ".local/share"),
    ("$XDG_CACHE_HOME/", ".cache"),
];

/// The home directory is not known, so the base directories have no default.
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

/// Expands the XDG variable at the start of one of the constants.
///
/// Variables that are unset or have relative paths get their default values.
///
/// # Errors
///
/// Fails if the default is needed but the home directory is unknown.
pub fn resolve(path: &str) -> Result<PathBuf, UnknownHome> {
    for (prefix, default) in XDG_DEFAULTS {
        if let Some(rest) = path.strip_prefix(prefix) {
            let variable = prefix.trim_matches(['$', '/']);
            let base = env::var_os(variable)
                .map(PathBuf::from)
                .filter(|dir| dir.is_absolute());
            let base = match base {
                Some(base) => base,
                None => env::home_dir().ok_or(UnknownHome)?.join(default),
            };
            return Ok(base.join(rest));
        }
    }
    Ok(path.into())
}
