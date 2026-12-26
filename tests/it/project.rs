#![expect(
    clippy::redundant_pub_crate,
    reason = "`unreachable_pub` refuses a plain `pub` here"
)]

use std::{
    env::{self, consts::EXE_SUFFIX},
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

use tempfile::TempDir;

/// A directory to run the command in, with its own home directory.
pub(super) struct Project {
    root: TempDir,
}

impl Project {
    pub(super) fn new(files: &[(&str, &str)]) -> Self {
        let project = Self {
            root: tempfile::tempdir().unwrap(),
        };
        fs::create_dir_all(project.path("home")).unwrap();
        fs::create_dir_all(project.path("work")).unwrap();
        for (path, content) in files {
            project.write(path, content);
        }
        project
    }

    pub(super) fn path(&self, path: &str) -> PathBuf {
        self.root.path().join(path)
    }

    pub(super) fn work(&self) -> PathBuf {
        self.path("work")
    }

    pub(super) fn write(&self, path: &str, content: &str) {
        let path = self.work().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    pub(super) fn read(&self, path: &str) -> String {
        fs::read_to_string(self.work().join(path)).unwrap()
    }

    pub(super) fn command_in(&self, dir: &Path, args: &[&str]) -> Command {
        let mut command = self.program_in(dir, env!("CARGO_BIN_EXE_tj").as_ref());
        command.args(args);
        command
    }

    /// Runs a program with the home directory of the project.
    pub(super) fn program_in(&self, dir: &Path, program: &OsStr) -> Command {
        let mut command = Command::new(program);
        command
            .current_dir(dir)
            .env("PATH", path_with(&self.programs()))
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_CACHE_HOME")
            .env_remove("YUKICODER_TOKEN")
            .stdin(Stdio::null());
        command
    }

    /// Does the same as [`Self::command_in`], but takes the given pages instead of the network.
    pub(super) fn offline(&self, args: &[&str], pages: &[(&str, &str)]) -> Command {
        for (url, content) in pages {
            let name = url.replace(|c: char| !c.is_ascii_alphanumeric(), "_");
            self.write(&format!("../pages/{name}"), content);
        }
        let mut command = self.program_in(&self.work(), example("offline").as_ref());
        command
            .args(args)
            .env("TJ_PAGES", self.path("pages"))
            .env("TJ_NOW", "0");
        command
    }

    /// Lists the directories of programs that commands can use.
    fn programs(&self) -> Vec<PathBuf> {
        let mut dirs = vec![self.path("bin"), stub().parent().unwrap().into()];
        // The `cargo` of rustup doesn't work with another home directory, but the real one does.
        if let Some(cargo) = env::var_os("CARGO") {
            dirs.extend(Path::new(&cargo).parent().map(Path::to_owned));
        }
        dirs
    }

    /// Caches the test cases of a problem that asks to double the input, and returns its URL.
    pub(super) fn cache_problem(&self) -> &'static str {
        // The SHA-256 of the URL.
        const CACHE: &str = "75fa9e6e7849c512fa774a71cd0a886462601874daade8d4bcceaf5ceb66f766";
        let test = format!(".verify-helper/cache/{CACHE}/test");
        self.write(&format!("{test}/a.in"), "21\n");
        self.write(&format!("{test}/a.out"), "42\n");
        "https://onlinejudge.u-aizu.ac.jp/problems/TEST"
    }

    /// Copies the stub, which acts by its name.
    pub(super) fn copy_stub(&self, path: &str) {
        let path = self.path(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(stub(), path).unwrap();
    }

    pub(super) fn run(&self, args: &[&str]) -> Output {
        self.command_in(&self.work(), args).output().unwrap()
    }

    #[track_caller]
    pub(super) fn succeed(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(output.status.success(), "{}", stderr(&output));
        String::from_utf8(output.stdout).unwrap()
    }

    #[track_caller]
    pub(super) fn fail(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert!(!output.status.success(), "{}", stderr(&output));
        stderr(&output)
    }
}

/// Finds the program of `src/testing/stub.rs`, which stands in for solutions and other programs.
fn stub() -> PathBuf {
    example("stub")
}

pub(super) fn example(name: &str) -> PathBuf {
    let tj = Path::new(env!("CARGO_BIN_EXE_tj"));
    let example = tj
        .with_file_name("examples")
        .join(format!("{name}{EXE_SUFFIX}"));
    assert!(example.is_file(), "run `cargo build --examples` first");
    example
}

fn path_with(dirs: &[PathBuf]) -> OsString {
    let path = env::var_os("PATH").unwrap();
    env::join_paths(dirs.iter().cloned().chain(env::split_paths(&path))).unwrap()
}

pub(super) fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
