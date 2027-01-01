//! The rectangles of a canvas, and the square tiles that it is cut into.
//!
//! Creusot proves that nothing here panics, and that:
//!
//! - every pixel of a canvas is in exactly one tile of its [`Tiling`], and no tile is empty or
//!   reaches outside the canvas;
//! - [`Tiling::under`] names every tile that shares a pixel with an area, and no other;
//! - [`PixelRect::intersect`] has the pixels that are in both rectangles, and no other.

#![expect(
    clippy::arithmetic_side_effects,
    reason = "Creusot proves that none of it can panic"
)]

#[cfg(creusot)]
pub mod logic;
pub use rect::{PixelRect, PixelSize};

mod rect;
#[cfg(creusot)]
#[expect(dead_code, reason = "a theorem is proved rather than called")]
mod theorems;

use std::ops::Range;

#[cfg(creusot)]
use creusot_std::{logic::Int, macros::ensures};
#[cfg(creusot)]
use logic::{has_tile, is_blank, is_in_grid, is_tile, is_within, least, meet};

/// How many pixels wide and high a tile is.
pub const TILE: u16 = 64;

/// The tiles of a canvas. Those on its right and bottom sides end where it does.
#[cfg_attr(not(creusot), derive(Debug))]
#[derive(Clone, Copy)]
pub struct Tiling {
    canvas: PixelSize,
}

/// Where a tile is among the others, counted from the top left one.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct TileIndex {
    pub row: usize,
    pub column: usize,
}

/// The tiles that are in some rows and in some columns.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
pub struct TileRange {
    pub rows: Range<usize>,
    pub columns: Range<usize>,
}

impl Tiling {
    #[cfg_attr(creusot, ensures(result.canvas == canvas))]
    #[must_use]
    pub fn new(canvas: PixelSize) -> Self {
        Self { canvas }
    }

    #[cfg_attr(creusot, ensures(result@ == (self.canvas.width@ + 63) / 64))]
    #[must_use]
    pub fn column_count(self) -> usize {
        tiles_up_to(self.canvas.width)
    }

    #[cfg_attr(creusot, ensures(result@ == (self.canvas.height@ + 63) / 64))]
    #[must_use]
    pub fn row_count(self) -> usize {
        tiles_up_to(self.canvas.height)
    }

    /// The pixels of a tile. None if the canvas does not reach that far.
    #[cfg_attr(creusot, ensures(is_tile(result, self.canvas, index.row@, index.column@)))]
    #[cfg_attr(creusot, ensures(is_within(result, self.canvas)))]
    #[cfg_attr(creusot, ensures(
        is_in_grid(self.canvas, index.row@, index.column@) == !is_blank(result)))]
    #[must_use]
    pub fn tile(self, index: TileIndex) -> PixelRect {
        let columns = pixels_of(index.column, self.canvas.width);
        let rows = pixels_of(index.row, self.canvas.height);
        PixelRect {
            left: columns.start,
            top: rows.start,
            right: columns.end,
            bottom: rows.end,
        }
    }

    /// The tiles that share a pixel with `area`, which has to have pixels, all of them on the
    /// canvas.
    #[cfg_attr(creusot, ensures(!is_blank(area) && is_within(area, self.canvas)
        ==> forall<tile: PixelRect, row: Int, column: Int>
            is_tile(tile, self.canvas, row, column) && is_in_grid(self.canvas, row, column)
                ==> has_tile(result, row, column) == meet(tile, area)))]
    #[cfg_attr(creusot, ensures(is_within(area, self.canvas)
        ==> result.rows.end@ <= (self.canvas.height@ + 63) / 64
            && result.columns.end@ <= (self.canvas.width@ + 63) / 64))]
    #[must_use]
    pub fn under(self, area: PixelRect) -> TileRange {
        TileRange {
            rows: tiles_under(area.rows()),
            columns: tiles_under(area.columns()),
        }
    }
}

/// How many tiles it takes to cover the first `pixels` pixels.
#[cfg_attr(creusot, ensures(result@ == (pixels@ + 63) / 64))]
fn tiles_up_to(pixels: u16) -> usize {
    (usize::from(pixels) + 63) / usize::from(TILE)
}

/// The tiles that some pixels are in.
#[cfg_attr(creusot, ensures(result.start@ == pixels.start@ / 64))]
#[cfg_attr(creusot, ensures(result.end@ == (pixels.end@ + 63) / 64))]
fn tiles_under(pixels: Range<u16>) -> Range<usize> {
    usize::from(pixels.start / TILE)..tiles_up_to(pixels.end)
}

/// The pixels of the tile with this index, in a row or a column of tiles that is `length` pixels
/// long.
#[cfg_attr(creusot, ensures(result.start@ == least(index@ * 64, length@)))]
#[cfg_attr(creusot, ensures(result.end@ == least((index@ + 1) * 64, length@)))]
fn pixels_of(index: usize, length: u16) -> Range<u16> {
    let start = index.saturating_mul(usize::from(TILE));
    let end = start.saturating_add(usize::from(TILE));
    at_most(start, length)..at_most(end, length)
}

/// `value`, or `limit` if that is smaller.
#[cfg_attr(creusot, ensures(result@ == least(value@, limit@)))]
#[expect(clippy::cast_possible_truncation, reason = "it is less than `limit`")]
fn at_most(value: usize, limit: u16) -> u16 {
    if value < usize::from(limit) {
        value as u16
    } else {
        limit
    }
}

#[cfg(test)]
mod tests;
