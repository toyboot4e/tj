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
