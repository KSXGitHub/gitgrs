use std::{
    num::NonZeroUsize,
    sync::{Mutex, PoisonError},
    thread,
};

/// Share `jobs` out among this thread and as many others as `threads` allows, and
/// return once every job is done.
pub(crate) fn run_all<Job: Send>(jobs: Vec<Job>, threads: NonZeroUsize, run: impl Fn(Job) + Sync) {
    let queue = Mutex::new(jobs.into_iter());
    let next = || queue.lock().unwrap_or_else(PoisonError::into_inner).next();
    let work = || {
        while let Some(job) = next() {
            run(job);
        }
    };
    thread::scope(|scope| {
        for _ in 1..threads.get() {
            // A thread that the system refuses leaves its share to the others.
            drop(thread::Builder::new().spawn_scoped(scope, work));
        }
        work();
    });
}

#[cfg(test)]
mod tests;
