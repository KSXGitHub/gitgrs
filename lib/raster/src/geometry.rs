use std::ops::Range;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct PixelSize {
    pub width: u16,
    pub height: u16,
}

impl PixelSize {
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    #[must_use]
    pub fn area(self) -> usize {
        usize::from(self.width).saturating_mul(usize::from(self.height))
    }
}

/// The pixels from `left` and `top` up to, but not including, `right` and `bottom`.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct PixelRect {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

impl PixelRect {
    #[must_use]
    pub fn size(self) -> PixelSize {
        PixelSize {
            width: self.right.saturating_sub(self.left),
            height: self.bottom.saturating_sub(self.top),
        }
    }

    #[must_use]
    pub fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    #[must_use]
    pub fn columns(self) -> Range<u16> {
        self.left..self.right
    }

    #[must_use]
    pub fn rows(self) -> Range<u16> {
        self.top..self.bottom
    }

    /// The pixels whose centres lie in an area. A centre on its left or top side is
    /// inside; one on its right or bottom side is not.
    pub(crate) fn covered(columns: Range<Subpixel>, rows: Range<Subpixel>) -> Self {
        Self {
            left: columns.start.first_centre(),
            top: rows.start.first_centre(),
            right: columns.end.first_centre(),
            bottom: rows.end.first_centre(),
        }
    }
}

impl From<PixelSize> for PixelRect {
    fn from(size: PixelSize) -> Self {
        Self {
            left: 0,
            top: 0,
            right: size.width,
            bottom: size.height,
        }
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
