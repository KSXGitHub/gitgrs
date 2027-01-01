//! The blocks of lines that changed between two texts, the hunks that they are grouped into,
//! and the rows that show a hunk.
//!
//! Creusot proves that nothing here panics, and that:
//!
//! - every block is in exactly one of the hunks that [`group`] returns;
//! - the hunks of a difference are in order and do not touch, in either text, and each has
//!   as many unchanged lines around its blocks in one text as in the other;
//! - the two parts that [`LineRange::cut`] returns are the range, without a line lost
//!   between them or in both;
//! - the rows of a [`Layout`] show every line of a hunk once, except for those that a fold
//!   hides, and none of these is shown as well;
//! - [`Layout::row_of`] finds the first row that shows a block.

#![cfg_attr(creusot, feature(allocator_api))]
#![expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "Creusot proves that none of them can panic"
)]

#[cfg(creusot)]
pub mod logic;

pub use layout::{Arrangement, Folding, Layout, Row};
pub use line::{Line, LineRange};

#[cfg(not(creusot))]
mod header;
mod layout;
mod line;

use std::ops::Range;

#[cfg(creusot)]
use creusot_std::{
    logic::Int,
    macros::{ensures, invariant, proof_assert, requires, snapshot},
};
#[cfg(creusot)]
use logic::{
    are_apart, has_every_block, has_no_block_twice, hunks_end_within_the_new_text, is_added,
    is_around, is_around_in_old, is_difference, least, new_end, one_more_block_is_in_a_hunk,
    one_more_block_leaves_them_apart,
};

/// Lines of the old text that lines of the new one took the place of. Either part can be
/// empty.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Block {
    pub old: LineRange,
    pub new: LineRange,
}

/// Blocks that are close to each other, with the unchanged lines around them.
#[cfg_attr(not(creusot), derive(Clone, Debug, Eq, PartialEq))]
pub struct Hunk {
    pub old: LineRange,
    pub new: LineRange,
    /// Which of the blocks are in it.
    pub blocks: Range<usize>,
    /// The line above it that says which function or section it is in. [`group`] does not
    /// look for it.
    pub heading: String,
}

/// Group `blocks` into hunks with up to `context` unchanged lines around each block, in a
/// file whose old version has `line_count` lines.
#[cfg_attr(creusot, ensures(has_every_block(result@, blocks@.len())))]
#[cfg_attr(creusot, ensures(has_no_block_twice(result@, blocks@.len())))]
#[cfg_attr(creusot, ensures(is_difference(blocks@, line_count@) ==> are_apart(result@)))]
#[cfg_attr(creusot, ensures(is_difference(blocks@, line_count@)
    ==> forall<hunk: Int> 0 <= hunk && hunk < result@.len()
        ==> is_around(result@[hunk], blocks@, line_count@, context@)))]
#[must_use]
pub fn group(blocks: &[Block], line_count: u32, context: u32) -> Vec<Hunk> {
    let mut hunks: Vec<Hunk> = Vec::new();
    let mut index = 0;
    #[cfg_attr(creusot, invariant(index@ <= blocks@.len()))]
    #[cfg_attr(creusot, invariant(has_every_block(hunks@, index@)))]
    #[cfg_attr(creusot, invariant(has_no_block_twice(hunks@, index@)))]
    #[cfg_attr(creusot, invariant(index@ > 0
        ==> hunks@.len() > 0 && hunks@[hunks@.len() - 1].blocks.end == index))]
    #[cfg_attr(creusot, invariant(is_difference(blocks@, line_count@) ==> are_apart(hunks@)))]
    #[cfg_attr(creusot, invariant(is_difference(blocks@, line_count@)
        ==> forall<hunk: Int> 0 <= hunk && hunk < hunks@.len()
            ==> is_around_in_old(hunks@[hunk], blocks@, line_count@, context@)
                && hunks@[hunk].new.end.0@ == least(new_end(hunks@[hunk], blocks@), u32::MAX@)))]
    while index < blocks.len() {
        #[cfg(creusot)]
        let before = snapshot! { hunks@ };
        let hunk = Hunk::around(index, blocks[index], context, line_count);
        #[cfg(creusot)]
        let added = snapshot! { hunk };
        add(&mut hunks, hunk);
        #[cfg(creusot)]
        proof_assert! {
            one_more_block_is_in_a_hunk(*before, hunks@, index@);
            is_difference(blocks@, line_count@) ==> {
                one_more_block_leaves_them_apart(
                    (*before, *added, hunks@), blocks@, line_count@, context@);
                are_apart(hunks@)
            }
        };
        index += 1;
    }
    #[cfg(creusot)]
    proof_assert! {
        is_difference(blocks@, line_count@) ==> {
            hunks_end_within_the_new_text(hunks@, blocks@, line_count@);
            forall<hunk: Int> 0 <= hunk && hunk < hunks@.len()
                ==> hunks@[hunk].new.end.0@ == new_end(hunks@[hunk], blocks@)
        }
    };
    hunks
}

