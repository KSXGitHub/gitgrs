//! Noticing what other programs do to a repository.
//!
//! What is watched are the files of git itself. The working directory is not, because it
//! can hold more directories than the system is able to watch.

#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "a test may panic"
    )
)]

pub use change::Change;

use crossbeam_channel::{Receiver, Sender, unbounded};
use derive_more::{Display, Error};
use gitgrs_git::Location;
use gitgrs_worker::Waker;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher as _};
use std::{
    path::Path,
    thread,
    time::{Duration, Instant},
};

mod change;

/// How long it has to be quiet before a change is reported.
const QUIET: Duration = Duration::from_millis(250);

/// How long a change is held back while others keep following it.
const LONGEST_DELAY: Duration = Duration::from_secs(1);

/// Why a repository cannot be watched.
#[derive(Debug, Display, Error)]
pub enum WatchError {
    #[display("the system does not watch the repository: {_0}")]
    System(#[error(source)] notify::Error),
    #[display("the system refuses another thread: {_0}")]
    Thread(#[error(source)] std::io::Error),
}

/// Watches a repository until it is dropped.
#[derive(Debug)]
pub struct Watch {
    changes: Receiver<Change>,
    /// Dropping it ends the thread, whose channel it holds.
    _watcher: RecommendedWatcher,
}

impl Watch {
    /// Watch the repository at `location`, and call `waker` whenever [`Self::poll`] has
    /// something to return.
    ///
    /// # Errors
    ///
    /// If the system allows no more directories to be watched, or refuses a thread.
    pub fn start(location: Location, waker: Waker) -> Result<Self, WatchError> {
        let (sender, events) = unbounded();
        let (reports, changes) = unbounded();
        let refs = [&location.common_dir, &location.git_dir].map(|parent| parent.join("refs"));
        let roots = [location.common_dir.clone(), location.git_dir.clone()];
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
            // It fails if the thread has ended, which it does once nobody reads its reports.
            sender.send(Change::of(event, &location)).ok();
        })
        .map_err(WatchError::System)?;
        for root in &roots {
            watch(&mut watcher, root, RecursiveMode::NonRecursive)?;
        }
        for root in refs.iter().filter(|root| root.is_dir()) {
            watch(&mut watcher, root, RecursiveMode::Recursive)?;
        }
        thread::Builder::new()
            .name("gitgrs-watch".to_owned())
            .spawn(move || report(&events, &reports, &waker))
            .map_err(WatchError::Thread)?;
        Ok(Self {
            changes,
            _watcher: watcher,
        })
    }

    /// What has changed since the last call.
    #[must_use]
    pub fn poll(&self) -> Change {
        self.changes.try_iter().fold(Change::default(), Change::and)
    }
}

fn watch(
    watcher: &mut RecommendedWatcher,
    path: &Path,
    mode: RecursiveMode,
) -> Result<(), WatchError> {
    watcher.watch(path, mode).map_err(WatchError::System)
}

/// Collect changes that follow each other, and report them as one.
fn report(events: &Receiver<Change>, reports: &Sender<Change>, waker: &Waker) {
    while let Ok(first) = events.recv() {
        if first.is_empty() {
            continue;
        }
        let deadline = Instant::now().checked_add(LONGEST_DELAY);
        let mut change = first;
        while let Ok(next) = events.recv_timeout(QUIET) {
            change = change.and(next);
            if deadline.is_none_or(|deadline| Instant::now() >= deadline) {
                break;
            }
        }
        if reports.send(change).is_err() {
            return;
        }
        waker.wake();
    }
}

#[cfg(test)]
mod tests;
