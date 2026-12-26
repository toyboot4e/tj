use super::*;

#[test]
fn spaces_requests_to_each_host() {
    let limiter = Limiter::new(interval);
    let now = Instant::now();
    for host in HOSTS {
        assert_eq!(limiter.reserve(host.name, now), Duration::ZERO);
        assert_eq!(limiter.reserve(host.name, now), host.interval);
        assert_eq!(limiter.reserve(host.name, now), host.interval * 2);
        let later = now + host.interval * 9;
        assert_eq!(limiter.reserve(host.name, later), Duration::ZERO);
    }
    assert_eq!(limiter.reserve("example.com", now), Duration::ZERO);
    assert_eq!(limiter.reserve("example.com", now), DEFAULT_INTERVAL);
}
