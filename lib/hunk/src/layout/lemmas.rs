//! Steps that the proofs of a [`Layout`](super::Layout) take.

use super::{
    Folding,
    logic::{
        adds_gap, frames, gap_before, gap_side, is_cut, is_cut_twice, is_even, is_hidden_from,
        is_member, leaves_context, once_if, pushed, shows, times_shown,
    },
    order::{is_in_order, precedes},
    part::{Folded, Gap, Part},
};
use crate::{
    Block, Hunk, LineRange,
    logic::{has_line, size},
};
use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, logic, requires},
};
use std::collections::BTreeSet;

/// Adding the two parts of a gap, one after the other, adds the gap.
#[logic]
#[requires(is_even(gap) && is_cut(gap, head, tail))]
#[requires(adds_gap(start, middle, open, head) && adds_gap(middle, end, open, tail))]
#[ensures(adds_gap(start, end, open, gap))]
pub fn two_gaps_add_up(
    start: Seq<Part>,
    middle: Seq<Part>,
    end: Seq<Part>,
    open: &BTreeSet<usize>,
    gap: Gap,
    head: Gap,
    tail: Gap,
) {
}

/// What stays in order above a place does so above one further down.
#[logic]
#[requires(is_in_order(parts, open, place))]
#[requires(place.0 <= further.0 && place.1 <= further.1 && place.2 <= further.2)]
#[ensures(is_in_order(parts, open, further))]
pub fn a_place_further_down_is_below(
    parts: Seq<Part>,
    open: &BTreeSet<usize>,
    place: (Int, Int, Int),
    further: (Int, Int, Int),
) {
}

/// A header has no lines, so it can be anywhere.
#[logic]
#[requires(is_in_order(parts, open, place))]
#[ensures(is_in_order(parts.snoc(Part::Header(hunk)), open, place))]
pub fn a_header_is_in_order(
    parts: Seq<Part>,
    open: &BTreeSet<usize>,
    place: (Int, Int, Int),
    hunk: usize,
) {
}

/// A part that shows the lines of a gap and no others adds the gap.
#[logic]
#[requires(is_even(gap) && match part { Part::Changed { .. } => false, _ => true })]
#[requires(forall<in_new: bool, line: Int>
    shows(part, open, in_new, line) == has_line(gap_side(gap, in_new), line))]
#[ensures(adds_gap(parts, parts.snoc(part), open, gap))]
pub fn a_part_adds_its_gap(parts: Seq<Part>, part: Part, open: &BTreeSet<usize>, gap: Gap) {
    proof_assert! { parts.snoc(part).subsequence(0, parts.len()) == parts };
    proof_assert! {
        forall<in_new: bool, line: Int> times_shown(parts.snoc(part), open, in_new, line)
            == times_shown(parts, open, in_new, line)
                + once_if(shows(part, open, in_new, line))
    }
}

/// Adding the parts that a gap is folded into adds the gap.
#[logic]
#[requires(is_even(gap) && is_cut_twice(gap, folded.before, folded.hidden, folded.after))]
#[requires(adds_gap(start, above, open, folded.before))]
#[requires(adds_gap(above, below, open, folded.hidden))]
#[requires(adds_gap(below, end, open, folded.after))]
#[ensures(adds_gap(start, end, open, gap))]
pub fn a_folded_gap_adds_up(
    (start, above, below, end): (Seq<Part>, Seq<Part>, Seq<Part>, Seq<Part>),
    open: &BTreeSet<usize>,
    gap: Gap,
    folded: Folded,
) {
    pearlite! {
        let rest = Gap {
            old: LineRange { start: folded.hidden.old.start, end: folded.after.old.end },
            new: LineRange { start: folded.hidden.new.start, end: folded.after.new.end },
        };
        proof_assert! {
            is_cut(gap, folded.before, rest) && is_cut(rest, folded.hidden, folded.after)
        };
        two_gaps_add_up(above, below, end, open, rest, folded.hidden, folded.after);
        two_gaps_add_up(start, above, end, open, gap, folded.before, rest)
    }
}

