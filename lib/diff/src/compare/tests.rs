use super::{Block, LineStat, Whitespace, compare};
use crate::Text;
use pretty_assertions::assert_eq;
use std::{
    ops::Range,
    time::{Duration, Instant},
};

fn text(content: &str) -> Text {
    Text::try_from(content.as_bytes().to_vec()).expect("it is short")
}

fn block(old: Range<u32>, new: Range<u32>) -> Block {
    Block {
        old: old.into(),
        new: new.into(),
    }
}

fn blocks(old: &str, new: &str, whitespace: Whitespace) -> Vec<Block> {
    compare(&text(old), &text(new), whitespace)
}

#[test]
fn a_block_covers_the_lines_that_differ() {
    let found = blocks("a\nb\nc\nd\n", "a\nB\nc\nd\ne\n", Whitespace::Compare);
    assert_eq!(found, [block(1..2, 1..2), block(4..4, 4..5)]);
    assert_eq!(
        LineStat::of(&found),
        LineStat {
            added: 2,
            removed: 1
        },
    );
}

#[test]
fn the_lines_of_several_files_are_counted_together() {
    let stat = |added, removed| LineStat { added, removed };
    let sum = stat(1, 2).plus(stat(30, 40));
    assert_eq!(sum, stat(31, 42));
    assert_eq!(sum.total(), 73);
    assert_eq!(stat(u32::MAX, 1).total(), u32::MAX);
}

#[test]
fn equal_texts_have_no_blocks() {
    assert_eq!(blocks("a\nb", "a\nb", Whitespace::Compare), []);
    assert_eq!(blocks("", "", Whitespace::Compare), []);
}

#[test]
fn a_text_can_be_empty() {
    assert_eq!(
        blocks("", "a\nb\n", Whitespace::Compare),
        [block(0..0, 0..2)],
    );
    assert_eq!(blocks("a\n", "", Whitespace::Compare), [block(0..1, 0..0)]);
}

#[test]
fn a_missing_newline_is_a_change_unless_whitespace_is_ignored() {
    assert_eq!(blocks("a", "a\n", Whitespace::Compare), [block(0..1, 0..1)]);
    assert_eq!(blocks("a", "a\n", Whitespace::Ignore), []);
}

#[test]
fn whitespace_is_ignored_wherever_it_is() {
    let old = "if (a) {\n\tb\n}\nend\n";
    let new = "if(a){\r\n  b \n}\nfin\n";
    assert_eq!(blocks(old, new, Whitespace::Ignore), [block(3..4, 3..4)]);
    assert_eq!(
        blocks(old, new, Whitespace::Compare),
        [block(0..2, 0..2), block(3..4, 3..4)],
    );
}

/// The added function is one block of whole functions, not one that begins with the
/// brace of the function before.
#[test]
fn a_block_follows_the_indentation() {
    let old = "fn a() {\n    x\n}\n\nfn c() {\n    x\n}\n";
    let new = "fn a() {\n    x\n}\n\nfn b() {\n    x\n}\n\nfn c() {\n    x\n}\n";
    for whitespace in [Whitespace::Compare, Whitespace::Ignore] {
        let found = blocks(old, new, whitespace);
        assert_eq!(found, [block(4..4, 4..8)], "{whitespace:?}");
        let found = blocks("if {\n  x\n}\n", "if {\n  y\n}\nif {\n  x\n}\n", whitespace);
        assert_eq!(found, [block(0..0, 0..3)], "{whitespace:?}");
    }
}

/// No two of these lines are equal, which a mistake in the table of lines would show only if
/// there are many.
#[test]
fn many_different_lines_stay_different_without_their_whitespace() {
    let all = |name| -> String { (0..1000).map(|index| format!("{name} {index}\n")).collect() };
    let found = blocks(&all("old"), &all("new"), Whitespace::Ignore);
    assert_eq!(found, [block(0..1000, 0..1000)]);
}

#[test]
fn a_text_with_many_changes_does_not_take_long() {
    const LINES: u32 = 60_000;
    let line = |index, is_new| match index % 3 {
        0 if is_new => format!("new {index}\n"),
        _ => format!("line {index}\n"),
    };
    let all = |is_new| -> String { (0..LINES).map(|index| line(index, is_new)).collect() };
    let (old, new) = (all(false), all(true));
    let start = Instant::now();
    let found = blocks(&old, &new, Whitespace::Compare);
    assert_eq!(found.len(), 20_000);
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed(),
    );
}
