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
