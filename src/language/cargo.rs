//! Binaries and examples of Cargo packages.

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Builder, Error, Toolchain, commands::Commands, display, extension, list_files};
use crate::{
    attributes::{self, Attributes},
    files, process,
};

pub(super) struct Cargo;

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

impl Toolchain for Cargo {
    fn settings(&self) -> String {
        "cargo".to_owned()
    }

    fn builders(&self, path: &Path, comments: &Attributes) -> Result<Vec<Box<dyn Builder>>, Error> {
        // Unit tests are often in libraries, which are not programs.
        if attributes::has_only_unit_tests(comments) {
            return Ok(vec![Box::new(Commands::default())]);
        }
        Ok(vec![Box::new(CargoTarget::find(path)?)])
    }
}

impl Builder for CargoTarget {
    fn compile_command(&self, _: &Path, _: &Path, _: &Path) -> Result<Option<Vec<String>>, Error> {
        Ok(Some(self.build_command()))
    }

    fn execute_command(&self, _: &Path, _: &Path, _: &Path) -> Result<Vec<String>, Error> {
        Ok(vec![self.executable.clone()])
    }

    fn dependencies(&self, _: &Path, basedir: &Path) -> Result<Vec<PathBuf>, Error> {
        list_files(basedir, |file| {
            extension(file) == Some("rs")
                || file.ends_with("Cargo.toml")
                || file.ends_with("Cargo.lock")
        })
    }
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

#[cfg(test)]
mod tests;
