use crate::PixelRect;
use std::ops::Range;

/// The pixels whose centres lie in an area. A centre on its left or top side is
/// inside; one on its right or bottom side is not.
pub(crate) fn covered(columns: Range<Subpixel>, rows: Range<Subpixel>) -> PixelRect {
    PixelRect {
        left: columns.start.first_centre(),
        top: rows.start.first_centre(),
        right: columns.end.first_centre(),
        bottom: rows.end.first_centre(),
    }
}

/// A position on the canvas, in the steps that a vertex is rounded to.
///
/// egui puts edges on the centres of pixels, and the scale factor moves them off by
/// a rounding error that this takes away. A position further out than eight million
/// pixels is moved to there.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Subpixel(i32);

impl Subpixel {
    const STEPS_PER_PIXEL: u16 = 256;
    const STEPS_BEFORE_CENTRE: i32 = 127;

    /// Nothing for infinity and for what is not a number.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a cast of a float saturates"
    )]
    pub(crate) fn from_pixels(pixels: f32) -> Option<Self> {
        let steps = pixels * f32::from(Self::STEPS_PER_PIXEL);
        pixels
            .is_finite()
            .then_some(Self((steps + 0.5f32.copysign(steps)) as i32))
    }

    pub(crate) fn to_pixels(self) -> f64 {
        f64::from(self.0) / f64::from(Self::STEPS_PER_PIXEL)
    }

    /// The position in pixels, if it lies between two of them.
    pub(crate) fn to_whole_pixels(self) -> Option<i32> {
        let pixels = self.0.div_euclid(i32::from(Self::STEPS_PER_PIXEL));
        (pixels.wrapping_mul(i32::from(Self::STEPS_PER_PIXEL)) == self.0).then_some(pixels)
    }

    pub(crate) fn bits(self) -> u32 {
        self.0.cast_unsigned()
    }

    /// The first pixel whose centre is here or further on.
    fn first_centre(self) -> u16 {
        let steps = self.0.saturating_add(Self::STEPS_BEFORE_CENTRE);
        let pixel = steps.div_euclid(i32::from(Self::STEPS_PER_PIXEL));
        u16::try_from(pixel.max(0)).unwrap_or(u16::MAX)
    }
}

/// The first pixel whose centre is at `position`, in pixels, or further on.
///
/// `f64::ceil` is a call to the C library on a baseline x86-64, and this runs
/// twice for every row of every triangle.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a cast of a float saturates"
)]
pub(crate) fn first_centre_from(position: f64) -> u16 {
    let offset = position - 0.5;
    let truncated = offset as u16;
    truncated.saturating_add(u16::from(f64::from(truncated) < offset))
}

/// Where part of a row lies in a picture that is stored row after row. Nothing if
/// the part reaches outside the row.
pub(crate) fn row_range(width: usize, row: usize, columns: Range<usize>) -> Option<Range<usize>> {
    let first = row.checked_mul(width)?;
    let start = first.checked_add(columns.start)?;
    let end = first.checked_add(columns.end)?;
    (start <= end && columns.end <= width).then_some(start..end)
}

#[cfg(test)]
mod tests;
