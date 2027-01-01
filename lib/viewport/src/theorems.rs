//! Properties that no contract of a single function states.

use crate::{Rows, ScrollBar, Viewport};
use creusot_std::macros::{ensures, requires};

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
