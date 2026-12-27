//! Tests that need a running contest and a person who takes part in it. Run them with
//! `just test-contest`.
//!
//! They submit only a solution of the person, who confirms it.

use crate::{
    person::{ask, ask_file, command, confirm, succeed, verdict},
    project::Project,
};

#[test]
#[ignore = "needs a running contest of AtCoder"]
fn atcoder() {
    let project = Project::new(&[]);
    let contest = ask("ID of the running contest, such as abc300");
    // The test project has no credentials.
    let stderr = project.fail(&["tasks", &contest]);
    assert!(stderr.contains("tj login"), "{stderr}");

    let work = project.work();
    succeed(command(
        &project,
        &work,
        &["new", &contest, "--choice", "next"],
    ));
    let task = work.join(&contest).join("a");
    assert!(task.join("tests/sample-1.in").is_file());
    confirm(&format!(
        "Do the samples in {} match the page?",
        task.display()
    ));

    let file = ask_file("When you have solved A, the path of your solution");
    let stdout = succeed(command(&project, &task, &["submit", &file, "--no-watch"]));
    assert!(stdout.is_empty(), "AtCoder asked for a CAPTCHA, or refused");
    verdict(command(&project, &task, &["watch"]));
    confirm("Does the verdict match the page?");
    eprintln!("try the keys at the bottom, wait for an update and quit");
    let status = command(&project, &task, &["standings"]).status().unwrap();
    assert!(status.success());
    confirm(
        "Do your rank and your favorites match the page, and the performances match ac-predictor?",
    );
}

#[test]
#[ignore = "needs a running contest of Codeforces and Competitive Companion"]
fn codeforces() {
    let project = Project::new(&[]);
    let handle = ask("Your handle on Codeforces");
    let settings = format!("codeforces_handle = {handle:?}\n");
    project.write("../home/.config/tj/config.toml", &settings);
    let contest = ask("ID of the running contest, such as 1900");

    let work = project.work();
    succeed(command(
        &project,
        &work,
        &["new", &contest, "--choice", "all"],
    ));
    let root = work.join(&contest);
    eprintln!("click the extension on https://codeforces.com/contest/{contest}");
    succeed(command(&project, &root, &["listen"]));
    let task = root.join("a");
    assert!(task.join("tests/sample-1.in").is_file());

    let file = ask_file("When you have solved A, the path of your solution");
    eprintln!("check that the page has A selected and submit");
    verdict(command(&project, &task, &["submit", &file]));
    confirm("Does the verdict match the page, such as \"pretests passed\"?");
}
