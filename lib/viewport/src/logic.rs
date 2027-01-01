//! What the contracts are stated in.

use crate::{Rows, Viewport};
use creusot_std::{
    logic::{Int, Seq},
    macros::logic,
};
use std::ops::Range;

#[logic(open(crate))]
pub fn in_rows(rows: Range<usize>, row: Int) -> bool {
    pearlite! { rows.start@ <= row && row < rows.end@ }
}

/// Whether a pixel of `row` is on screen.
#[logic(open(crate))]
pub fn on_screen(rows: Rows, view: Viewport, row: Int) -> bool {
    pearlite! {
        rows.height@ > 0 && view.height@ > 0
            && row * rows.height@ < view.top@ + view.height@
            && view.top@ < (row + 1) * rows.height@
    }
}

/// How far content of a height can be scrolled.
#[logic(open(crate))]
pub fn max_top(view_height: Int, content: Int) -> Int {
    if content > view_height {
        content - view_height
    } else {
        0
    }
}

/// Whether no block ends before an earlier one.
#[logic(open(crate))]
pub fn sorted(ends: Seq<u64>) -> bool {
    pearlite! {
        forall<left: Int, right: Int> 0 <= left && left <= right && right < ends.len()
            ==> ends[left]@ <= ends[right]@
    }
}

/// Where a block starts, which is where the block before it ends.
#[logic(open(crate))]
pub fn start(ends: Seq<u64>, block: Int) -> Int {
    pearlite! {
        if 0 < block && block <= ends.len() {
            ends[block - 1]@
        } else {
            0
        }
    }
}
