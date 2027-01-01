use crate::changed_part;
use pretty_assertions::assert_eq;
use proptest::prelude::*;
use std::ops::Range;

fn cut(line: &str, part: Range<usize>) -> &str {
    line.get(part).expect("it ends between characters")
}

fn parts<'line>(old: &'line str, new: &'line str) -> Option<(&'line str, &'line str)> {
    changed_part(old, new).map(|(old_part, new_part)| (cut(old, old_part), cut(new, new_part)))
}

#[test]
fn what_both_begin_and_end_with_is_left_out() {
    assert_eq!(parts("let a = 1;", "let a = 23;"), Some(("1", "23")));
    assert_eq!(
        parts("call(first)", "call(first, more)"),
        Some(("", ", more")),
    );
}

#[test]
fn the_shared_ends_do_not_overlap() {
    assert_eq!(parts("aaaaaa", "aaaaaaa"), Some(("", "a")));
}

/// The first byte of the two letters is the same.
#[test]
fn a_part_starts_and_ends_between_characters() {
    assert_eq!(parts("một hai ba", "một hại ba"), Some(("a", "ạ")));
    assert_eq!(parts("xyz é xyz", "xyz è xyz"), Some(("é", "è")));
}

#[test]
fn lines_with_little_in_common_have_no_part() {
    assert_eq!(parts("let first = 1;", "return second;"), None);
    assert_eq!(parts("", ""), None);
}

#[test]
fn a_part_can_be_in_the_middle_of_a_long_line() {
    let (start, end) = ("é=".repeat(1000), "ab ".repeat(1000));
    let (old, new) = (format!("{start}1{end}"), format!("{start}23{end}"));
    assert_eq!(parts(&old, &new), Some(("1", "23")));
}

/// How many bytes the characters take that both begin with.
fn shared(old: impl Iterator<Item = char>, new: impl Iterator<Item = char>) -> usize {
    let pairs = old.zip(new).take_while(|(old, new)| old == new);
    pairs.map(|(character, _)| character.len_utf8()).sum()
}

proptest! {
    /// Comparing bytes finds the same as comparing characters.
    #[test]
    fn a_part_has_no_character_at_its_ends_that_both_share(
        start in "[aéè]{0,150}",
        old in "[éèềể]{0,2}",
        new in "[éèềể]{0,2}",
        end in "[aéè]{0,150}",
    ) {
        let (old, new) = (format!("{start}{old}{end}"), format!("{start}{new}{end}"));
        if let Some((old_part, new_part)) = changed_part(&old, &new) {
            let start = shared(old.chars(), new.chars());
            let (old_rest, new_rest) = (cut(&old, start..old.len()), cut(&new, start..new.len()));
            let end = shared(old_rest.chars().rev(), new_rest.chars().rev());
            prop_assert_eq!(old_part, start..old.len() - end);
            prop_assert_eq!(new_part, start..new.len() - end);
        }
    }
}
