#![allow(
    clippy::tests_outside_test_module,
    reason = "integration tests are outside of any module"
)]

mod cases;
mod contest;
#[cfg(unix)]
mod demo;
mod doctor;
mod library_checker;
mod live;
mod manual;
#[cfg(unix)]
mod orphans;
mod person;
#[cfg(unix)]
mod picture;
mod processes;
mod project;
mod running;
mod standings;
mod submit;
mod system;
mod verify;
mod watch;
