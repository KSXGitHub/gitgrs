//! Which part of a long list is on screen.
//!
//! A list draws the rows on screen and no others, and a list of a million rows is
//! taller than an [`f32`] can address, so positions are whole pixels in a [`u64`].
//!
//! Creusot proves that nothing here panics or overflows, and that:
//!
//! - [`Rows::visible`] names a row exactly if a pixel of it is on screen;
//! - [`Viewport::reveal`] brings a row that fits on screen there in full;
//! - the thumb of a scroll bar stays in its track, and dragging it to either end of the
//!   track scrolls to that end of the content;
//! - [`block_at`] finds the block that covers a pixel, among blocks of any heights, and a
//!   pixel counted from [`start_of`] a block is found in that block.

#![expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "Creusot proves that none of them can panic"
)]

#[cfg(creusot)]
pub mod logic;
#[cfg(creusot)]
#[expect(dead_code, reason = "a theorem is proved rather than called")]
mod theorems;

use std::ops::Range;

#[cfg(creusot)]
use creusot_std::{
    logic::Int,
    macros::{ensures, invariant, proof_assert, requires},
};
#[cfg(creusot)]
use logic::{in_rows, max_top, on_screen, sorted, start};

/// The part of the content that is on screen, in pixels.
#[cfg_attr(not(creusot), derive(Debug, Default, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Viewport {
    /// How far the content is scrolled.
    pub top: u64,
    pub height: u64,
}

/// Rows of one height.
#[cfg_attr(not(creusot), derive(Debug, Default, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Rows {
    pub count: usize,
    pub height: u32,
}

/// The track of a scroll bar and the content that the bar moves, in pixels.
#[cfg_attr(not(creusot), derive(Debug, Default, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct ScrollBar {
    pub track: u32,
    pub content: u64,
    pub shortest_thumb: u32,
}

/// The part of a track that stands for the part of the content on screen.
#[cfg_attr(not(creusot), derive(Debug, Default, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Thumb {
    pub start: u32,
    pub length: u32,
}

impl Rows {
    /// How tall all the rows are together.
    #[cfg_attr(creusot, ensures(result@ == self.count@ * self.height@
        || result == u64::MAX && self.count@ * self.height@ > u64::MAX@))]
    #[must_use]
    pub fn total_height(self) -> u64 {
        (self.count as u64).saturating_mul(u64::from(self.height))
    }

    /// The rows with at least one pixel on screen.
    #[cfg_attr(creusot, ensures(result.start@ <= result.end@ && result.end@ <= self.count@))]
    #[cfg_attr(creusot, ensures(forall<row: Int> 0 <= row && row < self.count@
        ==> in_rows(result, row) == on_screen(self, view, row)))]
    #[must_use]
    pub fn visible(self, view: Viewport) -> Range<usize> {
        if self.height == 0 || view.height == 0 {
            return 0..0;
        }
        let height = u128::from(self.height);
        let first = u128::from(view.top);
        let last = first + u128::from(view.height) - 1;
        #[cfg(creusot)]
        proof_assert! {
            forall<row: Int> row > first@ / height@ ==> row * height@ > first@
        };
        #[cfg(creusot)]
        proof_assert! {
            forall<row: Int> row < first@ / height@ ==> (row + 1) * height@ <= first@
        };
        #[cfg(creusot)]
        proof_assert! {
            forall<row: Int> row <= last@ / height@ ==> row * height@ <= last@
        };
        #[cfg(creusot)]
        proof_assert! {
            forall<row: Int> row > last@ / height@ ==> row * height@ > last@
        };
        let start = at_most(first / height, self.count);
        let end = at_most(last / height + 1, self.count);
        start..end
    }
}

/// `value`, or `limit` if that is smaller.
#[cfg_attr(creusot, ensures(result@ == if value@ < limit@ { value@ } else { limit@ }))]
fn at_most(value: u128, limit: usize) -> usize {
    if value < limit as u128 {
        value as usize
    } else {
        limit
    }
}

impl Viewport {
    /// This viewport, moved up as far as it takes to show no more than `content`.
    #[cfg_attr(creusot, ensures(result.height == self.height))]
    #[cfg_attr(creusot, ensures(result.top@ <= max_top(self.height@, content@)))]
    #[cfg_attr(creusot, ensures(self.top@ <= max_top(self.height@, content@) ==> result == self))]
    #[must_use]
    pub fn within(self, content: u64) -> Self {
        let top = self.top.min(content.saturating_sub(self.height));
        Self { top, ..self }
    }

    /// This viewport, moved by as little as it takes to show `row`. Where the row is too
    /// tall to fit, its start is shown.
    #[cfg_attr(creusot, ensures(result.height == self.height))]
    #[cfg_attr(creusot, ensures(row.start@ <= row.end@ && row.end@ - row.start@ <= self.height@
        ==> result.top@ <= row.start@ && row.end@ <= result.top@ + result.height@))]
    #[cfg_attr(creusot, ensures(row.end@ - row.start@ > self.height@ ==> result.top == row.start))]
    #[cfg_attr(creusot, ensures(
        self.top@ <= row.start@ && row.start@ <= row.end@ && row.end@ <= self.top@ + self.height@
        ==> result == self))]
    #[must_use]
    pub fn reveal(self, row: Range<u64>) -> Self {
        let top = if row.start < self.top || row.end.saturating_sub(row.start) > self.height {
            row.start
        } else {
            self.top.max(row.end.saturating_sub(self.height))
        };
        Self { top, ..self }
    }
}

