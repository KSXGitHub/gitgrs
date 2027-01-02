use crate::window_system::ScrollDelta;
use egui::{Vec2, vec2};
use wayland_client::{
    WEnum,
    protocol::wl_pointer::{Axis, Event},
};

#[cfg(test)]
mod tests;

/// How many parts a step of the wheel has.
const PARTS_PER_STEP: f32 = 120.0;

/// What the pointer has scrolled since the last frame of its events. Positive is down and
/// right, as the protocol has it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Scroll {
    /// In parts of a step, from a wheel.
    parts: Vec2,
    /// In whole steps, from a wheel and a compositor that does not know parts.
    steps: Vec2,
    length: Vec2,
}

impl Scroll {
    pub(super) fn take(&mut self, event: &Event) {
        match *event {
            Event::Axis { axis, value, .. } => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "what an `f32` cannot hold becomes infinite"
                )]
                let length = value as f32;
                self.length += along(axis, length);
            }
            Event::AxisDiscrete { axis, discrete } => self.steps += along(axis, discrete as f32),
            Event::AxisValue120 { axis, value120 } => self.parts += along(axis, value120 as f32),
            _ => {}
        }
    }

    /// End a frame. A wheel reports the length as well, which depends on the compositor, so
    /// its steps go first.
    pub(super) fn finish(&mut self) -> Option<ScrollDelta> {
        let Self {
            parts,
            steps,
            length,
        } = std::mem::take(self);
        let steps = match parts == Vec2::ZERO {
            true => steps,
            false => vec2(parts.x / PARTS_PER_STEP, parts.y / PARTS_PER_STEP),
        };
        ScrollDelta::of_steps(-steps)
            .or_else(|| (length != Vec2::ZERO).then_some(ScrollDelta::Points(-length)))
    }
}

fn along(axis: WEnum<Axis>, length: f32) -> Vec2 {
    match axis {
        WEnum::Value(Axis::VerticalScroll) => vec2(0.0, length),
        WEnum::Value(Axis::HorizontalScroll) => vec2(length, 0.0),
        _ => Vec2::ZERO,
    }
}
