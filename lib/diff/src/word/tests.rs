use super::changed_part;
use pretty_assertions::assert_eq;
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
