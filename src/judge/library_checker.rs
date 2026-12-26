use std::{
    collections::BTreeMap,
    env,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Mutex, PoisonError},
};

use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;

use super::Kind;
use crate::{
    case::{self, Case, Format},
    compare::crlf_to_lf,
    error::Chain,
    etiquette::LIBRARY_CHECKER_INTERVAL,
    files,
    language::stack_options,
    parallel,
    paths::{self, UnknownHome},
    process,
    runner::CHECKER,
    style,
};

const REPOSITORY: &str = "https://github.com/yosupo06/library-checker-problems";

#[derive(Debug, Error)]
pub enum Error {
    #[error("problem {0} not found")]
    NotFound(String),
    #[error("failed to parse {}", path.display())]
    Info {
        path: PathBuf,
        source: Box<toml::de::Error>,
    },
    #[error("failed to parse {}", path.display())]
    Hashes {
        path: PathBuf,
        source: serde_json::Error,
    },
    #[error("unknown type of generator: {0}")]
    UnknownGenerator(String),
    #[error("unsupported type of parameter: {0}")]
    UnsupportedParameter(String),
    #[error("no hash for {0}")]
    NoHash(String),
    #[error("generated {0} differs from the official one")]
    HashMismatch(String),
    #[error(transparent)]
    UnknownHome(#[from] UnknownHome),
    #[error(transparent)]
    Case(#[from] case::Error),
    #[error(transparent)]
    File(#[from] files::Error),
    #[error(transparent)]
    Process(#[from] process::Error),
}

/// A problem on [Library Checker](https://judge.yosupo.jp).
///
/// Its test cases are generated from the public repository of the problems.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub id: String,
}

#[derive(Debug, Deserialize)]
struct Info {
    tests: Vec<Test>,
    #[serde(default)]
    params: BTreeMap<String, toml::Value>,
    checker: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Test {
    name: String,
    number: usize,
}

/// A step to produce one input file.
struct Source {
    name: String,
    generator: Generator,
}

enum Generator {
    File(PathBuf),
    Program { path: PathBuf, seed: usize },
}

impl Problem {
    pub(super) fn from_path(path: &[&str]) -> Option<Self> {
        match path {
            ["problem", id] if id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') => {
                Some(Self {
                    id: (*id).to_owned(),
                })
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        format!("https://judge.yosupo.jp/problem/{}", self.id)
    }

    pub(super) fn generate(&self, kind: Kind, dir: &Path, format: &Format) -> Result<(), Error> {
        let (repository, problem) = self.locate()?;
        generate(&repository, &problem, kind, dir, format)
    }

    /// Identifies the test cases and the checker in the repository, to tell when they change.
    pub(super) fn version(&self) -> Result<String, Error> {
        version(&self.locate()?.1)
    }

    /// Returns the directories of the repository and the problem.
    fn locate(&self) -> Result<(PathBuf, PathBuf), Error> {
        let mut repository = update_repository(false)?;
        let problem = match find(&repository, &self.id) {
            // The problem may be new.
            Err(Error::NotFound(_)) => {
                repository = update_repository(true)?;
                find(&repository, &self.id)?
            }
            found => found?,
        };
        Ok((repository, problem))
    }
}

/// Clones the repository if it is missing. Otherwise updates it if it is old or `is_outdated`, at
/// most once per run, and falls back to the old one without a connection.
pub(super) fn update_repository(is_outdated: bool) -> Result<PathBuf, Error> {
    static UPDATED: Mutex<bool> = Mutex::new(false);
    let mut updated = UPDATED.lock().unwrap_or_else(PoisonError::into_inner);
    let path = paths::resolve(paths::LIBRARY_CHECKER)?;
    let target = path.display().to_string();
    let git = process::git().unwrap_or_else(|| "git".to_owned());
    if !path.exists() {
        files::create_parent(&path)?;
        process::run_attached(
            &[&git, "clone", "--quiet", "--depth=1", REPOSITORY, &target].map(str::to_owned),
        )?;
        *updated = true;
    } else if !*updated && (is_outdated || is_old(&path)) {
        *updated = true;
        let pull = [&git, "-C", &target, "pull", "--quiet", "--ff-only"].map(str::to_owned);
        if let Err(e) = process::run_attached(&pull) {
            eprintln!(
                "warning: the problems of Library Checker may be outdated: {}",
                style::code_stderr(&Chain(&e).to_string())
            );
        }
    }
    drop(updated);
    Ok(path)
}

/// Tells whether the last update of the repository was long ago or failed.
fn is_old(repository: &Path) -> bool {
    let git = repository.join(".git");
    // Fetching empties this file first. It doesn't exist before the first update.
    let last_update = match git.join("FETCH_HEAD").metadata() {
        Ok(metadata) if metadata.len() == 0 => return true,
        Ok(metadata) => metadata.modified(),
        Err(_) => git.join("HEAD").metadata().and_then(|m| m.modified()),
    };
    // A time in the future is not old.
    last_update.map_or(true, |time| {
        time.elapsed()
            .is_ok_and(|elapsed| elapsed >= LIBRARY_CHECKER_INTERVAL)
    })
}

fn version(problem: &Path) -> Result<String, Error> {
    let mut hasher = Sha256::new();
    for path in [
        problem.join("hash.json"),
        problem.join(read_info(problem)?.checker()),
    ] {
        hasher.update(Sha256::digest(files::read(&path)?));
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn read_info(problem: &Path) -> Result<Info, Error> {
    let path = problem.join("info.toml");
    toml::from_str(&files::read_to_string(&path)?).map_err(|e| Error::Info {
        path,
        source: e.into(),
    })
}

impl Info {
    fn checker(&self) -> &str {
        self.checker.as_deref().unwrap_or("checker.cpp")
    }
}

fn find(repository: &Path, id: &str) -> Result<PathBuf, Error> {
    files::entries(repository)?
        .iter()
        .map(|category| category.path().join(id))
        .find(|dir| dir.join("info.toml").is_file())
        .ok_or_else(|| Error::NotFound(id.to_owned()))
}

fn generate(
    repository: &Path,
    problem: &Path,
    kind: Kind,
    dir: &Path,
    format: &Format,
) -> Result<(), Error> {
    let info = read_info(problem)?;
    files::write(&problem.join("params.h"), params_header(&info.params)?)?;

    let tests: Vec<_> = info
        .tests
        .iter()
        .filter(|test| kind == Kind::System || test.name == "example.in")
        .collect();
    let build = files::temporary_dir()?;
    let common = repository.join("common");
    let checker = Checker::new(&problem.join(info.checker()), &common)?;
    let mut programs = vec![(
        problem.join("sol/correct.cpp"),
        build.path().join("correct"),
    )];
    if !checker.restore(&build.path().join(CHECKER))? {
        programs.push((checker.source.clone(), build.path().join(CHECKER)));
    }
    for test in &tests {
        if let Some(stem) = test.name.strip_suffix(".cpp") {
            programs.push((
                problem.join("gen").join(&test.name),
                build.path().join(format!("gen-{stem}")),
            ));
        }
    }
    eprintln!("compile: {} programs", programs.len());
    parallel::map(&programs, parallel::default_jobs(), |(source, target)| {
        compile(source, target, &common)
    })
    .into_iter()
    .collect::<Result<(), _>>()?;
    checker.save(&build.path().join(CHECKER))?;

    let sources = sources(&tests, problem, build.path())?;
    let path = problem.join("hash.json");
    let hashes: BTreeMap<String, String> = serde_json::from_slice(&files::read(&path)?)
        .map_err(|source| Error::Hashes { path, source })?;
    eprintln!("generate: {} cases", sources.len());
    let solution = build.path().join("correct");
    parallel::map(&sources, parallel::default_jobs(), |source| {
        let case = source.generate(&solution)?;
        verify_hash(&hashes, &format!("{}.in", case.name), &case.input)?;
        verify_hash(&hashes, &format!("{}.out", case.name), &case.output)?;
        Ok::<_, Error>(format.write(dir, &case)?)
    })
    .into_iter()
    .collect::<Result<(), _>>()?;
    Ok(files::copy(
        &build.path().join(CHECKER),
        &dir.join(CHECKER),
    )?)
}

fn sources(tests: &[&Test], problem: &Path, build: &Path) -> Result<Vec<Source>, Error> {
    let mut sources = vec![];
    for test in tests {
        for i in 0..test.number {
            let (stem, extension) = test.name.rsplit_once('.').unwrap_or((&test.name, ""));
            let name = format!("{stem}_{i:02}");
            let generator = match extension {
                "in" => Generator::File(problem.join("gen").join(format!("{name}.in"))),
                "cpp" => Generator::Program {
                    path: build.join(format!("gen-{stem}")),
                    seed: i,
                },
                _ => return Err(Error::UnknownGenerator(test.name.clone())),
            };
            sources.push(Source { name, generator });
        }
    }
    Ok(sources)
}

impl Source {
    fn generate(&self, solution: &Path) -> Result<Case, Error> {
        let input = match &self.generator {
            Generator::File(path) => files::read(path)?,
            Generator::Program { path, seed } => process::capture(
                &[path.display().to_string(), seed.to_string()],
                Stdio::null(),
                None,
            )?,
        };
        let file = files::temporary(&input)?;
        let output = process::capture(
            &[solution.display().to_string()],
            files::open(file.path())?.into(),
            None,
        )?;
        Ok(Case {
            name: self.name.clone(),
            // C and Git write CRLF on Windows, while the hashes are of LF.
            input: crlf_to_lf(&input),
            output: crlf_to_lf(&output),
        })
    }
}

/// A checker, whose program is kept for other problems with the same one.
struct Checker {
    source: PathBuf,
    /// Where the program is kept, unless it depends on the problem.
    saved: Option<PathBuf>,
}

impl Checker {
    fn new(source: &Path, common: &Path) -> Result<Self, Error> {
        let content = files::read(source)?;
        let saved = if String::from_utf8_lossy(&content).contains("params.h") {
            None
        } else {
            let command = compile_command(Path::new(""), Path::new(""), common)?;
            let compiler = process::which(&command[0]).and_then(|path| path.canonicalize().ok());
            let mut hasher = Sha256::new();
            for part in [
                &content,
                &files::read(&common.join("testlib.h"))?,
                format!("{command:?} {compiler:?}").as_bytes(),
            ] {
                hasher.update(Sha256::digest(part));
            }
            let name = format!("{:x}{}", hasher.finalize(), env::consts::EXE_SUFFIX);
            Some(paths::resolve(paths::CHECKERS)?.join(name))
        };
        Ok(Self {
            source: source.to_owned(),
            saved,
        })
    }

    /// Copies the program to the path if it was saved before.
    fn restore(&self, target: &Path) -> Result<bool, files::Error> {
        match &self.saved {
            Some(saved) if saved.is_file() => files::copy(saved, target).map(|()| true),
            _ => Ok(false),
        }
    }

    fn save(&self, program: &Path) -> Result<(), files::Error> {
        match &self.saved {
            Some(saved) if !saved.is_file() => files::copy_atomically(program, saved),
            _ => Ok(()),
        }
    }
}

fn compile(source: &Path, target: &Path, common: &Path) -> Result<(), process::Error> {
    process::output(&compile_command(source, target, common)?).map(drop)
}

fn compile_command(
    source: &Path,
    target: &Path,
    common: &Path,
) -> Result<Vec<String>, process::Error> {
    let cxx = env::var("CXX").unwrap_or_else(|_| "g++".to_owned());
    let mut argv = process::split(&cxx)?;
    let stack_options = stack_options(&argv[0]);
    argv.extend(["-O2", "-std=c++17", "-w"].map(str::to_owned));
    argv.extend(stack_options.iter().map(|&option| option.to_owned()));
    argv.extend([
        "-I".to_owned(),
        common.display().to_string(),
        "-o".to_owned(),
        target.display().to_string(),
        source.display().to_string(),
    ]);
    Ok(argv)
}

/// Compares a file with its hash in the repository, to detect generators that depend on the
/// environment.
fn verify_hash(hashes: &BTreeMap<String, String>, file: &str, content: &[u8]) -> Result<(), Error> {
    let expected = hashes
        .get(file)
        .ok_or_else(|| Error::NoHash(file.to_owned()))?;
    let actual = format!("{:x}", Sha256::digest(content));
    if *expected == actual {
        Ok(())
    } else {
        Err(Error::HashMismatch(file.to_owned()))
    }
}

fn params_header(params: &BTreeMap<String, toml::Value>) -> Result<String, Error> {
    params
        .iter()
        .map(|(key, value)| match value {
            toml::Value::Integer(value) => Ok(format!("#define {key} (long long){value}\n")),
            toml::Value::Float(value) => Ok(format!("#define {key} {value:?}\n")),
            toml::Value::String(value) => Ok(format!("#define {key} \"{value}\"\n")),
            _ => Err(Error::UnsupportedParameter(key.clone())),
        })
        .collect()
}

#[cfg(test)]
mod tests;
