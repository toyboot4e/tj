use std::{
    sync::{
        Barrier,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use super::*;
use crate::session::Session;

const AOJ: [&str; 2] = [
    "https://onlinejudge.u-aizu.ac.jp/problems/DSL_1_A",
    "https://onlinejudge.u-aizu.ac.jp/problems/DSL_2_A",
];
const LIBRARY_CHECKER: &str = "https://judge.yosupo.jp/problem/unionfind";

#[test]
fn failures_are_not_retried() {
    let client = Client::new(Session::default());
    let downloads = Downloads::new(&client);
    let calls = AtomicUsize::new(0);
    for _ in 0..2 {
        let outcome = downloads.get_with(AOJ[0], || {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(Error::NoCases)
        });
        assert!(outcome.is_err());
    }
    assert_eq!(calls.into_inner(), 1);
}

#[test]
fn one_download_at_a_time_from_a_judge() {
    let client = Client::new(Session::default());
    let downloads = Downloads::new(&client);
    let (running, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
    thread::scope(|scope| {
        for url in AOJ {
            let (downloads, running, peak) = (&downloads, &running, &peak);
            scope.spawn(move || {
                downloads.get_with(url, || {
                    let now = running.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(20));
                    running.fetch_sub(1, Ordering::SeqCst);
                    Ok(PathBuf::new())
                })
            });
        }
    });
    assert_eq!(peak.into_inner(), 1);
}

#[test]
fn judges_do_not_wait_for_each_other() {
    let client = Client::new(Session::default());
    let downloads = Downloads::new(&client);
    // Neither download ends before the other one starts.
    let both = Barrier::new(2);
    thread::scope(|scope| {
        for url in [AOJ[0], LIBRARY_CHECKER] {
            let (downloads, both) = (&downloads, &both);
            scope.spawn(move || {
                downloads.get_with(url, || {
                    both.wait();
                    Ok(PathBuf::new())
                })
            });
        }
    });
}
