//! What the contracts are stated in.

use crate::{PixelRect, PixelSize, TileRange};
use creusot_std::{logic::Int, macros::logic};

#[logic(open(crate))]
pub fn least(left: Int, right: Int) -> Int {
    if left < right { left } else { right }
}

#[logic(open(crate))]
pub fn has_pixel(rect: PixelRect, column: Int, row: Int) -> bool {
    pearlite! {
        rect.left@ <= column && column < rect.right@ && rect.top@ <= row && row < rect.bottom@
    }
}

/// Whether a rectangle has no pixels.
#[logic(open(crate))]
pub fn is_blank(rect: PixelRect) -> bool {
    pearlite! { rect.left@ >= rect.right@ || rect.top@ >= rect.bottom@ }
}

#[logic(open(crate))]
pub fn is_within(rect: PixelRect, canvas: PixelSize) -> bool {
    pearlite! { rect.right@ <= canvas.width@ && rect.bottom@ <= canvas.height@ }
}

/// Whether two rectangles share a pixel.
#[logic(open(crate))]
pub fn meet(left: PixelRect, right: PixelRect) -> bool {
    pearlite! {
        exists<column: Int, row: Int>
            has_pixel(left, column, row) && has_pixel(right, column, row)
    }
}

/// Whether the canvas reaches into the tile of this row and this column.
#[logic(open(crate))]
pub fn is_in_grid(canvas: PixelSize, row: Int, column: Int) -> bool {
    pearlite! {
        0 <= row && row < (canvas.height@ + 63) / 64
            && 0 <= column && column < (canvas.width@ + 63) / 64
    }
}

/// Whether `rect` is the part of the canvas in the tile of this row and this column.
#[logic(open(crate))]
pub fn is_tile(rect: PixelRect, canvas: PixelSize, row: Int, column: Int) -> bool {
    pearlite! {
        rect.left@ == least(column * 64, canvas.width@)
            && rect.right@ == least((column + 1) * 64, canvas.width@)
            && rect.top@ == least(row * 64, canvas.height@)
            && rect.bottom@ == least((row + 1) * 64, canvas.height@)
    }
}

#[logic(open(crate))]
pub fn has_tile(tiles: TileRange, row: Int, column: Int) -> bool {
    pearlite! {
        tiles.rows.start@ <= row && row < tiles.rows.end@
            && tiles.columns.start@ <= column && column < tiles.columns.end@
    }
}
