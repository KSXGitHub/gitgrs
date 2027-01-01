//! What the contracts are stated in.

use creusot_std::{
    logic::{Int, Seq},
    macros::{ensures, logic, requires},
};
use std::ops::Range;

/// Whether the first `count` bytes are the same.
#[logic(open(crate))]
pub fn begin_alike(old: Seq<u8>, new: Seq<u8>, count: Int) -> bool {
    pearlite! {
        0 <= count && count <= old.len() && count <= new.len()
            && forall<at: Int> 0 <= at && at < count ==> old[at] == new[at]
    }
}

/// Whether the last `count` bytes are the same.
#[logic(open(crate))]
pub fn end_alike(old: Seq<u8>, new: Seq<u8>, count: Int) -> bool {
    pearlite! {
        0 <= count && count <= old.len() && count <= new.len()
            && forall<at: Int> 0 < at && at <= count
                ==> old[old.len() - at] == new[new.len() - at]
    }
}

/// Texts whose last `count` bytes are the same have `more` such bytes if those above are the
/// same too.
#[logic]
#[requires(end_alike(old, new, count) && 0 <= more)]
#[requires(count + more <= old.len() && count + more <= new.len())]
#[requires(forall<at: Int> 0 <= at && at < more
    ==> old[old.len() - count - more + at] == new[new.len() - count - more + at])]
#[ensures(end_alike(old, new, count + more))]
pub fn more_end_alike(old: Seq<u8>, new: Seq<u8>, count: Int, more: Int) {
    proof_assert! {
        forall<at: Int> count < at && at <= count + more ==> {
            let from_start = count + more - at;
            old[old.len() - count - more + from_start] == new[new.len() - count - more + from_start]
        }
    }
}

/// Whether no character of a UTF-8 text goes on across this position.
#[logic(open(crate))]
pub fn is_between_characters(text: Seq<u8>, at: Int) -> bool {
    pearlite! { at == 0 || at == text.len() || text[at]@ < 128 || text[at]@ >= 192 }
}

/// Whether `part` is a part of `text` that starts and ends between characters.
#[logic(open(crate))]
pub fn is_part(part: Range<usize>, text: Seq<u8>) -> bool {
    pearlite! {
        part.start@ <= part.end@ && part.end@ <= text.len()
            && is_between_characters(text, part.start@) && is_between_characters(text, part.end@)
    }
}

/// Whether two texts are the same before these parts of them, and after them too.
#[logic(open(crate))]
pub fn differ_only_in(texts: (Seq<u8>, Seq<u8>), parts: (Range<usize>, Range<usize>)) -> bool {
    pearlite! {
        let ((old, new), (old_part, new_part)) = (texts, parts);
        is_part(old_part, old) && is_part(new_part, new)
            && old_part.start == new_part.start && begin_alike(old, new, old_part.start@)
            && old.len() - old_part.end@ == new.len() - new_part.end@
            && end_alike(old, new, old.len() - old_part.end@)
    }
}

/// Whether an old line of `length` bytes has more bytes outside its part than either part has.
#[logic(open(crate))]
pub fn shares_more_than_it_changes(length: Int, parts: (Range<usize>, Range<usize>)) -> bool {
    pearlite! {
        let old = parts.0.end@ - parts.0.start@;
        let new = parts.1.end@ - parts.1.start@;
        length - old > old && length - old > new
    }
}

#[logic(open(crate))]
pub fn least(left: Int, right: Int) -> Int {
    if left < right { left } else { right }
}
