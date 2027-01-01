use super::{Selection, Version};
use crate::{Line, LineRange, Text, Whitespace, compare};
use gitgrs_patch::Direction;
use pretty_assertions::assert_eq;
use proptest::{collection::vec, prelude::*};

fn text(content: &str) -> Text {
    Text::try_from(content.as_bytes().to_vec()).expect("it is short")
}

fn one(line: u32) -> LineRange {
    (line..line + 1).into()
}

fn apply(old: &str, new: &str, selection: &Selection, direction: Direction) -> String {
    let (old, new) = (text(old), text(new));
    let blocks = compare(&old, &new, Whitespace::Compare);
    String::from_utf8(selection.patch(&old, &new, &blocks, direction)).expect("it is text")
}

const OLD: &str = "x\na\nb\ny\n";
const NEW: &str = "x\nc\nd\ny\nz\n";

#[test]
fn only_the_selected_lines_change() {
    let mut selection = Selection::default();
    selection.insert(Version::Old, one(2));
    selection.insert(Version::New, one(2));
    assert_eq!(
        apply(OLD, NEW, &selection, Direction::Apply),
        "x\na\nd\ny\n",
    );
    assert_eq!(
        apply(OLD, NEW, &selection, Direction::Undo),
        "x\nb\nc\ny\nz\n",
    );
}

#[test]
fn a_line_after_one_without_a_newline_starts_on_its_own() {
    let mut selection = Selection::default();
    selection.insert(Version::New, (0..2).into());
    let result = apply("foo", "foo\nbar\n", &selection, Direction::Apply);
    assert_eq!(result, "foo\nfoo\nbar\n");
}

#[test]
fn an_added_newline_is_one_of_the_kind_the_file_has() {
    let mut selection = Selection::default();
    selection.insert(Version::New, one(1));
    let result = apply("a\r\nb", "a\r\nc\r\n", &selection, Direction::Apply);
    assert_eq!(result, "a\r\nb\r\nc\r\n");
}

#[test]
fn whitespace_that_was_ignored_stays_as_it_is() {
    let (old, new) = (text("a\n b\nc\nd\n"), text("a\n    b\nC\n\td\n"));
    let blocks = compare(&old, &new, Whitespace::Ignore);
    let all = Selection::all(&blocks);
    let patch = |direction| all.patch(&old, &new, &blocks, direction);
    assert_eq!(patch(Direction::Apply), b"a\n b\nC\nd\n");
    assert_eq!(patch(Direction::Undo), b"a\n    b\nc\n\td\n");
}

#[test]
fn a_line_can_be_picked_and_dropped() {
    let mut selection = Selection::default();
    selection.insert(Version::Old, (1..4).into());
    selection.remove(Version::Old, one(2));
    selection.remove(Version::New, one(1));
    let picked = (0..5).filter(|line| selection.contains(Version::Old, Line(*line)));
    assert_eq!(picked.collect::<Vec<_>>(), [1, 3]);
    assert!(!selection.contains(Version::New, Line(1)));
    assert!(!selection.is_empty());
    selection.clear();
    assert!(selection.is_empty());
}

fn content() -> impl Strategy<Value = String> {
    vec(
        prop::sample::select(vec!["a\n", "b\n", "c\r\n", "\n", "d"]),
        0..12,
    )
    .prop_map(|lines| lines.concat())
}

proptest! {
    #[test]
    fn selecting_everything_gives_the_other_text(old in content(), new in content()) {
        let blocks = compare(&text(&old), &text(&new), Whitespace::Compare);
        let all = Selection::all(&blocks);
        prop_assert_eq!(apply(&old, &new, &all, Direction::Apply), new.clone());
        prop_assert_eq!(apply(&old, &new, &all, Direction::Undo), old.clone());
        let none = Selection::default();
        prop_assert_eq!(apply(&old, &new, &none, Direction::Apply), old.clone());
        prop_assert_eq!(apply(&old, &new, &none, Direction::Undo), new);
    }
}
