use super::{Composition, MOST_REMEMBERED};
use egui::ImeEvent;
use pretty_assertions::assert_eq;
use std::ops::Range;

fn preedit(text: &str, marked: Option<Range<usize>>) -> ImeEvent {
    ImeEvent::Preedit {
        text: text.to_owned(),
        active_range_chars: marked,
    }
}

fn commit(text: &str) -> ImeEvent {
    ImeEvent::Commit(text.to_owned())
}

fn delete(before_chars: usize) -> ImeEvent {
    ImeEvent::DeleteSurrounding {
        before_chars,
        after_chars: 0,
    }
}

fn after_writing(text: &str) -> Composition {
    let mut composition = Composition::default();
    composition.write(text.to_owned());
    assert_eq!(composition.finish(), [commit(text)]);
    composition
}

#[test]
fn a_text_is_composed_and_then_written() {
    let mut composition = Composition::default();
    composition.compose("にほ".to_owned(), 3, 6);
    assert_eq!(composition.finish(), [preedit("にほ", Some(1..2))]);
    composition.write("日本".to_owned());
    assert_eq!(composition.finish(), [commit("日本")]);
    assert_eq!(composition.finish(), [], "nothing is done twice");
}

#[test]
fn a_part_can_be_written_while_the_rest_is_composed() {
    let mut composition = Composition::default();
    composition.write("日本".to_owned());
    composition.compose("ご".to_owned(), -1, -1);
    assert_eq!(composition.finish(), [commit("日本"), preedit("ご", None)]);
    assert_eq!(composition.finish(), [preedit("", None)]);
}

/// The ends come from another program.
#[test]
fn ends_that_make_no_sense_stay_within_the_text() {
    for (begin, end, expected) in [
        (6, 3, Some(1..2)),
        (i32::MAX, 0, Some(0..2)),
        // In the middle of a character.
        (4, 4, Some(2..2)),
        (0, -1, None),
    ] {
        let mut composition = Composition::default();
        composition.compose("にほ".to_owned(), begin, end);
        assert_eq!(composition.finish(), [preedit("にほ", expected)]);
    }
}

/// A Vietnamese input method replaces the letters that it wrote, as in `tiê` and `tiế`.
#[test]
fn what_was_written_is_taken_back_in_characters() {
    let mut composition = after_writing("tiê");
    composition.delete(2);
    composition.write("ế".to_owned());
    assert_eq!(composition.finish(), [delete(1), commit("ế")]);
    composition.delete(u32::try_from("tiế".len()).unwrap());
    assert_eq!(composition.finish(), [delete(3)], "all of `tiế`");
}

#[test]
fn what_somebody_else_may_have_written_is_not_deleted() {
    let mut composition = after_writing("ab");
    composition.delete(3);
    assert_eq!(composition.finish(), [], "more than it wrote");
    let mut composition = after_writing("é");
    composition.delete(1);
    assert_eq!(composition.finish(), [], "half of a character");
    composition.forget_written();
    composition.delete(2);
    assert_eq!(composition.finish(), [], "a key came after it");
}

#[test]
fn what_is_composed_goes_before_something_is_deleted() {
    let mut composition = after_writing("a");
    composition.compose("b".to_owned(), 0, 0);
    composition.finish();
    composition.delete(1);
    composition.compose("c".to_owned(), 1, 1);
    assert_eq!(
        composition.finish(),
        [preedit("", None), delete(1), preedit("c", Some(1..1))],
    );
}

/// It would otherwise grow as long as somebody writes.
#[test]
fn what_was_written_long_ago_is_forgotten() {
    let mut composition = after_writing(&"x".repeat(MOST_REMEMBERED + 1));
    composition.write("ab".to_owned());
    composition.finish();
    composition.delete(3);
    assert_eq!(composition.finish(), [], "more than it remembers");
    composition.delete(2);
    assert_eq!(composition.finish(), [delete(2)]);
}
