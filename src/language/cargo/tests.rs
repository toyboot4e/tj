use super::*;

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
    let target = CargoTarget {
        manifest: String::new(),
        option: "--bin",
        name: String::new(),
        executable: String::new(),
    };
    let mut found = target
        .dependencies(Path::new("src/main.rs"), dir.path())
        .unwrap();
    found.sort();
    let expected = ["Cargo.lock", "Cargo.toml", "src/main.rs"];
    assert_eq!(found, expected.map(|name| dir.path().join(name)));
}
