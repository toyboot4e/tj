//! Languages that command templates build and run.

use std::path::Path;

use thiserror::Error;

use super::{Builder, Toolchain, display};
use crate::{attributes::Attributes, language, process};

#[derive(Debug, Error)]
pub enum Error {
    #[error("invalid command template `{template}`")]
    Template {
        template: String,
        source: TemplateError,
    },
}

/// What is wrong with a command template.
#[derive(Debug, Error)]
pub enum TemplateError {
    #[error(transparent)]
    Split(#[from] process::Error),
    #[error("unmatched brace: write `{{{{` or `}}}}` for a literal one")]
    UnmatchedBrace,
    #[error("unknown `{{{0}}}`")]
    UnknownPlaceholder(String),
}

#[derive(Clone, Default)]
pub(super) struct Commands {
    pub(super) compile: Option<String>,
    pub(super) execute: String,
}

impl Toolchain for Commands {
    fn settings(&self) -> String {
        format!("{:?} {}", self.compile, self.execute)
    }

    fn builders(&self, _: &Path, _: &Attributes) -> Result<Vec<Box<dyn Builder>>, language::Error> {
        Ok(vec![Box::new(self.clone())])
    }
}

impl Builder for Commands {
    fn compile_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Option<Vec<String>>, language::Error> {
        self.compile
            .as_deref()
            .map(|template| expand(template, path, basedir, tempdir))
            .transpose()
            .map_err(Into::into)
    }

    fn execute_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Vec<String>, language::Error> {
        Ok(expand(&self.execute, path, basedir, tempdir)?)
    }
}

/// Splits a command template into words and fills in the placeholders.
///
/// Splitting comes first so that a path with spaces stays one argument.
pub(super) fn expand(
    template: &str,
    path: &Path,
    basedir: &Path,
    tempdir: &Path,
) -> Result<Vec<String>, Error> {
    let lookup = |name: &str| match name {
        "path" => Some(display(path)),
        "basedir" => Some(display(basedir)),
        "tempdir" => Some(display(tempdir)),
        _ => None,
    };
    process::split(template)
        .map_err(TemplateError::from)
        .and_then(|words| words.iter().map(|word| format_word(word, lookup)).collect())
        .map_err(|source| Error::Template {
            template: template.to_owned(),
            source,
        })
}

/// Expands `{name}`, with `{{` and `}}` as escapes, like Python's `str.format`.
fn format_word(
    word: &str,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<String, TemplateError> {
    let mut result = String::new();
    let mut rest = word;
    while let Some(i) = rest.find(['{', '}']) {
        result.push_str(&rest[..i]);
        rest = &rest[i..];
        if let Some(tail) = rest.strip_prefix("{{") {
            result.push('{');
            rest = tail;
        } else if let Some(tail) = rest.strip_prefix("}}") {
            result.push('}');
            rest = tail;
        } else {
            let (name, tail) = rest
                .strip_prefix('{')
                .and_then(|r| r.split_once('}'))
                .ok_or(TemplateError::UnmatchedBrace)?;
            let value =
                lookup(name).ok_or_else(|| TemplateError::UnknownPlaceholder(name.to_owned()))?;
            result.push_str(&value);
            rest = tail;
        }
    }
    result.push_str(rest);
    Ok(result)
}

#[cfg(test)]
mod tests;
