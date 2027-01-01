use std::ops::Range;

#[cfg(creusot)]
use crate::logic::{has_pixel, is_blank};
#[cfg(creusot)]
use creusot_std::{logic::Int, macros::ensures};

#[cfg_attr(not(creusot), derive(Debug, Default, Eq, Hash, PartialEq))]
#[derive(Clone, Copy)]
pub struct PixelSize {
    pub width: u16,
    pub height: u16,
}

impl PixelSize {
    #[cfg_attr(creusot, ensures(result.width == width && result.height == height))]
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        Self { width, height }
    }

    /// How many pixels there are.
    #[cfg_attr(creusot, ensures(result@ == self.width@ * self.height@
        || result == usize::MAX && self.width@ * self.height@ > usize::MAX@))]
    #[must_use]
    pub fn area(self) -> usize {
        usize::from(self.width).saturating_mul(usize::from(self.height))
    }
}

/// The pixels from `left` and `top` up to, but not including, `right` and `bottom`.
#[cfg_attr(not(creusot), derive(Debug, Default, Eq, Hash, PartialEq))]
#[derive(Clone, Copy)]
pub struct PixelRect {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

impl PixelRect {
    #[cfg_attr(creusot, ensures(
        result.width@ == if self.left@ < self.right@ { self.right@ - self.left@ } else { 0 }))]
    #[cfg_attr(creusot, ensures(
        result.height@ == if self.top@ < self.bottom@ { self.bottom@ - self.top@ } else { 0 }))]
    #[must_use]
    pub fn size(self) -> PixelSize {
        PixelSize {
            width: self.right.saturating_sub(self.left),
            height: self.bottom.saturating_sub(self.top),
        }
    }

    #[cfg_attr(creusot, ensures(result == is_blank(self)))]
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    #[cfg_attr(creusot, ensures(forall<column: Int, row: Int> has_pixel(result, column, row)
        == (has_pixel(self, column, row) && has_pixel(other, column, row))))]
    #[must_use]
    pub fn intersect(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }

    #[cfg_attr(creusot, ensures(result.start == self.left && result.end == self.right))]
    #[must_use]
    pub fn columns(self) -> Range<u16> {
        self.left..self.right
    }

    #[cfg_attr(creusot, ensures(result.start == self.top && result.end == self.bottom))]
    #[must_use]
    pub fn rows(self) -> Range<u16> {
        self.top..self.bottom
    }
}

impl From<PixelSize> for PixelRect {
    #[cfg_attr(creusot, ensures(result.left@ == 0 && result.right == size.width))]
    #[cfg_attr(creusot, ensures(result.top@ == 0 && result.bottom == size.height))]
    fn from(size: PixelSize) -> Self {
        Self {
            left: 0,
            top: 0,
            right: size.width,
            bottom: size.height,
        }
    }
}

#[cfg(test)]
mod tests;
