use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// How far a job is, written by the job and read by the frame loop.
#[derive(Clone, Debug, Default)]
pub struct Progress(Arc<Counters>);

#[derive(Debug, Default)]
struct Counters {
    done: AtomicU64,
    total: AtomicU64,
}

/// A share of the work, from `0.0` to `1.0`.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Fraction(f32);

impl Fraction {
    #[must_use]
    pub fn get(self) -> f32 {
        self.0
    }
}

impl Progress {
    pub fn set_total(&self, total: u64) {
        self.0.total.store(total, Ordering::Relaxed);
    }

    pub fn set_done(&self, done: u64) {
        self.0.done.store(done, Ordering::Relaxed);
    }

    pub fn advance(&self, by: u64) {
        self.0.done.fetch_add(by, Ordering::Relaxed);
    }

    #[must_use]
    pub fn done(&self) -> u64 {
        self.0.done.load(Ordering::Relaxed)
    }

    /// Nothing until the total is known.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "a progress bar is narrower than an `f32` is precise"
    )]
    pub fn fraction(&self) -> Option<Fraction> {
        let total = self.0.total.load(Ordering::Relaxed);
        (total > 0).then(|| Fraction((self.done() as f32 / total as f32).min(1.0)))
    }
}
