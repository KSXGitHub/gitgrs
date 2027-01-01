use std::time::Instant;

/// The time that the frames are drawn at.
pub(super) struct Clock {
    started: Instant,
    /// How many seconds it is ahead.
    skipped: f64,
    /// The time that it stands still at, while it does.
    stopped: Option<f64>,
}

impl Clock {
    pub(super) fn start() -> Self {
        Self {
            started: Instant::now(),
            skipped: 0.0,
            stopped: None,
        }
    }

    pub(super) fn seconds(&self) -> f64 {
        let running = self.started.elapsed().as_secs_f64() + self.skipped;
        self.stopped.unwrap_or(running)
    }

    pub(super) fn skip_a_second(&mut self) {
        self.skipped += 1.0;
    }

    /// Stand still, so long after the last click that the next one is the first of two.
    pub(super) fn stop(&mut self) {
        self.skip_a_second();
        self.stopped = Some(self.seconds());
    }

    pub(super) fn go_on(&mut self) {
        self.stopped = None;
    }
}
