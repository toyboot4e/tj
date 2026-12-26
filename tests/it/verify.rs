use crate::project::Project;

const CONFIG: &str = r#"
[languages.sh]
compile = "cp {path} {tempdir}/solution"
execute = "sh {tempdir}/solution"
"#;
const URL: &str = "https://onlinejudge.u-aizu.ac.jp/problems/TEST";
/// The SHA-256 of `URL`.
const CACHE: &str = "75fa9e6e7849c512fa774a71cd0a886462601874daade8d4bcceaf5ceb66f766";

/// Creates a project whose cached problem asks for the input doubled.
fn project(files: &[(&str, &str)]) -> Project {
    let project = Project::new(files);
    project.write(".verify-helper/config.toml", CONFIG);
    project.write(&format!(".verify-helper/cache/{CACHE}/test/a.in"), "21\n");
    project.write(&format!(".verify-helper/cache/{CACHE}/test/a.out"), "42\n");
    project
}

fn solution(factor: u32) -> String {
    format!("# verification-helper: PROBLEM {URL}\nread -r x\necho $((x * {factor}))\n")
}

#[test]
fn reports_each_result() {
    let project = project(&[
        ("ok.test.sh", &solution(2)),
        ("dir with space/ok.test.sh", &solution(2)),
        ("wrong.test.sh", &solution(3)),
        ("ignored.test.sh", "# verification-helper: IGNORE\n"),
        ("no-problem.test.sh", "echo 42\n"),
        ("library.sh", "exit 1\n"),
        (".hidden/x.test.sh", "exit 1\n"),
    ]);
    let stderr = project.fail(&["verify"]);
    for message in [
        "2 verified, 2 failed, 1 ignored, 0 not run",
        "failed: wrong.test.sh",
        "PROBLEM is not specified",
    ] {
        assert!(stderr.contains(message), "{stderr}");
    }
    project.succeed(&["run", "ok.test.sh"]);
}

#[test]
fn attributes_change_judging() {
    let sleep = "# verification-helper: TLE 0.1\nsleep 30\n";
    let float = "# verification-helper: ERROR 1e-3\nread -r x\necho 42.0001\n";
    let with_problem = |s: &str| format!("# verification-helper: PROBLEM {URL}\n{s}");
    let project = project(&[
        ("slow.test.sh", &with_problem(sleep)),
        ("float.test.sh", &with_problem(float)),
        (
            "bad.test.sh",
            &with_problem("# verification-helper: ERROR x\n"),
        ),
        (
            "ok.test.sh",
            "# competitive-verifier: STANDALONE\nread -r x || exit 0; exit 1\n",
        ),
        ("ng.test.sh", "# competitive-verifier: STANDALONE\nexit 1\n"),
    ]);
    project.succeed(&["verify", "float.test.sh", "ok.test.sh"]);
    assert!(project.fail(&["verify", "slow.test.sh"]).contains("TLE"));
    assert!(
        project
            .fail(&["verify", "bad.test.sh"])
            .contains("invalid ERROR")
    );
    project.fail(&["verify", "ng.test.sh"]);
}

#[test]
fn cplusplus_macros() {
    let source = format!(
        "#define PROBLEM \"{URL}\"\n#include \"double.hpp\"\n#include <cstdio>\n\
         int main() {{ int x; scanf(\"%d\", &x); printf(\"%d\\n\", twice(x)); }}\n"
    );
    let ignored = format!("#define IGNORE\n{source}#error ignored\n");
    let project = project(&[
        ("lib/double.hpp", "int twice(int x) { return x * 2; }\n"),
        (
            "a.test.cpp",
            &source.replace("double.hpp", "lib/double.hpp"),
        ),
        ("ignored.test.cpp", &ignored.replace("#error ignored\n", "")),
    ]);
    // Every environment has a C++ compiler under this name if it has a linker.
    project.write(
        ".verify-helper/config.toml",
        "[[languages.cpp.environments]]\nCXX = 'c++'\nCXXFLAGS = ['-std=c++17']\n",
    );
    project.succeed(&["verify", "a.test.cpp"]);
    let output = project.run(&["verify", "a.test.cpp"]);
    assert!(crate::project::stderr(&output).contains("1 unchanged"));
    project.write("lib/double.hpp", "int twice(int x) { return x * 3; }\n");
    project.fail(&["verify", "a.test.cpp"]);
}

#[test]
fn fails_when_timeout_leaves_files() {
    let project = project(&[("ok.test.sh", &solution(2))]);
    let stderr = project.fail(&["verify", "--timeout", "0"]);
    assert!(stderr.contains("not run: ok.test.sh"), "{stderr}");
}

