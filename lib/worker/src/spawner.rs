use crate::{
    Cancel, Progress,
    task::{JobFailure, JobResult, Outbox, Stream, Task},
};
use crossbeam_channel::{Sender, unbounded};
use derive_more::{Display, Error};
use std::{
    any::Any,
    fmt, mem,
    num::NonZeroUsize,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
};

type Job = Box<dyn FnOnce() + Send>;

/// Called from a job's thread whenever the frame loop has something to look at.
#[derive(Clone)]
pub struct Waker(Arc<dyn Fn() + Send + Sync>);

impl Waker {
    pub fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        Self(Arc::new(wake))
    }

    pub fn wake(&self) {
        (self.0)();
    }
}

impl fmt::Debug for Waker {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Waker")
    }
}

/// The operating system refused to start a thread.
#[derive(Debug, Display, Error)]
#[display("could not start a worker thread: {_0}")]
pub struct SpawnError(#[error(source)] std::io::Error);

/// Starts jobs on background threads.
#[derive(Clone, Debug)]
pub struct Spawner {
    queue: Sender<Job>,
    waker: Waker,
    /// The threads that change files.
    writers: Arc<Mutex<Vec<JoinHandle<()>>>>,
}

impl Spawner {
    /// Start the threads that [`Self::spawn`] shares out.
    ///
    /// They end once every clone of the spawner is gone.
    pub fn new(threads: NonZeroUsize, waker: Waker) -> Result<Self, SpawnError> {
        let (queue, jobs) = unbounded::<Job>();
        for index in 0..threads.get() {
            let jobs = jobs.clone();
            thread::Builder::new()
                .name(format!("gitgrs-worker-{index}"))
                .spawn(move || {
                    for job in jobs {
                        job();
                    }
                })
                .map_err(SpawnError)?;
        }
        Ok(Self {
            queue,
            waker,
            writers: Arc::default(),
        })
    }

    /// What tells the owner of the jobs to look for results.
    #[must_use]
    pub fn waker(&self) -> &Waker {
        &self.waker
    }

    /// Run a job that computes: it waits for a free thread and gives one answer.
    pub fn spawn<Value, Failure>(
        &self,
        job: impl FnOnce(&Cancel, &Progress) -> Result<Value, Failure> + Send + 'static,
    ) -> Task<Value, Failure>
    where
        Value: Send + 'static,
        Failure: Send + 'static,
    {
        let (task, run) = self.prepare(job);
        // The queue closes only when its threads are gone, and a dropped job
        // closes the task's channel, which the task reports as abandoned.
        drop(self.queue.send(run));
        task
    }

    /// Run a job that waits for something else, such as a server or a hook, on a
    /// thread of its own, so that it does not hold up the jobs that compute.
    pub fn spawn_waiting<Value, Failure>(
        &self,
        job: impl FnOnce(&Cancel, &Progress) -> Result<Value, Failure> + Send + 'static,
    ) -> Task<Value, Failure>
    where
        Value: Send + 'static,
        Failure: Send + 'static,
    {
        let (task, run) = self.prepare(job);
        // A refused thread drops the job, which the task reports as abandoned.
        drop(
            thread::Builder::new()
                .name("gitgrs-waiting".to_owned())
                .spawn(run),
        );
        task
    }

    /// Run a job that changes files, and that [`Self::wait_for_writers`] waits for. It gets
    /// a thread of its own.
    pub fn spawn_writing<Value, Failure>(
        &self,
        job: impl FnOnce(&Cancel, &Progress) -> Result<Value, Failure> + Send + 'static,
    ) -> Task<Value, Failure>
    where
        Value: Send + 'static,
        Failure: Send + 'static,
    {
        let (task, run) = self.prepare(job);
        let thread = thread::Builder::new().name("gitgrs-writing".to_owned());
        // A refused thread drops the job, which the task reports as abandoned.
        if let Ok(writer) = thread.spawn(run) {
            let mut writers = self.writers();
            writers.retain(|writer| !writer.is_finished());
            writers.push(writer);
        }
        task
    }

    /// Wait until every job that changes files has ended.
    ///
    /// A program that ends before would stop them between two files. Cancel them first.
    pub fn wait_for_writers(&self) {
        let writers = mem::take(&mut *self.writers());
        for writer in writers {
            // A panic has been caught and sent to the task.
            drop(writer.join());
        }
    }

    fn writers(&self) -> MutexGuard<'_, Vec<JoinHandle<()>>> {
        self.writers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Run a job that hands over its results as it finds them.
    pub fn stream<Item, Failure>(
        &self,
        job: impl FnOnce(&Cancel, &Outbox<Item>) -> Result<(), Failure> + Send + 'static,
    ) -> Stream<Item, Failure>
    where
        Item: Send + 'static,
        Failure: Send + 'static,
    {
        let (sender, items) = unbounded();
        let outbox = Outbox::new(sender, self.waker.clone());
        let task = self.spawn(move |cancel, _| job(cancel, &outbox));
        Stream::new(items, task)
    }

    fn prepare<Value, Failure>(
        &self,
        job: impl FnOnce(&Cancel, &Progress) -> Result<Value, Failure> + Send + 'static,
    ) -> (Task<Value, Failure>, Job)
    where
        Value: Send + 'static,
        Failure: Send + 'static,
    {
        let (answer, task) = Task::channel();
        let cancel = task.cancel_token().clone();
        let progress = task.progress().clone();
        let waker = self.waker.clone();
        let run = move || {
            if !cancel.is_cancelled() {
                let result = run_caught(|| job(&cancel, &progress));
                // It fails if the task was dropped, and then nobody reads the answer.
                drop(answer.send(result));
            }
            drop(answer);
            waker.wake();
        };
        (task, Box::new(run))
    }
}

fn run_caught<Value, Failure>(
    job: impl FnOnce() -> Result<Value, Failure>,
) -> JobResult<Value, Failure> {
    // Whatever the job could have left half-changed is dropped with it.
    match catch_unwind(AssertUnwindSafe(job)) {
        Ok(result) => result.map_err(JobFailure::Failed),
        Err(payload) => Err(JobFailure::Panicked(panic_message(&*payload))),
    }
}

fn panic_message(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "no message".to_owned())
}
