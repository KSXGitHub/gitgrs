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

    pub(super) fn skip(&mut self, seconds: f64) {
        self.skipped += seconds;
    }

    /// Stand still, so long after the last click that the next one is the first of two.
    pub(super) fn stop(&mut self) {
        self.skip(1.0);
        self.stopped = Some(self.seconds());
    }

    pub(super) fn go_on(&mut self) {
        self.stopped = None;
    }
}
