use std::path::Path;

use sha2::{Digest, Sha256};

use super::guess_problem;
use crate::judge::{Judge, Problem};

/// One of the parts that files are split into, to verify them on several machines.
#[derive(Debug, Clone, Copy)]
pub struct Split {
    /// The number of parts, which is positive.
    pub size: u64,
    /// The number of this part, from zero.
    pub index: u64,
}

impl Split {
    /// Tells whether a file belongs to this part.
    ///
    /// It depends on nothing but the file, so that caches of the parts stay useful when others are
    /// added. Files that need downloads from the same judge stay together, as machines cannot space
    /// out their requests with each other.
    #[must_use]
    pub fn contains(&self, path: &Path) -> bool {
        let judge = guess_problem(path)
            .and_then(|url| Problem::from_url(&url).ok())
            .and_then(|problem| Judge::of(&problem));
        let key = judge.map_or_else(|| name(path), |judge| format!("{judge:?}"));
        self.has_key(&key)
    }

    fn has_key(&self, key: &str) -> bool {
        let hash = Sha256::digest(key);
        let number = hash
            .first_chunk()
            .map_or(0, |bytes| u64::from_be_bytes(*bytes));
        number % self.size == self.index
    }
}

/// Returns a name of the file that is the same on every system.
fn name(path: &Path) -> String {
    let parts: Vec<_> = path
        .strip_prefix(".")
        .unwrap_or(path)
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

#[cfg(test)]
mod tests;
