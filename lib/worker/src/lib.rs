//! Background jobs that can be cancelled and cannot take the window down.
//!
//! A frame loop hands a closure to a [`Spawner`] and keeps the [`Task`] it gets
//! back. The closure runs on another thread and the frame loop polls the task,
//! so neither waits for the other. Dropping the task cancels the job.

pub use cancel::Cancel;
pub use progress::{Fraction, Progress};
pub use spawner::{SpawnError, Spawner, Waker};
pub use task::{JobFailure, JobResult, Outbox, Stream, Task};

mod cancel;
mod progress;
mod spawner;
mod task;

#[cfg(test)]
mod tests;
