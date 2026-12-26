use std::fs;

use super::*;

const INFO: &str = "
checker = 'judge/checker.cpp'
[[tests]]
name = 'example.in'
number = 1
[[tests]]
name = 'random.cpp'
number = 2
[params]
N = 1_000
MIN = -5
EPS = 1e-6
NAME = 'x'
";

#[test]
fn header() {
    let info: Info = toml::from_str(INFO).unwrap();
    assert_eq!(
        params_header(&info.params).unwrap(),
        "#define EPS 1e-6\n#define MIN (long long)-5\n#define N (long long)1000\n#define NAME \"x\"\n"
    );
    let params = BTreeMap::from([("A".to_owned(), toml::Value::Boolean(true))]);
    assert!(params_header(&params).is_err());
}

#[test]
fn case_sources() {
    let info: Info = toml::from_str(INFO).unwrap();
    let tests: Vec<_> = info.tests.iter().collect();
    let sources = sources(&tests, Path::new("p"), Path::new("b")).unwrap();
    let names: Vec<_> = sources.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["example_00", "random_00", "random_01"]);
    assert!(
        matches!(&sources[0].generator, Generator::File(p) if p == Path::new("p/gen/example_00.in"))
    );
    assert!(matches!(
        &sources[2].generator,
        Generator::Program { path, seed: 1 } if path == Path::new("b/gen-random")
    ));
    let unknown = Test {
        name: "a.py".into(),
        number: 1,
    };
    assert!(super::sources(&[&unknown], Path::new("p"), Path::new("b")).is_err());
}

#[test]
fn hashes() {
    let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let hashes = BTreeMap::from([("a.in".to_owned(), hash.to_owned())]);
    assert!(verify_hash(&hashes, "a.in", b"abc").is_ok());
    assert!(verify_hash(&hashes, "a.in", b"abd").is_err());
    assert!(verify_hash(&hashes, "b.in", b"abc").is_err());
}

#[test]
fn finds_problem() {
    let repository = tempfile::tempdir().unwrap();
    let problem = repository.path().join("graph/lca");
    fs::create_dir_all(&problem).unwrap();
    assert!(find(repository.path(), "lca").is_err());
    fs::write(problem.join("info.toml"), INFO).unwrap();
    assert_eq!(find(repository.path(), "lca").unwrap(), problem);
}

#[test]
fn only_independent_checkers_are_shared() {
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, content: &str| {
        let path = dir.path().join(name);
        fs::write(&path, content).unwrap();
        path
    };
    write("testlib.h", "");
    let saved = |path: &Path| Checker::new(path, dir.path()).unwrap().saved;
    let same = [write("a.cpp", "1"), write("b.cpp", "1")].map(|path| saved(&path));
    assert!(same[0].is_some());
    assert_eq!(same[0], same[1]);
    assert_ne!(same[0], saved(&write("c.cpp", "2")));
    assert_eq!(saved(&write("d.cpp", "#include \"params.h\"")), None);

    write("testlib.h", "2");
    assert_ne!(same[0], saved(&dir.path().join("a.cpp")));
}

#[test]
fn restores_saved_checkers() {
    let dir = tempfile::tempdir().unwrap();
    let checker = Checker {
        source: PathBuf::new(),
        saved: Some(dir.path().join("saved/checker")),
    };
    let target = dir.path().join("target");
    assert!(!checker.restore(&target).unwrap());
    let program = dir.path().join("program");
    fs::write(&program, "x").unwrap();
    checker.save(&program).unwrap();
    assert!(checker.restore(&target).unwrap());
    assert_eq!(fs::read(&target).unwrap(), b"x");
}
