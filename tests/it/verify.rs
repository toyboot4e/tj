use crate::project::Project;

const CONFIG: &str = r#"
[languages.steps]
compile = "stub copy {path} {tempdir}/solution"
execute = "stub run {tempdir}/solution"
"#;
const URL: &str = "https://onlinejudge.u-aizu.ac.jp/problems/TEST";

/// Creates a project whose cached problem asks for the input doubled.
fn project(files: &[(&str, &str)]) -> Project {
    let project = Project::new(files);
    project.write(".verify-helper/config.toml", CONFIG);
    assert_eq!(project.cache_problem(), URL);
    project
}

fn solution(factor: u32) -> String {
    format!("# verification-helper: PROBLEM {URL}\nmultiply {factor}\n")
}

#[test]
fn reports_each_result() {
    let project = project(&[
        ("ok.test.steps", &solution(2)),
        ("dir with space/ok.test.steps", &solution(2)),
        ("wrong.test.steps", &solution(3)),
        ("ignored.test.steps", "# verification-helper: IGNORE\n"),
        ("no-problem.test.steps", "print 42\n"),
        ("library.steps", "exit 1\n"),
        (".hidden/x.test.steps", "exit 1\n"),
    ]);
    let stderr = project.fail(&["verify"]);
    for message in [
        "2 verified, 2 failed, 1 ignored, 0 not run",
        "\n━━ summary: tj verify ━━\nfailed: ",
        "failed: wrong.test.steps",
        "PROBLEM is not specified",
    ] {
        assert!(stderr.contains(message), "{stderr}");
    }
    let stderr = project.fail(&["verify", "wrong.test.steps", "--tle", "9"]);
    let header = "\n━━ summary: tj verify wrong.test.steps --tle 9 ━━\n";
    assert!(stderr.contains(header), "{stderr}");
    project.succeed(&["run", "ok.test.steps"]);
}

#[test]
fn attributes_change_judging() {
    let sleep = "# verification-helper: TLE 0.1\nsleep 30\n";
    let float = "# verification-helper: ERROR 1e-3\nprint 42.0001\n";
    let with_problem = |s: &str| format!("# verification-helper: PROBLEM {URL}\n{s}");
    let project = project(&[
        ("slow.test.steps", &with_problem(sleep)),
        ("float.test.steps", &with_problem(float)),
        (
            "bad.test.steps",
            &with_problem("# verification-helper: ERROR x\n"),
        ),
        (
            "ok.test.steps",
            "# competitive-verifier: STANDALONE\nexpect-end\n",
        ),
        (
            "ng.test.steps",
            "# competitive-verifier: STANDALONE\nexit 1\n",
        ),
    ]);
    project.succeed(&["verify", "float.test.steps", "ok.test.steps"]);
    assert!(project.fail(&["verify", "slow.test.steps"]).contains("TLE"));
    assert!(
        project
            .fail(&["verify", "bad.test.steps"])
            .contains("invalid ERROR")
    );
    project.fail(&["verify", "ng.test.steps"]);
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
        ("lib/other.hpp", ""),
        (
            "a.test.cpp",
            &source.replace("double.hpp", "lib/double.hpp"),
        ),
        ("ignored.test.cpp", &ignored.replace("#error ignored\n", "")),
    ]);
    // `c++` is the usual name of the default compiler, be it GCC or Clang.
    project.write(
        ".verify-helper/config.toml",
        "[[languages.cpp.environments]]\nCXX = 'c++'\nCXXFLAGS = ['-std=c++17']\n",
    );
    project.succeed(&["verify", "a.test.cpp"]);
    let output = project.run(&["verify", "a.test.cpp"]);
    assert!(crate::project::stderr(&output).contains("1 passed before"));
    // The compiler tells that nothing includes this file.
    project.write("lib/other.hpp", "changed");
    let output = project.run(&["verify", "a.test.cpp"]);
    assert!(crate::project::stderr(&output).contains("1 passed before"));
    project.write("lib/double.hpp", "int twice(int x) { return x * 3; }\n");
    project.fail(&["verify", "a.test.cpp"]);
}

