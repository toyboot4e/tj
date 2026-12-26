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
        }
        .is_ignored()
    };
    assert!(ignored("/usr/bin/g++-12", "IGNORE_IF_GCC"));
    assert!(!ignored("/usr/bin/g++-12", "IGNORE_IF_CLANG"));
    assert!(ignored("clang++", "IGNORE_IF_CLANG"));
    assert!(!ignored("clang++", "IGNORE_IF_GCC"));
    assert!(ignored("clang++", "IGNORE"));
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
        ("[languages.py]\nlist_attributes = 'x'", "a.test.py"),
    ] {
        assert!(detect(config, path).is_err(), "{config} {path}");
    }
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
    assert!(!is_verification_file("a.cpp", ""));
    assert!(!is_verification_file("a.test.txt", ""));
    assert!(is_verification_file(
        "a.rs",
        "// verification-helper: PROBLEM x"
    ));
    assert!(!is_verification_file("a.rs", "fn main() {}"));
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
