//! What the contracts are stated in.

use crate::{Block, Hunk, LineRange};
use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, logic, requires},
};
use std::ops::Range;

/// How many lines a range has.
#[logic(open(crate))]
pub fn size(lines: LineRange) -> Int {
    pearlite! {
        if lines.start.0@ < lines.end.0@ {
            lines.end.0@ - lines.start.0@
        } else {
            0
        }
    }
}

#[logic(open(crate))]
pub fn has_line(lines: LineRange, line: Int) -> bool {
    pearlite! { lines.start.0@ <= line && line < lines.end.0@ }
}

#[logic(open(crate))]
pub fn has_block(blocks: Range<usize>, block: Int) -> bool {
    pearlite! { blocks.start@ <= block && block < blocks.end@ }
}

/// How many lines the new text is ahead of the old one after a block.
#[logic(open(crate))]
pub fn shift_after(block: Block) -> Int {
    pearlite! { block.new.end.0@ - block.old.end.0@ }
}

/// Whether the blocks are the difference of an old text of `line_count` lines and a new one:
/// they are in order, and the lines between them are as many in both texts.
#[logic(open(crate))]
pub fn is_difference(blocks: Seq<Block>, line_count: Int) -> bool {
    pearlite! {
        (forall<index: Int> 0 <= index && index < blocks.len()
            ==> blocks[index].old.start.0@ <= blocks[index].old.end.0@
                && blocks[index].new.start.0@ <= blocks[index].new.end.0@
                && blocks[index].old.end.0@ <= line_count
                && blocks[index].new.start.0@ - blocks[index].old.start.0@
                    == if index == 0 { 0 } else { shift_after(blocks[index - 1]) })
        && (forall<left: Int, right: Int> 0 <= left && left < right && right < blocks.len()
            ==> blocks[left].old.end.0@ <= blocks[right].old.start.0@
                && blocks[left].new.end.0@ <= blocks[right].new.start.0@)
        && (blocks.len() > 0
            ==> line_count + shift_after(blocks[blocks.len() - 1]) <= u32::MAX@)
    }
}

/// Whether each of the first `count` blocks is in a hunk.
#[logic(open(crate))]
pub fn has_every_block(hunks: Seq<Hunk>, count: Int) -> bool {
    pearlite! {
        forall<block: Int> 0 <= block && block < count
            ==> exists<hunk: Int> 0 <= hunk && hunk < hunks.len()
                && has_block(hunks[hunk].blocks, block)
    }
}

/// Whether `after` is `before` with `next` below it or, if they touch, in its last hunk.
#[logic(open(crate))]
pub fn is_added(before: Seq<Hunk>, next: Hunk, after: Seq<Hunk>) -> bool {
    pearlite! {
        let last = before.len() - 1;
        if before.len() > 0 && next.old.start.0@ <= before[last].old.end.0@ {
            after.len() == before.len()
                && (forall<hunk: Int> 0 <= hunk && hunk < last ==> after[hunk] == before[hunk])
                && after[last].old.start == before[last].old.start
                && after[last].old.end == next.old.end
                && after[last].new.start == before[last].new.start
                && after[last].new.end == next.new.end
                && after[last].blocks.start == before[last].blocks.start
                && after[last].blocks.end == next.blocks.end
        } else {
            after == before.snoc(next)
        }
    }
}

/// A block that is added to the last hunk, or to a hunk of its own, leaves the others in
/// theirs.
#[logic]
#[requires(has_every_block(before, count) && before.len() <= after.len() && after.len() > 0)]
#[requires(forall<hunk: Int> 0 <= hunk && hunk < before.len()
    ==> after[hunk].blocks.start@ <= before[hunk].blocks.start@
        && before[hunk].blocks.end@ <= after[hunk].blocks.end@)]
#[requires(has_block(after[after.len() - 1].blocks, count))]
#[ensures(has_every_block(after, count + 1))]
pub fn one_more_block_is_in_a_hunk(before: Seq<Hunk>, after: Seq<Hunk>, count: Int) {}

