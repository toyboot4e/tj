//! Remembers which files passed, to skip them while nothing they depend on changes.

use std::{
    collections::{BTreeMap, btree_map::Entry},
    fs, io,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// What a file was verified with.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Everything other than files, such as compilers and their options.
    settings: String,
    /// Hashes of the file and its dependencies.
    files: BTreeMap<PathBuf, String>,
}

impl Record {
    /// Hashes the current content of the files.
    ///
    /// # Errors
    ///
    /// Fails if a file cannot be read.
    pub fn new(settings: String, files: impl IntoIterator<Item = PathBuf>) -> Result<Self> {
        let mut record = Self {
            settings,
            files: BTreeMap::new(),
        };
        record.add(files)?;
        Ok(record)
    }

    /// Hashes the current content of more files, keeping the hashes of those already added.
    ///
    /// # Errors
    ///
    /// Fails if a file cannot be read.
    pub fn add(&mut self, files: impl IntoIterator<Item = PathBuf>) -> Result<()> {
        for path in files {
            if let Entry::Vacant(entry) = self.files.entry(path) {
                let path = entry.key();
                let hash =
                    hash(path).with_context(|| format!("failed to read {}", path.display()))?;
                entry.insert(hash);
            }
        }
        Ok(())
    }

    fn is_current(&self, settings: &str) -> bool {
        self.settings == settings
            && self
                .files
                .iter()
                .all(|(path, expected)| hash(path).is_ok_and(|hash| hash == *expected))
    }
}

/// A directory with a record for each file that passed.
#[derive(Debug)]
pub struct Records {
    dir: PathBuf,
}

impl Records {
    #[must_use]
    pub const fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    /// Tells whether the file passed and nothing has changed since then.
    #[must_use]
    pub fn is_current(&self, path: &Path, settings: &str) -> bool {
        fs::read(self.location(path))
            .ok()
            .and_then(|json| serde_json::from_slice::<Record>(&json).ok())
            .is_some_and(|record| record.is_current(settings))
    }

    /// Remembers that a file passed.
    ///
    /// # Errors
    ///
    /// Fails if the record cannot be written.
    pub fn save(&self, path: &Path, record: &Record) -> Result<()> {
        fs::create_dir_all(&self.dir)?;
        let mut file = tempfile::NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer(&mut file, record)?;
        file.persist(self.location(path))?;
        Ok(())
    }

    /// Forgets that a file passed, if it did.
    ///
    /// # Errors
    ///
    /// Fails if the record exists but cannot be deleted.
    pub fn remove(&self, path: &Path) -> Result<()> {
        match fs::remove_file(self.location(path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    fn location(&self, path: &Path) -> PathBuf {
        // This also unifies the separators of Windows.
        let path: PathBuf = path
            .strip_prefix(".")
            .unwrap_or(path)
            .components()
            .collect();
        let name = Sha256::digest(path.as_os_str().as_encoded_bytes());
        self.dir.join(format!("{name:x}.json"))
    }
}

fn hash(path: &Path) -> io::Result<String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

#[cfg(test)]
mod tests;
