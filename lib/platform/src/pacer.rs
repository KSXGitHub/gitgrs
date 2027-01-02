use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// A window that nobody sees still runs its timers, but seldom.
const INTERVAL_WHILE_HIDDEN: Duration = Duration::from_secs(1);

/// How often the monitor shows a new picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RefreshRate(f64);

impl RefreshRate {
    pub(crate) const DEFAULT: Self = Self(60.0);

    /// Work out the rate from the timings of a video mode. `None` for a mode that
    /// does not tell, as those of a virtual screen do not.
    pub(crate) fn from_timings(dot_clock: u32, width: u16, height: u16) -> Option<Self> {
        Self::from_hertz(f64::from(dot_clock) / (f64::from(width) * f64::from(height)))
    }

    /// Take the rate that a Wayland compositor names. `None` for a monitor without one.
    pub(crate) fn from_millihertz(rate: i32) -> Option<Self> {
        Self::from_hertz(f64::from(rate) / 1000.0)
    }

    fn from_hertz(rate: f64) -> Option<Self> {
        (rate.is_finite() && rate >= 1.0).then(|| Self(rate.clamp(24.0, 240.0)))
    }

    pub(crate) fn max(self, other: Self) -> Self {
        Self(self.0.max(other.0))
    }

    fn interval(self) -> Duration {
        Duration::try_from_secs_f64(self.0.recip()).unwrap_or_default()
    }
}

/// Decides when the next frame starts: at once after a rest, and otherwise no
/// sooner than the monitor can show it.
#[derive(Debug)]
pub(crate) struct Pacer {
    refresh_rate: RefreshRate,
    is_hidden: bool,
    /// Whether the window system has said that the picture of the last frame was shown.
    is_shown: bool,
    last_start: Option<Instant>,
    /// When the next frame is wanted.
    wanted: Option<Instant>,
}

impl Pacer {
    pub(crate) fn new() -> Self {
        Self {
            refresh_rate: RefreshRate::DEFAULT,
            is_hidden: false,
            is_shown: false,
            last_start: None,
            wanted: None,
        }
    }

    pub(crate) fn set_refresh_rate(&mut self, refresh_rate: RefreshRate) {
        self.refresh_rate = refresh_rate;
    }

    pub(crate) fn set_hidden(&mut self, is_hidden: bool) {
        self.is_hidden = is_hidden;
    }

    /// Note that the picture of the last frame was shown, which is when the next one is due.
    pub(crate) fn picture_shown(&mut self) {
        self.is_shown = true;
    }

    /// Ask for a frame. Of several wishes, the earliest counts.
    pub(crate) fn want_frame_at(&mut self, time: Instant) {
        self.wanted = Some(self.wanted.map_or(time, |earlier| earlier.min(time)));
    }

    /// Note that a frame starts, which fulfils every wish so far.
    pub(crate) fn frame_starts(&mut self, now: Instant) {
        self.last_start = Some(now);
        self.is_shown = false;
        self.wanted = None;
    }

    /// When the next frame is to start. `None` if none was asked for.
    pub(crate) fn next_start(&self) -> Option<Instant> {
        let wanted = self.wanted?;
        let interval = match (self.is_hidden, self.is_shown) {
            (true, _) => INTERVAL_WHILE_HIDDEN,
            // Every frame starts a little late. A whole interval from there would be later
            // each time, until the monitor is missed. Half of it is for a compositor that
            // says at once that it has shown a picture.
            (false, true) => {
                let half = self.refresh_rate.interval().checked_div(2);
                half.unwrap_or_default()
            }
            (false, false) => self.refresh_rate.interval(),
        };
        let earliest = self
            .last_start
            .and_then(|last_start| last_start.checked_add(interval));
        earliest.max(Some(wanted))
    }
}
