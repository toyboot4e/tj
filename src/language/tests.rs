use std::{env, fs};

use super::*;

fn detect(config: &str, path: &str) -> Result<Language, Error> {
    Language::detect(&toml::from_str(config).unwrap(), Path::new(path))
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "placeholders of command templates"
)]
fn detects_languages() {
    let settings = |config: &str, path: &str| detect(config, path).unwrap().settings();
    assert_eq!(settings("", "a.test.rs"), "cargo");
    assert_eq!(settings("", "a_test.java"), "javac");
    let python = settings("", "a.test.py");
    assert!(python.starts_with("None ") && python.contains("python"));
    assert_eq!(
        settings("[languages.py]\nexecute = 'pypy3 {path}'", "a.test.py"),
        "None pypy3 {path}"
    );
    assert_eq!(
        settings("[languages.rs]\nexecute = 'x'\ncompile = 'y'", "a.test.rs"),
        "Some(\"y\") x"
    );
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
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "placeholders of command templates"
)]
fn default_commands() {
    for (path, expected) in [
        ("a.test.go", "go run {path}"),
        ("a.test.hs", "runghc {path}"),
        ("a.test.rb", "ruby {path}"),
        ("a.test.ruby", "ruby {path}"),
    ] {
        let settings = detect("", path).unwrap().settings();
        assert_eq!(settings, format!("None {expected}"), "{path}");
    }
}

#[test]
fn configured_rust_is_not_cargo() {
    let dependencies = |config: &str| detect(config, "a.test.rs").unwrap().dependencies;
    assert_eq!(dependencies(""), Dependencies::Cargo);
    let config = "[languages.rs]\nexecute = 'x'";
    assert_eq!(dependencies(config), Dependencies::SameLanguage);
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
    assert!(cpp("-O1").contains("-O1"));
    assert_ne!(cpp("-O1"), cpp("-O2"));
    let nim = |flag: &str| {
        let config = format!("[[languages.nim.environments]]\nNIMFLAGS = ['{flag}']");
        settings(&config, "a.test.nim")
    };
    assert!(nim("-d:x").contains("-d:x"));
    assert_ne!(nim("-d:x"), nim("-d:y"));
    assert_ne!(settings("", "a.test.py"), settings("", "a.test.rb"));
    assert_ne!(settings("", "a.test.rs"), settings("", "a_test.java"));
}

#[test]
fn related_extensions() {
    for (a, b, expected) in [
        ("cpp", "hpp", true),
        ("rb", "ruby", true),
        ("xyz", "xyz", true),
        ("cpp", "py", false),
        ("xyz", "cpp", false),
    ] {
        assert_eq!(rules::is_same_language(a, b), expected, "{a} {b}");
        assert_eq!(rules::is_same_language(b, a), expected, "{b} {a}");
    }
}

/// Returns the commands to compile and execute a file with each environment.
fn commands(config: &str, path: &str) -> Vec<(Vec<String>, Vec<String>)> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "").unwrap();
    let language = detect(config, path.to_str().unwrap()).unwrap();
    let shorten = |argv: Vec<String>| {
        let base = display(dir.path());
        argv.iter()
            .map(|word| word.replace(&base, "base"))
            .collect()
    };
    let temp = Path::new("temp");
    language
        .targets(&path, dir.path())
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
        let path = dir.path().join(name);
        fs::write(&path, "// verification-helper: STANDALONE\n").unwrap();
        let language = detect(config, name).unwrap();
        let targets = language.targets(&path, dir.path()).unwrap();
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
