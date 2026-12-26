use std::{
    env,
    path::{Path, PathBuf},
};

use thiserror::Error;

use crate::{
    attributes::{self, Attributes},
    config::Config,
    files, process,
};

mod cargo;
mod commands;
mod cpp;
mod dependencies;
mod java;
mod nim;
mod rules;

use cargo::Cargo;
use commands::Commands;
use cpp::Cpp;
use dependencies::Dependencies;
use java::JavaClass;
use nim::Nim;
use rules::{Backend, Rule};

pub use cpp::stack_options;
pub use rules::{Description, descriptions};

#[derive(Debug, Error)]
pub enum Error {
    #[error("the file has no extension")]
    NoExtension,
    #[error("languages.{0}: the built-in C++ support cannot be overwritten")]
    BuiltinCpp(String),
    #[error("unsupported language: add [languages.{0}] to the config file")]
    Unsupported(String),
    #[error("languages.{0}.list_attributes is not supported: use `verification-helper:` comments")]
    ListAttributes(String),
    #[error("languages.{0}.execute is not specified")]
    NoExecute(String),
    #[error("CXX is not specified in languages.cpp.environments")]
    NoCxx,
    #[error("the class path is invalid")]
    ClassPath(#[from] env::JoinPathsError),
    #[error("no C++ compilers found")]
    NoCompilers,
    #[error("the compiler printed no dependencies")]
    NoDependencies,
    #[error("Cargo.toml not found")]
    NoManifest,
    #[error("unexpected output of `cargo metadata`")]
    Metadata(#[from] serde_json::Error),
    #[error("{} is not a binary or an example", .0.display())]
    NotCargoTarget(PathBuf),
    #[error("invalid command template `{template}`")]
    Template {
        template: String,
        source: TemplateError,
    },
    #[error(transparent)]
    File(#[from] files::Error),
    #[error(transparent)]
    Process(#[from] process::Error),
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

/// How to build and run the files of a language, with the settings of the user.
pub struct Language {
    toolchain: Box<dyn Toolchain>,
    dependencies: Dependencies,
    list_dependencies: Option<String>,
}

/// One way to build and run a verification file, with the attributes that apply to it.
pub struct Target {
    pub attributes: Attributes,
    builder: Box<dyn Builder>,
    dependencies: Dependencies,
    list_dependencies: Option<String>,
}

/// What differs between languages.
trait Toolchain {
    /// See [`Language::settings`].
    fn settings(&self) -> String;

    /// Returns a builder of the file for each environment. `comments` are the attributes in its
    /// comments.
    fn builders(&self, path: &Path, comments: &Attributes) -> Result<Vec<Box<dyn Builder>>, Error>;
}

/// One environment of a [`Toolchain`]. [`Target`] has the docs of the methods with the same names.
trait Builder {
    fn environment(&self) -> Option<&str> {
        None
    }

    /// Returns the attributes of the file, given those in its comments.
    fn attributes(
        &self,
        comments: &Attributes,
        _path: &Path,
        _basedir: &Path,
    ) -> Result<Attributes, Error> {
        Ok(comments.clone())
    }

    /// Tells whether attributes other than `IGNORE` exclude this environment.
    fn is_ignored(&self, _attributes: &Attributes) -> bool {
        false
    }

    fn compile_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Option<Vec<String>>, Error>;

    fn execute_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Vec<String>, Error>;

    /// Asks the compiler which files it reads. Only for [`Dependencies::Compiler`].
    fn compiler_dependencies(&self, _path: &Path, _basedir: &Path) -> Result<Vec<PathBuf>, Error> {
        Err(Error::NoDependencies)
    }
}

impl Language {
    #[must_use]
    pub fn is_verification_file(config: &Config, path: &Path) -> bool {
        extension(path)
            .and_then(|ext| Rule::find(config, ext))
            .is_some_and(|(rule, _)| rule.is_verification_file(path))
    }

    /// Chooses how to build and run a file by its extension.
    ///
    /// # Errors
    ///
    /// Fails if the language is not supported or its settings are incomplete, or if there is no C++
    /// compiler.
    pub fn detect(config: &Config, path: &Path) -> Result<Self, Error> {
        let ext = extension(path).ok_or(Error::NoExtension)?;
        let (rule, settings) =
            Rule::find(config, ext).ok_or_else(|| Error::Unsupported(ext.to_owned()))?;
        let settings = settings.cloned().unwrap_or_default();
        let has_commands = settings.compile.is_some() || settings.execute.is_some();

        let toolchain: Box<dyn Toolchain> = match rule.backend {
            Backend::Cpp if has_commands => return Err(Error::BuiltinCpp(ext.to_owned())),
            Backend::Cpp => {
                return Ok(Self {
                    toolchain: Box::new(Cpp::new(config.languages.get("cpp"))?),
                    dependencies: rule.dependencies,
                    list_dependencies: None,
                });
            }
            Backend::Cargo => Box::new(Cargo),
            _ if settings.list_attributes.is_some() => {
                return Err(Error::ListAttributes(ext.to_owned()));
            }
            Backend::Nim if let Some(environments) = &settings.environments => {
                Box::new(Nim::new(environments))
            }
            Backend::JavaClass if !has_commands && !rules::DOT_TEST.matches(path) => {
                Box::new(JavaClass)
            }
            Backend::Nim | Backend::JavaClass | Backend::Commands => Box::new(Commands {
                compile: settings.compile.or_else(|| rule.compile.map(str::to_owned)),
                execute: settings
                    .execute
                    .or_else(|| rule.execute.map(str::to_owned))
                    .ok_or_else(|| Error::NoExecute(ext.to_owned()))?,
            }),
        };
        Ok(Self {
            toolchain,
            dependencies: rule.dependencies,
            list_dependencies: settings.list_dependencies,
        })
    }

    /// Describes how to build and run files, to tell when it changes.
    #[must_use]
    pub fn settings(&self) -> String {
        self.toolchain.settings()
    }

    /// Lists the targets of the file except for ignored ones.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or preprocessed, or if no Cargo target has it as its source.
    pub fn targets(&self, path: &Path, basedir: &Path) -> Result<Vec<Target>, Error> {
        let source = files::read(path)?;
        let comments = attributes::from_comments(&String::from_utf8_lossy(&source));

        let mut targets = vec![];
        for builder in self.toolchain.builders(path, &comments)? {
            let target = Target {
                attributes: builder.attributes(&comments, path, basedir)?,
                builder,
                dependencies: self.dependencies,
                list_dependencies: self.list_dependencies.clone(),
            };
            if !target.is_ignored() {
                targets.push(target);
            }
        }
        Ok(targets)
    }
}

impl Target {
    /// Returns a name that tells the target apart from others of the file, if it can have several.
    #[must_use]
    pub fn environment(&self) -> Option<&str> {
        self.builder.environment()
    }

    /// Returns the command to build the file, or `None` if there is nothing to build.
    ///
    /// # Errors
    ///
    /// Fails if the command template is malformed or has unknown placeholders.
    pub fn compile_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Option<Vec<String>>, Error> {
        self.builder.compile_command(path, basedir, tempdir)
    }

    /// Returns the command to run the program that [`Target::compile_command`] builds.
    ///
    /// # Errors
    ///
    /// Fails if the command template is malformed or has unknown placeholders, or if `tempdir`
    /// cannot be in a class path of Java.
    pub fn execute_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Vec<String>, Error> {
        self.builder.execute_command(path, basedir, tempdir)
    }

    /// Lists files that affect the result, which may include the file itself.
    ///
    /// # Errors
    ///
    /// Fails if the command that lists the files is malformed or fails, or if a directory cannot be
    /// read.
    pub fn dependencies(&self, path: &Path, basedir: &Path) -> Result<Vec<PathBuf>, Error> {
        if let Some(template) = &self.list_dependencies {
            let argv = commands::expand(template, path, basedir, Path::new(""))?;
            let output = process::output(&argv)?;
            return Ok(output.lines().map(PathBuf::from).collect());
        }
        self.dependencies.find(&*self.builder, path, basedir)
    }

    fn is_ignored(&self) -> bool {
        self.attributes.contains_key("IGNORE") || self.builder.is_ignored(&self.attributes)
    }
}

/// Lists the files under `basedir` that `filter` accepts.
fn list_files(basedir: &Path, filter: impl Fn(&Path) -> bool) -> Result<Vec<PathBuf>, Error> {
    let files = files::list(basedir, filter)?;
    Ok(files.iter().map(|file| basedir.join(file)).collect())
}

fn executable(tempdir: &Path) -> String {
    display(&tempdir.join("a.out"))
}

fn extension(path: &Path) -> Option<&str> {
    path.extension()?.to_str()
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests;
