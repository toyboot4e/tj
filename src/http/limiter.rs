use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use crate::etiquette::{DEFAULT_INTERVAL, HOSTS};

/// Spaces out the requests to each host.
pub(super) struct Limiter {
    interval: fn(&str) -> Duration,
    /// When the next request to each host may start.
    next: Mutex<HashMap<String, Instant>>,
}

impl Limiter {
    pub(super) fn new(interval: fn(&str) -> Duration) -> Self {
        Self {
            interval,
            next: Mutex::default(),
        }
    }

    /// Blocks until a request to the host may start.
    pub(super) fn wait(&self, host: &str) {
        thread::sleep(self.reserve(host, Instant::now()));
    }

    /// Takes the next free slot of the host, and returns the time until then.
    fn reserve(&self, host: &str, now: Instant) -> Duration {
        let mut next = self.next.lock().unwrap_or_else(PoisonError::into_inner);
        let start = next.get(host).map_or(now, |&next| next.max(now));
        next.insert(host.to_owned(), start + (self.interval)(host));
        drop(next);
        start - now
    }
}

/// Returns the declared interval of a host.
pub(super) fn interval(host: &str) -> Duration {
    HOSTS
        .iter()
        .find(|h| h.name == host)
        .map_or(DEFAULT_INTERVAL, |h| h.interval)
}

#[cfg(test)]
mod tests;
