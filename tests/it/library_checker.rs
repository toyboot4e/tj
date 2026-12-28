//! Generates test cases of Library Checker from a small repository of problems.

use std::{
    collections::BTreeMap,
    env::consts::EXE_SUFFIX,
    fs,
    time::{Duration, SystemTime},
};

use sha2::{Digest, Sha256};

use crate::project::{Project, stderr};

const REPOSITORY: &str = "../home/.cache/tj/library-checker-problems";

const DOUBLE: &str = "#include <cstdio>\n\
    int main() { int x; std::scanf(\"%d\", &x); std::printf(\"%d\\n\", x * 2); }\n";
/// A checker that is only for its problem.
const DEPENDENT: &str = "#include \"params.h\"\nint main() {}\n";

/// Creates a repository without problems, that Git cannot update.
fn project() -> Project {
    let project = Project::new(&[]);
    // The stub fails, as it doesn't know the arguments of Git.
    project.copy_stub(&format!("bin/git{EXE_SUFFIX}"));
    project.write(&format!("{REPOSITORY}/common/testlib.h"), "");
    project.write(&format!("{REPOSITORY}/.git/HEAD"), "x");
    project
}

/// Writes a problem that asks to double the input. `cases` has the expected inputs and outputs.
fn write_problem(project: &Project, id: &str, files: &[(&str, &str)], cases: &[(&str, &str)]) {
    let hashes: BTreeMap<_, _> = cases
        .iter()
        .map(|(file, content)| (file, format!("{:x}", Sha256::digest(content))))
        .collect();
    let hashes = serde_json::to_string(&hashes).unwrap();
    for (name, content) in [
        ("info.toml", "[[tests]]\nname = 'example.in'\nnumber = 1\n"),
        ("gen/example_00.in", "1\n"),
        ("sol/correct.cpp", DOUBLE),
        ("checker.cpp", DEPENDENT),
        ("hash.json", &hashes),
    ]
    .iter()
    .chain(files)
    {
        project.write(&format!("{REPOSITORY}/math/{id}/{name}"), content);
    }
}

const EXAMPLE: [(&str, &str); 2] = [("example_00.in", "1\n"), ("example_00.out", "2\n")];

/// Downloads the test cases of a problem into a directory of the same name, which must be new.
fn download(project: &Project, id: &str, args: &[&str]) -> Result<String, String> {
    let url = format!("https://judge.yosupo.jp/problem/{id}");
    let output = project.run(&[&["download", &url, "-d", id], args].concat());
    let stderr = stderr(&output);
    if output.status.success() {
        Ok(stderr)
    } else {
        Err(stderr)
    }
}

#[test]
fn generates_cases() {
    let project = project();
    let info = "[[tests]]\nname = 'example.in'\nnumber = 1\n\
        [[tests]]\nname = 'random.cpp'\nnumber = 2\n\
        [params]\nN = 1_000\nMIN = -5\nHALF = 0.5\nNAME = 'x'\n";
    let generator = "#include <cstdio>\n#include \"../params.h\"\n\
        int main(int, char** argv) {\n\
        static_assert(sizeof(N) == 8 && MIN == -5 && HALF + HALF == 1 && NAME[0] == 'x');\n\
        std::printf(\"%lld%s\\n\", N, argv[1]); }\n";
    let cases = [
        ("example_00.in", "1\n"),
        ("example_00.out", "2\n"),
        // The number of the test case is the seed.
        ("random_00.in", "10000\n"),
        ("random_00.out", "20000\n"),
        ("random_01.in", "10001\n"),
        ("random_01.out", "20002\n"),
    ];
    let files = [("info.toml", info), ("gen/random.cpp", generator)];
    write_problem(&project, "double", &files, &cases);

    let checker = format!("checker{EXE_SUFFIX}");
    for (args, count) in [(&[][..], 2), (&["--system"], 6)] {
        download(&project, "double", args).unwrap();
        for (name, content) in &cases[..count] {
            assert_eq!(project.read(&format!("double/{name}")), *content, "{name}");
        }
        let dir = project.work().join("double");
        assert!(dir.join(&checker).is_file());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), count + 1);
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn unusable_problems_are_errors() {
    let project = project();
    let test = |name: &str| format!("[[tests]]\nname = '{name}'\nnumber = 1\n");
    for (id, file, content, cases, expected) in [
        ("fine", "sol/correct.cpp", DOUBLE.into(), &EXAMPLE[..], None),
        (
            "wrong",
            "sol/correct.cpp",
            DOUBLE.replace("x * 2", "x * 3"),
            &EXAMPLE,
            Some("differs from the official one"),
        ),
        (
            "unknown",
            "info.toml",
            test("example.in"),
            &EXAMPLE[..1],
            Some("no hash for example_00.out"),
        ),
        (
            "script",
            "info.toml",
            test("random.py"),
            &EXAMPLE,
            Some("unknown type of generator: random.py"),
        ),
        (
            "flag",
            "info.toml",
            test("example.in") + "[params]\nA = true\n",
            &EXAMPLE,
            Some("unsupported type of parameter: A"),
        ),
    ] {
        write_problem(&project, id, &[(file, &content)], cases);
        let error = download(&project, id, &["--system"]).err();
        assert_eq!(error.is_some(), expected.is_some(), "{id}: {error:?}");
        let error = error.unwrap_or_default();
        assert!(
            error.contains(expected.unwrap_or_default()),
            "{id}: {error}"
        );
    }
    let error = download(&project, "missing", &[]).unwrap_err();
    assert!(error.contains("problem missing not found"), "{error}");
}

