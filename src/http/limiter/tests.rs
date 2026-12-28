use super::*;

const INTERVAL: Duration = Duration::from_millis(50);
const LONG: Duration = Duration::from_secs(10);

#[test]
fn spaces_requests_to_each_host() {
    let limiter = Limiter::new(|host| if host == "slow" { LONG } else { INTERVAL });
    let start = Instant::now();
    limiter.wait("slow");
    for _ in 0..3 {
        limiter.wait("fast");
    }
    assert!(start.elapsed() >= INTERVAL * 2);
    assert!(start.elapsed() < LONG);
}

#[test]
fn quiet_hosts_save_up_no_requests() {
    let limiter = Limiter::new(|_| INTERVAL);
    limiter.wait("a");
    thread::sleep(INTERVAL * 3);
    let start = Instant::now();
    limiter.wait("a");
    limiter.wait("a");
    assert!(start.elapsed() >= INTERVAL);
}
