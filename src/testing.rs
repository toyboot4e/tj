//! What unit tests share.

use std::env::{self, consts::EXE_SUFFIX};

/// Returns a command that takes steps separated by spaces with `testing/stub.rs`.
pub(crate) fn stub(steps: &str) -> Vec<String> {
    let name = format!("examples/stub{EXE_SUFFIX}");
    let stub = env::current_exe()
        .unwrap()
        .ancestors()
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
        .expect("run `cargo test` without choosing targets, to build examples");
    let mut argv = vec![stub.display().to_string()];
    argv.extend(steps.split_whitespace().map(str::to_owned));
    argv
}
