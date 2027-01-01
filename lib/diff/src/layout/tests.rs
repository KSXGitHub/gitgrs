use super::{Arrangement, Layout, Row};
use crate::{Block, Line, Text, Whitespace, compare, hunks};
use pretty_assertions::assert_eq;

fn text(content: &str) -> Text {
    Text::try_from(content.as_bytes().to_vec()).expect("it is short")
}

fn layout(old: &str, new: &str, context: u32, arrangement: Arrangement) -> Layout {
    let (old, new) = (text(old), text(new));
    let blocks = compare(&old, &new, Whitespace::Compare);
    Layout::new(&hunks(&old, &blocks, context), &blocks, arrangement)
}

fn rows(layout: &Layout) -> Vec<Row> {
    let rows = (0..layout.row_count()).map(|index| layout.row(index).expect("a row"));
    rows.collect()
}

fn unchanged(old: u32, new: u32) -> Row {
    Row::Unchanged {
        old: Line(old),
        new: Line(new),
    }
}

fn changed(block: usize, old: Option<u32>, new: Option<u32>) -> Row {
    Row::Changed {
        block,
        old: old.map(Line),
        new: new.map(Line),
    }
}

const OLD: &str = "a\nb\nc\nd\ne\n";
const NEW: &str = "a\nB\nd\ne\nf\n";

#[test]
fn removed_lines_are_above_added_ones() {
    let layout = layout(OLD, NEW, 3, Arrangement::Unified);
    let expected = [
        Row::Header(0),
        unchanged(0, 0),
        changed(0, Some(1), None),
        changed(0, Some(2), None),
        changed(0, None, Some(1)),
        unchanged(3, 2),
        unchanged(4, 3),
        changed(1, None, Some(4)),
    ];
    assert_eq!(rows(&layout), expected);
    assert_eq!(layout.row(expected.len()), None);
}

#[test]
fn removed_and_added_lines_are_side_by_side() {
    let expected = [
        Row::Header(0),
        unchanged(0, 0),
        changed(0, Some(1), Some(1)),
        changed(0, Some(2), None),
        unchanged(3, 2),
        unchanged(4, 3),
        changed(1, None, Some(4)),
    ];
    assert_eq!(rows(&layout(OLD, NEW, 3, Arrangement::Split)), expected);
}

#[test]
fn each_hunk_has_a_header() {
    let layout = layout(OLD, NEW, 0, Arrangement::Split);
    let expected = [
        Row::Header(0),
        changed(0, Some(1), Some(1)),
        changed(0, Some(2), None),
        Row::Header(1),
        changed(1, None, Some(4)),
    ];
    assert_eq!(rows(&layout), expected);
    let headers = [0, 1, 2].map(|hunk| layout.header_of(hunk));
    assert_eq!(headers, [Some(0), Some(3), None]);
}

#[test]
fn nothing_to_show_has_no_rows() {
    let layout = layout(OLD, OLD, 3, Arrangement::Unified);
    assert_eq!((layout.row_count(), layout.row(0)), (0, None));
}

/// Both texts together have more lines than a `u32` can count.
#[test]
fn a_huge_change_takes_no_memory() {
    let block = Block {
        old: (0..u32::MAX).into(),
        new: (0..u32::MAX).into(),
    };
    let hunk = crate::Hunk {
        old: block.old,
        new: block.new,
        blocks: 0..1,
        heading: String::new(),
    };
    let layout = Layout::new(&[hunk], &[block], Arrangement::Unified);
    let count = layout.row_count();
    assert_eq!(count, 8_589_934_591);
    assert_eq!(
        layout.row(count - 1),
        Some(changed(0, None, Some(u32::MAX - 1))),
    );
}