/// Whether no block is in two hunks, and none past the first `count` is in any.
#[logic(open(crate))]
pub fn has_no_block_twice(hunks: Seq<Hunk>, count: Int) -> bool {
    pearlite! {
        (forall<hunk: Int> 0 <= hunk && hunk < hunks.len()
            ==> hunks[hunk].blocks.start@ < hunks[hunk].blocks.end@
                && hunks[hunk].blocks.end@ <= count)
        && (forall<left: Int, right: Int> 0 <= left && left < right && right < hunks.len()
            ==> hunks[left].blocks.end@ <= hunks[right].blocks.start@)
    }
}

/// Whether `hunk` does not end before it starts.
#[logic(open(crate))]
pub fn is_upright(hunk: Hunk) -> bool {
    pearlite! {
        hunk.old.start.0@ <= hunk.old.end.0@ && hunk.new.start.0@ <= hunk.new.end.0@
    }
}

/// Whether the hunks are in order, with a line between each and the next in both texts.
#[logic(open(crate))]
pub fn are_apart(hunks: Seq<Hunk>) -> bool {
    pearlite! {
        forall<left: Int, right: Int> 0 <= left && left < right && right < hunks.len()
            ==> hunks[left].old.end.0@ < hunks[right].old.start.0@
                && hunks[left].new.end.0@ < hunks[right].new.start.0@
    }
}

/// Whether `hunk` is its blocks with `context` unchanged lines around them, or as many as there
/// are, and as many in one text as in the other. Blocks that are further apart than both
/// their contexts are not in one hunk.
#[logic(open(crate))]
pub fn is_around(hunk: Hunk, blocks: Seq<Block>, line_count: Int, context: Int) -> bool {
    pearlite! {
        is_around_in_old(hunk, blocks, line_count, context)
            && hunk.new.end.0@ == new_end(hunk, blocks) && are_close(hunk, blocks, context)
    }
}

/// [`is_around()`], except that it does not say where the hunk ends in the new text.
#[logic(open(crate))]
pub fn is_around_in_old(hunk: Hunk, blocks: Seq<Block>, line_count: Int, context: Int) -> bool {
    pearlite! {
        let first = blocks[hunk.blocks.start@];
        let last = blocks[hunk.blocks.end@ - 1];
        let above = first.old.start.0@ - hunk.old.start.0@;
        let below = hunk.old.end.0@ - last.old.end.0@;
        0 <= above && above == least(context, least(first.old.start.0@, first.new.start.0@))
            && hunk.new.start.0@ == first.new.start.0@ - above
            && 0 <= below && below == least(context, line_count - last.old.end.0@)
            && hunk.old.end.0@ <= line_count
    }
}

/// Whether no more than the contexts of both lie between a block of `hunk` and the next.
#[logic(open(crate))]
pub fn are_close(hunk: Hunk, blocks: Seq<Block>, context: Int) -> bool {
    pearlite! {
        forall<index: Int> hunk.blocks.start@ < index && index < hunk.blocks.end@
            ==> blocks[index].old.start.0@ - blocks[index - 1].old.end.0@ <= 2 * context
    }
}

/// The end of `hunk` in the new text, as far below its last block as in the old text.
#[logic(open(crate))]
pub fn new_end(hunk: Hunk, blocks: Seq<Block>) -> Int {
    pearlite! { hunk.old.end.0@ + shift_after(blocks[hunk.blocks.end@ - 1]) }
}

#[logic(open(crate))]
pub fn least(left: Int, right: Int) -> Int {
    if left < right { left } else { right }
}

/// Hunks that are apart in the old text are apart in the new one too.
#[logic]
#[requires(is_difference(blocks, line_count))]
#[requires(0 <= hunk.blocks.start@ && hunk.blocks.start@ < hunk.blocks.end@)]
#[requires(hunk.blocks.end == next.blocks.start && next.blocks.start@ < blocks.len())]
#[requires(is_around_in_old(hunk, blocks, line_count, context))]
#[requires(hunk.new.end.0@ == least(new_end(hunk, blocks), u32::MAX@))]
#[requires(next.old.start.0@ - next.new.start.0@
    == blocks[next.blocks.start@].old.start.0@ - blocks[next.blocks.start@].new.start.0@)]
