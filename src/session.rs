use std::{fs, io::Write as _, path::Path};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::paths;

/// Credentials for the judges.
#[derive(Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    /// The value of the `REVEL_SESSION` cookie.
    pub atcoder: Option<String>,
    /// An API key or a token for submission.
    pub yukicoder: Option<String>,
}

impl Session {
    /// Loads the saved session. `$YUKICODER_TOKEN` takes precedence over the saved token.
    ///
    /// # Errors
    ///
    /// Fails if the session file cannot be read or is malformed.
    pub fn load() -> Result<Self> {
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
    pub fn load_saved() -> Result<Self> {
        Self::read(&paths::resolve(paths::SESSION)?)
    }

    /// Saves the session so that only the user can read it.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be written.
    pub fn save(&self) -> Result<()> {
        self.write(&paths::resolve(paths::SESSION)?)
    }

    fn read(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        serde_json::from_slice(&fs::read(path)?)
            .with_context(|| format!("failed to parse {}", path.display()))
    }

    fn write(&self, path: &Path) -> Result<()> {
        let dir = path.parent().context("the session file has no directory")?;
        fs::create_dir_all(dir)?;
        // Temporary files are readable only by the owner on Unix. On Windows, the home directory is.
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.write_all(b"\n")?;
        file.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
