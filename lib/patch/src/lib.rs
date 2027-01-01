//! Applying some lines of a diff and leaving the others.
//!
//! Staging, unstaging and discarding a selection of lines all come down to
//! [`patch`], given the whole file as a list of [`Change`]s.
//!
//! Creusot proves that nothing here panics, and that:
//!
//! - selecting every line gives the one file exactly, and selecting none the other, down
//!   to a missing newline at the end;
//! - undoing a selection is applying the lines that were not selected;
//! - a line that the selection leaves alone keeps its bytes and its place, and a line
//!   that is put after an unterminated one does not run into it.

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

#[cfg(creusot)]
use creusot_std::macros::{ensures, invariant, snapshot};
#[cfg(creusot)]
use logic::{keeps, patched, terminated};

/// Which files a line of a diff is in.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub enum Side {
    Both,
    Old,
    New,
}

/// A line of a diff, with its terminator if it has one.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub struct Change<'text> {
    pub side: Side,
    pub line: &'text [u8],
}

/// Which file a selection starts from.
#[cfg_attr(not(creusot), derive(Debug, Eq, PartialEq))]
#[derive(Clone, Copy)]
pub enum Direction {
    /// Start from the old file, and make the selected changes.
    Apply,
    /// Start from the new file, and take the selected changes back.
    Undo,
}

/// The file with the selected lines of `script` changed. A line past the end of
/// `selected` is not selected. A line without a terminator gets `ending` if another
/// follows it.
#[cfg_attr(creusot, ensures(
    result@ == patched(script@, direction, selected@, ending@, script@.len())))]
#[must_use]
pub fn patch(
    script: &[Change<'_>],
    direction: Direction,
    selected: &[bool],
    ending: &[u8],
) -> Vec<u8> {
    let mut file = Vec::new();
    let mut index = 0;
    #[cfg_attr(creusot, invariant(index@ <= script@.len()))]
    #[cfg_attr(creusot, invariant(
        file@ == patched(script@, direction, selected@, ending@, index@)))]
    while index < script.len() {
        let change = script[index];
        let is_selected = index < selected.len() && selected[index];
        if is_kept(change.side, direction, is_selected) {
            terminate(&mut file, ending);
            append(&mut file, change.line);
        }
        index += 1;
    }
    file
}

/// Whether a line ends up in the file.
#[cfg_attr(creusot, ensures(result == keeps(side, direction, is_selected)))]
fn is_kept(side: Side, direction: Direction, is_selected: bool) -> bool {
    match (side, direction) {
        (Side::Both, _) => true,
        (Side::Old, Direction::Apply) | (Side::New, Direction::Undo) => !is_selected,
        (Side::New, Direction::Apply) | (Side::Old, Direction::Undo) => is_selected,
    }
}

/// End the last line of `file` if it is open.
#[cfg_attr(creusot, ensures((^file)@ == terminated(file@, ending@)))]
fn terminate(file: &mut Vec<u8>, ending: &[u8]) {
    let length = file.len();
    if length > 0 && file[length - 1] != b'\n' {
        append(file, ending);
    }
}

#[cfg_attr(creusot, ensures((^file)@ == file@.concat(bytes@)))]
fn append(file: &mut Vec<u8>, bytes: &[u8]) {
    #[cfg(creusot)]
    let before = snapshot! { *file };
    let mut index = 0;
    #[cfg_attr(creusot, invariant(index@ <= bytes@.len()))]
    #[cfg_attr(creusot, invariant(file@ == before@.concat(bytes@.subsequence(0, index@))))]
    while index < bytes.len() {
        file.push(bytes[index]);
        index += 1;
    }
}

#[cfg(test)]
mod tests;
