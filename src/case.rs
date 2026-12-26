use std::{
    collections::BTreeMap,
    path::{MAIN_SEPARATOR, Path, PathBuf},
};

use regex::Regex;
use thiserror::Error;

use crate::files;

pub const DEFAULT_FORMAT: &str = "%s.%e";

pub const FORBIDDEN_IN_NAMES: &[char] = if cfg!(windows) {
    &['/', '\\', '\0', '<', '>', ':', '"', '|', '?', '*']
} else {
    &['/', '\\', '\0']
};

#[derive(Debug, Error)]
pub enum Error {
    #[error("the format needs one `%s` and one `%e`: {0}")]
    InvalidFormat(String),
    #[error(transparent)]
    Pattern(#[from] regex::Error),
    #[error("{} has no input file", .0.display())]
    NoInput(PathBuf),
    #[error("refusing to use {0:?} as a file name")]
    UnsafeName(String),
    #[error("no output for `{0}`")]
    NoOutput(String),
    #[error("unexpected order of samples: `{first}`, `{second}`")]
    UnexpectedOrder { first: String, second: String },
    #[error(transparent)]
    File(#[from] files::Error),
}

/// A downloaded test case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    pub name: String,
    pub input: Vec<u8>,
    pub output: Vec<u8>,
}

/// The files of a test case on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseFiles {
    pub name: String,
    pub input: PathBuf,
    pub output: Option<PathBuf>,
}

/// Maps names of test cases to file paths, with `%s` for the name and `%e` for `in` or `out`.
#[derive(Debug, Clone)]
pub struct Format {
    format: String,
    pattern: Regex,
}

impl Format {
    /// Parses a format.
    ///
    /// # Errors
    ///
    /// Fails unless the format has exactly one `%s` and one `%e`.
    pub fn new(format: &str) -> Result<Self, Error> {
        if format.matches("%s").count() != 1 || format.matches("%e").count() != 1 {
            return Err(Error::InvalidFormat(format.to_owned()));
        }
        let pattern = regex::escape(format)
            .replace("%s", "(?P<name>.+)")
            .replace("%e", "(?P<ext>in|out)");
        Ok(Self {
            format: format.to_owned(),
            pattern: Regex::new(&format!("^{pattern}$"))?,
        })
    }

    /// Returns the path of a file, relative to the directory of the test cases.
    ///
    /// ```
    /// let format = tj::case::Format::new("%e/%s.txt")?;
    /// assert_eq!(format.path("random_01", "in"), "in/random_01.txt");
    /// # Ok::<_, tj::case::Error>(())
    /// ```
    #[must_use]
    pub fn path(&self, name: &str, ext: &str) -> String {
        // The name is inserted last because it may contain `%e`.
        let (head, tail) = self.format.split_once("%s").unwrap_or_default();
        format!(
            "{}{name}{}",
            head.replace("%e", ext),
            tail.replace("%e", ext)
        )
    }

    fn parse<'a>(&self, path: &'a str) -> Option<(&'a str, &'a str)> {
        let captures = self.pattern.captures(path)?;
        Some((
            captures.name("name")?.as_str(),
            captures.name("ext")?.as_str(),
        ))
    }

    /// Finds test cases in a directory and its subdirectories, sorted by name. Skips hidden files,
    /// backups of editors and files that don't match the format.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be read, or if an output has no input.
    pub fn find(&self, dir: &Path) -> Result<Vec<CaseFiles>, Error> {
        let mut inputs = BTreeMap::new();
        let mut outputs = BTreeMap::new();
        for path in walk(dir)? {
            let Some(relative) = path.strip_prefix(dir).ok().and_then(Path::to_str) else {
                continue;
            };
            if is_backup_or_hidden(&path) {
                continue;
            }
            // Formats always separate directories with `/`.
            match self.parse(&relative.replace(MAIN_SEPARATOR, "/")) {
                Some((name, "in")) => inputs.insert(name.to_owned(), path),
                Some((name, _)) => outputs.insert(name.to_owned(), path),
                None => None,
            };
        }
        let cases: Vec<_> = inputs
            .into_iter()
            .map(|(name, input)| CaseFiles {
                output: outputs.remove(&name),
                name,
                input,
            })
            .collect();
        if let Some(path) = outputs.into_values().next() {
            return Err(Error::NoInput(path));
        }
        Ok(cases)
    }

    /// Writes the files of a test case, creating directories as needed.
    ///
    /// # Errors
    ///
    /// Fails if the name is empty, starts with `.` or has any of [`FORBIDDEN_IN_NAMES`], or if a
    /// file cannot be written.
    pub fn write(&self, dir: &Path, case: &Case) -> Result<(), Error> {
        if !is_safe_name(&case.name) {
            return Err(Error::UnsafeName(case.name.clone()));
        }
        for (ext, content) in [("in", &case.input), ("out", &case.output)] {
            files::write(&dir.join(self.path(&case.name, ext)), content)?;
        }
        Ok(())
    }
}

/// Pairs up sample inputs and outputs that a problem statement lists in turns.
///
/// # Errors
///
/// Fails if the blocks don't alternate between inputs and outputs, judging by their titles.
pub fn pair_samples(
    blocks: impl IntoIterator<Item = (String, String)>,
) -> Result<Vec<Case>, Error> {
    let mut blocks = blocks.into_iter();
    let mut cases = vec![];
    while let Some((input_title, input)) = blocks.next() {
        let Some((output_title, output)) = blocks.next() else {
            return Err(Error::NoOutput(input_title));
        };
        if mentions_output(&input_title) || !mentions_output(&output_title) {
            return Err(Error::UnexpectedOrder {
                first: input_title,
                second: output_title,
            });
        }
        cases.push(Case {
            name: format!("sample-{}", cases.len() + 1),
            input: text_file(&input),
            output: text_file(&output),
        });
    }
    Ok(cases)
}

fn mentions_output(title: &str) -> bool {
    title.contains("出力") || title.to_ascii_lowercase().contains("output")
}

/// Converts CRLF to LF, strips leading whitespace, and adds a newline to the end if there is none.
fn text_file(text: &str) -> Vec<u8> {
    let mut text = text.replace("\r\n", "\n").trim_start().to_owned();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.into_bytes()
}

/// Tells whether a name from the network makes a visible file that stays inside the directory.
fn is_safe_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(FORBIDDEN_IN_NAMES)
}

fn is_backup_or_hidden(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        n.starts_with('.') || n.ends_with('~') || (n.starts_with('#') && n.ends_with('#'))
    })
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>, files::Error> {
    let mut found = vec![];
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in files::entries(&dir)? {
            let path = entry.path();
            let file_type = entry.file_type().map_err(files::Error::read(&path))?;
            if file_type.is_dir() {
                pending.push(path);
            } else {
                found.push(path);
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
