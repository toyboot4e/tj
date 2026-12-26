use std::{
    env, fs,
    path::{Component, Path, PathBuf},
};

use serde::Deserialize;
use thiserror::Error;

use crate::{
    attributes::{self, Attributes},
    config::{Config, EnvironmentConfig, LanguageConfig},
    files, process,
};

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
    #[error("unmatched brace; write `{{{{` or `}}}}` for a literal one")]
    UnmatchedBrace,
    #[error("unknown `{{{0}}}`")]
    UnknownPlaceholder(String),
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

const CPP_EXTENSIONS: [&str; 4] = ["cpp", "hpp", "cc", "h"];

/// Extensions with their default commands to compile and execute.
const SCRIPTS: [(&str, Option<&str>, &str); 7] = [
    ("go", None, "go run {path}"),
    ("hs", None, "runghc {path}"),
    ("java", None, "java {path}"),
    (
        "nim",
        Some(
            "nim cpp -p:. -o:{tempdir}/a.out --nimcache:{tempdir}/nimcache -d:release --hints:off {path}",
        ),
        "{tempdir}/a.out",
    ),
    (
        "py",
        None,
        // `python3` may be a stub that opens the store on Windows.
        if cfg!(windows) {
            "env PYTHONPATH={basedir} python {path}"
        } else {
            "env PYTHONPATH={basedir} python3 {path}"
        },
    ),
    ("rb", None, "ruby {path}"),
    ("ruby", None, "ruby {path}"),
];

pub enum Language {
    Cpp(Vec<Compiler>),
    /// A binary or an example of a Cargo package.
    Cargo,
    Nim {
        environments: Vec<NimEnvironment>,
        list_dependencies: Option<String>,
    },
    /// A class whose package matches its directory. No class can have the name of a `.test.java`
    /// file, so the source launcher runs those.
    JavaClass {
        list_dependencies: Option<String>,
    },
    Templates {
        compile: Option<String>,
        execute: String,
        list_dependencies: Option<String>,
    },
}

#[derive(Debug, Clone)]
pub struct Compiler {
    cxx: String,
    flags: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct NimEnvironment {
    compile_to: String,
    flags: Vec<String>,
}

/// One way to build and run a verification file, with the attributes that apply to it.
pub struct Target<'a> {
    pub attributes: Attributes,
    builder: Builder<'a>,
    list_dependencies: Option<&'a str>,
}

