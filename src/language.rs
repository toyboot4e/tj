use std::{fs, path::Path};

use anyhow::{Context, Result, bail, ensure};

use crate::{
    attributes::{self, Attributes},
    config::{Config, LanguageConfig},
    process,
};

const CPP_EXTENSIONS: [&str; 4] = ["cpp", "hpp", "cc", "h"];

pub enum Language {
    Cpp(Vec<Compiler>),
    UserDefined {
        compile: Option<String>,
        execute: String,
    },
}

#[derive(Debug, Clone)]
pub struct Compiler {
    cxx: String,
    flags: Vec<String>,
}

/// One way to build and run a verification file, with the attributes that apply to it.
pub struct Target<'a> {
    pub attributes: Attributes,
    builder: Builder<'a>,
}

enum Builder<'a> {
    Cpp(&'a Compiler),
    UserDefined {
        compile: Option<&'a str>,
        execute: &'a str,
    },
}

impl Language {
    #[must_use]
    pub fn is_supported(config: &Config, path: &Path) -> bool {
        extension(path)
            .is_some_and(|e| CPP_EXTENSIONS.contains(&e) || config.languages.contains_key(e))
    }

    pub fn detect(config: &Config, path: &Path) -> Result<Self> {
        let ext = extension(path).context("the file has no extension")?;
        let language = config.languages.get(ext);

        if CPP_EXTENSIONS.contains(&ext) {
            ensure!(
                language.is_none_or(|l| l.compile.is_none() && l.execute.is_none()),
                "languages.{ext}: the built-in C++ support cannot be overwritten"
            );
            return Ok(Self::Cpp(compilers(config.languages.get("cpp"))?));
        }

        let Some(language) = language else {
            bail!("unsupported language: add [languages.{ext}] to the config file");
        };
        ensure!(
            language.list_attributes.is_none(),
            "languages.{ext}.list_attributes is not supported: use `verification-helper:` comments"
        );
        Ok(Self::UserDefined {
            compile: language.compile.clone(),
            execute: language
                .execute
                .clone()
                .with_context(|| format!("languages.{ext}.execute is not specified"))?,
        })
    }

    /// Lists the targets of the file except for ignored ones.
    pub fn targets(&self, path: &Path, basedir: &Path) -> Result<Vec<Target<'_>>> {
        let source =
            fs::read(path).with_context(|| format!("failed to read {}", path.display()))?;
        let comments = attributes::from_comments(&String::from_utf8_lossy(&source));

        let targets = match self {
            Self::UserDefined { compile, execute } => vec![Target {
                attributes: comments,
                builder: Builder::UserDefined {
                    compile: compile.as_deref(),
                    execute,
                },
            }],
            Self::Cpp(compilers) => compilers
                .iter()
                .map(|compiler| {
                    let attributes = if comments.is_empty() {
                        compiler.macros(path, basedir)?
                    } else {
                        comments.clone()
                    };
                    Ok(Target {
                        attributes,
                        builder: Builder::Cpp(compiler),
                    })
                })
                .collect::<Result<_>>()?,
        };
        Ok(targets.into_iter().filter(|t| !t.is_ignored()).collect())
    }
}

impl Target<'_> {
    /// Returns the command to build the file, or `None` if there is nothing to build.
    pub fn compile_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Option<Vec<String>>> {
        match self.builder {
            Builder::Cpp(compiler) => {
                let mut argv = compiler.base_command(basedir);
                argv.extend(["-o".into(), executable(tempdir), display(path)]);
                Ok(Some(argv))
            }
            Builder::UserDefined { compile, .. } => compile
                .map(|template| expand(template, path, basedir, tempdir))
                .transpose(),
        }
    }

    pub fn execute_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Vec<String>> {
        match self.builder {
            Builder::Cpp(_) => Ok(vec![executable(tempdir)]),
            Builder::UserDefined { execute, .. } => expand(execute, path, basedir, tempdir),
        }
    }

    fn is_ignored(&self) -> bool {
        let has = |key| self.attributes.contains_key(key);
        has("IGNORE")
            || match self.builder {
                Builder::Cpp(compiler) if compiler.is_clang() => has("IGNORE_IF_CLANG"),
                Builder::Cpp(compiler) if compiler.is_gcc() => has("IGNORE_IF_GCC"),
                _ => false,
            }
    }
}

