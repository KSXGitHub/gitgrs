use crate::{
    scale::Scale,
    units::{LONGEST_SIDE, PixelPosition},
};
use egui::{Pos2, Rect, Vec2};
use gitgrs_raster::PixelSize;

#[cfg(test)]
mod tests;

/// What a scale of one is in the units of `wp_fractional_scale_v1`.
const ONE: u32 = 120;

/// How many pixels the compositor wants for its unit of length, in parts of 120.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct SurfaceScale(u32);

/// A size in the unit of length of the compositor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LogicalSize {
    pub(super) width: u16,
    pub(super) height: u16,
}

/// A place in a window, in the unit of length of the compositor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LogicalPosition {
    pub(super) left: i32,
    pub(super) top: i32,
}

/// A part of a window, in the unit of length of the compositor.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct LogicalRect {
    pub(super) position: LogicalPosition,
    pub(super) size: LogicalSize,
}

impl SurfaceScale {
    pub(super) const ONE: Self = Self(ONE);

    /// Take a number of parts of 120. `None` if it is zero. A scale beyond what `Scale`
    /// holds is brought into its range, so that the two stay the same.
    pub(super) fn from_parts(parts: u32) -> Option<Self> {
        let least = ONE / 2;
        let most = ONE.saturating_mul(8);
        (parts > 0).then(|| Self(parts.clamp(least, most)))
    }

    /// Take a whole number. `None` if it is not positive.
    pub(super) fn from_factor(factor: i32) -> Option<Self> {
        Self::from_parts(u32::try_from(factor).ok()?.saturating_mul(ONE))
    }

    /// The whole number that is not less, for a buffer that cannot have another.
    pub(super) fn whole(self) -> i32 {
        i32::try_from(self.0.div_ceil(ONE)).unwrap_or(1)
    }

    pub(super) fn scale(self) -> Scale {
        Scale::new(self.factor()).unwrap_or(Scale::ONE)
    }

    fn factor(self) -> f32 {
        self.0 as f32 / ONE as f32
    }

    /// The pixels that the compositor expects for a size.
    pub(super) fn pixel_size(self, size: LogicalSize) -> PixelSize {
        let side = |length: u16| {
            u16::try_from(self.pixels(length.into()))
                .unwrap_or(u16::MAX)
                .clamp(1, LONGEST_SIDE)
        };
        PixelSize::new(side(size.width), side(size.height))
    }

    /// The pixels that a length takes. The compositor rounds a half up as well.
    pub(super) fn pixels(self, length: u32) -> u32 {
        length.saturating_mul(self.0).saturating_add(ONE / 2) / ONE
    }

    pub(super) fn pixel_position(self, left: f64, top: f64) -> PixelPosition {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a place in a window fits into an `f32`"
        )]
        let coordinate = |length: f64| length as f32 * self.factor();
        PixelPosition {
            x: coordinate(left),
            y: coordinate(top),
        }
    }

    /// Bring points of a window into the unit of the compositor.
    pub(super) fn logical_size(self, points: Vec2, scale: Scale) -> LogicalSize {
        let longest = f32::from(LONGEST_SIDE);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "a cast of a float saturates"
        )]
        let side = |length: f32| {
            (length * scale.factor() / self.factor())
                .round()
                .clamp(1.0, longest) as u16
        };
        LogicalSize {
            width: side(points.x),
            height: side(points.y),
        }
    }

    pub(super) fn logical_rect(self, points: Rect, scale: Scale) -> LogicalRect {
        LogicalRect {
            position: self.logical_position(points.min, scale),
            size: self.logical_size(points.size(), scale),
        }
    }

    /// Bring a point of a window into the unit of the compositor.
    pub(super) fn logical_position(self, point: Pos2, scale: Scale) -> LogicalPosition {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a cast of a float saturates"
        )]
        let coordinate = |length: f32| (length * scale.factor() / self.factor()).round() as i32;
        LogicalPosition {
            left: coordinate(point.x),
            top: coordinate(point.y),
        }
    }
}

impl LogicalSize {
    /// The sides that are the smaller ones.
    pub(super) fn smaller(self, other: Self) -> Self {
        Self {
            width: self.width.min(other.width),
            height: self.height.min(other.height),
        }
    }

    /// The sides that are the larger ones.
    pub(super) fn larger(self, other: Self) -> Self {
        Self {
            width: self.width.max(other.width),
            height: self.height.max(other.height),
        }
    }

    /// Take the sides that a compositor names. `None` for a side of zero, which leaves the
    /// size to the window.
    pub(super) fn new(width: i32, height: i32) -> Option<Self> {
        let side = |length: i32| {
            let length = u16::try_from(length.min(LONGEST_SIDE.into())).ok()?;
            (length > 0).then_some(length)
        };
        Some(Self {
            width: side(width)?,
            height: side(height)?,
        })
    }
}