#[test]
fn unsupported_problem() {
    let project = project(&[(
        "a.test.sh",
        "# verification-helper: PROBLEM https://example.com\n",
    )]);
    let stderr = project.fail(&["verify"]);
    assert!(stderr.contains("unsupported URL"), "{stderr}");
}

#[test]
fn finds_files_outside_of_build_products() {
    let project = project(&[
        ("crate/Cargo.toml", ""),
        ("crate/target/a.test.sh", "exit 1\n"),
        ("crate/ok.test.sh", &solution(2)),
        ("target/ok.test.sh", &solution(2)),
    ]);
    let output = project.run(&["verify", "-j", "2"]);
    let stderr = crate::project::stderr(&output);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("2 verified, 0 failed"), "{stderr}");
}

#[test]
fn memory_limit() {
    let source = solution(2).replace("read", "# verification-helper: MLE 0\nread");
    let project = project(&[("a.test.sh", &source)]);
    let stderr = project.fail(&["verify"]);
    assert!(stderr.contains("MLE"), "{stderr}");
}

#[test]
fn config_file_is_optional_unless_given() {
    let project = Project::new(&[]);
    project.succeed(&["verify"]);
    let stderr = project.fail(&["verify", "--config-file", "none.toml"]);
    assert!(stderr.contains("failed to read none.toml"), "{stderr}");
    project.write("broken.toml", "[");
    project.fail(&["verify", "--config-file", "broken.toml"]);
}

#[test]
fn files_run_in_parallel_without_mixing_output() {
    let names: Vec<_> = (0..8).map(|i| format!("{i}.test.sh")).collect();
    let sources: Vec<_> = (0..8).map(|i| solution(2 + i % 2)).collect();
    let files: Vec<_> = names
        .iter()
        .zip(&sources)
        .map(|(name, source)| (&**name, &**source))
        .collect();
    let project = project(&files);
    let stderr = project.fail(&["verify", "-j", "4"]);
    assert!(stderr.contains("4 verified, 4 failed"), "{stderr}");
    for block in stderr.split("verify: ").skip(1) {
        let i: u32 = block[..1].parse().unwrap();
        let expected = if i.is_multiple_of(2) { "AC a" } else { "WA a" };
        assert!(block.contains(expected), "{stderr}");
        assert!(block.contains(&format!("$ cp {i}.test.sh")), "{stderr}");
    }
    let cache = project.work().join(".verify-helper/cache");
    let is_build = |entry: std::io::Result<std::fs::DirEntry>| {
        let name = entry.unwrap().file_name();
        name.to_string_lossy().starts_with("build-")
    };
    assert!(!std::fs::read_dir(cache).unwrap().any(is_build));
}

#[test]
fn skips_unchanged_files() {
    let project = project(&[
        ("a.test.sh", &solution(2)),
        ("wrong.test.sh", &solution(3)),
        ("README", ""),
    ]);
    let expect = |args: &[&str], expected: &str| {
        let output = project.run(&[&["verify"], args].concat());
        let stderr = crate::project::stderr(&output);
        assert!(stderr.contains(expected), "{expected}: {stderr}");
    };
    expect(
        &[],
        "1 verified, 1 failed, 0 ignored, 0 not run, 0 unchanged",
    );
    expect(
        &[],
        "0 verified, 1 failed, 0 ignored, 0 not run, 1 unchanged",
    );
    project.write("README", "changed");
    expect(
        &["./a.test.sh"],
        "0 verified, 0 failed, 0 ignored, 0 not run, 1 unchanged",
    );
    expect(&["a.test.sh", "--force"], "1 verified, 0 failed");
    expect(&["a.test.sh", "--tle", "50"], "1 verified, 0 failed");
    // Any file of the language may be a dependency.
    project.write("library.sh", "");
    project.write("wrong.test.sh", &solution(2));
    expect(
        &[],
        "2 verified, 0 failed, 0 ignored, 0 not run, 0 unchanged",
    );
    expect(
        &[],
        "0 verified, 0 failed, 0 ignored, 0 not run, 2 unchanged",
    );

    let config = format!("{CONFIG}list_dependencies = 'echo README'\n");
    project.write(".verify-helper/config.toml", &config);
    expect(&["a.test.sh", "--force"], "1 verified");
    project.write("library.sh", "changed");
    expect(&["a.test.sh"], "1 unchanged");
    project.write("README", "changed again");
    expect(&["a.test.sh"], "1 verified");
}
