use std::{
    collections::BTreeMap,
    env,
    fmt::Write as _,
    fs::{self, File},
    path::{Path, PathBuf},
    process::Stdio,
    sync::OnceLock,
};

use anyhow::{Context, Result, bail, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::Kind;
use crate::{
    case::{Case, Format},
    compare::crlf_to_lf,
    language::STACK_OPTIONS,
    parallel, paths, process,
    runner::CHECKER,
};

const REPOSITORY: &str = "https://github.com/yosupo06/library-checker-problems";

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

    pub(super) fn generate(&self, kind: Kind, dir: &Path, format: &Format) -> Result<()> {
        let repository = update_repository()?;
        let problem = find(repository, &self.id)?;
        generate(repository, &problem, kind, dir, format)
    }
}

/// Clones or updates the repository, once per run.
fn update_repository() -> Result<&'static Path> {
    static UPDATED: OnceLock<PathBuf> = OnceLock::new();
    if let Some(path) = UPDATED.get() {
        return Ok(path);
    }
    let path = paths::resolve(paths::LIBRARY_CHECKER)?;
    let target = path.display().to_string();
    if path.exists() {
        process::run(&["git", "-C", &target, "pull", "--quiet", "--ff-only"].map(str::to_owned))?;
    } else {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        process::run(
            &["git", "clone", "--quiet", "--depth=1", REPOSITORY, &target].map(str::to_owned),
        )?;
    }
    Ok(UPDATED.get_or_init(|| path))
}

fn find(repository: &Path, id: &str) -> Result<PathBuf> {
    fs::read_dir(repository)
        .with_context(|| format!("failed to read {}", repository.display()))?
        .filter_map(Result::ok)
        .map(|category| category.path().join(id))
        .find(|dir| dir.join("info.toml").is_file())
        .with_context(|| format!("problem {id} not found"))
}

fn generate(
    repository: &Path,
    problem: &Path,
    kind: Kind,
    dir: &Path,
    format: &Format,
) -> Result<()> {
    let info: Info = toml::from_str(&fs::read_to_string(problem.join("info.toml"))?)?;
    fs::write(problem.join("params.h"), params_header(&info.params)?)?;

    let tests: Vec<_> = info
        .tests
        .iter()
        .filter(|test| kind == Kind::System || test.name == "example.in")
        .collect();
    let build = tempfile::tempdir()?;
    let common = repository.join("common");
    let checker = info.checker.as_deref().unwrap_or("checker.cpp");
    let mut programs = vec![
        (
            problem.join("sol/correct.cpp"),
            build.path().join("correct"),
        ),
        (problem.join(checker), build.path().join(CHECKER)),
    ];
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
    .collect::<Result<()>>()?;

    let sources = sources(&tests, problem, build.path())?;
    let hashes: BTreeMap<String, String> =
        serde_json::from_slice(&fs::read(problem.join("hash.json"))?)?;
    eprintln!("generate: {} cases", sources.len());
    let solution = build.path().join("correct");
    parallel::map(&sources, parallel::default_jobs(), |source| {
        let case = source.generate(&solution)?;
        verify_hash(&hashes, &format!("{}.in", case.name), &case.input)?;
        verify_hash(&hashes, &format!("{}.out", case.name), &case.output)?;
        format.write(dir, &case)
    })
    .into_iter()
    .collect::<Result<()>>()?;
    fs::copy(build.path().join(CHECKER), dir.join(CHECKER))?;
    Ok(())
}

fn sources(tests: &[&Test], problem: &Path, build: &Path) -> Result<Vec<Source>> {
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
                _ => bail!("unknown type of generator: {}", test.name),
            };
            sources.push(Source { name, generator });
        }
    }
    Ok(sources)
}

impl Source {
    fn generate(&self, solution: &Path) -> Result<Case> {
        let input = match &self.generator {
            Generator::File(path) => {
                fs::read(path).with_context(|| format!("failed to read {}", path.display()))?
            }
            Generator::Program { path, seed } => run(
                &[path.display().to_string(), seed.to_string()],
                Stdio::null(),
            )?,
        };
        let mut file = tempfile::NamedTempFile::new()?;
        std::io::Write::write_all(&mut file, &input)?;
        let output = run(
            &[solution.display().to_string()],
            File::open(file.path())?.into(),
        )?;
        Ok(Case {
            name: self.name.clone(),
            // C and Git write CRLF on Windows, while the hashes are of LF.
            input: crlf_to_lf(&input),
            output: crlf_to_lf(&output),
        })
    }
}

fn run(argv: &[String], stdin: Stdio) -> Result<Vec<u8>> {
    let execution = process::execute(argv, stdin, None)?;
    ensure!(
        execution.succeeded(),
        "{} failed: {}",
        process::join(argv)?,
        execution.status
    );
    Ok(execution.stdout)
}

fn compile(source: &Path, target: &Path, common: &Path) -> Result<()> {
    let cxx = env::var("CXX").unwrap_or_else(|_| "g++".to_owned());
    let mut argv = process::split(&cxx)?;
    argv.extend(["-O2", "-std=c++17", "-w"].map(str::to_owned));
    argv.extend(STACK_OPTIONS.iter().map(|&option| option.to_owned()));
    argv.extend([
        "-I".to_owned(),
        common.display().to_string(),
        "-o".to_owned(),
        target.display().to_string(),
        source.display().to_string(),
    ]);
    process::output(&argv).map(drop)
}

/// Compares a file with its hash in the repository, to detect generators that depend on the
/// environment.
fn verify_hash(hashes: &BTreeMap<String, String>, file: &str, content: &[u8]) -> Result<()> {
    let expected = hashes
        .get(file)
        .with_context(|| format!("no hash for {file}"))?;
    let actual = format!("{:x}", Sha256::digest(content));
    ensure!(
        *expected == actual,
        "generated {file} differs from the official one"
    );
    Ok(())
}

fn params_header(params: &BTreeMap<String, toml::Value>) -> Result<String> {
    let mut header = String::new();
    for (key, value) in params {
        match value {
            toml::Value::Integer(value) => writeln!(header, "#define {key} (long long){value}")?,
            toml::Value::Float(value) => writeln!(header, "#define {key} {value:?}")?,
            toml::Value::String(value) => writeln!(header, "#define {key} \"{value}\"")?,
            _ => bail!("unsupported type of parameter: {key}"),
        }
    }
    Ok(header)
}

#[cfg(test)]
mod tests;