enum Builder<'a> {
    Cpp(&'a Compiler),
    Cargo(CargoTarget),
    Nim(&'a NimEnvironment),
    JavaClass,
    Templates {
        compile: Option<&'a str>,
        execute: &'a str,
    },
}

impl Language {
    #[must_use]
    pub fn is_supported(config: &Config, path: &Path) -> bool {
        extension(path).is_some_and(|e| {
            CPP_EXTENSIONS.contains(&e)
                || e == "rs"
                || script(e).is_some()
                || config.languages.contains_key(e)
        })
    }

    /// Tells verification files by their names, or by their comments in Rust.
    #[must_use]
    pub fn is_verification_file(config: &Config, path: &Path) -> bool {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let is_named = if extension(path) == Some("py") {
            name.contains(".test.py")
        } else {
            has_test_suffix(path) || name.ends_with("_test.nim") || name.ends_with("_test.java")
        };
        let is_cargo = || {
            extension(path) == Some("rs")
                && !config.languages.contains_key("rs")
                && fs::read(path).is_ok_and(|source| {
                    attributes::from_comments(&String::from_utf8_lossy(&source))
                        .contains_key("PROBLEM")
                })
        };
        Self::is_supported(config, path) && (is_named || is_cargo())
    }

    /// Chooses how to build and run a file by its extension.
    ///
    /// # Errors
    ///
    /// Fails if the language is not supported or its settings are incomplete, or if there is no C++
    /// compiler.
    pub fn detect(config: &Config, path: &Path) -> Result<Self, Error> {
        let ext = extension(path).ok_or(Error::NoExtension)?;
        let language = config.language(ext);

        if CPP_EXTENSIONS.contains(&ext) {
            if language.is_some_and(|l| l.compile.is_some() || l.execute.is_some()) {
                return Err(Error::BuiltinCpp(ext.to_owned()));
            }
            return Ok(Self::Cpp(compilers(config.languages.get("cpp"))?));
        }

        if ext == "rs" && language.is_none() {
            return Ok(Self::Cargo);
        }
        let (default_compile, default_execute) = script(ext).unzip();
        if language.is_none() && default_execute.is_none() {
            return Err(Error::Unsupported(ext.to_owned()));
        }
        let language = language.cloned().unwrap_or_default();
        if language.list_attributes.is_some() {
            return Err(Error::ListAttributes(ext.to_owned()));
        }
        if ext == "nim"
            && let Some(environments) = &language.environments
        {
            return Ok(Self::Nim {
                environments: environments.iter().map(NimEnvironment::new).collect(),
                list_dependencies: language.list_dependencies,
            });
        }
        if ext == "java"
            && !has_test_suffix(path)
            && language.compile.is_none()
            && language.execute.is_none()
        {
            return Ok(Self::JavaClass {
                list_dependencies: language.list_dependencies,
            });
        }
        Ok(Self::Templates {
            compile: language
                .compile
                .or_else(|| default_compile.flatten().map(str::to_owned)),
            execute: language
                .execute
                .or_else(|| default_execute.map(str::to_owned))
                .ok_or_else(|| Error::NoExecute(ext.to_owned()))?,
            list_dependencies: language.list_dependencies,
        })
    }

    /// Describes how to build and run files, to tell when it changes.
    #[must_use]
    pub fn settings(&self) -> String {
        match self {
            Self::Cpp(compilers) => compilers
                .iter()
                .map(|compiler| {
                    // The resolved path changes with the version on some systems, such as Nix.
                    let path = process::which(&compiler.cxx).and_then(|p| p.canonicalize().ok());
                    format!("{} {path:?} {:?}", compiler.cxx, compiler.flags)
                })
                .collect::<Vec<_>>()
                .join("; "),
            Self::Cargo => "cargo".to_owned(),
            Self::Nim { environments, .. } => format!("nim {environments:?}"),
            Self::JavaClass { .. } => "javac".to_owned(),
            Self::Templates {
                compile, execute, ..
            } => format!("{compile:?} {execute}"),
        }
    }

    /// Lists the targets of the file except for ignored ones.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or preprocessed, or if no Cargo target has it as its source.
    pub fn targets(&self, path: &Path, basedir: &Path) -> Result<Vec<Target<'_>>, Error> {
        let source = files::read(path)?;
        let comments = attributes::from_comments(&String::from_utf8_lossy(&source));

        let targets = match self {
            Self::Cargo => vec![Target {
                attributes: comments,
                builder: Builder::Cargo(CargoTarget::find(path)?),
                list_dependencies: None,
            }],
            Self::Nim {
                environments,
                list_dependencies,
            } => environments
                .iter()
                .map(|environment| Target {
                    attributes: comments.clone(),
                    builder: Builder::Nim(environment),
                    list_dependencies: list_dependencies.as_deref(),
                })
                .collect(),
            Self::JavaClass { list_dependencies } => vec![Target {
                attributes: comments,
                builder: Builder::JavaClass,
                list_dependencies: list_dependencies.as_deref(),
            }],
            Self::Templates {
                compile,
                execute,
                list_dependencies,
            } => vec![Target {
                attributes: comments,
                builder: Builder::Templates {
                    compile: compile.as_deref(),
                    execute,
                },
                list_dependencies: list_dependencies.as_deref(),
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
                        list_dependencies: None,
                    })
                })
                .collect::<Result<_, Error>>()?,
        };
        Ok(targets.into_iter().filter(|t| !t.is_ignored()).collect())
    }
}

