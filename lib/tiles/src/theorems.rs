//! Properties that no contract of a single function states.

use crate::{
    PixelRect, PixelSize, TILE, TileIndex, Tiling,
    logic::{has_pixel, is_in_grid},
};
use creusot_std::macros::{ensures, requires};

/// A pixel of the canvas is in the tile that is returned, and in no other.
#[requires(column@ < canvas.width@ && row@ < canvas.height@)]
#[ensures(is_in_grid(canvas, result.0.row@, result.0.column@))]
#[ensures(has_pixel(result.1, column@, row@))]
#[ensures(has_pixel(result.2, column@, row@) == (other == result.0))]
pub fn a_pixel_is_in_one_tile(
    canvas: PixelSize,
    (column, row): (u16, u16),
    other: TileIndex,
) -> (TileIndex, PixelRect, PixelRect) {
    let tiling = Tiling::new(canvas);
    let index = TileIndex {
        row: usize::from(row / TILE),
        column: usize::from(column / TILE),
    };
    (index, tiling.tile(index), tiling.tile(other))
}
