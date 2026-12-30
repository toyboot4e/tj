use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{
    files,
    paths::{self, UnknownHome},
};

#[derive(Debug, Error)]
pub enum Error {
    #[error(transparent)]
    UnknownHome(#[from] UnknownHome),
    #[error(transparent)]
    File(#[from] files::Error),
    #[error("failed to parse {}", path.display())]
    Parse {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("failed to encode the session")]
    Encode(#[source] serde_json::Error),
}

/// Credentials for the judges.
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// The value of the `REVEL_SESSION` cookie.
    pub atcoder: Option<String>,
    /// An API key or a token for submission.
    pub yukicoder: Option<String>,
    pub shareoj: Option<ShareOjTokens>,
}

/// What a login to ShareOJ returns.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShareOjTokens {
    pub access: String,
    /// Gets a new access token, for 30 days after the login.
    pub refresh: String,
    /// When the access token expires, in seconds since the Unix epoch.
    pub expires_at: u64,
}

impl Session {
    /// Loads the saved session. `$YUKICODER_TOKEN` takes precedence over the saved token.
    ///
    /// # Errors
    ///
    /// Fails if the session file cannot be read or is malformed.
    pub fn load() -> Result<Self, Error> {
        let mut session = Self::load_saved()?;
        if let Some(token) = std::env::var("YUKICODER_TOKEN")
            .ok()
            .filter(|t| !t.is_empty())
        {
            session.yukicoder = Some(token);
        }
        Ok(session)
    }

    /// Loads the saved session without looking at the environment.
    ///
    /// # Errors
    ///
    /// Fails if the session file cannot be read or is malformed.
    pub fn load_saved() -> Result<Self, Error> {
        Self::read(&paths::resolve(paths::SESSION)?)
    }

    /// Saves the session so that only the user can read it.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn save(&self) -> Result<(), Error> {
        self.write(&paths::resolve(paths::SESSION)?)
    }

    fn read(path: &Path) -> Result<Self, Error> {
        if !path.exists() {
            return Ok(Self::default());
        }
        serde_json::from_slice(&files::read(path)?).map_err(|source| Error::Parse {
            path: path.to_owned(),
            source,
        })
    }

    fn write(&self, path: &Path) -> Result<(), Error> {
        let mut json = serde_json::to_vec_pretty(self).map_err(Error::Encode)?;
        json.push(b'\n');
        // Only the owner can read the file on Unix. On Windows, the home directory protects it.
        Ok(files::write_atomically(path, &json)?)
    }
}

#[cfg(test)]
mod tests;
