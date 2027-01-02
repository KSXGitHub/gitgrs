use super::{
    devices::{scroll_axes, valuators},
    scroll::{SmoothScroll, step_of_button},
};
use crate::window_system::{InputEvent, ScrollDelta};
use egui::PointerButton;
use x11rb::protocol::{
    xinput::{DeviceChangedEvent, MotionEvent},
    xproto::{ButtonPressEvent, Timestamp},
};

#[cfg(test)]
mod tests;

/// What the buttons and the valuators of the pointer mean.
pub(super) struct Pointer {
    scroll: SmoothScroll,
    /// When the pointer last reported scrolling by itself. The server repeats such a
    /// motion as a press of the buttons 4 to 7 at the same time.
    last_smooth_scroll: Option<Timestamp>,
}

impl Pointer {
    pub(super) fn new(scroll: SmoothScroll) -> Self {
        Self {
            scroll,
            last_smooth_scroll: None,
        }
    }

    /// Take where the pointer stands, as when it came into the window and may have
    /// scrolled elsewhere.
    pub(super) fn set_scrolling(&mut self, scroll: SmoothScroll) {
        self.scroll = scroll;
    }

    pub(super) fn replaced(&mut self, event: &DeviceChangedEvent) {
        self.scroll = SmoothScroll::new(scroll_axes(&event.classes));
    }

    /// Take a motion of XInput, which tells how far the pointer scrolled.
    pub(super) fn scrolled(&mut self, event: &MotionEvent) -> Option<ScrollDelta> {
        let delta = self.scroll.scroll(valuators(event))?;
        self.last_smooth_scroll = Some(event.time);
        Some(delta)
    }

    pub(super) fn button_pressed(&self, event: &ButtonPressEvent) -> Option<InputEvent> {
        if let Some(step) = step_of_button(event.detail) {
            let is_new = self.last_smooth_scroll != Some(event.time);
            return is_new.then_some(InputEvent::Scrolled(ScrollDelta::Steps(step)));
        }
        pointer_button(event.detail).map(InputEvent::ButtonPressed)
    }

    pub(super) fn button_released(&self, event: &ButtonPressEvent) -> Option<InputEvent> {
        pointer_button(event.detail).map(InputEvent::ButtonReleased)
    }
}

fn pointer_button(button: u8) -> Option<PointerButton> {
    Some(match button {
        1 => PointerButton::Primary,
        2 => PointerButton::Middle,
        3 => PointerButton::Secondary,
        8 => PointerButton::Extra1,
        9 => PointerButton::Extra2,
        _ => return None,
    })
}
