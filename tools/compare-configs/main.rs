//! Prints how `tj` would verify the files of projects, for `compare.py`.

use std::{
    collections::BTreeMap,
    env,
    error::Error,
    io,
    path::{Path, PathBuf},
};

use serde::Serialize;
use tj::{
    config::Config,
    language::{Language, Target},
    verify,
};

#[derive(Serialize)]
struct File {
    is_found: bool,
    /// `None` if the file cannot be verified.
    targets: Option<Vec<Plan>>,
}

#[derive(Serialize)]
struct Plan {
    problem: Option<String>,
    error: Option<String>,
    compile: Option<Vec<String>>,
    execute: Vec<String>,
    dependencies: Option<Vec<PathBuf>>,
}

/// Reads the directories of projects, each with the files to look at.
fn main() -> Result<(), Box<dyn Error>> {
    let projects: Vec<(PathBuf, Vec<PathBuf>)> = serde_json::from_reader(io::stdin().lock())?;
    let results = projects
        .iter()
        .map(|(directory, paths)| {
            env::set_current_dir(directory)?;
            let basedir = env::current_dir()?;
            Ok(Config::load(None)
                .ok()
                .map(|config| look_at(&config, paths, &basedir)))
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;
    println!("{}", serde_json::to_string(&results)?);
    Ok(())
}

fn look_at<'a>(
    config: &Config,
    paths: &'a [PathBuf],
    basedir: &Path,
) -> Result<BTreeMap<&'a Path, File>, String> {
    let found = verify::find_files(config, Path::new(".")).map_err(|e| e.to_string())?;
    let is_found = |path: &Path| {
        found
            .iter()
            .any(|f| f.strip_prefix(".").unwrap_or(f) == path)
    };
    Ok(paths
        .iter()
        .map(|path| {
            let file = File {
                is_found: is_found(path),
                targets: plans(config, path, basedir).ok(),
            };
            (path.as_path(), file)
        })
        .collect())
}

fn plans(config: &Config, path: &Path, basedir: &Path) -> Result<Vec<Plan>, Box<dyn Error>> {
    let language = Language::detect(config, path)?;
    let targets = language.targets(path, basedir)?;
    targets
        .iter()
        .map(|target| plan(target, path, basedir))
        .collect()
}

fn plan(target: &Target<'_>, path: &Path, basedir: &Path) -> Result<Plan, Box<dyn Error>> {
    let tempdir = Path::new(".temp");
    Ok(Plan {
        problem: target.attributes.get("PROBLEM").cloned(),
        error: target.attributes.get("ERROR").cloned(),
        compile: target.compile_command(path, basedir, tempdir)?,
        execute: target.execute_command(path, basedir, tempdir)?,
        dependencies: target
            .dependencies(path, basedir)
            .ok()
            .map(|files| files.iter().map(|file| basedir.join(file)).collect()),
    })
}
