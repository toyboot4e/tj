use super::{super::commands::Commands, *};
use crate::files;

fn find(dependencies: Dependencies, path: &str) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    let basedir = dir.path().join("verify");
    for name in [
        "src/lib.hs",
        "src/lib.rs",
        "verify/Cargo.lock",
        "verify/Cargo.toml",
        "verify/README.md",
        "verify/a.test.hs",
        "verify/src/b.hs",
        "verify/src/main.rs",
    ] {
        files::write(&dir.path().join(name), "").unwrap();
    }
    let found = dependencies
        .find(&Commands::default(), Path::new(path), &basedir)
        .unwrap();
    let relative = |file: &PathBuf| {
        let file = file.strip_prefix(&basedir).unwrap();
        file.display().to_string().replace('\\', "/")
    };
    found.iter().map(relative).collect()
}

#[test]
fn files_of_the_language_are_dependencies() {
    let found = find(Dependencies::SameLanguage, "a.test.hs");
    assert_eq!(found, ["a.test.hs", "src/b.hs"]);
}

#[test]
fn cargo_dependencies() {
    let found = find(Dependencies::Cargo, "src/main.rs");
    assert_eq!(found, ["Cargo.lock", "Cargo.toml", "src/main.rs"]);
}

#[test]
fn only_compilers_tell_dependencies() {
    let builder = Commands::default();
    let found = Dependencies::Compiler.find(&builder, Path::new("a.cpp"), Path::new("."));
    assert!(matches!(found, Err(Error::NoDependencies)));
}
