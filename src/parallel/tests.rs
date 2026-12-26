use std::time::Duration;

use super::*;

#[test]
fn slots_limit_concurrency() {
    let slots = Slots::new(2);
    let (running, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
    map(&[(); 8], 8, |()| {
        slots.run(|| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            thread::sleep(Duration::from_millis(20));
            running.fetch_sub(1, Ordering::SeqCst);
        });
    });
    assert_eq!(peak.into_inner(), 2);
}

#[test]
fn try_map_stops_after_a_failure() {
    let calls = AtomicUsize::new(0);
    let result = try_map(&[1, 2, 3, 4], 1, |&x| {
        calls.fetch_add(1, Ordering::SeqCst);
        if x == 2 { Err(x) } else { Ok(x) }
    });
    assert_eq!(result, Err(2));
    assert_eq!(calls.into_inner(), 2);
}

#[test]
fn zero_slots_do_not_block() {
    assert_eq!(Slots::new(0).run(|| 1), 1);
}

#[test]
fn default_jobs_follow_cpus() {
    let cpus = thread::available_parallelism().unwrap().get();
    let jobs = default_jobs();
    assert!((1..=8).contains(&jobs));
    assert_eq!(jobs == 1, cpus == 1);
}

#[test]
fn timed_jobs_leave_cpus_free() {
    let cpus = thread::available_parallelism().unwrap().get();
    let jobs = timed_jobs();
    assert!((1..=8).contains(&jobs));
    assert!(jobs == 1 || jobs * 2 <= cpus);
    assert_eq!(jobs == 1, cpus < 4);
}

#[test]
fn prints_in_order() {
    let output = Mutex::new(String::new());
    let printer = InOrder::new(|text| output.lock().unwrap().push_str(text));
    let shown = || output.lock().unwrap().clone();
    printer.write(1, "b");
    printer.finish(2);
    assert_eq!(shown(), "");
    printer.write(0, "a");
    assert_eq!(shown(), "a");
    printer.finish(0);
    // The next item continues without waiting for its end.
    assert_eq!(shown(), "ab");
    printer.write(1, "c");
    assert_eq!(shown(), "abc");
    printer.finish(1);
    printer.write(3, "d");
    assert_eq!(shown(), "abcd");
}
