use std::{
    collections::BTreeMap,
    panic::resume_unwind,
    sync::{
        Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
};

/// Whether the system has threads.
pub const HAS_THREADS: bool = cfg!(not(target_os = "wasi"));

/// Applies `f` to every item on up to `jobs` threads, keeping the order of the results.
///
/// ```
/// assert_eq!(tj::parallel::map(&[1, 2, 3], 2, |x| x * 2), [2, 4, 6]);
/// ```
pub fn map<T: Sync, R: Send>(items: &[T], jobs: usize, f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if !HAS_THREADS {
        return items.iter().map(f).collect();
    }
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

/// Runs both at the same time if there are threads, and returns the results.
///
/// ```
/// assert_eq!(tj::parallel::join(|| 1, || "a"), (1, "a"));
/// ```
pub fn join<A: Send, B>(a: impl FnOnce() -> A + Send, b: impl FnOnce() -> B) -> (A, B) {
    if !HAS_THREADS {
        return (a(), b());
    }
    thread::scope(|scope| {
        let a = scope.spawn(a);
        let b = b();
        (a.join().unwrap_or_else(|panic| resume_unwind(panic)), b)
    })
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

/// Returns the number of threads for programs whose time is measured: half of the CPUs, up to 8.
///
/// Programs that share every CPU take longer, and could exceed their time limits.
#[must_use]
pub fn timed_jobs() -> usize {
    thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8))
}

/// Prints the texts of items that run at the same time in the order of the items.
///
/// The first unfinished item prints right away, and the texts of later ones wait for it.
///
/// ```
/// let output = std::sync::Mutex::new(String::new());
/// let printer = tj::parallel::InOrder::new(|text| output.lock().unwrap().push_str(text));
/// printer.write(1, "b");
/// printer.finish(1);
/// printer.write(0, "a");
/// printer.finish(0);
/// assert_eq!(*output.lock().unwrap(), "ab");
/// ```
#[derive(Debug)]
pub struct InOrder<F> {
    queue: Mutex<Queue>,
    print: F,
}

#[derive(Debug, Default)]
struct Queue {
    /// The index of the first unfinished item.
    current: usize,
    waiting: BTreeMap<usize, Waiting>,
}

#[derive(Debug, Default)]
struct Waiting {
    text: String,
    is_finished: bool,
}

impl<F: Fn(&str)> InOrder<F> {
    pub const fn new(print: F) -> Self {
        Self {
            queue: Mutex::new(Queue {
                current: 0,
                waiting: BTreeMap::new(),
            }),
            print,
        }
    }

    /// Prints a text of the item with the index, or keeps it until the earlier items finish.
    pub fn write(&self, index: usize, text: &str) {
        let mut queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        if index == queue.current {
            (self.print)(text);
        } else {
            queue.waiting.entry(index).or_default().text.push_str(text);
        }
    }

    /// Lets the next items print. Every item has to finish, even without any text.
    pub fn finish(&self, index: usize) {
        let mut queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        queue.waiting.entry(index).or_default().is_finished = true;
        loop {
            let current = queue.current;
            let Some(item) = queue.waiting.remove(&current) else {
                break;
            };
            if !item.text.is_empty() {
                (self.print)(&item.text);
            }
            if !item.is_finished {
                break;
            }
            queue.current += 1;
        }
    }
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
