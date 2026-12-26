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
fn zero_slots_do_not_block() {
    assert_eq!(Slots::new(0).run(|| 1), 1);
}
