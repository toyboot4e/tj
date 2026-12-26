use std::{
    env::{self, consts::EXE_SUFFIX},
    ffi::OsString,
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
        let mut command = Command::new(env!("CARGO_BIN_EXE_tj"));
        command
            .args(args)
            .current_dir(dir)
            .env(
                "PATH",
                path_with(&[self.path("bin"), stub().parent().unwrap().into()]),
            )
            .env("HOME", self.path("home"))
            .env("USERPROFILE", self.path("home"))
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_DATA_HOME")
            .env_remove("XDG_CACHE_HOME")
            .env_remove("YUKICODER_TOKEN")
            .stdin(Stdio::null());
        command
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
pub(super) fn stub() -> PathBuf {
    let tj = Path::new(env!("CARGO_BIN_EXE_tj"));
    let stub = tj
        .with_file_name("examples")
        .join(format!("stub{EXE_SUFFIX}"));
    assert!(
        stub.is_file(),
        "run `cargo test` without choosing targets, to build examples"
    );
    stub
}

fn path_with(dirs: &[PathBuf]) -> OsString {
    let path = env::var_os("PATH").unwrap();
    env::join_paths(dirs.iter().cloned().chain(env::split_paths(&path))).unwrap()
}

pub(super) fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
