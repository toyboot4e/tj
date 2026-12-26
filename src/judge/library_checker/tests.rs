use std::{
    fs,
    time::{Duration, SystemTime},
};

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

    // Other runs may be using the saved program.
    fs::write(&program, "y").unwrap();
    checker.save(&program).unwrap();
    checker.restore(&target).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"x");
}

#[test]
fn generates_cases() {
    let repository = tempfile::tempdir().unwrap();
    let problem = repository.path().join("math/double");
    let write = |name: &str, content: &str| files::write(&problem.join(name), content).unwrap();
    write(
        "info.toml",
        "[[tests]]\nname = 'example.in'\nnumber = 1\n\
         [[tests]]\nname = 'random.cpp'\nnumber = 1\n[params]\nFIRST = 7\n",
    );
    write("gen/example_00.in", "1\n");
    write(
        "gen/random.cpp",
        "#include <cstdio>\n#include \"../params.h\"\n\
         int main() { std::printf(\"%lld\\n\", FIRST); }\n",
    );
    write(
        "sol/correct.cpp",
        "#include <cstdio>\n\
         int main() { int x; std::scanf(\"%d\", &x); std::printf(\"%d\\n\", x * 2); }\n",
    );
    // A checker that uses the parameters is not saved outside of the test.
    write("checker.cpp", "#include \"params.h\"\nint main() {}\n");
    let hashes: BTreeMap<_, _> = [
        ("example_00.in", "1\n"),
        ("example_00.out", "2\n"),
        ("random_00.in", "7\n"),
        ("random_00.out", "14\n"),
    ]
    .map(|(file, content)| (file, format!("{:x}", Sha256::digest(content))))
    .into();
    write("hash.json", &serde_json::to_string(&hashes).unwrap());

    let first = version(&problem).unwrap();
    assert_eq!(first, version(&problem).unwrap());
    write("checker.cpp", "#include \"params.h\"\nint main() {}\n\n");
    let second = version(&problem).unwrap();
    assert_ne!(first, second);
    let json = fs::read_to_string(problem.join("hash.json")).unwrap();
    write("hash.json", &format!("{json}\n"));
    assert_ne!(second, version(&problem).unwrap());

    let format = Format::new(case::DEFAULT_FORMAT).unwrap();
    for (kind, expected) in [
        (Kind::Sample, &["example_00"][..]),
        (Kind::System, &["example_00", "random_00"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        generate(repository.path(), &problem, kind, dir.path(), &format).unwrap();
        let cases = format.find(dir.path()).unwrap();
        let names: Vec<_> = cases.iter().map(|case| case.name.as_str()).collect();
        assert_eq!(names, expected);
        assert!(dir.path().join(CHECKER).is_file());
    }
}

#[test]
fn repositories_get_old() {
    let repository = tempfile::tempdir().unwrap();
    let write = |name: &str, content: &str, age: Duration| {
        let path = repository.path().join(".git").join(name);
        files::write(&path, content).unwrap();
        let file = fs::File::options().append(true).open(path).unwrap();
        file.set_modified(SystemTime::now().checked_sub(age).unwrap())
            .unwrap();
    };
    let old = LIBRARY_CHECKER_INTERVAL + Duration::from_mins(1);
    let recent = LIBRARY_CHECKER_INTERVAL / 2;
    assert!(is_old(repository.path()));
    write("HEAD", "x", recent);
    assert!(!is_old(repository.path()));
    write("HEAD", "x", old);
    assert!(is_old(repository.path()));
    write("FETCH_HEAD", "x", recent);
    assert!(!is_old(repository.path()));
    write("FETCH_HEAD", "", recent);
    assert!(is_old(repository.path()));
    write("FETCH_HEAD", "x", old);
    assert!(is_old(repository.path()));
}
