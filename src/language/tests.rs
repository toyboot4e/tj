use std::{env, fs};

use super::*;
use crate::testing::stub;

fn detect(config: &str, path: &str) -> Result<Language, Error> {
    Language::detect(&toml::from_str(config).unwrap(), Path::new(path))
}

/// Writes a file and returns its targets.
fn targets(config: &str, dir: &Path, name: &str, content: &str) -> Result<Vec<Target>, Error> {
    let path = dir.join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, content).unwrap();
    detect(config, name)?.targets(&path, dir)
}

/// Returns the commands to compile and execute a file with each environment.
fn commands(config: &str, name: &str) -> Vec<(Vec<String>, Vec<String>)> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    let shorten = |argv: Vec<String>| {
        let base = display(dir.path());
        argv.iter()
            .map(|word| word.replace(&base, "base").replace('\\', "/"))
            .collect()
    };
    let temp = Path::new("temp");
    targets(config, dir.path(), name, "")
        .unwrap()
        .iter()
        .map(|target| {
            let compile = target.compile_command(&path, dir.path(), temp).unwrap();
            let execute = target.execute_command(&path, dir.path(), temp).unwrap();
            (shorten(compile.unwrap_or_default()), shorten(execute))
        })
        .collect()
}

#[test]
fn incomplete_settings_are_errors() {
    for (config, path) in [
        ("", "a.test.unknown"),
        ("", "Makefile"),
        ("[languages.xyz]\ncompile = 'x'", "a.test.xyz"),
        ("[languages.cpp]\nexecute = 'x'", "a.test.cpp"),
        ("[languages.cpp]\nenvironments = []", "a.test.cpp"),
        ("[[languages.cpp.environments]]", "a.test.cpp"),
        ("[languages.py]\nlist_attributes = 'x'", "a.test.py"),
    ] {
        assert!(detect(config, path).is_err(), "{config} {path}");
    }
}

#[test]
fn scripts_run_without_settings() {
    for name in ["a.test.py", "a.test.rb", "a.test.ruby"] {
        let (compile, execute) = commands("", name).remove(0);
        assert_eq!(compile, Vec::<String>::new(), "{name}");
        assert_eq!(execute.last(), Some(&format!("base/{name}")));
    }
    assert_eq!(commands("", "a.test.ruby")[0].1[0], "ruby");
}

#[test]
fn templates() {
    let config = "[languages.x]\ncompile = \"cc {path} -o '{tempdir}/a.out' {{x}} -I{basedir}\"\n\
                  execute = \"'{tempdir}/a.out' 'a b'\"";
    let (compile, execute) = commands(config, "a b.test.x").remove(0);
    let expected = ["cc", "base/a b.test.x", "-o", "temp/a.out", "{x}", "-Ibase"];
    assert_eq!(compile, expected);
    assert_eq!(execute, ["temp/a.out", "a b"]);

    let dir = tempfile::tempdir().unwrap();
    for template in ["cc {unknown}", "cc {path", "cc 'x", ""] {
        let config = format!("[languages.x]\nexecute = {template:?}");
        let target = targets(&config, dir.path(), "a.test.x", "")
            .unwrap()
            .remove(0);
        let argv = target.execute_command(Path::new("a.test.x"), dir.path(), dir.path());
        assert!(argv.is_err(), "{template}");
    }
}

#[test]
fn cargo_libraries_are_not_programs() {
    let dir = tempfile::tempdir().unwrap();
    let error = |content| {
        targets("", dir.path(), "src/lib.rs", content)
            .err()
            .map(|e| e.to_string())
    };
    fs::write(
        dir.path().join("Cargo.toml"),
        "[package]\nname = 'x'\nedition = '2024'\n",
    )
    .unwrap();
    let found = error("").unwrap();
    assert!(found.ends_with("is not a binary or an example"), "{found}");
    assert_eq!(error("// competitive-verifier: UNITTEST X"), None);
}

#[test]
fn compilers_ignore_files() {
    let dir = tempfile::tempdir().unwrap();
    for (cxx, attribute, expected) in [
        ("/usr/bin/g++-12", "IGNORE_IF_GCC", true),
        ("/usr/bin/g++-12", "IGNORE_IF_CLANG", false),
        ("clang++", "IGNORE_IF_CLANG", true),
        ("clang++", "IGNORE_IF_GCC", false),
        ("clang++", "IGNORE", true),
        ("c++", "IGNORE_IF_GCC", false),
        ("c++", "IGNORE_IF_CLANG", false),
    ] {
        let config = format!("[[languages.cpp.environments]]\nCXX = '{cxx}'\nCXXFLAGS = []");
        let content = format!("// verification-helper: {attribute}\n");
        let targets = targets(&config, dir.path(), "a.test.cpp", &content).unwrap();
        assert_eq!(targets.is_empty(), expected, "{cxx} {attribute}");
    }
}

