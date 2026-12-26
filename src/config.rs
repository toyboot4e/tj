use std::{collections::BTreeMap, fs, io, path::Path};

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::paths;

#[derive(Debug, Default, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub languages: BTreeMap<String, LanguageConfig>,
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct LanguageConfig {
    pub environments: Option<Vec<CppEnvironmentConfig>>,
    pub compile: Option<String>,
    pub execute: Option<String>,
    pub list_attributes: Option<String>,
    /// A command that prints the paths a file depends on, one per line.
    pub list_dependencies: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CppEnvironmentConfig {
    #[serde(rename = "CXX")]
    pub cxx: String,
    #[serde(rename = "CXXFLAGS")]
    pub cxxflags: Option<Vec<String>>,
}

impl Config {
    /// Loads the config file. Without an explicit path, a missing default file means an empty config.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or is malformed.
    pub fn load(explicit: Option<&Path>) -> Result<Self> {
        let path = explicit.unwrap_or_else(|| Path::new(paths::VERIFY_CONFIG));
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if explicit.is_none() && e.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(e) => return Err(e).with_context(|| format!("failed to read {}", path.display())),
        };
        toml::from_str(&text).with_context(|| format!("failed to parse {}", path.display()))
    }
}
