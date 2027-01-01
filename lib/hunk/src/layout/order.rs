//! What it is for the parts of a [`Layout`](super::Layout) to be in order.

use super::{logic::shows, part::Part};
use crate::{Block, Hunk, logic::size};
use creusot_std::{
    logic::{Int, Seq},
    macros::logic,
};
use std::collections::BTreeSet;

/// Whether `above` can be anywhere above `below`: its lines come first in both texts, and so
/// does its block, whose removed lines are above the added ones.
#[logic(open(super))]
pub fn precedes(above: Part, below: Part, open: &BTreeSet<usize>) -> bool {
    pearlite! {
        (forall<in_new: bool, first: Int, second: Int>
            shows(above, open, in_new, first) && shows(below, open, in_new, second)
                ==> first < second)
            && match (above, below) {
                (
                    Part::Changed { index: first, block: removed },
                    Part::Changed { index: second, block: added },
                ) => first@ < second@
                    || first == second && size(removed.new) == 0 && size(added.old) == 0,
                _ => true,
            }
    }
}

/// Whether the lines of both texts ascend from part to part, the removed lines of a block above
/// its added ones.
#[logic(open(super))]
pub fn ascend(parts: Seq<Part>, open: &BTreeSet<usize>) -> bool {
    pearlite! {
        forall<above: Int, below: Int> 0 <= above && above < below && below < parts.len()
            ==> precedes(parts[above], parts[below], open)
    }
}

/// Whether the parts ascend and are all above a place, which is a line of the old text, one of
/// the new text and a block.
#[logic(open(super))]
pub fn is_in_order(parts: Seq<Part>, open: &BTreeSet<usize>, place: (Int, Int, Int)) -> bool {
    pearlite! {
        ascend(parts, open) && forall<part: Int> 0 <= part && part < parts.len()
            ==> is_above(parts[part], open, place)
    }
}

#[logic(open(super))]
pub fn is_above(part: Part, open: &BTreeSet<usize>, place: (Int, Int, Int)) -> bool {
    pearlite! {
        (forall<line: Int> shows(part, open, false, line) ==> line < place.0)
            && (forall<line: Int> shows(part, open, true, line) ==> line < place.1)
            && match part {
                Part::Changed { index, .. } => index@ < place.2,
                _ => true,
            }
    }
}

/// Whether the parts are in order above a block that does not end before it starts.
#[logic(open(super))]
pub fn is_ordered_above(
    parts: Seq<Part>,
    open: &BTreeSet<usize>,
    block: Block,
    index: usize,
) -> bool {
    pearlite! {
        block.old.start.0@ <= block.old.end.0@ && block.new.start.0@ <= block.new.end.0@
            && is_in_order(parts, open, (block.old.start.0@, block.new.start.0@, index@))
    }
}

/// Whether the parts are in order above what is below a block.
#[logic(open(super))]
pub fn is_ordered_below(
    parts: Seq<Part>,
    open: &BTreeSet<usize>,
    block: Block,
    index: usize,
) -> bool {
    pearlite! { is_in_order(parts, open, (block.old.end.0@, block.new.end.0@, index@ + 1)) }
}

#[logic(open(super))]
pub fn place_above(hunk: Hunk) -> (Int, Int, Int) {
    pearlite! { (hunk.old.start.0@, hunk.new.start.0@, hunk.blocks.start@) }
}

#[logic(open(super))]
pub fn place_below(hunk: Hunk) -> (Int, Int, Int) {
    pearlite! { (hunk.old.end.0@, hunk.new.end.0@, hunk.blocks.end@) }
}

/// The place below the first `count` hunks.
#[logic(open(super))]
pub fn place_after(hunks: Seq<Hunk>, count: Int) -> (Int, Int, Int) {
    if count > 0 {
        place_below(hunks[count - 1])
    } else {
        (0, 0, 0)
    }
}

/// Whether each hunk starts where the one before it ends, or further on.
#[logic(open(super))]
pub fn all_follow(hunks: Seq<Hunk>) -> bool {
    pearlite! {
        forall<hunk: Int> 0 < hunk && hunk < hunks.len() ==> {
            let above = place_below(hunks[hunk - 1]);
            let below = place_above(hunks[hunk]);
            above.0 <= below.0 && above.1 <= below.1 && above.2 <= below.2
        }
    }
}
