//! Work for a few threads, with results in a fixed order.
use std::sync::atomic::{AtomicUsize, Ordering};

const THREADS: usize = 4;

/// Runs one job for every number below `count`. Every thread prepares its own tools once, because
/// made-up learners stay on the thread they were made on.
pub fn spread<C, T: Send>(
    count: usize,
    prepare: impl Fn() -> C + Sync,
    job: impl Fn(usize, &C) -> T + Sync,
) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let mut found: Vec<(usize, T)> = std::thread::scope(|scope| {
        let work = || {
            let tools = prepare();
            let mut own = Vec::new();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                if at >= count {
                    return own;
                }
                own.push((at, job(at, &tools)));
            }
        };
        let threads: Vec<_> = (0..THREADS).map(|_| scope.spawn(work)).collect();
        let done = threads.into_iter().map(|thread| thread.join());
        done.flat_map(|own| own.expect("a job failed")).collect()
    });
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, result)| result).collect()
}