#[test]
fn compile_errors_have_a_verdict() {
    let project = project(&[
        ("wrong.test.steps", &solution(3)),
        ("broken.test.x", &solution(2)),
        // The attributes come from the preprocessor, which fails first.
        ("missing.test.cpp", "#include \"missing.hpp\"\n"),
        ("no-compiler.test.y", &solution(2)),
    ]);
    let config = format!(
        "{CONFIG}[languages.x]\ncompile = 'stub warn why exit 1'\nexecute = 'stub'\n\
         [languages.y]\ncompile = '/no/such/compiler'\nexecute = 'stub'\n\
         [[languages.cpp.environments]]\nCXX = 'c++'\n"
    );
    project.write(".verify-helper/config.toml", &config);
    let stderr = project.fail(&["verify"]);
    for message in [
        "\nCE broken.test.x: ",
        "\nCE missing.test.cpp: ",
        "\nerror: no-compiler.test.y: ",
        "\nerror: wrong.test.steps: ",
        "\nfailed: broken.test.x CE\n",
        "\nfailed: missing.test.cpp CE\n",
        "\nfailed: no-compiler.test.y\n",
        "\nfailed: wrong.test.steps\n",
        "0 verified, 4 failed",
    ] {
        assert!(stderr.contains(message), "{message}: {stderr}");
    }
}

#[test]
fn fails_when_timeout_leaves_files() {
    let project = project(&[("ok.test.steps", &solution(2))]);
    let stderr = project.fail(&["verify", "--timeout", "0"]);
    assert!(stderr.contains("not run: ok.test.steps"), "{stderr}");
}

#[test]
fn unsupported_problem() {
    let project = project(&[(
        "a.test.steps",
        "# verification-helper: PROBLEM https://example.com\n",
    )]);
    let stderr = project.fail(&["verify"]);
    assert!(stderr.contains("unsupported URL"), "{stderr}");
}

#[test]
fn finds_files_outside_of_build_products() {
    let project = project(&[
        ("crate/Cargo.toml", ""),
        ("crate/target/a.test.steps", "exit 1\n"),
        ("crate/ok.test.steps", &solution(2)),
        ("target/ok.test.steps", &solution(2)),
    ]);
    let output = project.run(&["verify", "-j", "2"]);
    let stderr = crate::project::stderr(&output);
    assert!(output.status.success(), "{stderr}");
    assert!(stderr.contains("2 verified, 0 failed"), "{stderr}");
}

#[test]
fn memory_limit() {
    let source = solution(2).replace("multiply", "# verification-helper: MLE 0\nmultiply");
    let project = project(&[("a.test.steps", &source)]);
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
fn ignores_cache_in_git() {
    let project = Project::new(&[]);
    let path = ".verify-helper/.gitignore";
    project.succeed(&["verify"]);
    assert_eq!(project.read(path), ".gitignore\ncache/\n");
    project.write(path, "mine\n");
    project.succeed(&["verify"]);
    assert_eq!(project.read(path), "mine\n");
}

#[test]
fn files_run_in_parallel_without_mixing_output() {
    let names: Vec<_> = (0..8).map(|i| format!("{i}.test.steps")).collect();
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
        assert!(
            block.contains(&format!("$ stub copy {i}.test.steps")),
            "{stderr}"
        );
    }
    let order: Vec<_> = stderr
        .split("verify: ")
        .skip(1)
        .map(|block| &block[..1])
        .collect();
    assert_eq!(order.concat(), "01234567", "{stderr}");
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
        ("a.test.steps", &solution(2)),
        ("wrong.test.steps", &solution(3)),
        ("README", ""),
    ]);
    let expect = |args: &[&str], expected: &str| {
        let output = project.run(&[&["verify"], args].concat());
        let stderr = crate::project::stderr(&output);
        assert!(stderr.contains(expected), "{expected}: {stderr}");
    };
    expect(&[], "1 verified, 1 failed, 0 ignored, 0 not run");
    expect(
        &[],
        "1 verified (1 passed before), 1 failed, 0 ignored, 0 not run",
    );
    assert!(
        project
            .work()
            .join(".verify-helper/cache/verified")
            .is_dir()
    );
    project.write("README", "changed");
    expect(
        &["./a.test.steps"],
        "1 verified (1 passed before), 0 failed, 0 ignored, 0 not run",
    );
    expect(&["a.test.steps", "--force"], "1 verified, 0 failed");
    expect(&["a.test.steps", "--tle", "50"], "1 verified, 0 failed");
    expect(&["a.test.steps"], "1 verified, 0 failed");
    // Any file of the language may be a dependency.
    project.write("library.steps", "");
    project.write("wrong.test.steps", &solution(2));
    expect(&[], "2 verified, 0 failed, 0 ignored, 0 not run");
    expect(
        &[],
        "2 verified (2 passed before), 0 failed, 0 ignored, 0 not run",
    );

    let config = format!("{CONFIG}list_dependencies = 'stub print README'\n");
    project.write(".verify-helper/config.toml", &config);
    expect(&["a.test.steps", "--force"], "1 verified,");
    project.write("library.steps", "changed");
    expect(&["a.test.steps"], "1 passed before");
    project.write("README", "changed again");
    expect(&["a.test.steps"], "1 verified,");
}