impl Target<'_> {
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
        match &self.builder {
            Builder::Cpp(compiler) => {
                let mut argv = compiler.base_command(basedir);
                argv.extend(["-o".into(), executable(tempdir), display(path)]);
                Ok(Some(argv))
            }
            Builder::Cargo(target) => Ok(Some(target.build_command())),
            Builder::Nim(environment) => Ok(Some(environment.command(path, tempdir))),
            Builder::JavaClass => Ok(Some(vec![
                "javac".into(),
                "-d".into(),
                display(tempdir),
                "-sourcepath".into(),
                display(basedir),
                display(path),
            ])),
            Builder::Templates { compile, .. } => compile
                .map(|template| expand(template, path, basedir, tempdir))
                .transpose(),
        }
    }

    /// Returns the command to run the program that [`Target::compile_command`] builds.
    ///
    /// # Errors
    ///
    /// Fails if the command template is malformed or has unknown placeholders.
    pub fn execute_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Vec<String>, Error> {
        match &self.builder {
            Builder::Cpp(_) | Builder::Nim(_) => Ok(vec![executable(tempdir)]),
            Builder::JavaClass => Ok(vec![
                "java".into(),
                "-cp".into(),
                class_path(tempdir)?,
                class_name(path, basedir),
            ]),
            Builder::Cargo(target) => Ok(vec![target.executable.clone()]),
            Builder::Templates { execute, .. } => expand(execute, path, basedir, tempdir),
        }
    }

    /// Lists files that affect the result, other than the file itself.
    ///
    /// # Errors
    ///
    /// Fails if the command that lists the files fails, or if a directory cannot be read.
    pub fn dependencies(&self, path: &Path, basedir: &Path) -> Result<Vec<PathBuf>, Error> {
        let list = |filter: &dyn Fn(&Path) -> bool| {
            let files = files::list(basedir, filter)?;
            Ok(files.iter().map(|file| basedir.join(file)).collect())
        };
        if let Some(template) = self.list_dependencies {
            let output = process::output(&expand(template, path, basedir, Path::new(""))?)?;
            return Ok(output.lines().map(PathBuf::from).collect());
        }
        match &self.builder {
            Builder::Cpp(compiler) => compiler.dependencies(path, basedir),
            Builder::Cargo(_) => list(&|file| {
                extension(file) == Some("rs")
                    || file.ends_with("Cargo.toml")
                    || file.ends_with("Cargo.lock")
            }),
            // We don't know what the file imports, so any file of the language may matter.
            Builder::Nim(_) | Builder::JavaClass | Builder::Templates { .. } => {
                list(&|file| is_same_language(extension(file), extension(path)))
            }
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

/// The Cargo target whose main source file is a verification file.
#[derive(Debug)]
struct CargoTarget {
    manifest: String,
    option: &'static str,
    name: String,
    executable: String,
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    target_directory: PathBuf,
}

#[derive(Deserialize)]
struct Package {
    manifest_path: String,
    targets: Vec<MetadataTarget>,
}

#[derive(Deserialize)]
struct MetadataTarget {
    name: String,
    kind: Vec<String>,
    src_path: PathBuf,
}

impl CargoTarget {
    fn find(path: &Path) -> Result<Self, Error> {
        // Cargo prints paths without the `\\?\` prefix of Windows.
        let path = dunce::canonicalize(path).map_err(files::Error::read(path))?;
        let manifest = path
            .ancestors()
            .map(|dir| dir.join("Cargo.toml"))
            .find(|manifest| manifest.is_file())
            .ok_or(Error::NoManifest)?;
        let metadata = process::output(&[
            "cargo".into(),
            "metadata".into(),
            "--no-deps".into(),
            "--format-version=1".into(),
            "--manifest-path".into(),
            display(&manifest),
        ])?;
        Self::from_metadata(&metadata, &path)
    }

    fn from_metadata(metadata: &str, path: &Path) -> Result<Self, Error> {
        let metadata: Metadata = serde_json::from_str(metadata)?;
        for package in metadata.packages {
            for target in package.targets {
                let (option, dir) = match target.kind.first().map(String::as_str) {
                    Some("bin") => ("--bin", "release"),
                    Some("example") => ("--example", "release/examples"),
                    _ => continue,
                };
                if target.src_path == path {
                    return Ok(Self {
                        manifest: package.manifest_path,
                        option,
                        executable: display(
                            &metadata.target_directory.join(dir).join(&target.name),
                        ),
                        name: target.name,
                    });
                }
            }
        }
        Err(Error::NotCargoTarget(path.to_owned()))
    }

    fn build_command(&self) -> Vec<String> {
        vec![
            "cargo".into(),
            "build".into(),
            "--release".into(),
            "--manifest-path".into(),
            self.manifest.clone(),
            self.option.into(),
            self.name.clone(),
        ]
    }
}

impl NimEnvironment {
    fn new(config: &EnvironmentConfig) -> Self {
        let default_flags = || vec!["-d:release".into(), "--hints:off".into()];
        Self {
            compile_to: config.compile_to.clone().unwrap_or_else(|| "cpp".into()),
            flags: config.nimflags.clone().unwrap_or_else(default_flags),
        }
    }

    fn command(&self, path: &Path, tempdir: &Path) -> Vec<String> {
        let mut argv = vec![
            "nim".into(),
            self.compile_to.clone(),
            "-p:.".into(),
            format!("-o:{}", executable(tempdir)),
            format!("--nimcache:{}", display(&tempdir.join("nimcache"))),
        ];
        argv.extend_from_slice(&self.flags);
        argv.push(display(path));
        argv
    }
}

/// Puts compiled classes before what the user has in `$CLASSPATH`.
fn class_path(classes: &Path) -> Result<String, env::JoinPathsError> {
    let inherited = env::var_os("CLASSPATH").unwrap_or_default();
    let inherited = env::split_paths(&inherited).filter(|path| !path.as_os_str().is_empty());
    let paths = std::iter::once(classes.to_owned()).chain(inherited);
    Ok(env::join_paths(paths)?.to_string_lossy().into_owned())
}

/// Derives the name of a class from its path, as in `a/b/C.java` for `a.b.C`.
fn class_name(path: &Path, basedir: &Path) -> String {
    let path = path.strip_prefix(basedir).unwrap_or(path);
    let names: Vec<_> = path
        .with_extension("")
        .components()
        .filter(|component| *component != Component::CurDir)
        .map(|component| component.as_os_str().to_string_lossy().into_owned())
        .collect();
    names.join(".")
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

    fn dependencies(&self, path: &Path, basedir: &Path) -> Result<Vec<PathBuf>, Error> {
        let mut argv = self.base_command(basedir);
        argv.extend(["-MM".into(), display(path)]);
        let mut files = parse_make_rule(&process::output(&argv)?)?;
        // The compiler may be a script in the repository.
        if self.cxx.contains('/') && Path::new(&self.cxx).is_relative() {
            files.push(PathBuf::from(&self.cxx));
        }
        Ok(files)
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

/// Lists the prerequisites of a rule that a compiler prints with `-MM`.
fn parse_make_rule(rule: &str) -> Result<Vec<PathBuf>, Error> {
    let (_, files) = rule.split_once(": ").ok_or(Error::NoDependencies)?;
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

fn script(extension: &str) -> Option<(Option<&'static str>, &'static str)> {
    SCRIPTS
        .iter()
        .find(|(e, ..)| *e == extension)
        .map(|&(_, compile, execute)| (compile, execute))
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

/// Splits a command template into words and fills in the placeholders.
///
/// Splitting comes first so that a path with spaces stays one argument.
fn expand(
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

fn executable(tempdir: &Path) -> String {
    display(&tempdir.join("a.out"))
}

/// Tells whether files with the extensions may import each other.
fn is_same_language(a: Option<&str>, b: Option<&str>) -> bool {
    let is_ruby = |extension| matches!(extension, Some("rb" | "ruby"));
    a == b || (is_ruby(a) && is_ruby(b))
}

/// Tells whether the name is like `a.test.cpp`.
fn has_test_suffix(path: &Path) -> bool {
    path.file_name()
        .is_some_and(|name| name.to_string_lossy().contains(".test."))
}

fn extension(path: &Path) -> Option<&str> {
    path.extension()?.to_str()
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests;
