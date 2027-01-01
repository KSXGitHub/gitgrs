//! What a whole layout amounts to.

use super::{
    Arrangement, Layout, Row,
    logic::{
        all_frame, are_placed, frames, hunk_side, is_balanced, is_row, line_in, once_if, row_count,
        rows_of, shows, times_in_hunks, times_shown,
    },
    order::{all_follow, ascend, precedes},
    part::Part,
};
use crate::{
    Block, Hunk, group,
    logic::{are_apart, has_line, is_around, is_difference, is_upright},
};
use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, logic, proof_assert, requires, variant},
    snapshot::Snapshot,
};
use gitgrs_viewport::{block_at, logic::start};
use std::collections::BTreeSet;

/// The rows of a difference show a line of either text once if a hunk has it, and otherwise
/// not at all. They ascend in both texts, and a block has its removed lines above the added
/// ones.
#[requires(is_difference(blocks@, line_count@))]
#[ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
    times_shown(result.1.parts@, open, in_new, line) <= 1)]
#[ensures(forall<open: &BTreeSet<usize>, in_new: bool, line: Int>
    (times_shown(result.1.parts@, open, in_new, line) == 1)
        == exists<hunk: Int> 0 <= hunk && hunk < result.0@.len()
            && has_line(hunk_side(result.0@[hunk], in_new), line))]
#[ensures(forall<open: &BTreeSet<usize>> ascend(result.1.parts@, open))]
#[ensures(are_placed(result.1.parts@, result.0@, blocks@, (arrangement, None)))]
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
    proof_assert! { all_follow(hunks@) };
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

/// A row shows a later line of either text than the rows above it.
#[requires(ascend(layout.parts@, *open))]
#[requires(forall<part: Int> 0 <= part && part < layout.parts@.len()
    ==> is_balanced(layout.parts@[part]))]
#[requires(above@ < below@ && row_count(*layout) < usize::MAX@)]
#[ensures(match result {
    Some((first, second)) => forall<in_new: bool> lines_ascend(first, second, in_new),
    None => below@ >= row_count(*layout),
})]
pub fn lines_ascend_from_row_to_row(
    layout: &Layout,
    open: Snapshot<&BTreeSet<usize>>,
    above: usize,
    below: usize,
) -> Option<(Row, Row)> {
    let (first, second) = (layout.row(above)?, layout.row(below)?);
    let part = block_at(&layout.ends, above as u64);
    let other = block_at(&layout.ends, below as u64);
    proof_assert! {
        start(layout.ends@, part@) <= above@ && above@ < layout.ends@[part@]@
            && start(layout.ends@, other@) <= below@ && below@ < layout.ends@[other@]@
            && part@ <= other@ && other@ < layout.parts@.len()
    };
    proof_assert! {
        forall<found: Int> 0 <= found && found < layout.parts@.len() ==>
            (start(layout.ends@, found) <= above@ && above@ < layout.ends@[found]@
                ==> found == part@)
            && (start(layout.ends@, found) <= below@ && below@ < layout.ends@[found]@
                ==> found == other@)
    };
    proof_assert! {
        is_row(first, layout.parts@[part@], above@ - start(layout.ends@, part@))
            && is_row(second, layout.parts@[other@], below@ - start(layout.ends@, other@))
    };
    proof_assert! {
        forall<in_new: bool> {
            a_row_shows_a_line_of_its_part(first, layout.parts@[part@],
                above@ - start(layout.ends@, part@), *open, in_new);
            shows_line_of(layout.parts@[part@], *open, in_new, first)
        }
    };
    proof_assert! {
        forall<in_new: bool> {
            a_row_shows_a_line_of_its_part(second, layout.parts@[other@],
                below@ - start(layout.ends@, other@), *open, in_new);
            shows_line_of(layout.parts@[other@], *open, in_new, second)
        }
    };
    proof_assert! {
        part@ < other@ ==> precedes(layout.parts@[part@], layout.parts@[other@], *open)
    };
    proof_assert! {
        part@ < other@ ==> forall<in_new: bool> {
            lines_of_parts_ascend(
                (layout.parts@[part@], layout.parts@[other@]), (first, second), *open, in_new);
            lines_ascend(first, second, in_new)
        }
    };
    proof_assert! {
        part@ == other@ ==> forall<in_new: bool> {
            let top = start(layout.ends@, part@);
            lines_in_a_part_ascend(
                layout.parts@[part@], (first, second), (above@ - top, below@ - top), in_new);
            lines_ascend(first, second, in_new)
        }
    };
    Some((first, second))
}

/// Whether the line of one text in `first` is above that in `second`, if both show one.
#[logic]
fn lines_ascend(first: Row, second: Row, in_new: bool) -> bool {
    pearlite! {
        match (line_in(first, in_new), line_in(second, in_new)) {
            (Some(first), Some(second)) => first.0@ < second.0@,
            _ => true,
        }
    }
}

/// Whether the line that `row` shows is one that `part` shows.
#[logic]
fn shows_line_of(part: Part, open: &BTreeSet<usize>, in_new: bool, row: Row) -> bool {
    pearlite! {
        match line_in(row, in_new) {
            Some(line) => shows(part, open, in_new, line.0@),
            None => true,
        }
    }
}

/// The line that a row shows is one of its part.
#[logic]
#[requires(is_row(row, part, offset) && is_balanced(part))]
#[requires(0 <= offset && offset < rows_of(part))]
#[ensures(shows_line_of(part, open, in_new, row))]
fn a_row_shows_a_line_of_its_part(
    row: Row,
    part: Part,
    offset: Int,
    open: &BTreeSet<usize>,
    in_new: bool,
) {
}

#[logic]
#[requires(precedes(parts.0, parts.1, open))]
#[requires(shows_line_of(parts.0, open, in_new, rows.0))]
#[requires(shows_line_of(parts.1, open, in_new, rows.1))]
#[ensures(lines_ascend(rows.0, rows.1, in_new))]
fn lines_of_parts_ascend(
    parts: (Part, Part),
    rows: (Row, Row),
    open: &BTreeSet<usize>,
    in_new: bool,
) {
}

#[logic]
#[requires(is_balanced(part) && 0 <= offsets.0 && offsets.0 < offsets.1)]
#[requires(offsets.1 < rows_of(part))]
#[requires(is_row(rows.0, part, offsets.0) && is_row(rows.1, part, offsets.1))]
#[ensures(lines_ascend(rows.0, rows.1, in_new))]
fn lines_in_a_part_ascend(part: Part, rows: (Row, Row), offsets: (Int, Int), in_new: bool) {}