/// Returns what a file depends on among `files`, relative to their directory.
fn dependencies(config: &str, name: &str, files: &[&str]) -> Vec<String> {
    let dir = tempfile::tempdir().unwrap();
    for file in files {
        files::write(&dir.path().join(file), "").unwrap();
    }
    // Cargo is not needed for this.
    let content = "// competitive-verifier: UNITTEST X\n";
    let target = targets(config, dir.path(), name, content)
        .unwrap()
        .remove(0);
    let found = target.dependencies(&dir.path().join(name), dir.path());
    let relative = |path: &PathBuf| {
        let path = path.strip_prefix(dir.path()).unwrap();
        display(path).replace('\\', "/")
    };
    found.unwrap().iter().map(relative).collect()
}

#[test]
fn files_of_the_language_are_dependencies() {
    let files = ["README.md", "b.py", "src/b.rb", "src/c.ruby", "src/d.xyz"];
    let found = dependencies("", "a.test.rb", &files);
    assert_eq!(found, ["a.test.rb", "src/b.rb", "src/c.ruby"]);
    let custom = "[languages.xyz]\nexecute = 'x'";
    let found = dependencies(custom, "a.test.xyz", &files);
    assert_eq!(found, ["a.test.xyz", "src/d.xyz"]);
}

#[test]
fn cargo_dependencies() {
    let files = ["Cargo.lock", "Cargo.toml", "README.md", "src/lib.rs"];
    let found = dependencies("", "src/main.rs", &files);
    assert_eq!(
        found,
        ["Cargo.lock", "Cargo.toml", "src/lib.rs", "src/main.rs"]
    );
    // A configured language has nothing to do with Cargo.
    let config = "[languages.rs]\nexecute = 'x'";
    let found = dependencies(config, "src/main.rs", &files);
    assert_eq!(found, ["src/lib.rs", "src/main.rs"]);
}

#[test]
fn compilers_tell_dependencies() {
    let dir = tempfile::tempdir().unwrap();
    let dependencies = |rule: &str| {
        let cxx = stub("").remove(0);
        let config = format!(
            "[[languages.cpp.environments]]\nCXX = '{cxx}'\n\
             CXXFLAGS = ['print', {rule:?}, 'exit', '0']"
        );
        let content = "// verification-helper: STANDALONE\n";
        let target = targets(&config, dir.path(), "a.test.cpp", content)
            .unwrap()
            .remove(0);
        target.dependencies(Path::new("a.test.cpp"), dir.path())
    };
    let rule = "a.o: a.test.cpp \\\n  lib/b.hpp dir\\ with\\ space/c.hpp \\\n d$$\\#.hpp\n";
    let expected = ["a.test.cpp", "lib/b.hpp", "dir with space/c.hpp", "d$#.hpp"];
    assert_eq!(dependencies(rule).unwrap(), expected.map(PathBuf::from));
    let rule = "a.o: a.test.cpp C:\\lib\\b.hpp \\\r\n C:/c.hpp\r\n";
    let expected = ["a.test.cpp", r"C:\lib\b.hpp", "C:/c.hpp"];
    assert_eq!(dependencies(rule).unwrap(), expected.map(PathBuf::from));
    assert!(dependencies("").is_err());
}

#[test]
fn names_of_languages_are_unique() {
    let descriptions = descriptions();
    for description in &descriptions {
        for name in description.aliases.iter().chain([&description.name]) {
            let found = descriptions.iter().filter(|d| d.has_name(name));
            assert_eq!(found.count(), 1, "{name}");
        }
    }
}

#[test]
fn settings_tell_languages_apart() {
    let settings = |config: &str, path: &str| detect(config, path).unwrap().settings();
    let cpp = |flag: &str| {
        let config = format!("[[languages.cpp.environments]]\nCXX = 'x'\nCXXFLAGS = ['{flag}']");
        settings(&config, "a.test.cpp")
    };
    assert_ne!(cpp("-O1"), cpp("-O2"));
    let nim = |flag: &str| {
        let config = format!("[[languages.nim.environments]]\nNIMFLAGS = ['{flag}']");
        settings(&config, "a.test.nim")
    };
    assert_ne!(nim("-d:x"), nim("-d:y"));
    assert_ne!(settings("", "a.test.py"), settings("", "a.test.rb"));
    assert_ne!(settings("", "a.test.rs"), settings("", "a_test.java"));
}

