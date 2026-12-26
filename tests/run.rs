use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{Command, Output},
};

use tempfile::TempDir;

const CONFIG: &str = r#"
[languages.sh]
compile = "cp {path} {tempdir}/solution"
execute = "sh {tempdir}/solution"
"#;

struct Project(TempDir);

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let project = Self(tempfile::tempdir().unwrap());
        let oj = project.path().join(".bin/oj");
        project.write(".bin/oj", include_str!("fake-oj.sh"));
        fs::set_permissions(oj, fs::Permissions::from_mode(0o755)).unwrap();
        project.write(".verify-helper/config.toml", CONFIG);
        for (path, content) in files {
            project.write(path, content);
        }
        project
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn write(&self, path: &str, content: &str) {
        let path = self.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn run(&self, args: &[&str]) -> Output {
        let path = env::var_os("PATH").unwrap();
        let dirs = std::iter::once(self.path().join(".bin")).chain(env::split_paths(&path));
        Command::new(env!("CARGO_BIN_EXE_toy-verify"))
            .arg("run")
            .args(args)
            .current_dir(self.path())
            .env("PATH", env::join_paths(dirs).unwrap())
            .env("FAKE_OJ_LOG", self.path().join(".oj.log"))
            .env("YUKICODER_TOKEN", "hunter2")
            .env_remove("DROPBOX_TOKEN")
            .output()
            .unwrap()
    }

    fn count(&self, subcommand: &str) -> usize {
        fs::read_to_string(self.path().join(".oj.log"))
            .unwrap_or_default()
            .lines()
            .filter(|line| line.starts_with(subcommand))
            .count()
    }
}

fn solution(problem: &str, factor: u32) -> String {
    format!(
        "# verification-helper: PROBLEM https://example.com/{problem}\nread -r x\necho $((x * {factor}))\n"
    )
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn reports_each_result() {
    let project = Project::new(&[
        ("ok.test.sh", &solution("a", 2)),
        ("dir with space/ok.test.sh", &solution("a", 2)),
        ("wrong.test.sh", &solution("a", 3)),
        ("ignored.test.sh", "# verification-helper: IGNORE\n"),
        ("no-problem.test.sh", "echo 42\n"),
        ("library.sh", "exit 1\n"),
        (".hidden/x.test.sh", "exit 1\n"),
    ]);
    let output = project.run(&[]);
    let stderr = stderr(&output);

    assert!(!output.status.success());
    assert!(
        stderr.contains("2 verified, 2 failed, 1 ignored, 0 not run"),
        "{stderr}"
    );
    assert!(stderr.contains("failed: wrong.test.sh"), "{stderr}");
    assert!(stderr.contains("PROBLEM is not specified"), "{stderr}");
}

#[test]
fn reuses_downloaded_cases() {
    let project = Project::new(&[("ok.test.sh", &solution("a", 2))]);
    for _ in 0..2 {
        let output = project.run(&["ok.test.sh"]);
        assert!(output.status.success(), "{}", stderr(&output));
    }
    assert_eq!(project.count("download"), 1);
    assert_eq!(project.count("test"), 2);
}

#[test]
fn does_not_reuse_partial_download() {
    let project = Project::new(&[("x.test.sh", &solution("broken", 2))]);
    for _ in 0..2 {
        assert!(!project.run(&[]).status.success());
    }
    assert_eq!(project.count("download"), 2);
    assert_eq!(project.count("test"), 0);
}

#[test]
fn does_not_log_tokens() {
    let project = Project::new(&[("ok.test.sh", &solution("a", 2))]);
    let output = project.run(&[]);
    assert!(!stderr(&output).contains("hunter2"));
    let log = fs::read_to_string(project.path().join(".oj.log")).unwrap();
    assert!(log.contains("--yukicoder-token hunter2"));
}

#[test]
fn fails_when_timeout_leaves_files() {
    let project = Project::new(&[("ok.test.sh", &solution("a", 2))]);
    let output = project.run(&["--timeout", "0"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("not run: ok.test.sh"));
}
