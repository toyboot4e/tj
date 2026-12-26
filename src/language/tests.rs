use std::fs;

use super::*;

fn expand_template(template: &str) -> Result<Vec<String>, Error> {
    expand(
        template,
        Path::new("a b.test.sh"),
        Path::new("/base"),
        Path::new("tmp"),
    )
}

#[test]
fn template() {
    assert_eq!(
        expand_template("cc {path} -o '{tempdir}/a.out' {{x}} -I{basedir}").unwrap(),
        ["cc", "a b.test.sh", "-o", "tmp/a.out", "{x}", "-I/base"]
    );
    assert!(expand_template("cc {unknown}").is_err());
    assert!(expand_template("cc {path").is_err());
    assert!(expand_template("cc 'x").is_err());
    assert!(expand_template("").is_err());
}

fn compiler(cxx: &str) -> Compiler {
    Compiler {
        cxx: cxx.into(),
        flags: vec![],
    }
}

#[test]
fn ignore_by_compiler() {
    let ignored = |cxx: &str, key: &str| {
        Target {
            attributes: Attributes::from([(key.into(), String::new())]),
            builder: Builder::Cpp(&compiler(cxx)),
            list_dependencies: None,
        }
        .is_ignored()
    };
    assert!(ignored("/usr/bin/g++-12", "IGNORE_IF_GCC"));
    assert!(!ignored("/usr/bin/g++-12", "IGNORE_IF_CLANG"));
    assert!(ignored("clang++", "IGNORE_IF_CLANG"));
    assert!(!ignored("clang++", "IGNORE_IF_GCC"));
    assert!(ignored("clang++", "IGNORE"));
    assert!(!ignored("c++", "IGNORE_IF_GCC"));
    assert!(!ignored("c++", "IGNORE_IF_CLANG"));
}

fn detect(config: &str, path: &str) -> Result<Language, Error> {
    Language::detect(&toml::from_str(config).unwrap(), Path::new(path))
}

#[test]
#[expect(
    clippy::literal_string_with_formatting_args,
    reason = "placeholders of command templates"
)]
fn detects_languages() {
    assert!(matches!(detect("", "a.test.rs"), Ok(Language::Cargo)));
    assert!(matches!(
        detect("", "a.test.py"),
        Ok(Language::Templates { compile: None, execute, .. }) if execute.contains("python")
    ));
    assert!(matches!(
        detect("[languages.py]\nexecute = 'pypy3 {path}'", "a.test.py"),
        Ok(Language::Templates { compile: None, execute, .. }) if execute == "pypy3 {path}"
    ));
    assert!(matches!(
        detect("[languages.rs]\nexecute = 'x'\ncompile = 'y'", "a.test.rs"),
        Ok(Language::Templates {
            compile: Some(_),
            ..
        })
    ));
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
        assert!(
            matches!(detect("", path), Ok(Language::Templates { execute, .. }) if execute == expected),
            "{path}"
        );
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

#[test]
fn cargo_targets() {
    let metadata = r#"{"target_directory": "/t", "packages": [{"manifest_path": "/p/Cargo.toml",
        "targets": [{"name": "p", "kind": ["lib"], "src_path": "/p/src/lib.rs"},
                    {"name": "b", "kind": ["bin"], "src_path": "/p/src/bin/b.rs"},
                    {"name": "e", "kind": ["example"], "src_path": "/p/examples/e.rs"}]}]}"#;
    let find = |path: &str| CargoTarget::from_metadata(metadata, Path::new(path));
    let binary = find("/p/src/bin/b.rs").unwrap();
    assert_eq!(Path::new(&binary.executable), Path::new("/t/release/b"));
    let example = find("/p/examples/e.rs").unwrap();
    assert_eq!(
        Path::new(&example.executable),
        Path::new("/t/release/examples/e")
    );
    assert_eq!(
        example.build_command().join(" "),
        "cargo build --release --manifest-path /p/Cargo.toml --example e"
    );
    assert!(find("/p/src/lib.rs").is_err());
}

#[test]
fn make_rules() {
    let rule = "a.o: a.test.cpp \\\n  lib/b.hpp dir\\ with\\ space/c.hpp \\\n d$$\\#.hpp\n";
    let expected = ["a.test.cpp", "lib/b.hpp", "dir with space/c.hpp", "d$#.hpp"];
    assert_eq!(parse_make_rule(rule).unwrap(), expected.map(PathBuf::from));
    let rule = "a.o: a.test.cpp C:\\lib\\b.hpp \\\r\n C:/c.hpp\r\n";
    let expected = ["a.test.cpp", r"C:\lib\b.hpp", "C:/c.hpp"];
    assert_eq!(parse_make_rule(rule).unwrap(), expected.map(PathBuf::from));
    assert!(parse_make_rule("").is_err());
}

#[test]
fn cargo_dependencies() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "Cargo.toml",
        "Cargo.lock",
        "README.md",
        "src/main.rs",
        "src/a.txt",
    ] {
        files::write(&dir.path().join(name), "").unwrap();
    }
    let target = Target {
        attributes: Attributes::new(),
        builder: Builder::Cargo(CargoTarget {
            manifest: String::new(),
            option: "--bin",
            name: String::new(),
            executable: String::new(),
        }),
        list_dependencies: None,
    };
    let mut found = target
        .dependencies(Path::new("src/main.rs"), dir.path())
        .unwrap();
    found.sort();
    let expected = ["Cargo.lock", "Cargo.toml", "src/main.rs"];
    assert_eq!(found, expected.map(|name| dir.path().join(name)));
}
