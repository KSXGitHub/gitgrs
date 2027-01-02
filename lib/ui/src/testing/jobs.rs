use super::Stage;
use crate::app::job_threads;
use gitgrs_worker::Task;
use std::sync::{
    Arc,
    mpsc::{self, RecvError, Sender},
};

/// Jobs that keep every thread busy.
#[must_use]
pub(crate) struct HeldJobs {
    jobs: Vec<(Sender<()>, Task<(), RecvError>)>,
    _hold: Arc<()>,
}

impl Stage {
    /// Let no job begin that is asked for from now on, until the result is dropped.
    pub(crate) fn hold_jobs(&mut self) -> HeldJobs {
        self.hold_jobs_and(|| {})
    }

    /// Hold the jobs, and do something on each thread once it has nothing else to do.
    fn hold_jobs_and(&mut self, begin: impl Fn() + Clone + Send + 'static) -> HeldJobs {
        let mut held = HeldJobs {
            jobs: Vec::new(),
            _hold: Arc::clone(&self.hold),
        };
        self.act(|env| {
            for _ in 0..job_threads().get() {
                let (hold, released) = mpsc::channel();
                let begin = begin.clone();
                let job = env.spawner.spawn(move |_, _| {
                    begin();
                    released.recv()
                });
                held.jobs.push((hold, job));
            }
        });
        held
    }

    /// Wait for every job that changes files to be over, and for the window to know of it.
    pub(crate) fn finish_writing(&mut self) {
        self.act(|env| env.spawner.wait_for_writers());
        // Only now does the window ask for the job that reads the repository again.
        self.frame();
        self.finish_jobs();
    }

    /// Wait for every job that computes to be over, and draw what it found.
    pub(crate) fn finish_jobs(&mut self) {
        let (begin, begun) = mpsc::channel();
        let threads = job_threads().get();
        let held = self.hold_jobs_and(move || begin.send(()).expect("somebody waits for it"));
        // Once all threads are at one of these, none is at another job.
        for _ in 0..threads {
            begun.recv().expect("the job begins");
        }
        drop(held);
        self.frame();
    }
}