#[test]
fn lists_dependencies() {
    let project = project(&[
        ("a.test.steps", &solution(2)),
        (
            "b.test.steps",
            "# verification-helper: LOCALCASE ./cases\nmultiply 2\n",
        ),
        ("cases/x.in", "1\n"),
        ("lib/library.steps", ""),
        ("README", ""),
    ]);
    let list = |args: &[&str]| {
        let stdout = project.succeed(&[&["verify", "--list-dependencies"], args].concat());
        stdout.replace('\\', "/")
    };
    let steps = "a.test.steps\nb.test.steps\n";
    let library = "lib/library.steps\n";
    assert_eq!(list(&["./a.test.steps"]), format!("{steps}{library}"));
    assert_eq!(list(&[]), format!("{steps}cases\ncases/x.in\n{library}"));

    let config = format!("{CONFIG}list_dependencies = 'stub print README'\n");
    project.write(".verify-helper/config.toml", &config);
    assert_eq!(list(&["a.test.steps"]), "README\na.test.steps\n");
    assert!(
        !project
            .work()
            .join(".verify-helper/cache/verified")
            .exists()
    );
    project.fail(&["verify", "--list-dependencies", "README"]);
}

#[test]
fn describes_languages() {
    let project = Project::new(&[]);
    let all = project.succeed(&["languages"]);
    for name in ["C++\n", "\nHaskell\n", "\nOthers\n"] {
        assert!(all.contains(name), "{all}");
    }
    let others = project.succeed(&["languages", "others"]);
    assert!(others.contains("`[languages.<extension>]`"), "{others}");
    assert!(others.contains("`execute` in the settings"), "{others}");
    let haskell = project.succeed(&["languages", "HS"]);
    assert!(haskell.starts_with("Haskell\n"), "{haskell}");
    assert!(haskell.contains("`runghc {path}`"), "{haskell}");
    assert!(all.contains(&haskell), "{haskell}");
    assert_eq!(project.succeed(&["languages", "haskell"]), haskell);
    let two = project.succeed(&["languages", "c++", "rust"]);
    assert!(
        two.starts_with("C++\n") && two.contains("\n\nRust\n"),
        "{two}"
    );
    for (language, requirement) in [("java", "package"), ("rust", "Cargo package")] {
        let shown = project.succeed(&["languages", language]);
        let notes = shown.split_once("  Notes:\n").unwrap().1;
        assert!(notes.contains(requirement), "{shown}");
    }
    assert!(!haskell.contains("Notes:"), "{haskell}");
    assert!(project.fail(&["languages", "x"]).contains("Haskell"));
}

