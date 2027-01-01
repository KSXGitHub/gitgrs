//! Properties of whole histories.

use crate::{Commit, Lanes, logic::awaited, position};
use creusot_std::{
    logic::Int,
    macros::{ensures, invariant, requires},
};

/// The line from a commit to a parent is there when the parent's row comes, however
/// many other commits are listed between the two.
#[requires(child.parents@.contains(parent.node))]
#[requires(forall<row: Int> 0 <= row && row < between@.len()
    ==> between@[row].node != parent.node && between@[row].patience == None)]
#[ensures(result)]
pub fn a_line_reaches_every_parent(
    lanes: &mut Lanes,
    child: Commit<'_>,
    between: &[Commit<'_>],
    parent: Commit<'_>,
) -> bool {
    lanes.place(child);
    let mut row = 0;
    #[invariant(awaited(lanes.lanes@, parent.node))]
    while row < between.len() {
        lanes.place(between[row]);
        row += 1;
    }
    position(&lanes.lanes, parent.node).is_some()
}