/// An open fold shows the first line of its gap, and adds the gap along with the lines below.
#[logic]
#[requires(is_even(gap) && size(gap.old) > 0 && is_member(*open, &block))]
#[requires(is_cut(gap, first, shown) && size(first.old) == 1)]
#[requires(adds_gap(start.snoc(Part::Fold { block, gap }), end, open, shown))]
#[ensures(adds_gap(start, end, open, gap))]
pub fn an_open_fold_adds_its_gap(
    start: Seq<Part>,
    end: Seq<Part>,
    open: &BTreeSet<usize>,
    (block, gap): (usize, Gap),
    (first, shown): (Gap, Gap),
) {
    pearlite! {
        let fold = Part::Fold { block, gap };
        a_part_adds_its_gap(start, fold, open, first);
        two_gaps_add_up(start, start.snoc(fold), end, open, gap, first, shown)
    }
}

/// The lines that a part shows of a block are in order below what is above the block.
#[logic]
#[requires(is_in_order(parts, open, (block.old.start.0@, block.new.start.0@, index@)))]
#[requires(block.old.start.0@ <= block.old.end.0@ && block.new.start.0@ <= block.new.end.0@)]
#[requires(lines.old == block.old || size(lines.old) == 0)]
#[requires(lines.new == block.new || size(lines.new) == 0)]
#[ensures(is_in_order(pushed(parts, Part::Changed { index, block: lines }), open,
    (block.old.end.0@, block.new.end.0@, index@ + 1)))]
pub fn a_block_is_in_order(
    parts: Seq<Part>,
    open: &BTreeSet<usize>,
    index: usize,
    block: Block,
    lines: Block,
) {
}

/// The added lines of a block are in order below its removed ones.
#[logic]
#[requires(is_in_order(parts, open, (block.old.start.0@, block.new.start.0@, index@)))]
#[requires(block.old.start.0@ <= block.old.end.0@ && block.new.start.0@ <= block.new.end.0@)]
#[requires(removed.old == block.old && size(removed.new) == 0)]
#[requires(added.new == block.new && size(added.old) == 0)]
#[ensures(is_in_order(
    pushed(pushed(parts, Part::Changed { index, block: removed }),
        Part::Changed { index, block: added }),
    open, (block.old.end.0@, block.new.end.0@, index@ + 1)))]
pub fn a_block_in_two_is_in_order(
    parts: Seq<Part>,
    open: &BTreeSet<usize>,
    index: usize,
    block: Block,
    (removed, added): (Block, Block),
) {
    pearlite! {
        a_block_is_in_order(parts, open, index, block, removed);
        a_block_is_in_order(parts, open, index, block, added);
        proof_assert! {
            precedes(Part::Changed { index, block: removed },
                Part::Changed { index, block: added }, open)
        }
    }
}

/// What is hidden between two blocks leaves the context of both, and so that of every block.
#[logic]
#[requires(frames(hunk, blocks))]
#[requires(hunk.blocks.start@ <= index && index <= hunk.blocks.end@)]
#[requires(index > hunk.blocks.start@ ==> kept.0 == u32::MAX)]
#[requires(index < hunk.blocks.end@ ==> kept.1 == u32::MAX)]
#[ensures(forall<hidden: Gap>
    is_hidden_from(hidden, gap_before(hunk, blocks, index), kept, folding)
        ==> leaves_context(hidden, hunk, blocks, folding))]
pub fn a_hidden_gap_leaves_the_context(
    hunk: Hunk,
    blocks: Seq<Block>,
    index: Int,
    kept: (u32, u32),
    folding: Option<Folding>,
) {
    pearlite! {
        let gap = gap_before(hunk, blocks, index);
        proof_assert! {
            forall<above: Int> hunk.blocks.start@ <= above && above < index
                ==> blocks[above].old.end.0@ <= gap.old.start.0@
                    && blocks[above].new.end.0@ <= gap.new.start.0@
        };
        proof_assert! {
            forall<below: Int> index <= below && below < hunk.blocks.end@
                ==> gap.old.end.0@ <= blocks[below].old.start.0@
                    && gap.new.end.0@ <= blocks[below].new.start.0@
        };
        proof_assert! {
            hunk.old.start.0@ <= gap.old.start.0@ && hunk.new.start.0@ <= gap.new.start.0@
        };
        proof_assert! {
            gap.old.end.0@ <= hunk.old.end.0@ && gap.new.end.0@ <= hunk.new.end.0@
        }
    }
}