#[test]
fn edits_while_verifying_are_not_skipped() {
    let project = project(&[
        ("a.test.steps", &solution(2)),
        ("edited", &solution(2).replace(URL, "https://example.com")),
    ]);
    // This edits the file after its attributes are read.
    let config = format!("{CONFIG}list_dependencies = 'stub copy edited {{path}}'\n");
    project.write(".verify-helper/config.toml", &config);
    project.succeed(&["verify"]);
    let stderr = project.fail(&["verify"]);
    assert!(stderr.contains("unsupported URL"), "{stderr}");
}

/// Uses every default compiler with the default options, which make the stack large.
#[test]
fn deep_recursion() {
    let source = "// verification-helper: STANDALONE
#include <cstdio>
int depth(int n) {
    volatile char frame[1000];
    frame[n % 1000] = 1;
    return n == 0 ? 0 : depth(n - 1) + frame[n % 1000];
}
int main() { return std::printf(\"%d\", depth(100000)) == 6 ? 0 : 1; }
";
    Project::new(&[("a.test.cpp", source)]).succeed(&["verify"]);
}

#[test]
fn cargo_binaries() {
    let project = Project::new(&[(
        "Cargo.toml",
        "[package]\nname = 'solutions'\nedition = '2024'\n",
    )]);
    let url = project.cache_problem();
    let source = format!(
        "// verification-helper: PROBLEM {url}
fn main() {{
    let line = std::io::read_to_string(std::io::stdin()).unwrap();
    println!(\"{{}}\", line.trim().parse::<u32>().unwrap() * 2);
}}
"
    );
    project.write("src/bin/ok.rs", &source);
    project.write("examples/ok.rs", &source);
    project.write("examples/wrong.rs", &source.replace("* 2", "* 3"));
    let stderr = project.fail(&["verify"]);
    assert!(stderr.contains("2 verified, 1 failed"), "{stderr}");
}

#[test]
fn failed_downloads_leave_nothing() {
    let next = solution(2).replace("TEST", "NEXT");
    let project = project(&[("a.test.steps", &next)]);
    let data = "https://judgedat.u-aizu.ac.jp/testcases/NEXT";
    let verify = |pages: &[(&str, &str)]| {
        let output = project.offline(&["verify"], pages).output().unwrap();
        crate::project::stderr(&output)
    };
    let header = format!("{data}/header");
    let stderr = verify(&[(&header, r#"{"headers": []}"#)]);
    assert!(stderr.contains("no test cases found"), "{stderr}");

    let header = (&*header, r#"{"headers": [{"serial": 1, "name": "a"}]}"#);
    let input = (&*format!("{data}/1/in"), "21\n");
    let stderr = verify(&[header, input]);
    assert!(stderr.contains("1/out returned 404"), "{stderr}");
    assert!(stderr.contains("1 failed"), "{stderr}");

    let stderr = verify(&[header, input, (&*format!("{data}/1/out"), "42\n")]);
    assert!(stderr.contains("download:"), "{stderr}");
    assert!(stderr.contains("1 verified,"), "{stderr}");
}

#[test]
fn downloads_ahead() {
    let next = solution(2).replace("TEST", "NEXT");
    let library_checker = solution(2).replace(URL, "https://judge.yosupo.jp/problem/aplusb");
    let project = project(&[
        (
            "slow.test.steps",
            "# verification-helper: STANDALONE\nsleep 2\n",
        ),
        ("next.test.steps", &next),
        ("generated.test.steps", &library_checker),
    ]);
    // Nothing may clone the repository of Library Checker.
    project.copy_stub(&format!("bin/git{}", std::env::consts::EXE_SUFFIX));
    let verify = |args: &[&str]| {
        let args = [&["verify", "-j", "1", "slow.test.steps"], args].concat();
        let data = "https://judgedat.u-aizu.ac.jp/testcases/NEXT";
        let header = r#"{"headers": [{"serial": 1, "name": "a"}]}"#;
        let pages = [
            (&*format!("{data}/header"), header),
            (&*format!("{data}/1/in"), "21\n"),
            (&*format!("{data}/1/out"), "42\n"),
        ];
        let output = project.offline(&args, &pages).output().unwrap();
        (output.status.success(), crate::project::stderr(&output))
    };

    // Generating test cases would slow down the running program.
    let (_, stderr) = verify(&["generated.test.steps", "--timeout", "1"]);
    assert!(stderr.contains("not run: generated.test.steps"), "{stderr}");
    assert!(!stderr.contains("download:"), "{stderr}");

    // The other time limit makes the slow file run again.
    let args = ["next.test.steps", "--timeout", "60", "--tle", "50"];
    let (is_success, stderr) = verify(&args);
    assert!(is_success, "{stderr}");
    // An empty line comes before the download, which can be the first to print.
    let stderr = format!("\n{stderr}");
    let download = format!("\n\ndownload: {}\n", URL.replace("TEST", "NEXT"));
    let download = stderr.find(&download).unwrap();
    assert!(download < stderr.find("verify: next").unwrap(), "{stderr}");
}

#[test]
fn downloads_nothing_after_timeout() {
    let next = solution(2).replace("TEST", "NEXT");
    let local = "# verification-helper: LOCALCASE cases\nprint 1\n";
    let project = project(&[("next.test.steps", &next), ("slow.test.steps", local)]);
    // Checking whether this changed takes longer than a download, which would start meanwhile.
    project.write("cases/a.in", &"0".repeat(1 << 24));
    project.write("cases/a.out", "1\n");
    let verify = |args: &[&str]| {
        let data = "https://judgedat.u-aizu.ac.jp/testcases/NEXT";
        let header = r#"{"headers": [{"serial": 1, "name": "a"}]}"#;
        let pages = [
            (&*format!("{data}/header"), header),
            (&*format!("{data}/1/in"), "21\n"),
            (&*format!("{data}/1/out"), "42\n"),
        ];
        let args = [&["verify", "-j", "1"], args].concat();
        crate::project::stderr(&project.offline(&args, &pages).output().unwrap())
    };
    let stderr = verify(&["slow.test.steps"]);
    assert!(stderr.contains("1 verified,"), "{stderr}");

    let stderr = verify(&["next.test.steps", "slow.test.steps", "--timeout", "0"]);
    assert!(
        stderr.contains("1 verified (1 passed before), 0 failed, 0 ignored, 1 not run"),
        "{stderr}"
    );
    assert!(!stderr.contains("download:"), "{stderr}");
    let stderr = verify(&["next.test.steps"]);
    assert!(stderr.contains("download:"), "{stderr}");
}

#[test]
fn compiles_while_preparing_problems() {
    let library_checker = solution(2).replace(URL, "https://judge.yosupo.jp/problem/aplusb");
    let project = project(&[
        (
            "downloaded.test.steps",
            &solution(2).replace("TEST", "NEXT"),
        ),
        ("generated.test.steps", &library_checker),
    ]);
    // Cloning the repository of Library Checker fails.
    project.copy_stub(&format!("bin/git{}", std::env::consts::EXE_SUFFIX));
    for path in ["downloaded.test.steps", "generated.test.steps"] {
        let output = project.offline(&["verify", path], &[]).output().unwrap();
        let stderr = crate::project::stderr(&output);
        assert!(stderr.contains("failed to prepare"), "{stderr}");
        assert!(stderr.contains("$ stub copy"), "{stderr}");
    }
}

#[test]
fn local_cases() {
    let source = |attributes: &str| format!("# competitive-verifier: {attributes}\nmultiply 2\n");
    let project = project(&[
        ("lib/file.test.steps", &source("LOCALCASE ./cases")),
        ("lib/root.test.steps", &source("LOCALCASE //lib/cases")),
        ("test/parent.test.steps", &source("LOCALCASE ../lib/cases")),
        ("lib/bare.test.steps", &source("LOCALCASE cases")),
        ("lib/cases/sub/a.in", "1\n"),
        ("lib/cases/sub/a.out", "2\n"),
    ]);
    let stderr = crate::project::stderr(&project.run(&["verify"]));
    assert!(stderr.contains("4 verified, 0 failed"), "{stderr}");
    assert!(stderr.contains("sub/a"), "{stderr}");
    let stderr = crate::project::stderr(&project.run(&["verify"]));
    assert!(stderr.contains("4 passed before"), "{stderr}");

    project.write("lib/cases/b.in", "2\n");
    project.write("lib/cases/b.out", "5\n");
    let stderr = project.fail(&["verify"]);
    assert!(stderr.contains("0 verified, 4 failed"), "{stderr}");
    project.write("lib/cases/b.out", "4\n");
    project.succeed(&["verify"]);
    project.write("lib/cases/b.out", "5\n");
    project.fail(&["verify"]);

    // The root comes first without `./`.
    project.write("cases/c.in", "3\n");
    project.write("cases/c.out", "6\n");
    project.succeed(&["verify", "lib/bare.test.steps"]);
    project.fail(&["verify", "lib/file.test.steps"]);
}

#[test]
fn local_cases_add_to_other_checks() {
    let with_cases = |source: &str| format!("# competitive-verifier: LOCALCASE ./cases\n{source}");
    let project = project(&[
        ("a.test.steps", &with_cases(&solution(2))),
        ("wrong.test.steps", &with_cases(&solution(3))),
        (
            "standalone.test.steps",
            &with_cases("# competitive-verifier: STANDALONE\nexit 1\n"),
        ),
        ("empty.test.steps", "# competitive-verifier: LOCALCASE\n"),
        (
            "none.test.steps",
            "# competitive-verifier: LOCALCASE ./none\n",
        ),
        ("cases/zero.in", "0\n"),
        ("cases/zero.out", "0\n"),
    ]);
    project.succeed(&["verify", "a.test.steps"]);
    let stderr = project.fail(&["verify", "wrong.test.steps"]);
    assert!(
        stderr.contains("AC zero") && stderr.contains("WA a"),
        "{stderr}"
    );
    project.fail(&["verify", "standalone.test.steps"]);
    let stderr = project.fail(&["verify", "empty.test.steps"]);
    assert!(stderr.contains("LOCALCASE needs a value"), "{stderr}");
    let stderr = project.fail(&["verify", "none.test.steps"]);
    assert!(stderr.contains("failed to read"), "{stderr}");
    project.write("cases/zero.out", "1\n");
    project.fail(&["verify", "a.test.steps"]);
}

#[test]
fn unit_tests() {
    let unit_test = "competitive-verifier: UNITTEST UNIT_TEST_RESULT";
    let project = project(&[
        // Neither of them is a program.
        ("a_test.steps", &format!("# {unit_test}\nexit 1\n")),
        ("src/lib.rs", &format!("// {unit_test}\n")),
    ]);
    let verify = |result: Option<&str>| {
        let mut command = project.command_in(&project.work(), &["verify"]);
        command.env_remove("UNIT_TEST_RESULT");
        if let Some(result) = result {
            command.env("UNIT_TEST_RESULT", result);
        }
        crate::project::stderr(&command.output().unwrap())
    };
    for result in ["true", "true", "1", ""] {
        let stderr = verify(Some(result));
        assert!(stderr.contains("2 verified, 0 failed"), "{stderr}");
    }
    for result in ["false", "False", "0"] {
        let stderr = verify(Some(result));
        assert!(stderr.contains("0 verified, 2 failed"), "{stderr}");
        assert!(stderr.contains("the unit tests failed"), "{stderr}");
    }
    let stderr = verify(None);
    assert!(stderr.contains("UNIT_TEST_RESULT"), "{stderr}");
    assert!(stderr.contains("0 verified, 2 failed"), "{stderr}");
}

#[test]
fn unit_tests_add_to_other_checks() {
    let source = format!(
        "# competitive-verifier: UNITTEST UNIT_TEST_RESULT\n{}",
        solution(3)
    );
    let project = project(&[("a.test.steps", &source)]);
    let mut command = project.command_in(&project.work(), &["verify"]);
    let output = command.env("UNIT_TEST_RESULT", "true").output().unwrap();
    let stderr = crate::project::stderr(&output);
    assert!(stderr.contains("WA a"), "{stderr}");
}

/// Writes a problem that asks to multiply the input, as in the repository of Library Checker.
fn write_library_checker(project: &Project, factor: u32) {
    let repository = "../home/.cache/tj/library-checker-problems";
    let write = |name: &str, content: &str| {
        project.write(&format!("{repository}/{name}"), content);
    };
    write("common/testlib.h", "");
    // The checker is not shared, as it includes the parameters.
    write(
        "math/times/checker.cpp",
        "#include \"params.h\"\n#include <fstream>\n\
         int main(int, char** argv) { int a, b; std::ifstream(argv[2]) >> a;\n\
         std::ifstream(argv[3]) >> b; return a != b; }\n",
    );
    write(
        "math/times/info.toml",
        "[[tests]]\nname = 'example.in'\nnumber = 1\n",
    );
    write("math/times/gen/example_00.in", "1\n");
    write(
        "math/times/sol/correct.cpp",
        &format!("#include <cstdio>\nint main() {{ std::puts(\"{factor}\"); }}\n"),
    );
    // The SHA-256 of the files.
    let output = match factor {
        2 => "53c234e5e8472b6ac51c1ae1cab3fe06fad053beb8ebfd8977b010655bfdd3c3",
        3 => "1121cfccd5913f0a63fec40a6ffd44ea64f9dc135c66634ba001d10bcf4302a2",
        _ => unreachable!(),
    };
    let input = "4355a46b19d348dc2f57c046f8ef63d4538ebb936000f3c9ee954a27460dd865";
    write(
        "math/times/hash.json",
        &format!(r#"{{"example_00.in": "{input}", "example_00.out": "{output}"}}"#),
    );
}

#[test]
fn library_checker_changes_test_cases() {
    let project = Project::new(&[(
        "a.test.steps",
        "# verification-helper: PROBLEM https://judge.yosupo.jp/problem/times\nmultiply 2\n",
    )]);
    project.write(".verify-helper/config.toml", CONFIG);
    // This fails, as the stub doesn't know the arguments of Git.
    project.copy_stub(&format!("bin/git{}", std::env::consts::EXE_SUFFIX));
    let fetched = "../home/.cache/tj/library-checker-problems/.git/FETCH_HEAD";
    project.write(fetched, "x");
    let verify = || crate::project::stderr(&project.run(&["verify"]));

    write_library_checker(&project, 2);
    let stderr = verify();
    assert!(stderr.contains("1 verified,"), "{stderr}");
    let stderr = verify();
    assert!(stderr.contains("1 passed before"), "{stderr}");
    assert!(!stderr.contains("git"), "{stderr}");

    // Without a connection, the last known test cases stay.
    project.write(fetched, "");
    let stderr = verify();
    assert!(stderr.contains("may be outdated"), "{stderr}");
    assert!(stderr.contains("1 passed before"), "{stderr}");

    project.write(fetched, "x");
    write_library_checker(&project, 3);
    let stderr = verify();
    assert!(stderr.contains("generate: 1 cases"), "{stderr}");
    assert!(stderr.contains("1 failed"), "{stderr}");
    write_library_checker(&project, 2);
    let stderr = verify();
    assert!(stderr.contains("1 verified,"), "{stderr}");

    let checker = "../home/.cache/tj/library-checker-problems/math/times/checker.cpp";
    project.write(checker, "#include \"params.h\"\nint main() { return 1; }\n");
    let stderr = verify();
    assert!(stderr.contains("generate: 1 cases"), "{stderr}");
    assert!(stderr.contains("1 failed"), "{stderr}");
}

#[test]
fn annotations_in_macros() {
    let double = "#include <cstdio>\n\
        int main() { int x; std::scanf(\"%d\", &x); std::printf(\"%d\\n\", x * 2); }\n";
    let project = Project::new(&[
        (
            "a.test.cpp",
            &format!("#define LOCALCASE \"./cases\"\n{double}"),
        ),
        // This is not a program.
        ("b.test.cpp", "#define UNITTEST \"UNIT_TEST_RESULT\"\n"),
        ("cases/a.in", "1\n"),
        ("cases/a.out", "2\n"),
        (
            ".verify-helper/config.toml",
            "[[languages.cpp.environments]]\nCXX = 'c++'\n",
        ),
    ]);
    let verify = |result: &str| {
        let mut command = project.command_in(&project.work(), &["verify"]);
        let output = command.env("UNIT_TEST_RESULT", result).output().unwrap();
        crate::project::stderr(&output)
    };
    let stderr = verify("true");
    assert!(stderr.contains("2 verified, 0 failed"), "{stderr}");
    let stderr = verify("false");
    assert!(stderr.contains("1 failed"), "{stderr}");
    assert!(stderr.contains("1 passed before"), "{stderr}");
    project.write("cases/a.out", "3\n");
    let stderr = verify("true");
    assert!(stderr.contains("1 verified, 1 failed"), "{stderr}");
}

#[test]
fn local_cases_of_cargo_binaries() {
    let project = Project::new(&[
        (
            "Cargo.toml",
            "[package]\nname = 'solutions'\nedition = '2024'\n",
        ),
        (
            "src/bin/a.rs",
            "// competitive-verifier: LOCALCASE //cases\nfn main() { println!(\"2\"); }\n",
        ),
        ("cases/a.in", "1\n"),
        ("cases/a.out", "2\n"),
    ]);
    let stderr = crate::project::stderr(&project.run(&["verify"]));
    assert!(stderr.contains("1 verified, 0 failed"), "{stderr}");
}

#[test]
fn splits_files() {
    let names: Vec<_> = (0..12).map(|i| format!("{i}.test.steps")).collect();
    let files: Vec<_> = names
        .iter()
        .map(|name| (&**name, "# verification-helper: STANDALONE\n"))
        .collect();
    let project = project(&files);
    let mut found: Vec<_> = ["0", "1", "2"]
        .iter()
        .flat_map(|index| {
            let output = project.run(&["verify", "--split-size", "3", "--split-index", index]);
            assert!(output.status.success());
            let stderr = crate::project::stderr(&output);
            let files = stderr
                .lines()
                .filter_map(|line| line.strip_prefix("━━ verify: ")?.strip_suffix(" ━━"));
            files.map(str::to_owned).collect::<Vec<_>>()
        })
        .collect();
    found.sort();
    let mut names = names;
    names.sort();
    assert_eq!(found, names);

    for args in [
        &["--split-size", "3"][..],
        &["--split-index", "0"],
        &["--split-size", "0", "--split-index", "0"],
        &["--split-size", "3", "--split-index", "3"],
    ] {
        let stderr = project.fail(&[&["verify"], args].concat());
        assert!(stderr.contains("--split-"), "{stderr}");
    }
}

#[test]
fn summaries_tell_what_was_tested() {
    let source = format!(
        "// verification-helper: PROBLEM {URL}\n#include <cstdio>\n\
         int main() {{ int x; std::scanf(\"%d\", &x); std::printf(\"%d\\n\", x * 2); }}\n"
    );
    let project = project(&[("a.test.cpp", &source), ("lib/b.test.steps", &solution(2))]);
    let environment = "[[languages.cpp.environments]]\nCXX = 'c++'\n";
    let verify = |environments: &str| {
        project.write(
            ".verify-helper/config.toml",
            &format!("{CONFIG}{environments}"),
        );
        crate::project::stderr(&project.run(&["verify", "--force"]))
    };
    let stderr = verify(environment);
    assert!(stderr.contains("━━ AC  AC × 1 · max "), "{stderr}");
    assert!(stderr.contains(" MB · a.test.cpp"), "{stderr}");
    let path = std::path::Path::new("lib").join("b.test.steps");
    let title = format!(" MB · {}", path.display());
    assert!(stderr.contains(&title), "{stderr}");
    let stderr = verify(&environment.repeat(2));
    let title = " MB · a.test.cpp, c++";
    assert_eq!(stderr.matches(title).count(), 2, "{stderr}");
}