#[test]
fn only_independent_checkers_are_shared() {
    let project = project();
    let independent = "int main() {}\n";
    for (id, checker, count) in [
        ("a", independent, 2),
        ("b", independent, 1),
        ("c", "int main() { return 0; }\n", 2),
        ("d", DEPENDENT, 2),
        ("e", DEPENDENT, 2),
    ] {
        write_problem(&project, id, &[("checker.cpp", checker)], &EXAMPLE);
        let stderr = download(&project, id, &[]).unwrap();
        let expected = format!("compile: {count} programs");
        assert!(stderr.contains(&expected), "{id}: {stderr}");
        let checker = project.work().join(id).join(format!("checker{EXE_SUFFIX}"));
        assert!(checker.is_file(), "{id}");
    }

    // Checkers include this.
    project.write(&format!("{REPOSITORY}/common/testlib.h"), "// new\n");
    fs::remove_dir_all(project.work().join("a")).unwrap();
    let stderr = download(&project, "a", &[]).unwrap();
    assert!(stderr.contains("compile: 2 programs"), "{stderr}");
}

#[test]
fn shared_checkers_stay_as_they_are() {
    let project = project();
    let files = [("checker.cpp", "int main() {}\n")];
    write_problem(&project, "a", &files, &EXAMPLE);
    write_problem(&project, "b", &files, &EXAMPLE);
    download(&project, "a", &[]).unwrap();
    let mut saved = fs::read_dir(project.path("home/.cache/tj/library-checker-checkers")).unwrap();
    let saved = saved.next().unwrap().unwrap().path();
    let link = project.path("link");
    fs::hard_link(&saved, &link).unwrap();
    download(&project, "b", &[]).unwrap();
    // Other runs may be using the program, so it is still the same file.
    fs::write(&link, "x").unwrap();
    assert_eq!(fs::read(&saved).unwrap(), b"x");
}

#[test]
fn repositories_get_old() {
    let project = project();
    write_problem(&project, "double", &[], &EXAMPLE);
    let git = format!("{REPOSITORY}/.git");
    let write = |name: &str, content: &str, hours: u64| {
        let path = format!("{git}/{name}");
        project.write(&path, content);
        let file = fs::File::options()
            .append(true)
            .open(project.work().join(path))
            .unwrap();
        let time = SystemTime::now().checked_sub(Duration::from_hours(hours));
        file.set_modified(time.unwrap()).unwrap();
    };
    let is_updated = || {
        let stderr = download(&project, "double", &[]).unwrap();
        fs::remove_dir_all(project.work().join("double")).unwrap();
        stderr.contains("may be outdated")
    };
    write("HEAD", "x", 23);
    assert!(!is_updated());
    write("HEAD", "x", 25);
    assert!(is_updated());
    write("FETCH_HEAD", "x", 23);
    assert!(!is_updated());
    // The last update failed.
    write("FETCH_HEAD", "", 0);
    assert!(is_updated());
    write("FETCH_HEAD", "x", 25);
    assert!(is_updated());
}
