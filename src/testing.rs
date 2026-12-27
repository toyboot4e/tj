//! What unit tests share.

#![expect(
    clippy::redundant_pub_crate,
    reason = "`unreachable_pub` refuses a plain `pub` here"
)]

use std::{
    env::{self, consts::EXE_SUFFIX},
    time::Duration,
};

use crate::process::Execution;

/// Returns a command that runs `testing/stub.rs` with steps separated by spaces.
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

/// Replaces the time and the memory, which differ in each run, so that snapshots can have them.
pub(crate) const fn fix_usage(execution: &mut Execution) {
    execution.elapsed = Duration::from_millis(12);
    execution.memory = 3_000_000;
}
