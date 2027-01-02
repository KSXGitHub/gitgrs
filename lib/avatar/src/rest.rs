use crate::key::Service;
use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

/// How long a server that turned a question down is left alone.
const REST: Duration = Duration::from_mins(15);

/// The servers that turned a question down, and when.
#[derive(Debug, Default)]
pub(crate) struct Rests(Mutex<HashMap<Service, Instant>>);

impl Rests {
    pub(crate) fn begin(&self, service: Service, now: Instant) {
        let mut rests = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        rests.insert(service, now);
    }

    pub(crate) fn is_resting(&self, service: Service, now: Instant) -> bool {
        let rests = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let since = rests.get(&service);
        since.is_some_and(|since| now.saturating_duration_since(*since) < REST)
    }
}

#[cfg(test)]
mod tests;
