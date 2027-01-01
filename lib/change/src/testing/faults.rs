//! A disk on which some operations fail, chosen by the order in which they come.

use std::{
    io::{self, ErrorKind},
    sync::{Mutex, MutexGuard, PoisonError},
};

/// The operations that fail, where the first one has the number 0.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Broken {
    Nothing,
    One(usize),
    Two(usize, usize),
    AllFrom(usize),
}

impl Broken {
    fn contains(self, number: usize) -> bool {
        match self {
            Self::Nothing => false,
            Self::One(only) => number == only,
            Self::Two(first, second) => number == first || number == second,
            Self::AllFrom(first) => number >= first,
        }
    }
}

#[derive(Debug)]
struct Plan {
    attempts: usize,
    broken: Broken,
}

/// Which operations fail, and how many were attempted.
#[derive(Debug)]
pub(crate) struct Faults(Mutex<Plan>);

impl Faults {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(Plan {
            attempts: 0,
            broken: Broken::Nothing,
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Plan> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Count the operations anew, and let these fail.
    pub(crate) fn plan(&self, broken: Broken) {
        *self.lock() = Plan {
            attempts: 0,
            broken,
        };
    }

    /// How many operations were attempted since the last [`Self::plan`].
    pub(crate) fn attempts(&self) -> usize {
        self.lock().attempts
    }

    pub(crate) fn attempt(&self) -> io::Result<()> {
        let mut plan = self.lock();
        let number = plan.attempts;
        plan.attempts = number.saturating_add(1);
        if plan.broken.contains(number) {
            Err(ErrorKind::StorageFull.into())
        } else {
            Ok(())
        }
    }
}
