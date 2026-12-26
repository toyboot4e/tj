use std::{
    sync::{
        Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};

/// Applies `f` to every item on up to `jobs` threads, keeping the order of the results.
///
/// ```
/// assert_eq!(tj::parallel::map(&[1, 2, 3], 2, |x| x * 2), [2, 4, 6]);
/// ```
pub fn map<T: Sync, R: Send>(items: &[T], jobs: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let results = Mutex::new(Vec::with_capacity(items.len()));
    thread::scope(|scope| {
        for _ in 0..jobs.clamp(1, items.len().max(1)) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    let result = f(item);
                    results
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((i, result));
                }
            });
        }
    });
    let mut results = results.into_inner().unwrap_or_else(PoisonError::into_inner);
    results.sort_by_key(|&(i, _)| i);
    results.into_iter().map(|(_, result)| result).collect()
}

/// Does the same as [`map`], but starts nothing more once an item fails.
///
/// ```
/// assert_eq!(tj::parallel::try_map(&["1", "2"], 2, |s| s.parse()), Ok(vec![1, 2]));
/// assert!(tj::parallel::try_map(&["1", "x"], 2, |s| s.parse::<u8>()).is_err());
/// ```
///
/// # Errors
///
/// Fails with the error of the first item that failed, in the order of the items.
pub fn try_map<T: Sync, R: Send, E: Send>(
    items: &[T],
    jobs: usize,
    f: impl Fn(&T) -> Result<R, E> + Sync,
) -> Result<Vec<R>, E> {
    let failed = AtomicBool::new(false);
    map(items, jobs, |item| {
        if failed.load(Ordering::Relaxed) {
            return None;
        }
        let result = f(item);
        if result.is_err() {
            failed.store(true, Ordering::Relaxed);
        }
        Some(result)
    })
    .into_iter()
    .flatten()
    .collect()
}

/// Returns the number of threads for work whose timing doesn't matter: one for each CPU, up to 8.
#[must_use]
pub fn default_jobs() -> usize {
    thread::available_parallelism().map_or(1, |n| n.get().min(8))
}

/// Limits how many programs run at the same time across threads.
#[derive(Debug)]
pub struct Slots {
    free: Mutex<usize>,
    released: Condvar,
}

impl Slots {
    #[must_use]
    pub fn new(count: usize) -> Self {
        Self {
            free: Mutex::new(count.max(1)),
            released: Condvar::new(),
        }
    }

    /// Calls `f` once a slot is free.
    pub fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        let free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        *self
            .released
            .wait_while(free, |free| *free == 0)
            .unwrap_or_else(PoisonError::into_inner) -= 1;
        let _slot = Slot(self);
        f()
    }
}

struct Slot<'a>(&'a Slots);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        *self.0.free.lock().unwrap_or_else(PoisonError::into_inner) += 1;
        self.0.released.notify_one();
    }
}

#[cfg(test)]
mod tests;
