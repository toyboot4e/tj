use std::{env, path::PathBuf};

use anyhow::{Context, Result};

const APP: &str = "tj";

/// Holds the config file and templates.
pub fn config() -> Result<PathBuf> {
    base("XDG_CONFIG_HOME", ".config")
}

/// Holds the session file.
pub fn data() -> Result<PathBuf> {
    base("XDG_DATA_HOME", ".local/share")
}

pub fn cache() -> Result<PathBuf> {
    base("XDG_CACHE_HOME", ".cache")
}

fn base(variable: &str, fallback: &str) -> Result<PathBuf> {
    let base = match env::var_os(variable).map(PathBuf::from) {
        Some(dir) if dir.is_absolute() => dir,
        _ => env::home_dir()
            .context("the home directory is unknown")?
            .join(fallback),
    };
    Ok(base.join(APP))
}
