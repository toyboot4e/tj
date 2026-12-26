use std::{
    collections::BTreeMap,
    fs,
    path::{MAIN_SEPARATOR, Path, PathBuf},
};

use anyhow::{Context, Result, bail, ensure};
use regex::Regex;

pub const DEFAULT_FORMAT: &str = "%s.%e";

pub const FORBIDDEN_IN_NAMES: &[char] = if cfg!(windows) {
    &['/', '\\', '\0', '<', '>', ':', '"', '|', '?', '*']
} else {
    &['/', '\\', '\0']
};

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
    pub fn new(format: &str) -> Result<Self> {
        ensure!(
            format.matches("%s").count() == 1 && format.matches("%e").count() == 1,
            "the format needs one `%s` and one `%e`: {format}"
        );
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
    /// # anyhow::Ok(())
    /// ```
    #[must_use]
    pub fn path(&self, name: &str, ext: &str) -> String {
        // `%e` goes first because a name may contain it.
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

    /// Finds test cases in a directory, sorted by name. Other files are left alone.
    ///
    /// # Errors
    ///
    /// Fails if the directory cannot be read, or if an output has no input.
    pub fn find(&self, dir: &Path) -> Result<Vec<CaseFiles>> {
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
        if let Some(path) = outputs.values().next() {
            bail!("{} has no input file", path.display());
        }
        Ok(cases)
    }

    /// Writes the files of a test case, creating directories as needed.
    ///
    /// # Errors
    ///
    /// Fails if the name would leave the directory, or if a file cannot be written.
    pub fn write(&self, dir: &Path, case: &Case) -> Result<()> {
        ensure!(
            is_safe_name(&case.name),
            "refusing to use {:?} as a file name",
            case.name
        );
        for (ext, content) in [("in", &case.input), ("out", &case.output)] {
            let path = dir.join(self.path(&case.name, ext));
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, content)
                .with_context(|| format!("failed to write {}", path.display()))?;
        }
        Ok(())
    }
}

/// Pairs up sample inputs and outputs that a problem statement lists in turns.
///
/// # Errors
///
/// Fails if the blocks don't alternate between inputs and outputs, judging by their titles.
pub fn pair_samples(blocks: impl IntoIterator<Item = (String, String)>) -> Result<Vec<Case>> {
    let mut blocks = blocks.into_iter();
    let mut cases = vec![];
    while let Some((input_title, input)) = blocks.next() {
        let (output_title, output) = blocks
            .next()
            .with_context(|| format!("no output for `{input_title}`"))?;
        ensure!(
            !mentions_output(&input_title) && mentions_output(&output_title),
            "unexpected order of samples: `{input_title}`, `{output_title}`"
        );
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

/// Strips leading blanks and ends the text with exactly the newline it needs.
fn text_file(text: &str) -> Vec<u8> {
    let mut text = text.replace("\r\n", "\n").trim_start().to_owned();
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text.into_bytes()
}

/// Tells whether a name stays inside the directory, as names come from the network.
fn is_safe_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(FORBIDDEN_IN_NAMES)
}

fn is_backup_or_hidden(path: &Path) -> bool {
    path.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        n.starts_with('.') || n.ends_with('~') || (n.starts_with('#') && n.ends_with('#'))
    })
}

fn walk(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut files = vec![];
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        let entries =
            fs::read_dir(&dir).with_context(|| format!("failed to read {}", dir.display()))?;
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else {
                files.push(entry.path());
            }
        }
    }
    Ok(files)
}

#[cfg(test)]
mod tests;
