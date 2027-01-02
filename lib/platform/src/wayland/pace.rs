use super::State;
use crate::window_system::WindowEvent;
use std::time::{Duration, Instant};
use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::wl_callback::{self, WlCallback},
};

#[cfg(test)]
mod tests;

/// A compositor that has not shown a picture for so long has hidden the window.
const PATIENCE: Duration = Duration::from_secs(1);

/// Marks the callback that says when the next picture is due.
pub(super) struct FrameCallback;

/// Follows which pictures the compositor has shown.
#[derive(Debug, Default)]
pub(super) struct Pace {
    /// When the picture was handed over that the compositor has not shown yet.
    waiting_since: Option<Instant>,
    /// Whether the compositor has kept the window waiting for so long that nobody can see
    /// it.
    is_overdue: bool,
}

impl Pace {
    pub(super) fn is_waiting(&self) -> bool {
        self.waiting_since.is_some()
    }

    pub(super) fn is_overdue(&self) -> bool {
        self.is_overdue
    }

    pub(super) fn handed_over(&mut self, now: Instant) {
        self.waiting_since = Some(now);
    }

    /// Note that the compositor has shown the picture. Returns whether the window was taken
    /// for a hidden one.
    fn shown(&mut self) -> bool {
        self.waiting_since = None;
        std::mem::take(&mut self.is_overdue)
    }

    /// When to take the window for a hidden one. `None` if it is one, or if nothing is to be
    /// shown.
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.waiting_since
            .filter(|_| !self.is_overdue)?
            .checked_add(PATIENCE)
    }

    /// Returns whether the deadline has passed, and only once.
    pub(super) fn becomes_overdue(&mut self, now: Instant) -> bool {
        let is_late = self.deadline().is_some_and(|deadline| now >= deadline);
        self.is_overdue |= is_late;
        is_late
    }
}

impl Dispatch<WlCallback, FrameCallback> for State {
    fn event(
        state: &mut Self,
        _: &WlCallback,
        event: wl_callback::Event,
        _: &FrameCallback,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { .. } = event {
            state.events.push_back(WindowEvent::PictureShown);
            if state.pace.shown() {
                state.events.push_back(WindowEvent::StateChanged);
            }
        }
    }
}
