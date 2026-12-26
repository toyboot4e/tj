use std::{fs, io::Write as _, path::Path};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::dirs;

const FILE: &str = "session.json";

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

    pub fn load_saved() -> Result<Self> {
        Self::read(&dirs::data()?)
    }

    pub fn save(&self) -> Result<()> {
        self.write(&dirs::data()?)
    }

    fn read(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        serde_json::from_slice(&fs::read(&path)?)
            .with_context(|| format!("failed to parse {}", path.display()))
    }

    fn write(&self, dir: &Path) -> Result<()> {
        fs::create_dir_all(dir)?;
        // Temporary files are readable only by the owner on Unix. On Windows, the home directory is.
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, self)?;
        file.write_all(b"\n")?;
        file.persist(dir.join(FILE))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
