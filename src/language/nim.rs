//! Nim with configured environments. Without them, it is built by command templates.

use std::path::Path;

use super::{Builder, Error, Toolchain, display, executable};
use crate::{attributes::Attributes, config::EnvironmentConfig};

pub(super) struct Nim {
    environments: Vec<NimEnvironment>,
}

// The records of verified files have its `Debug` output, so renaming it or a field outdates them.
#[derive(Debug, Clone)]
struct NimEnvironment {
    compile_to: String,
    flags: Vec<String>,
}

impl Nim {
    pub(super) fn new(environments: &[EnvironmentConfig]) -> Self {
        Self {
            environments: environments.iter().map(NimEnvironment::new).collect(),
        }
    }
}

impl Toolchain for Nim {
    fn settings(&self) -> String {
        format!("nim {:?}", self.environments)
    }

    fn builders(&self, _: &Path, _: &Attributes) -> Result<Vec<Box<dyn Builder>>, Error> {
        Ok(self
            .environments
            .iter()
            .map(|environment| Box::new(environment.clone()) as _)
            .collect())
    }
}

impl Builder for NimEnvironment {
    fn environment(&self) -> Option<&str> {
        Some(&self.compile_to)
    }

    fn compile_command(
        &self,
        path: &Path,
        _: &Path,
        tempdir: &Path,
    ) -> Result<Option<Vec<String>>, Error> {
        Ok(Some(self.command(path, tempdir)))
    }

    fn execute_command(&self, _: &Path, _: &Path, tempdir: &Path) -> Result<Vec<String>, Error> {
        Ok(vec![executable(tempdir)])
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
