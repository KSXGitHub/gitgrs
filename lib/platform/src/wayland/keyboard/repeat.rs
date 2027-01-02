use kbvm::Keycode;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// A compositor could ask for more repetitions than a window can take.
const LEAST_INTERVAL: Duration = Duration::from_millis(5);

/// How a key repeats that is held down.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Rhythm {
    /// How long the key has to be held down first.
    delay: Duration,
    interval: Duration,
}

#[derive(Clone, Copy, Debug)]
struct HeldKey {
    keycode: Keycode,
    due: Instant,
}

/// Repeats the key that is held down, which a compositor leaves to the window.
#[derive(Debug)]
pub(super) struct Repeat {
    /// `None` if the user has turned this off.
    rhythm: Option<Rhythm>,
    held: Option<HeldKey>,
}

impl Default for Repeat {
    /// What most desktops do, for a compositor that does not say.
    fn default() -> Self {
        Self {
            rhythm: Some(Rhythm {
                delay: Duration::from_millis(500),
                interval: Duration::from_millis(33),
            }),
            held: None,
        }
    }
}

impl Repeat {
    /// Take the repetitions per second and the delay in milliseconds.
    pub(super) fn set_rhythm(&mut self, rate: i32, delay: i32) {
        let rate = u32::try_from(rate).unwrap_or_default();
        let interval = Duration::from_secs(1).checked_div(rate);
        self.rhythm = interval.map(|interval| Rhythm {
            delay: Duration::from_millis(u64::try_from(delay).unwrap_or_default()),
            interval: interval.max(LEAST_INTERVAL),
        });
    }

    pub(super) fn start(&mut self, keycode: Keycode, now: Instant) {
        let due = self.rhythm.and_then(|rhythm| now.checked_add(rhythm.delay));
        self.held = due.map(|due| HeldKey { keycode, due });
    }

    /// Stop if it is this key that repeats.
    pub(super) fn stop_key(&mut self, keycode: Keycode) {
        self.held = self.held.filter(|held| held.keycode != keycode);
    }

    pub(super) fn stop(&mut self) {
        self.held = None;
    }

    pub(super) fn deadline(&self) -> Option<Instant> {
        Some(self.held?.due)
    }

    /// The key that repeats, if it is time. A window that was busy does not catch up on
    /// what it missed.
    pub(super) fn due(&mut self, now: Instant) -> Option<Keycode> {
        let HeldKey { keycode, .. } = self.held.filter(|held| now >= held.due)?;
        let due = self
            .rhythm
            .and_then(|rhythm| now.checked_add(rhythm.interval));
        self.held = due.map(|due| HeldKey { keycode, due });
        Some(keycode)
    }
}
