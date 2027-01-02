//! Between the points of egui and the pixels of the screen.

use crate::scale::Scale;
use egui::{Pos2, Vec2, pos2, vec2};
use gitgrs_raster::PixelSize;

#[cfg(test)]
mod tests;

/// The longest side that X can describe for a window.
pub(crate) const LONGEST_SIDE: u16 = 32_767;

/// A place in a window, which can be between two pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PixelPosition {
    pub(crate) x: f32,
    pub(crate) y: f32,
}

impl From<(i16, i16)> for PixelPosition {
    fn from((x, y): (i16, i16)) -> Self {
        Self {
            x: x.into(),
            y: y.into(),
        }
    }
}

pub(crate) fn pixel_size(points: Vec2, scale: Scale) -> PixelSize {
    let longest = f32::from(LONGEST_SIDE);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a cast of a float saturates"
    )]
    let side = |length: f32| (length * scale.factor()).round().clamp(1.0, longest) as u16;
    PixelSize::new(side(points.x), side(points.y))
}

pub(crate) fn point_size(size: PixelSize, scale: Scale) -> Vec2 {
    let side = |length: u16| f32::from(length) / scale.factor();
    vec2(side(size.width), side(size.height))
}

pub(crate) fn point_position(position: PixelPosition, scale: Scale) -> Pos2 {
    let coordinate = |pixels: f32| pixels / scale.factor();
    pos2(coordinate(position.x), coordinate(position.y))
}

/// A position that does not fit is brought to the nearest edge.
pub(crate) fn pixel_position(position: Pos2, scale: Scale) -> (i16, i16) {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a cast of a float saturates"
    )]
    let coordinate = |length: f32| (length * scale.factor()).round() as i16;
    (coordinate(position.x), coordinate(position.y))
}
