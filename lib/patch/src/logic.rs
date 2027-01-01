//! What the contracts are stated in.

use crate::{Change, Direction, Side};
use creusot_std::{
    logic::{Int, Seq},
    macros::{logic, requires, variant},
};

/// Whether the last line has no terminator.
#[logic(open(crate))]
pub fn is_open(file: Seq<u8>) -> bool {
    pearlite! { file.len() > 0 && file[file.len() - 1] != 10u8 }
}

/// `file` after its last line got `ending`, if it was open.
#[logic(open(crate))]
pub fn terminated(file: Seq<u8>, ending: Seq<u8>) -> Seq<u8> {
    if is_open(file) {
        file.concat(ending)
    } else {
        file
    }
}

#[logic(open(crate))]
pub fn keeps(side: Side, direction: Direction, is_selected: bool) -> bool {
    match (side, direction) {
        (Side::Both, _) => true,
        (Side::Old, Direction::Apply) | (Side::New, Direction::Undo) => !is_selected,
        (Side::New, Direction::Apply) | (Side::Old, Direction::Undo) => is_selected,
    }
}

#[logic(open(crate))]
pub fn selects(selected: Seq<bool>, index: Int) -> bool {
    pearlite! { index < selected.len() && selected[index] }
}

/// The file that the first `count` lines of `script` give.
#[logic(open(crate))]
#[variant(count)]
#[requires(0 <= count && count <= script.len())]
pub fn patched(
    script: Seq<Change>,
    direction: Direction,
    selected: Seq<bool>,
    ending: Seq<u8>,
    count: Int,
) -> Seq<u8> {
    pearlite! {
        if count <= 0 {
            Seq::empty()
        } else {
            let before = patched(script, direction, selected, ending, count - 1);
            let change = script[count - 1];
            if keeps(change.side, direction, selects(selected, count - 1)) {
                terminated(before, ending).concat(change.line@)
            } else {
                before
            }
        }
    }
}

/// Whether the file `side` has the line.
#[logic(open(crate))]
pub fn is_in(change: Change, side: Side) -> bool {
    change.side == Side::Both || change.side == side
}

/// The first `count` lines of `script` that are in the file `side`, as they are.
#[logic(open(crate))]
#[variant(count)]
#[requires(0 <= count && count <= script.len())]
pub fn file(script: Seq<Change>, side: Side, count: Int) -> Seq<u8> {
    pearlite! {
        if count <= 0 {
            Seq::empty()
        } else if is_in(script[count - 1], side) {
            file(script, side, count - 1).concat(script[count - 1].line@)
        } else {
            file(script, side, count - 1)
        }
    }
}

/// Whether only the last line of the file `side` may lack its terminator.
#[logic(open(crate))]
pub fn is_well_formed(script: Seq<Change>, side: Side) -> bool {
    pearlite! {
        forall<earlier: Int, later: Int> 0 <= earlier && earlier < later && later < script.len()
            && is_in(script[earlier], side) && is_in(script[later], side)
            ==> script[earlier].line@.len() > 0 && !is_open(script[earlier].line@)
    }
}
