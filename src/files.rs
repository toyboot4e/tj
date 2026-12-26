//! File operations whose errors name the file.

use std::{
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use tempfile::{NamedTempFile, TempDir};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum Error {
    #[error("failed to read {}", path.display())]
    Read { path: PathBuf, source: io::Error },
    #[error("failed to write {}", path.display())]
    Write { path: PathBuf, source: io::Error },
    #[error("failed to delete {}", path.display())]
    Delete { path: PathBuf, source: io::Error },
    #[error("failed to copy {} to {}", from.display(), to.display())]
    Copy {
        from: PathBuf,
        to: PathBuf,
        source: io::Error,
    },
    #[error("failed to create a temporary file")]
    Temporary(#[source] io::Error),
}

impl Error {
    pub(crate) fn read(path: &Path) -> impl FnOnce(io::Error) -> Self {
        |source| Self::Read {
            path: path.to_owned(),
            source,
        }
    }

    pub(crate) fn write(path: &Path) -> impl FnOnce(io::Error) -> Self {
        |source| Self::Write {
            path: path.to_owned(),
            source,
        }
    }

    pub(crate) fn delete(path: &Path) -> impl FnOnce(io::Error) -> Self {
        |source| Self::Delete {
            path: path.to_owned(),
            source,
        }
    }
}

/// Reads a whole file.
///
/// # Errors
///
/// Fails if the file cannot be read.
pub fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(Error::read(path))
}

/// Reads a whole file as text.
///
/// # Errors
///
/// Fails if the file cannot be read or is not UTF-8.
pub fn read_to_string(path: &Path) -> Result<String, Error> {
    fs::read_to_string(path).map_err(Error::read(path))
}

/// Opens a file to read it.
///
/// # Errors
///
/// Fails if the file cannot be opened.
pub fn open(path: &Path) -> Result<fs::File, Error> {
    fs::File::open(path).map_err(Error::read(path))
}

/// Writes a whole file, creating its directory if needed.
///
/// # Errors
///
/// Fails if the directory cannot be created or the file cannot be written.
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<(), Error> {
    create_parent(path)?;
    fs::write(path, content).map_err(Error::write(path))
}

/// Does the same as [`write()`], but leaves the old content if it fails. On Unix, only the owner can
/// read the file.
///
/// # Errors
///
/// Fails if the directory cannot be created or the file cannot be written.
pub fn write_atomically(path: &Path, content: &[u8]) -> Result<(), Error> {
    create_parent(path)?;
    let mut file = NamedTempFile::new_in(parent(path)).map_err(Error::Temporary)?;
    file.write_all(content).map_err(Error::write(path))?;
    file.persist(path)
        .map_err(|e| Error::write(path)(e.error))?;
    Ok(())
}

/// Deletes a file.
///
/// # Errors
///
/// Fails if the file doesn't exist or cannot be deleted.
pub fn remove(path: &Path) -> Result<(), Error> {
    fs::remove_file(path).map_err(Error::delete(path))
}

/// Creates a directory and its parents, unless they exist.
///
/// # Errors
///
/// Fails if a directory cannot be created.
pub fn create_dir(path: &Path) -> Result<(), Error> {
    fs::create_dir_all(path).map_err(Error::write(path))
}

/// Creates the directory of a file, unless it exists.
///
/// # Errors
///
/// Fails if a directory cannot be created.
pub fn create_parent(path: &Path) -> Result<(), Error> {
    create_dir(parent(path))
}

/// Copies a file with its permissions.
///
/// # Errors
///
/// Fails if one of the files cannot be accessed.
pub fn copy(from: &Path, to: &Path) -> Result<(), Error> {
    match fs::copy(from, to) {
        Ok(_) => Ok(()),
        Err(source) => Err(Error::Copy {
            from: from.to_owned(),
            to: to.to_owned(),
            source,
        }),
    }
}

/// Does the same as [`copy`], but nobody sees an incomplete file. Creates the directory if needed.
///
/// # Errors
///
/// Fails if one of the files cannot be accessed or the directory cannot be created.
pub fn copy_atomically(from: &Path, to: &Path) -> Result<(), Error> {
    create_parent(to)?;
    let file = NamedTempFile::new_in(parent(to)).map_err(Error::Temporary)?;
    let partial = file.into_temp_path();
    copy(from, &partial)?;
    partial.persist(to).map_err(|e| Error::write(to)(e.error))
}

/// Creates a temporary file, which is deleted when the value is dropped.
///
/// # Errors
///
/// Fails if the file cannot be created or written.
pub fn temporary(content: &[u8]) -> Result<NamedTempFile, Error> {
    let mut file = NamedTempFile::new().map_err(Error::Temporary)?;
    file.write_all(content).map_err(Error::Temporary)?;
    Ok(file)
}

/// Creates a temporary directory, which is deleted when the value is dropped.
///
/// # Errors
///
/// Fails if the directory cannot be created.
pub fn temporary_dir() -> Result<TempDir, Error> {
    tempfile::tempdir().map_err(Error::Temporary)
}

/// Lists the entries of a directory.
///
/// # Errors
///
/// Fails if the directory cannot be read.
pub fn entries(dir: &Path) -> Result<Vec<fs::DirEntry>, Error> {
    fs::read_dir(dir)
        .and_then(Iterator::collect)
        .map_err(Error::read(dir))
}

/// Lists all files under a directory in no particular order, with the directory in their paths.
///
/// # Errors
///
/// Fails if a directory cannot be read.
pub fn walk(dir: &Path) -> Result<Vec<PathBuf>, Error> {
    let mut found = vec![];
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in entries(&dir)? {
            let path = entry.path();
            if entry.file_type().map_err(Error::read(&path))?.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    Ok(found)
}

/// Lists the files under a directory that pass the filter, sorted and relative to the directory.
/// Skips hidden files and directories, and build products of Cargo.
///
/// # Errors
///
/// Fails if a directory cannot be read.
pub fn list(root: &Path, filter: impl Fn(&Path) -> bool) -> Result<Vec<PathBuf>, Error> {
    let mut found = vec![];
    let mut pending = vec![root.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in entries(&dir)? {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let is_target = name == "target" && dir.join("Cargo.toml").exists();
            if name.starts_with('.') || is_target {
                continue;
            }
            let path = entry.path();
            if entry.file_type().map_err(Error::read(&path))?.is_dir() {
                pending.push(path);
            } else if path.is_file() && filter(&path) {
                found.push(path.strip_prefix(root).unwrap_or(&path).to_owned());
            }
        }
    }
    found.sort();
    Ok(found)
}

fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}
