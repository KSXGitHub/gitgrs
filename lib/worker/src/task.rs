use crate::{Cancel, Progress, Waker};
use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded};
use derive_more::{Display, Error};

/// Why a job has no answer.
#[derive(Clone, Debug, Display, Eq, Error, PartialEq)]
pub enum JobFailure<Failure> {
    Failed(Failure),
    #[display("internal error: {_0}")]
    Panicked(#[error(not(source))] String),
    #[display("the job ended without an answer")]
    Abandoned,
}

pub type JobResult<Value, Failure> = Result<Value, JobFailure<Failure>>;

/// A job that gives one answer. Dropping it cancels the job, unless it is to [outlive] that.
///
/// [outlive]: Self::outlive
#[derive(Debug)]
pub struct Task<Value, Failure> {
    answer: Receiver<JobResult<Value, Failure>>,
    cancel: Cancel,
    progress: Progress,
    is_finished: bool,
    outlives: bool,
}

impl<Value, Failure> Task<Value, Failure> {
    pub(crate) fn channel() -> (Sender<JobResult<Value, Failure>>, Self) {
        let (sender, answer) = bounded(1);
        let task = Self {
            answer,
            cancel: Cancel::default(),
            progress: Progress::default(),
            is_finished: false,
            outlives: false,
        };
        (sender, task)
    }

    /// Let the job go on after this is dropped. Then [`Self::cancel`] alone cancels it.
    #[must_use]
    pub fn outlive(mut self) -> Self {
        self.outlives = true;
        self
    }

    /// The answer, the first time this is called after it arrived.
    pub fn poll(&mut self) -> Option<JobResult<Value, Failure>> {
        if self.is_finished {
            return None;
        }
        let answer = match self.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(JobFailure::Abandoned),
        };
        self.is_finished = true;
        Some(answer)
    }

    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.is_finished
    }

    pub fn cancel(&self) {
        self.cancel.cancel();
    }

    #[must_use]
    pub fn cancel_token(&self) -> &Cancel {
        &self.cancel
    }

    #[must_use]
    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    /// Wait for the answer. For a program without a frame loop, such as a test.
    pub fn wait(mut self) -> JobResult<Value, Failure> {
        self.is_finished = true;
        self.answer.recv().unwrap_or(Err(JobFailure::Abandoned))
    }
}

impl<Value, Failure> Drop for Task<Value, Failure> {
    fn drop(&mut self) {
        if !self.outlives {
            self.cancel.cancel();
        }
    }
}

/// Where a streaming job puts what it finds.
#[derive(Debug)]
pub struct Outbox<Item> {
    sender: Sender<Item>,
    waker: Waker,
}

impl<Item> Outbox<Item> {
    pub(crate) fn new(sender: Sender<Item>, waker: Waker) -> Self {
        Self { sender, waker }
    }

    pub fn send(&self, item: Item) {
        // A receiver that is gone has cancelled the job too.
        drop(self.sender.send(item));
        self.waker.wake();
    }
}

/// A job that hands over its results as it finds them. Dropping it cancels the job.
#[derive(Debug)]
pub struct Stream<Item, Failure> {
    items: Receiver<Item>,
    task: Task<(), Failure>,
    /// How the job ended, until the owner is told.
    end: Option<JobResult<(), Failure>>,
}

impl<Item, Failure> Stream<Item, Failure> {
    pub(crate) fn new(items: Receiver<Item>, task: Task<(), Failure>) -> Self {
        Self {
            items,
            task,
            end: None,
        }
    }

    /// What arrived since the last call.
    pub fn drain(&self) -> impl Iterator<Item = Item> {
        self.items.try_iter()
    }

    /// How the job ended, once every item it sent has been drained.
    pub fn poll_end(&mut self) -> Option<JobResult<(), Failure>> {
        // The job may send items until it ends, so the look at them comes after that.
        self.end = self.end.take().or_else(|| self.task.poll());
        self.items.is_empty().then(|| self.end.take()).flatten()
    }

    /// Whether [`Self::poll_end`] has said how the job ended.
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.task.is_finished() && self.end.is_none()
    }

    pub fn cancel(&self) {
        self.task.cancel();
    }
}
