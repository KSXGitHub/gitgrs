use super::{Block, LineStat, Whitespace, compare};
use crate::Text;
use pretty_assertions::assert_eq;
use std::ops::Range;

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
    assert_eq!(blocks(old, new, Whitespace::Compare), [block(4..4, 4..8)]);
}