/// Add a hunk below the others, or to the last of them if they touch.
#[cfg_attr(creusot, ensures(is_added(hunks@, next, (^hunks)@)))]
fn add(hunks: &mut Vec<Hunk>, next: Hunk) {
    let count = hunks.len();
    if count > 0 && next.old.start.0 <= hunks[count - 1].old.end.0 {
        hunks[count - 1].extend_to(&next);
    } else {
        hunks.push(next);
    }
}

impl Hunk {
    /// The hunk of one block, in a file whose old version has `line_count` lines.
    #[cfg_attr(creusot, requires(index@ < usize::MAX@))]
    #[cfg_attr(creusot, ensures(result.blocks.start == index && result.blocks.end@ == index@ + 1))]
    #[cfg_attr(creusot, ensures({
        let head = least(least(block.old.start.0@, block.new.start.0@), context@);
        result.old.start.0@ == block.old.start.0@ - head
            && result.new.start.0@ == block.new.start.0@ - head
    }))]
    #[cfg_attr(creusot, ensures(block.old.end.0@ <= line_count@ ==> {
        let tail = least(line_count@ - block.old.end.0@, context@);
        result.old.end.0@ == block.old.end.0@ + tail
            && result.new.end.0@ == least(block.new.end.0@ + tail, u32::MAX@)
    }))]
    fn around(index: usize, block: Block, context: u32, line_count: u32) -> Self {
        let head = block.old.start.0.min(block.new.start.0).min(context);
        let tail = line_count.saturating_sub(block.old.end.0).min(context);
        Self {
            old: widen(block.old, head, tail),
            new: widen(block.new, head, tail),
            blocks: index..index + 1,
            heading: "".to_owned(),
        }
    }

    #[cfg_attr(creusot, ensures((^self).old.start == self.old.start
        && (^self).old.end == next.old.end))]
    #[cfg_attr(creusot, ensures((^self).new.start == self.new.start
        && (^self).new.end == next.new.end))]
    #[cfg_attr(creusot, ensures((^self).blocks.start == self.blocks.start
        && (^self).blocks.end == next.blocks.end))]
    fn extend_to(&mut self, next: &Self) {
        self.old.end = next.old.end;
        self.new.end = next.new.end;
        self.blocks.end = next.blocks.end;
    }
}

/// `lines`, along with `head` lines above them and `tail` lines below.
#[cfg_attr(creusot, requires(head@ <= lines.start.0@))]
#[cfg_attr(creusot, ensures(result.start.0@ == lines.start.0@ - head@))]
#[cfg_attr(creusot, ensures(result.end.0@ == least(lines.end.0@ + tail@, u32::MAX@)))]
fn widen(lines: LineRange, head: u32, tail: u32) -> LineRange {
    LineRange {
        start: Line(lines.start.0 - head),
        end: lines.end.plus(tail),
    }
}

#[cfg(test)]
mod tests;
