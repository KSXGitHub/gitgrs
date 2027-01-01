//! Properties that no contract of a single function states.

use crate::{
    Rows, ScrollBar, Viewport, block_at,
    logic::{sorted, start},
    start_of,
};
use creusot_std::{
    logic::Int,
    macros::{ensures, requires},
};

/// Dragging the thumb to an end of its track scrolls to that end of the content.
#[requires(bar.content@ > view.height@ && bar.track@ > 0)]
#[ensures(result)]
pub fn the_ends_of_the_track_are_the_ends_of_the_content(bar: ScrollBar, view: Viewport) -> bool {
    bar.drag(view, 0).top == 0 && bar.drag(view, bar.track).top == bar.content - view.height
}

/// A row that was revealed is among the rows to draw.
#[requires(row@ < rows.count@ && rows.height@ > 0 && view.height@ >= rows.height@)]
#[requires(rows.count@ * rows.height@ <= u64::MAX@)]
#[ensures(result)]
pub fn a_revealed_row_is_visible(rows: Rows, view: Viewport, row: usize) -> bool {
    let start = row as u64 * u64::from(rows.height);
    let end = start + u64::from(rows.height);
    let visible = rows.visible(view.reveal(start..end));
    visible.start <= row && row < visible.end
}

/// The block that is found for a pixel has that pixel, so the distance from its start is
/// one of its own pixels.
#[requires(sorted(ends@))]
#[requires(exists<block: Int> 0 <= block && block < ends@.len() && pixel@ < ends@[block]@)]
#[ensures(result.0@ < ends@.len() && start(ends@, result.0@) + result.1@ == pixel@)]
#[ensures(pixel@ < ends@[result.0@]@)]
pub fn a_pixel_is_in_the_block_found_for_it(ends: &[u64], pixel: u64) -> (usize, u64) {
    let block = block_at(ends, pixel);
    (block, pixel - start_of(ends, block))
}

/// Counting from the start of a block finds that block again.
#[requires(sorted(ends@) && block@ < ends@.len())]
#[requires(start(ends@, block@) + offset@ < ends@[block@]@)]
#[ensures(result)]
pub fn a_pixel_counted_from_a_block_is_in_it(ends: &[u64], block: usize, offset: u64) -> bool {
    let pixel = start_of(ends, block) + offset;
    block_at(ends, pixel) == block && pixel - start_of(ends, block) == offset
}
