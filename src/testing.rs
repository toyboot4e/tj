//! What unit tests share.

#![expect(
    clippy::redundant_pub_crate,
    reason = "`unreachable_pub` refuses a plain `pub` here"
)]

use std::env::{self, consts::EXE_SUFFIX};

/// Returns a command that takes steps separated by spaces with `testing/stub.rs`.
pub(crate) fn stub(steps: &str) -> Vec<String> {
    let name = format!("examples/stub{EXE_SUFFIX}");
    let stub = env::current_exe()
        .unwrap()
        .ancestors()
        .map(|dir| dir.join(&name))
        .find(|path| path.is_file())
        .expect("run `cargo build --examples` first");
    let mut argv = vec![stub.display().to_string()];
    argv.extend(steps.split_whitespace().map(str::to_owned));
    argv
}
