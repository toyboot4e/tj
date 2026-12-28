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

#[test]
fn hosts_have_their_intervals() {
    assert_eq!(interval("codeforces.com"), Duration::from_secs(2));
    assert_eq!(
        interval("judgedat.u-aizu.ac.jp"),
        Duration::from_millis(100)
    );
    assert_eq!(interval("example.com"), Duration::from_secs(1));
}
