//! Which files the result of a verification file depends on.

use std::path::{Path, PathBuf};

use super::{Builder, Error, extension, list_files, rules};

/// How to find the files. `tj languages` shows [`Dependencies::describe`], so each way is described
/// next to its code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Dependencies {
    Compiler,
    SameLanguage,
    Cargo,
}

impl Dependencies {
    pub(super) fn find(
        self,
        builder: &dyn Builder,
        path: &Path,
        basedir: &Path,
    ) -> Result<Vec<PathBuf>, Error> {
        match self {
            Self::Compiler => builder.compiler_dependencies(path, basedir),
            Self::SameLanguage => list_files(basedir, |file| {
                extension(file)
                    .zip(extension(path))
                    .is_some_and(|(a, b)| rules::is_same_language(a, b))
            }),
            Self::Cargo => list_files(basedir, |file| {
                extension(file) == Some("rs")
                    || file.ends_with("Cargo.toml")
                    || file.ends_with("Cargo.lock")
            }),
        }
    }

    /// Describes the files for users, with one string for each line.
    pub(super) const fn describe(self) -> &'static [&'static str] {
        match self {
            Self::Compiler => &["exactly the files that the compiler reads, except system headers"],
            Self::SameLanguage => &[
                "every file of the language under the directory where `tj` runs, as it can't tell \
                 what a file imports",
                "Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory \
                 above all of the files, or set `list_dependencies`",
            ],
            Self::Cargo => &[
                "every `.rs` file, `Cargo.toml` and `Cargo.lock` under the directory where `tj` \
                 runs",
                "Changes elsewhere, such as in `../src`, go unnoticed. Run `tj` in a directory \
                 above all of the files",
            ],
        }
    }
}

#[cfg(test)]
mod tests;