#[test]
fn settings_under_names_of_languages() {
    for (config, path, expected) in [
        ("[languages.haskell]\nexecute = 'x'", "a.test.hs", "x"),
        ("[languages.hs]\nexecute = 'x'", "a.test.hs", "x"),
        ("[languages.ruby]\nexecute = 'x'", "a.test.rb", "x"),
        (
            "[languages.ruby]\nexecute = 'x'\n[languages.rb]\nexecute = 'y'",
            "a.test.rb",
            "y",
        ),
    ] {
        assert_eq!(commands(config, path)[0].1, [expected], "{config}");
    }
}

#[test]
fn nim_environments() {
    let config = "[[languages.nim.environments]]\ncompile_to = 'c'\nNIMFLAGS = ['-d:x y']\n\
                  [[languages.nim.environments]]\n";
    let found = commands(config, "a_test.nim");
    let compile: Vec<_> = found.iter().map(|(compile, _)| compile).collect();
    assert_eq!(compile.len(), 2);
    assert_eq!(compile[0][..3], ["nim", "c", "-p:."]);
    assert!(compile[0].contains(&"-d:x y".to_owned()));
    assert_eq!(compile[1][..3], ["nim", "cpp", "-p:."]);
    assert!(compile[1].contains(&"-d:release".to_owned()));
    // What runs is what the compiler creates.
    for (compile, execute) in &found {
        assert_eq!(execute.len(), 1);
        assert!(compile.contains(&format!("-o:{}", execute[0])));
    }
}

#[test]
fn nim_without_environments() {
    let (compile, execute) = commands("", "a_test.nim").remove(0);
    assert_eq!(compile[..2], ["nim", "cpp"]);
    assert_eq!(execute.len(), 1);
    assert!(compile.contains(&format!("-o:{}", execute[0])));
}

#[test]
fn environments_have_names_if_there_can_be_several() {
    let nim = "[[languages.nim.environments]]\ncompile_to = 'c'\n[[languages.nim.environments]]\n";
    let cpp = "[[languages.cpp.environments]]\nCXX = '/bin/g++'\nCXXFLAGS = []\n";
    let dir = tempfile::tempdir().unwrap();
    for (config, name, expected) in [
        (nim, "a.test.nim", &[Some("c"), Some("cpp")][..]),
        (cpp, "a.test.cpp", &[Some("g++")]),
        ("", "a.test.py", &[None]),
    ] {
        let content = "// verification-helper: STANDALONE\n";
        let targets = targets(config, dir.path(), name, content).unwrap();
        let found: Vec<_> = targets.iter().map(Target::environment).collect();
        assert_eq!(found, expected, "{name}");
    }
}

#[test]
fn java_classes() {
    let (compile, execute) = commands("", "a/b/C_test.java").remove(0);
    assert_eq!(compile[..3], ["javac", "-d", "temp"]);
    assert_eq!(execute.last().unwrap(), "a.b.C_test");
    let class_path: Vec<_> = env::split_paths(&execute[2]).collect();
    assert_eq!(class_path[0], Path::new("temp"));
    assert!(class_path.iter().all(|path| !path.as_os_str().is_empty()));
    let (compile, execute) = commands("", "a.test.java").remove(0);
    assert_eq!(compile, Vec::<String>::new());
    assert_eq!(execute.len(), 2);
}

#[test]
fn verification_files() {
    let dir = tempfile::tempdir().unwrap();
    let config = Config::default();
    let is_verification_file = |name: &str, content: &str| {
        let path = dir.path().join(name);
        fs::write(&path, content).unwrap();
        Language::is_verification_file(&config, &path)
    };
    assert!(is_verification_file("a.test.cpp", ""));
    assert!(is_verification_file("a_test.nim", ""));
    assert!(is_verification_file("a_test.java", ""));
    assert!(is_verification_file("a.test.py", ""));
    assert!(!is_verification_file("a.test.x.py", ""));
    assert!(!is_verification_file("a.cpp", ""));
    assert!(!is_verification_file("a.test.txt", ""));
    assert!(is_verification_file(
        "a.rs",
        "// verification-helper: PROBLEM x"
    ));
    assert!(is_verification_file(
        "a.rs",
        "// competitive-verifier: LOCALCASE x"
    ));
    assert!(!is_verification_file("a.rs", "fn main() {}"));
    let unit_test = "// competitive-verifier: UNITTEST X";
    assert!(is_verification_file("a_test.go", unit_test));
    assert!(!is_verification_file("a_test.go", ""));
}
