//! C++, with one environment for each compiler.

use std::path::{Path, PathBuf};

use thiserror::Error;

use super::{Builder, Toolchain, display, executable};
use crate::{
    attributes::{self, Attributes},
    config::{EnvironmentConfig, LanguageConfig},
    language, process,
};

#[derive(Debug, Error)]
pub enum Error {
    #[error("CXX is not specified in languages.cpp.environments")]
    NoCxx,
    #[error("no C++ compilers found")]
    NoCompilers,
}

pub(super) struct Cpp {
    compilers: Vec<Compiler>,
}

#[derive(Debug, Clone)]
struct Compiler {
    cxx: String,
    flags: Vec<String>,
}

impl Cpp {
    pub(super) fn new(config: Option<&LanguageConfig>) -> Result<Self, Error> {
        Ok(Self {
            compilers: compilers(config)?,
        })
    }
}

impl Toolchain for Cpp {
    fn settings(&self) -> String {
        self.compilers
            .iter()
            .map(|compiler| {
                // The resolved path changes with the version on some systems, such as Nix.
                let path = process::which(&compiler.cxx).and_then(|p| p.canonicalize().ok());
                format!("{} {path:?} {:?}", compiler.cxx, compiler.flags)
            })
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn builders(&self, _: &Path, _: &Attributes) -> Result<Vec<Box<dyn Builder>>, language::Error> {
        Ok(self
            .compilers
            .iter()
            .map(|compiler| Box::new(compiler.clone()) as _)
            .collect())
    }
}

impl Builder for Compiler {
    fn environment(&self) -> Option<&str> {
        Some(self.name())
    }

    fn attributes(
        &self,
        comments: &Attributes,
        path: &Path,
        basedir: &Path,
    ) -> Result<Attributes, language::Error> {
        if comments.is_empty() {
            Ok(self.macros(path, basedir)?)
        } else {
            Ok(comments.clone())
        }
    }

    fn is_ignored(&self, attributes: &Attributes) -> bool {
        (self.is_clang() && attributes.contains_key("IGNORE_IF_CLANG"))
            || (self.is_gcc() && attributes.contains_key("IGNORE_IF_GCC"))
    }

    fn compile_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Option<Vec<String>>, language::Error> {
        let mut argv = self.base_command(basedir);
        argv.extend(["-o".into(), executable(tempdir), display(path)]);
        Ok(Some(argv))
    }

    fn execute_command(
        &self,
        _: &Path,
        _: &Path,
        tempdir: &Path,
    ) -> Result<Vec<String>, language::Error> {
        Ok(vec![executable(tempdir)])
    }

    fn compiler_dependencies(
        &self,
        path: &Path,
        basedir: &Path,
    ) -> Result<Vec<PathBuf>, language::Error> {
        let mut argv = self.base_command(basedir);
        argv.extend(["-MM".into(), display(path)]);
        let mut files = parse_make_rule(&process::output(&argv)?)?;
        // The compiler may be a script in the repository.
        if self.cxx.contains('/') && Path::new(&self.cxx).is_relative() {
            files.push(PathBuf::from(&self.cxx));
        }
        Ok(files)
    }
}

impl Compiler {
    fn base_command(&self, basedir: &Path) -> Vec<String> {
        let mut argv = vec![self.cxx.clone()];
        argv.extend_from_slice(&self.flags);
        argv.extend(["-I".into(), display(basedir)]);
        argv
    }

    fn macros(&self, path: &Path, basedir: &Path) -> Result<Attributes, process::Error> {
        let mut argv = self.base_command(basedir);
        argv.extend(["-dM".into(), "-E".into(), display(path)]);
        Ok(attributes::from_macros(&process::output(&argv)?))
    }

    fn name(&self) -> &str {
        Path::new(&self.cxx)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
    }

    fn is_clang(&self) -> bool {
        self.name().contains("clang++")
    }

    fn is_gcc(&self) -> bool {
        !self.is_clang() && self.name().contains("g++")
    }
}

/// Returns the linker options of a compiler for a large stack, on systems where C++ programs don't
/// inherit the limit.
#[must_use]
pub fn stack_options(cxx: &str) -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &["-Wl,-stack_size,0x10000000"]
    } else if cfg!(windows) {
        // Clang uses the linker of either Visual Studio or MinGW, depending on how it was built.
        let target = process::output(&[cxx.to_owned(), "-dumpmachine".to_owned()]);
        if target.is_ok_and(|target| target.contains("msvc")) {
            &["-Wl,/STACK:0x10000000"]
        } else {
            &["-Wl,--stack=0x10000000"]
        }
    } else {
        &[]
    }
}

fn compilers(config: Option<&LanguageConfig>) -> Result<Vec<Compiler>, Error> {
    let default_flags = |cxx: &str| {
        ["--std=c++17", "-O2", "-Wall"]
            .iter()
            .chain(stack_options(cxx))
            .map(|&flag| flag.to_owned())
            .collect::<Vec<_>>()
    };

    let installed = || {
        ["g++", "clang++"]
            .into_iter()
            .filter_map(process::which)
            .map(|cxx| display(&cxx))
            .map(|cxx| Compiler {
                flags: default_flags(&cxx),
                cxx,
            })
            .collect()
    };
    let configured = |environments: &Vec<EnvironmentConfig>| {
        environments
            .iter()
            .map(|e| {
                let cxx = e.cxx.clone().ok_or(Error::NoCxx)?;
                let flags = e.cxxflags.clone().unwrap_or_else(|| default_flags(&cxx));
                Ok(Compiler { cxx, flags })
            })
            .collect::<Result<_, Error>>()
    };
    let compilers: Vec<_> = config
        .and_then(|c| c.environments.as_ref())
        .map_or_else(|| Ok(installed()), configured)?;
    if compilers.is_empty() {
        return Err(Error::NoCompilers);
    }
    Ok(compilers)
}

/// Lists the prerequisites of a rule that a compiler prints with `-MM`.
fn parse_make_rule(rule: &str) -> Result<Vec<PathBuf>, language::Error> {
    let (_, files) = rule
        .split_once(": ")
        .ok_or(language::Error::NoDependencies)?;
    let mut found = vec![];
    let mut file = String::new();
    let mut chars = files.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('\\', Some('\n' | '\r')) => {}
            ('\\', Some(&next @ (' ' | '#'))) | ('$', Some(&next @ '$')) => {
                file.push(next);
                chars.next();
            }
            (' ' | '\n' | '\r', _) => {
                if !file.is_empty() {
                    found.push(PathBuf::from(std::mem::take(&mut file)));
                }
            }
            _ => file.push(c),
        }
    }
    if !file.is_empty() {
        found.push(PathBuf::from(file));
    }
    Ok(found)
}

#[cfg(test)]
mod tests;
