//! Java classes, compiled with `javac`.

use std::{
    env,
    path::{Component, Path},
};

use super::{Builder, Error, Toolchain, display};
use crate::attributes::Attributes;

/// A class whose package matches its directory. No class can have the name of a `.test.java`
/// file, so the source launcher runs those.
#[derive(Clone, Copy)]
pub(super) struct JavaClass;

impl Toolchain for JavaClass {
    fn settings(&self) -> String {
        "javac".to_owned()
    }

    fn builders(&self, _: &Path, _: &Attributes) -> Result<Vec<Box<dyn Builder>>, Error> {
        Ok(vec![Box::new(*self)])
    }
}

impl Builder for JavaClass {
    fn compile_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Option<Vec<String>>, Error> {
        Ok(Some(vec![
            "javac".into(),
            "-d".into(),
            display(tempdir),
            "-sourcepath".into(),
            display(basedir),
            display(path),
        ]))
    }

    fn execute_command(
        &self,
        path: &Path,
        basedir: &Path,
        tempdir: &Path,
    ) -> Result<Vec<String>, Error> {
        Ok(vec![
            "java".into(),
            "-cp".into(),
            class_path(tempdir)?,
            class_name(path, basedir),
        ])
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
