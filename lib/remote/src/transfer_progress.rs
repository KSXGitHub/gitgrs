use crate::interruptible::POLL_INTERVAL;
use gitgrs_worker::Progress;
use gix::progress::{Count, Id, MessageLevel, NestedProgress, Step, StepShared, Unit};
use gix_pack::index::write::ProgressId;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
};

/// Turns what the library counts while it receives a pack into one fraction:
/// every object is counted when it arrives and when it is indexed.
pub(crate) struct TransferProgress {
    shared: Arc<Counters>,
    sampler: Option<JoinHandle<()>>,
}

#[derive(Default)]
struct Counters {
    received: StepShared,
    indexed: StepShared,
    total: AtomicUsize,
    finished: AtomicBool,
}

impl Counters {
    fn publish(&self, progress: &Progress) {
        let count = |counter: &AtomicUsize| {
            u64::try_from(counter.load(Ordering::Relaxed)).unwrap_or(u64::MAX)
        };
        progress.set_total(count(&self.total).saturating_mul(2));
        progress.set_done(count(&self.received).saturating_add(count(&self.indexed)));
    }
}

impl TransferProgress {
    /// The library's threads count without a call that could be listened to, so
    /// a thread of this reads the counters until this is dropped.
    pub(crate) fn new(progress: &Progress) -> Self {
        let shared = Arc::<Counters>::default();
        let counters = Arc::clone(&shared);
        let progress = progress.clone();
        let sampler = thread::Builder::new()
            .name("gitgrs-remote-progress".to_owned())
            .spawn(move || {
                while !counters.finished.load(Ordering::Relaxed) {
                    counters.publish(&progress);
                    thread::park_timeout(POLL_INTERVAL);
                }
                counters.publish(&progress);
            });
        Self {
            shared,
            sampler: sampler.ok(),
        }
    }

    /// What to give to the library.
    pub(crate) fn sink(&self) -> Sink {
        Sink {
            shared: Arc::clone(&self.shared),
            counter: StepShared::default(),
            counts_received: false,
        }
    }
}

impl Drop for TransferProgress {
    fn drop(&mut self) {
        self.shared.finished.store(true, Ordering::Relaxed);
        if let Some(sampler) = self.sampler.take() {
            sampler.thread().unpark();
            // The thread has nothing to report but that it is done.
            let _ = sampler.join();
        }
    }
}

/// One of the library's counters.
pub(crate) struct Sink {
    shared: Arc<Counters>,
    counter: StepShared,
    counts_received: bool,
}

impl Count for Sink {
    fn set(&self, step: Step) {
        self.counter.store(step, Ordering::Relaxed);
    }

    fn step(&self) -> Step {
        self.counter.load(Ordering::Relaxed)
    }

    fn inc_by(&self, step: Step) {
        self.counter.fetch_add(step, Ordering::Relaxed);
    }

    fn counter(&self) -> StepShared {
        Arc::clone(&self.counter)
    }
}

impl gix::Progress for Sink {
    fn init(&mut self, max: Option<Step>, _: Option<Unit>) {
        if let Some(total) = max.filter(|_| self.counts_received) {
            self.shared.total.store(total, Ordering::Relaxed);
        }
    }

    fn set_name(&mut self, _: String) {}

    fn name(&self) -> Option<String> {
        None
    }

    fn id(&self) -> Id {
        gix::progress::UNKNOWN
    }

    fn message(&self, _: MessageLevel, _: String) {}
}

impl NestedProgress for Sink {
    type SubProgress = Self;

    fn add_child(&mut self, _: impl Into<String>) -> Self {
        Self {
            shared: Arc::clone(&self.shared),
            counter: StepShared::default(),
            counts_received: false,
        }
    }

    fn add_child_with_id(&mut self, name: impl Into<String>, id: Id) -> Self {
        let counter = if id == Id::from(ProgressId::IndexObjects) {
            &self.shared.received
        } else if id == Id::from(ProgressId::ResolveObjects) {
            &self.shared.indexed
        } else {
            return self.add_child(name);
        };
        Self {
            counter: Arc::clone(counter),
            counts_received: id == Id::from(ProgressId::IndexObjects),
            shared: Arc::clone(&self.shared),
        }
    }
}
