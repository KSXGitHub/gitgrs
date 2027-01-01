//! The part in which two lines differ.
//!
//! Creusot proves that nothing here panics, and that:
//!
//! - two lines are the same before and after the parts that [`changed_part`] returns, and the
//!   parts have nothing at their start or their end that could be left out as well;
//! - there are no such parts only where a line changes as much as it shares, or more;
//! - what the lines begin with in common does not overlap what they end with in common, even
//!   where one line repeats itself;
//! - a part starts and ends between two characters.

#![expect(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    reason = "Creusot proves that none of them can panic"
)]

#[cfg(creusot)]
pub mod logic;

use std::ops::Range;

#[cfg(creusot)]
use creusot_std::macros::{ensures, invariant, proof_assert, requires};
#[cfg(creusot)]
use logic::{
    are_smallest, begin_alike, differ_only_in, end_alike, is_between_characters, is_longest_end,
    is_longest_start, least, more_end_alike, shares_more_than_it_changes,
};

/// The part of each line that the other does not share, leaving out what they begin and
/// end with. `None` if the lines have too little in common for that to tell anything.
#[cfg_attr(creusot, ensures({
    let texts = (old@.to_bytes(), new@.to_bytes());
    match result {
        Some(parts) => differ_only_in(texts, parts) && are_smallest(texts, parts)
            && shares_more_than_it_changes(texts.0.len(), parts),
        None => exists<parts: (Range<usize>, Range<usize>)>
            differ_only_in(texts, parts) && are_smallest(texts, parts)
                && !shares_more_than_it_changes(texts.0.len(), parts),
    }
}))]
#[must_use]
pub fn changed_part(old: &str, new: &str) -> Option<(Range<usize>, Range<usize>)> {
    let (old, new) = (old.as_bytes(), new.as_bytes());
    let start = shared_start(old, new);
    let end = shared_end(old, new, old.len().min(new.len()) - start);
    let (old_end, new_end) = (old.len() - end, new.len() - end);
    let longest = (old_end - start).max(new_end - start);
    let parts = (start..old_end, start..new_end);
    #[cfg(creusot)]
    proof_assert! {
        differ_only_in((old@, new@), parts) && are_smallest((old@, new@), parts)
    };
    if start + end > longest {
        Some(parts)
    } else {
        None
    }
}

/// How many bytes are compared at once. One after another takes too long for a line of a
/// megabyte.
const BLOCK: usize = 64;

/// How many bytes both begin with, up to the end of a character.
#[cfg_attr(creusot, ensures(begin_alike(old@, new@, result@)))]
#[cfg_attr(creusot, ensures(
    is_between_characters(old@, result@) && is_between_characters(new@, result@)))]
#[cfg_attr(creusot, ensures(is_longest_start(old@, new@, result@)))]
fn shared_start(old: &[u8], new: &[u8]) -> usize {
    let mut shared = same_at_start(old, new);
    #[cfg_attr(creusot, invariant(begin_alike(old@, new@, shared@)))]
    #[cfg_attr(creusot, invariant(is_longest_start(old@, new@, shared@)))]
    while !(is_boundary(old, shared) && is_boundary(new, shared)) {
        shared -= 1;
    }
    shared
}

/// How many bytes both end with, from the start of a character on and no more than `most`.
#[cfg_attr(creusot, requires(most@ <= old@.len() && most@ <= new@.len()))]
#[cfg_attr(creusot, ensures(end_alike(old@, new@, result@) && result@ <= most@))]
#[cfg_attr(creusot, ensures(is_between_characters(old@, old@.len() - result@)
    && is_between_characters(new@, new@.len() - result@)))]
#[cfg_attr(creusot, ensures(is_longest_end(old@, new@, most@, result@)))]
fn shared_end(old: &[u8], new: &[u8], most: usize) -> usize {
    let mut shared = same_at_end(old, new, most);
    #[cfg_attr(creusot, invariant(end_alike(old@, new@, shared@) && shared@ <= most@))]
    #[cfg_attr(creusot, invariant(is_longest_end(old@, new@, most@, shared@)))]
    while !(is_boundary(old, old.len() - shared) && is_boundary(new, new.len() - shared)) {
        shared -= 1;
    }
    shared
}

/// Whether `at` is between two characters, or at an end of the text.
#[cfg_attr(creusot, requires(at@ <= text@.len()))]
#[cfg_attr(creusot, ensures(result == is_between_characters(text@, at@)))]
fn is_boundary(text: &[u8], at: usize) -> bool {
    at == 0 || at == text.len() || text[at] < 128 || text[at] >= 192
}

/// How many bytes both begin with.
#[cfg_attr(creusot, ensures(begin_alike(old@, new@, result@)))]
#[cfg_attr(creusot, ensures(result@ == least(old@.len(), new@.len())
    || old@[result@] != new@[result@]))]
fn same_at_start(old: &[u8], new: &[u8]) -> usize {
    let most = old.len().min(new.len());
    let mut same = 0;
    #[cfg_attr(creusot, invariant(begin_alike(old@, new@, same@)))]
    while most - same >= BLOCK && are_same(&old[same..same + BLOCK], &new[same..same + BLOCK]) {
        same += BLOCK;
    }
    #[cfg_attr(creusot, invariant(begin_alike(old@, new@, same@)))]
    while same < most && old[same] == new[same] {
        same += 1;
    }
    same
}

/// How many bytes both end with, but no more than `most`.
#[cfg_attr(creusot, requires(most@ <= old@.len() && most@ <= new@.len()))]
#[cfg_attr(creusot, ensures(end_alike(old@, new@, result@) && result@ <= most@))]
#[cfg_attr(creusot, ensures(result@ == most@
    || old@[old@.len() - 1 - result@] != new@[new@.len() - 1 - result@]))]
fn same_at_end(old: &[u8], new: &[u8], most: usize) -> usize {
    let mut same = 0;
    #[cfg_attr(creusot, invariant(end_alike(old@, new@, same@) && same@ <= most@))]
    while most - same >= BLOCK {
        let (old_end, new_end) = (old.len() - same, new.len() - same);
        if !are_same(
            &old[old_end - BLOCK..old_end],
            &new[new_end - BLOCK..new_end],
        ) {
            break;
        }
        #[cfg(creusot)]
        proof_assert! { more_end_alike(old@, new@, same@, BLOCK@); true };
        same += BLOCK;
    }
    #[cfg_attr(creusot, invariant(end_alike(old@, new@, same@) && same@ <= most@))]
    while same < most && old[old.len() - 1 - same] == new[new.len() - 1 - same] {
        same += 1;
    }
    same
}

#[cfg_attr(creusot, ensures(result ==> begin_alike(old@, new@, old@.len())))]
fn are_same(old: &[u8], new: &[u8]) -> bool {
    old == new
}

#[cfg(test)]
mod tests;