impl Compiler {
    fn base_command(&self, basedir: &Path) -> Vec<String> {
        let mut argv = vec![self.cxx.clone()];
        argv.extend_from_slice(&self.flags);
        argv.extend(["-I".into(), display(basedir)]);
        argv
    }

    fn macros(&self, path: &Path, basedir: &Path) -> Result<Attributes> {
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

fn compilers(config: Option<&LanguageConfig>) -> Result<Vec<Compiler>> {
    let default_flags = || {
        let mut flags = vec!["--std=c++17", "-O2", "-Wall"];
        if cfg!(target_os = "macos") {
            flags.push("-Wl,-stack_size,0x10000000");
        }
        flags.into_iter().map(str::to_owned).collect::<Vec<_>>()
    };

    let compilers: Vec<_> = if let Some(environments) = config.and_then(|c| c.environments.as_ref())
    {
        environments
            .iter()
            .map(|e| Compiler {
                cxx: e.cxx.clone(),
                flags: e.cxxflags.clone().unwrap_or_else(default_flags),
            })
            .collect()
    } else {
        ["g++", "clang++"]
            .into_iter()
            .filter_map(process::which)
            .map(|cxx| Compiler {
                cxx: display(&cxx),
                flags: default_flags(),
            })
            .collect()
    };
    ensure!(!compilers.is_empty(), "no C++ compilers found");
    Ok(compilers)
}

/// Splits a command template into words and fills in the placeholders.
///
/// Splitting comes first so that a path with spaces stays one argument.
fn expand(template: &str, path: &Path, basedir: &Path, tempdir: &Path) -> Result<Vec<String>> {
    let words =
        shlex::split(template).with_context(|| format!("unbalanced quotes in `{template}`"))?;
    ensure!(!words.is_empty(), "empty command template");
    words
        .iter()
        .map(|word| {
            format_word(word, |name| match name {
                "path" => Some(display(path)),
                "basedir" => Some(display(basedir)),
                "tempdir" => Some(display(tempdir)),
                _ => None,
            })
            .with_context(|| format!("invalid command template `{template}`"))
        })
        .collect()
}

/// Expands `{name}`, with `{{` and `}}` as escapes, like Python's `str.format`.
fn format_word(word: &str, lookup: impl Fn(&str) -> Option<String>) -> Result<String> {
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
                .context("unmatched brace; write `{{` or `}}` for a literal one")?;
            result.push_str(&lookup(name).with_context(|| format!("unknown `{{{name}}}`"))?);
            rest = tail;
        }
    }
    result.push_str(rest);
    Ok(result)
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
mod tests {
    use super::*;

    fn expand_template(template: &str) -> Result<Vec<String>> {
        expand(
            template,
            Path::new("a b.test.sh"),
            Path::new("/base"),
            Path::new("tmp"),
        )
    }

    #[test]
    fn template() {
        assert_eq!(
            expand_template("cc {path} -o '{tempdir}/a.out' {{x}} -I{basedir}").unwrap(),
            ["cc", "a b.test.sh", "-o", "tmp/a.out", "{x}", "-I/base"]
        );
        assert!(expand_template("cc {unknown}").is_err());
        assert!(expand_template("cc {path").is_err());
        assert!(expand_template("cc 'x").is_err());
        assert!(expand_template("").is_err());
    }

    fn compiler(cxx: &str) -> Compiler {
        Compiler {
            cxx: cxx.into(),
            flags: vec![],
        }
    }

    #[test]
    fn ignore_by_compiler() {
        let ignored = |cxx: &str, key: &str| {
            Target {
                attributes: Attributes::from([(key.into(), String::new())]),
                builder: Builder::Cpp(&compiler(cxx)),
            }
            .is_ignored()
        };
        assert!(ignored("/usr/bin/g++-12", "IGNORE_IF_GCC"));
        assert!(!ignored("/usr/bin/g++-12", "IGNORE_IF_CLANG"));
        assert!(ignored("clang++", "IGNORE_IF_CLANG"));
        assert!(!ignored("clang++", "IGNORE_IF_GCC"));
        assert!(ignored("clang++", "IGNORE"));
    }
}
