use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use serde::Deserialize;
use thiserror::Error;

use crate::{files, paths};

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    File(#[from] files::Error),
    #[error("failed to parse {}", path.display())]
    Parse {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
}

#[derive(Debug, Default, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub languages: BTreeMap<String, LanguageConfig>,
}

#[derive(Debug, Default, Clone, Deserialize)]
pub struct LanguageConfig {
    pub environments: Option<Vec<EnvironmentConfig>>,
    pub compile: Option<String>,
    pub execute: Option<String>,
    pub list_attributes: Option<String>,
    /// A command that prints the paths a file depends on, one per line.
    pub list_dependencies: Option<String>,
}

/// How to compile C++ or Nim. Each language reads only its own fields.
#[derive(Debug, Default, Clone, Deserialize)]
pub struct EnvironmentConfig {
    #[serde(rename = "CXX")]
    pub cxx: Option<String>,
    #[serde(rename = "CXXFLAGS")]
    pub cxxflags: Option<Vec<String>>,
    /// The backend of Nim, such as `cpp`.
    pub compile_to: Option<String>,
    #[serde(rename = "NIMFLAGS")]
    pub nimflags: Option<Vec<String>>,
}

impl Config {
    /// Finds the settings for an extension. `oj-verify` has some of them under the language's name.
    #[must_use]
    pub fn language(&self, extension: &str) -> Option<&LanguageConfig> {
        let names: &[&str] = match extension {
            "hs" => &["haskell", "hs"],
            // `oj-verify` reads `ruby` only for `.ruby` files.
            "rb" => &["rb", "ruby"],
            _ => &[extension],
        };
        names.iter().find_map(|&name| self.languages.get(name))
    }

    /// Loads the config file. Without an explicit path, a missing default file means an empty config.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or is malformed.
    pub fn load(explicit: Option<&Path>) -> Result<Self, Error> {
        let path = explicit.unwrap_or_else(|| Path::new(paths::VERIFY_CONFIG));
        if explicit.is_none() && matches!(path.try_exists(), Ok(false)) {
            return Ok(Self::default());
        }
        toml::from_str(&files::read_to_string(path)?).map_err(|e| Error::Parse {
            path: path.to_owned(),
            source: e.into(),
        })
    }
}