#[requires(hunk.old.end.0@ < next.old.start.0@)]
#[ensures(hunk.new.end.0@ < next.new.start.0@)]
#[ensures(hunk.old.start.0@ <= hunk.old.end.0@ && hunk.new.start.0@ <= hunk.new.end.0@)]
fn are_as_far_apart_in_new(
    hunk: Hunk,
    next: Hunk,
    blocks: Seq<Block>,
    line_count: Int,
    context: Int,
) {
}

/// Hunks that are apart are so with one more below the last.
#[logic]
#[requires(are_apart(hunks))]
#[requires(hunks.len() > 0 ==> {
    let last = hunks[hunks.len() - 1];
    last.old.start.0@ <= last.old.end.0@ && last.old.end.0@ < next.old.start.0@
        && last.new.start.0@ <= last.new.end.0@ && last.new.end.0@ < next.new.start.0@
})]
#[ensures(are_apart(hunks.snoc(next)))]
fn one_more_hunk_is_apart(hunks: Seq<Hunk>, next: Hunk) {}

/// Hunks that are apart are so wherever the last one ends.
#[logic]
#[requires(are_apart(before) && before.len() == after.len())]
#[requires(forall<hunk: Int> 0 <= hunk && hunk < before.len() - 1 ==> after[hunk] == before[hunk])]
#[requires(before.len() > 0 ==> {
    let last = before.len() - 1;
    after[last].old.start == before[last].old.start
        && after[last].new.start == before[last].new.start
})]
#[ensures(are_apart(after))]
fn a_longer_last_hunk_is_apart(before: Seq<Hunk>, after: Seq<Hunk>) {}

/// Hunks that are apart are so with one more block in the last of them or below it.
#[logic]
#[requires(is_difference(blocks, line_count))]
#[requires(are_apart(hunks.0) && is_added(hunks.0, hunks.1, hunks.2))]
#[requires(hunks.1.blocks.start@ < blocks.len())]
#[requires(hunks.1.old.start.0@ - hunks.1.new.start.0@
    == blocks[hunks.1.blocks.start@].old.start.0@ - blocks[hunks.1.blocks.start@].new.start.0@)]
#[requires(hunks.0.len() > 0 ==> {
    let last = hunks.0[hunks.0.len() - 1];
    last.blocks.start@ < last.blocks.end@ && last.blocks.end == hunks.1.blocks.start
        && is_around_in_old(last, blocks, line_count, context)
        && last.new.end.0@ == least(new_end(last, blocks), u32::MAX@)
})]
#[ensures(are_apart(hunks.2))]
fn one_more_block_leaves_them_apart(
    hunks: (Seq<Hunk>, Hunk, Seq<Hunk>),
    blocks: Seq<Block>,
    line_count: Int,
    context: Int,
) {
    pearlite! {
        let (before, next, after) = hunks;
        if after.len() == before.len() {
            a_longer_last_hunk_is_apart(before, after)
        } else {
            if before.len() > 0 {
                are_as_far_apart_in_new(
                    before[before.len() - 1], next, blocks, line_count, context)
            };
            one_more_hunk_is_apart(before, next)
        }
    }
}

/// A hunk ends above the next one, and the last above the end of the new text, so that a
/// [`u32`] can count the lines up to there.
#[logic]
#[requires(is_difference(blocks, line_count) && are_apart(hunks))]
#[requires(hunks.len() > 0 ==> hunks[hunks.len() - 1].blocks.end@ == blocks.len()
    && hunks[hunks.len() - 1].blocks.start@ < blocks.len()
    && hunks[hunks.len() - 1].old.end.0@ <= line_count)]
#[requires(forall<hunk: Int> 0 <= hunk && hunk < hunks.len()
    ==> hunks[hunk].new.end.0@ == least(new_end(hunks[hunk], blocks), u32::MAX@))]
