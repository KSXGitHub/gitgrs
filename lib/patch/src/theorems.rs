//! What the whole of a patch amounts to.

use crate::{
    Change, Direction, Side,
    logic::{file, is_in, is_open, is_well_formed, keeps, patched, selects},
    patch,
};
use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, logic, proof_assert, requires, variant},
};

/// Applying every line gives the new file.
#[requires(is_well_formed(script@, Side::New))]
#[requires(selected@.len() >= script@.len())]
#[requires(forall<index: Int> 0 <= index && index < script@.len() ==> selected@[index])]
#[ensures(result@ == file(script@, Side::New, script@.len()))]
pub fn applying_all_gives_the_new_file(
    script: &[Change<'_>],
    selected: &[bool],
    ending: &[u8],
) -> Vec<u8> {
    proof_assert! {
        keeping_a_file_gives_it(
            script@, Side::New, Direction::Apply, selected@, ending@, script@.len());
        true
    };
    patch(script, Direction::Apply, selected, ending)
}

/// Applying no line gives the old file.
#[requires(is_well_formed(script@, Side::Old))]
#[ensures(result@ == file(script@, Side::Old, script@.len()))]
pub fn applying_none_gives_the_old_file(script: &[Change<'_>], ending: &[u8]) -> Vec<u8> {
    proof_assert! {
        keeping_a_file_gives_it(
            script@, Side::Old, Direction::Apply, Seq::empty(), ending@, script@.len());
        true
    };
    patch(script, Direction::Apply, &[], ending)
}

/// Undoing every line gives the old file, so staging a file and then unstaging all of it
/// changes nothing.
#[requires(is_well_formed(script@, Side::Old))]
#[requires(selected@.len() >= script@.len())]
#[requires(forall<index: Int> 0 <= index && index < script@.len() ==> selected@[index])]
#[ensures(result@ == file(script@, Side::Old, script@.len()))]
pub fn undoing_all_gives_the_old_file(
    script: &[Change<'_>],
    selected: &[bool],
    ending: &[u8],
) -> Vec<u8> {
    proof_assert! {
        keeping_a_file_gives_it(
            script@, Side::Old, Direction::Undo, selected@, ending@, script@.len());
        true
    };
    patch(script, Direction::Undo, selected, ending)
}

/// Undoing some lines is the same as applying the others.
#[requires(selected@.len() == script@.len() && others@.len() == script@.len())]
#[requires(forall<index: Int> 0 <= index && index < script@.len()
    ==> others@[index] == !selected@[index])]
#[ensures(result.0@ == result.1@)]
pub fn undoing_a_selection_is_applying_the_rest(
    script: &[Change<'_>],
    selected: &[bool],
    others: &[bool],
    ending: &[u8],
) -> (Vec<u8>, Vec<u8>) {
    proof_assert! {
        opposites_agree(script@, selected@, others@, ending@, script@.len());
        true
    };
    (
        patch(script, Direction::Undo, selected, ending),
        patch(script, Direction::Apply, others, ending),
    )
}

/// A patch that keeps the lines of one file, and no others, is that file.
#[logic]
#[variant(count)]
#[requires(0 <= count && count <= script.len())]
#[requires(is_well_formed(script, side))]
#[requires(forall<index: Int> 0 <= index && index < script.len()
    ==> keeps(script[index].side, direction, selects(selected, index))
        == is_in(script[index], side))]
#[ensures(patched(script, direction, selected, ending, count) == file(script, side, count))]
fn keeping_a_file_gives_it(
    script: Seq<Change>,
    side: Side,
    direction: Direction,
    selected: Seq<bool>,
    ending: Seq<u8>,
    count: Int,
) {
    pearlite! {
        if count > 0 {
            keeping_a_file_gives_it(script, side, direction, selected, ending, count - 1);
            if is_in(script[count - 1], side) {
                terminated_lines_leave_nothing_open(script, side, count - 1)
            }
        }
    }
}

/// A file of terminated lines is not open.
#[logic]
#[variant(count)]
#[requires(0 <= count && count <= script.len())]
#[requires(forall<index: Int> 0 <= index && index < count && is_in(script[index], side)
    ==> script[index].line@.len() > 0 && !is_open(script[index].line@))]
#[ensures(!is_open(file(script, side, count)))]
fn terminated_lines_leave_nothing_open(script: Seq<Change>, side: Side, count: Int) {
    if count > 0 {
        terminated_lines_leave_nothing_open(script, side, count - 1)
    }
}

#[logic]
#[variant(count)]
#[requires(0 <= count && count <= script.len())]
#[requires(selected.len() == script.len() && others.len() == script.len())]
#[requires(forall<index: Int> 0 <= index && index < script.len()
    ==> others[index] == !selected[index])]
#[ensures(patched(script, Direction::Undo, selected, ending, count)
    == patched(script, Direction::Apply, others, ending, count))]
fn opposites_agree(
    script: Seq<Change>,
    selected: Seq<bool>,
    others: Seq<bool>,
    ending: Seq<u8>,
    count: Int,
) {
    if count > 0 {
        opposites_agree(script, selected, others, ending, count - 1)
    }
}
