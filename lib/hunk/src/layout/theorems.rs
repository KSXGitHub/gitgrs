//! What a whole layout amounts to.

use super::{
    Arrangement, Layout, Row,
    logic::{all_frame, frames, hunk_side, once_if, row_count, times_in_hunks, times_shown},
};
use crate::{
    Block, Hunk, group,
    logic::{are_apart, has_line, is_around, is_difference, is_upright},
};
use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, logic, proof_assert, requires, variant},
};
use std::collections::BTreeSet;

/// The rows of a difference show a line of either text once if a hunk has it, and otherwise
/// not at all.
#[requires(is_difference(blocks@, line_count@))]
#[ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
    times_shown(result.1.parts@, open, in_new, line) <= 1)]
#[ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
    (times_shown(result.1.parts@, open, in_new, line) == 1)
        == exists<hunk: Int> 0 <= hunk && hunk < result.0@.len()
            && has_line(hunk_side(result.0@[hunk], in_new), line))]
pub fn a_line_of_a_hunk_is_shown_once(
    blocks: &[Block],
    line_count: u32,
    context: u32,
    arrangement: Arrangement,
) -> (Vec<Hunk>, Layout) {
    let hunks = group(blocks, line_count, context);
    proof_assert! {
        forall<hunk: Int> 0 <= hunk && hunk < hunks@.len() ==> {
            a_hunk_frames_its_blocks(hunks@[hunk], blocks@, line_count@, context@);
            frames(hunks@[hunk], blocks@) && is_upright(hunks@[hunk])
        }
    };
    proof_assert! { all_frame(hunks@, blocks@) };
    proof_assert! {
        forall<in_new: bool, line: Int> {
            a_line_is_in_one_hunk(hunks@, hunks@.len(), in_new, line);
            times_in_hunks(hunks@, hunks@.len(), in_new, line) == once_if(exists<hunk: Int>
                0 <= hunk && hunk < hunks@.len()
                    && has_line(hunk_side(hunks@[hunk], in_new), line))
        }
    };
    let layout = Layout::new(&hunks, blocks, arrangement);
    (hunks, layout)
}

/// The row that [`Layout::row_of`] finds shows the block, and no row above it does.
#[requires(row_count(*layout) < usize::MAX@)]
#[ensures(result)]
pub fn the_row_of_a_block_is_the_first_that_shows_it(
    layout: &Layout,
    block: usize,
    other: usize,
) -> bool {
    let shows_block = |row: usize| match layout.row(row) {
        Some(Row::Changed { block: shown, .. }) => shown == block,
        _ => false,
    };
    match layout.row_of(block) {
        Some(first) => shows_block(first) && (other >= first || !shows_block(other)),
        None => !shows_block(other),
    }
}

#[logic]
#[requires(is_difference(blocks, line_count) && is_around(hunk, blocks, line_count, context))]
#[requires(hunk.blocks.start@ < hunk.blocks.end@ && hunk.blocks.end@ <= blocks.len())]
#[ensures(frames(hunk, blocks) && is_upright(hunk))]
fn a_hunk_frames_its_blocks(hunk: Hunk, blocks: Seq<Block>, line_count: Int, context: Int) {}

/// Hunks that do not touch share no line.
#[logic]
#[variant(count)]
#[requires(0 <= count && count <= hunks.len() && are_apart(hunks))]
#[requires(forall<hunk: Int> 0 <= hunk && hunk < hunks.len() ==> is_upright(hunks[hunk]))]
#[ensures(times_in_hunks(hunks, count, in_new, line) == if exists<hunk: Int>
    0 <= hunk && hunk < count && has_line(hunk_side(hunks[hunk], in_new), line) { 1 } else { 0 })]
fn a_line_is_in_one_hunk(hunks: Seq<Hunk>, count: Int, in_new: bool, line: Int) {
    if count > 0 {
        a_line_is_in_one_hunk(hunks, count - 1, in_new, line)
    }
}