#[ensures(forall<hunk: Int> 0 <= hunk && hunk < hunks.len()
    ==> hunks[hunk].new.end.0@ == new_end(hunks[hunk], blocks))]
pub fn hunks_end_within_the_new_text(hunks: Seq<Hunk>, blocks: Seq<Block>, line_count: Int) {
    proof_assert! {
        forall<hunk: Int> 0 <= hunk && hunk < hunks.len() - 1
            ==> hunks[hunk].new.end.0@ < hunks[hunks.len() - 1].new.start.0@
    }
}

/// Whether `hunk` is the one of a single block.
#[logic(open(crate))]
pub fn is_of_one_block(
    hunk: Hunk,
    index: Int,
    block: Block,
    (line_count, context): (Int, Int),
) -> bool {
    pearlite! {
        let head = least(least(block.old.start.0@, block.new.start.0@), context);
        let tail = least(line_count - block.old.end.0@, context);
        hunk.blocks.start@ == index && hunk.blocks.end@ == index + 1
            && hunk.old.start.0@ == block.old.start.0@ - head
            && hunk.new.start.0@ == block.new.start.0@ - head
            && (block.old.end.0@ <= line_count ==> hunk.old.end.0@ == block.old.end.0@ + tail
                && hunk.new.end.0@ == least(block.new.end.0@ + tail, u32::MAX@))
    }
}

/// Whether `hunks` are the first `count` blocks with their contexts. The end of the last one
/// in the new text is known only to where a [`u32`] can count.
#[logic(open(crate))]
pub fn are_grouped(
    hunks: Seq<Hunk>,
    blocks: Seq<Block>,
    count: Int,
    (line_count, context): (Int, Int),
) -> bool {
    pearlite! {
        are_apart(hunks) && (hunks.len() > 0 ==> hunks[hunks.len() - 1].blocks.end@ == count)
            && forall<hunk: Int> 0 <= hunk && hunk < hunks.len() ==> {
                let hunk = hunks[hunk];
                is_around_in_old(hunk, blocks, line_count, context)
                    && hunk.new.end.0@ == least(new_end(hunk, blocks), u32::MAX@)
                    && are_close(hunk, blocks, context)
            }
    }
}

/// The hunks of some blocks become those of one more block by adding its hunk.
#[logic]
#[requires(is_difference(blocks, limits.0) && 0 <= limits.1)]
#[requires(0 <= count && count < blocks.len())]
#[requires(has_no_block_twice(hunks.0, count) && are_grouped(hunks.0, blocks, count, limits))]
#[requires(is_of_one_block(hunks.1, count, blocks[count], limits))]
#[requires(is_added(hunks.0, hunks.1, hunks.2))]
#[ensures(are_grouped(hunks.2, blocks, count + 1, limits))]
pub fn one_more_block_is_grouped(
    hunks: (Seq<Hunk>, Hunk, Seq<Hunk>),
    blocks: Seq<Block>,
    count: Int,
    limits: (Int, Int),
) {
    pearlite! {
        one_more_block_leaves_them_apart(hunks, blocks, limits.0, limits.1);
        let (before, _, after) = hunks;
        let last = after[after.len() - 1];
        proof_assert! { is_around_in_old(last, blocks, limits.0, limits.1) };
        proof_assert! {
            last.blocks.end@ == count + 1
                && last.new.end.0@ == least(new_end(last, blocks), u32::MAX@)
        };
        proof_assert! {
            after.len() == before.len()
                ==> blocks[count].old.start.0@ - blocks[count - 1].old.end.0@ <= 2 * limits.1
        };
        proof_assert! {
            after.len() == before.len() ==> are_close(before[before.len() - 1], blocks, limits.1)
        };
        proof_assert! { are_close(last, blocks, limits.1) };
        proof_assert! { forall<hunk: Int> 0 <= hunk && hunk < after.len() - 1
            ==> after[hunk] == before[hunk] }
    }
}
