use egui::{Vec2, vec2};

#[cfg(test)]
mod tests;

/// What a whole step of the wheel scrolls when a touchpad makes it in parts.
const POINTS_PER_STEP: f32 = 40.0;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Direction {
    Vertical,
    Horizontal,
}

/// A valuator of the pointer that counts how far it has scrolled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollAxis {
    pub(crate) number: u16,
    pub(crate) direction: Direction,
    /// How far the value moves for one step of a wheel. Negative for a wheel that
    /// counts the other way.
    pub(crate) increment: f64,
    /// `None` until the value is known.
    pub(crate) value: Option<f64>,
}

/// How far the content moves. Positive is down and right, as egui has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ScrollDelta {
    /// Whole steps of a wheel.
    Steps(Vec2),
    Points(Vec2),
}

/// Turns the values of a pointer into how far it scrolled.
#[derive(Clone, Debug, Default)]
pub(crate) struct SmoothScroll {
    axes: Vec<ScrollAxis>,
}

impl SmoothScroll {
    pub(crate) fn new(axes: Vec<ScrollAxis>) -> Self {
        Self { axes }
    }

    /// Take the valuators of a motion, by number and value.
    pub(crate) fn scroll(
        &mut self,
        valuators: impl IntoIterator<Item = (u16, f64)>,
    ) -> Option<ScrollDelta> {
        let mut steps = Vec2::ZERO;
        for (number, value) in valuators {
            for axis in self.axes.iter_mut().filter(|axis| axis.number == number) {
                let travelled = axis.travel_to(value);
                match axis.direction {
                    Direction::Vertical => steps.y -= travelled,
                    Direction::Horizontal => steps.x -= travelled,
                }
            }
        }
        if steps == Vec2::ZERO {
            return None;
        }
        Some(match steps == steps.round() {
            true => ScrollDelta::Steps(steps),
            false => {
                ScrollDelta::Points(vec2(steps.x * POINTS_PER_STEP, steps.y * POINTS_PER_STEP))
            }
        })
    }
}

impl ScrollAxis {
    fn travel_to(&mut self, value: f64) -> f32 {
        let travelled = self
            .value
            .replace(value)
            .map_or_default(|last| (value - last) / self.increment);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "what an `f32` cannot hold becomes infinite"
        )]
        let travelled = travelled as f32;
        match travelled.is_finite() {
            true => travelled,
            false => 0.0,
        }
    }
}

/// The step that one of the buttons 4 to 7 stands for.
pub(crate) fn step_of_button(button: u8) -> Option<Vec2> {
    Some(match button {
        4 => Vec2::DOWN,
        5 => Vec2::UP,
        6 => Vec2::RIGHT,
        7 => Vec2::LEFT,
        _ => return None,
    })
}