impl ScrollBar {
    /// Where the thumb is, or [`None`] where all the content is on screen.
    #[cfg_attr(creusot, ensures((result == None) == (self.content@ <= view.height@)))]
    #[cfg_attr(creusot, ensures(match result {
        Some(thumb) => thumb.start@ + thumb.length@ <= self.track@
            && (view.top@ == 0 ==> thumb.start@ == 0)
            && (view.top@ >= self.content@ - view.height@
                ==> thumb.start@ + thumb.length@ == self.track@),
        None => true,
    }))]
    #[must_use]
    pub fn thumb(self, view: Viewport) -> Option<Thumb> {
        let hidden = self.hidden(view)?;
        let length = self.thumb_length(view);
        let free = self.track - length;
        let start = scale(u64::from(free), view.top.min(hidden), hidden);
        Some(Thumb {
            start: narrow(start, free),
            length,
        })
    }

    /// How far to scroll for the thumb to start at `start`.
    #[cfg_attr(creusot, ensures(result.height == view.height))]
    #[cfg_attr(creusot, ensures(result.top@ <= max_top(view.height@, self.content@)))]
    #[cfg_attr(creusot, ensures(start@ == 0 ==> result.top@ == 0))]
    #[cfg_attr(creusot, ensures(0 < start@ && start@ == self.track@
        ==> result.top@ == max_top(view.height@, self.content@)))]
    #[must_use]
    pub fn drag(self, view: Viewport, start: u32) -> Viewport {
        let top = match self.hidden(view) {
            Some(hidden) if start > 0 => {
                let free = self.track - self.thumb_length(view);
                if start >= free {
                    hidden
                } else {
                    scale(hidden, start.into(), free.into())
                }
            }
            _ => 0,
        };
        Viewport { top, ..view }
    }

    /// How much of the content is off screen, if any is.
    #[cfg_attr(creusot, ensures(match result {
        Some(hidden) => hidden@ > 0 && hidden@ == self.content@ - view.height@,
        None => self.content@ <= view.height@,
    }))]
    fn hidden(self, view: Viewport) -> Option<u64> {
        if self.content > view.height {
            Some(self.content - view.height)
        } else {
            None
        }
    }

    #[cfg_attr(creusot, requires(self.content@ > view.height@))]
    #[cfg_attr(creusot, ensures(result@ <= self.track@))]
    #[cfg_attr(creusot, ensures(self.shortest_thumb@ <= self.track@
        ==> result@ >= self.shortest_thumb@))]
    fn thumb_length(self, view: Viewport) -> u32 {
        let length = scale(self.track.into(), view.height, self.content);
        narrow(length, self.track)
            .max(self.shortest_thumb)
            .min(self.track)
    }
}

/// `value * part / whole`.
#[cfg_attr(creusot, requires(0 < whole@ && part@ <= whole@))]
#[cfg_attr(creusot, ensures(result@ <= value@))]
#[cfg_attr(creusot, ensures(result@ == value@ * part@ / whole@))]
#[cfg_attr(creusot, ensures(part@ == 0 ==> result@ == 0))]
#[cfg_attr(creusot, ensures(part == whole ==> result == value))]
#[expect(
    clippy::cast_possible_truncation,
    reason = "`part` is no more than `whole`"
)]
fn scale(value: u64, part: u64, whole: u64) -> u64 {
    let product = u128::from(value) * u128::from(part);
    let scaled = product / u128::from(whole);
    scaled as u64
}

/// `value`, or `limit` if that is smaller.
#[cfg_attr(creusot, ensures(result@ == if value@ < limit@ { value@ } else { limit@ }))]
#[expect(clippy::cast_possible_truncation, reason = "it is less than `limit`")]
fn narrow(value: u64, limit: u32) -> u32 {
    if value < u64::from(limit) {
        value as u32
    } else {
        limit
    }
}

/// The block that covers `pixel`, where `ends` says at which pixel each block ends. Past
/// the last block this is the number of blocks.
#[cfg_attr(creusot, ensures(result@ <= ends@.len()))]
#[cfg_attr(creusot, ensures(sorted(ends@) ==> forall<block: Int> 0 <= block && block < ends@.len()
    ==> (block < result@) == (ends@[block]@ <= pixel@)))]
#[must_use]
pub fn block_at(ends: &[u64], pixel: u64) -> usize {
    let mut low = 0;
    let mut high = ends.len();
    #[cfg_attr(creusot, invariant(low@ <= high@ && high@ <= ends@.len()))]
    #[cfg_attr(creusot, invariant(sorted(ends@) ==> forall<block: Int>
        0 <= block && block < low@ ==> ends@[block]@ <= pixel@))]
    #[cfg_attr(creusot, invariant(sorted(ends@) ==> forall<block: Int>
        high@ <= block && block < ends@.len() ==> ends@[block]@ > pixel@))]
    while low < high {
        let middle = low + (high - low) / 2;
        if ends[middle] <= pixel {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// The first pixel of `block`, where `ends` says at which pixel each block ends. Right
/// after the last block this is the end of that one, and further on it is 0.
#[cfg_attr(creusot, ensures(result@ == start(ends@, block@)))]
#[must_use]
pub fn start_of(ends: &[u64], block: usize) -> u64 {
    if block == 0 || block > ends.len() {
        0
    } else {
        ends[block - 1]
    }
}

#[cfg(test)]
mod tests;
