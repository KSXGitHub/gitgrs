//! The rows that show the difference of two texts.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "a test fails by panicking"
)]

use gitgrs_diff::{
    Arrangement, Block, Folding, HeadingRule, Hunk, Layout, Line, Row, Text, Whitespace, compare,
    hunks,
};
use pretty_assertions::assert_eq;
use std::collections::BTreeSet;

fn text(content: &str) -> Text {
    Text::try_from(content.as_bytes().to_vec()).expect("it is short")
}

fn layout(old: &str, new: &str, context: u32, arrangement: Arrangement) -> Layout {
    let (old, new) = (text(old), text(new));
    let blocks = compare(&old, &new, Whitespace::Compare);
    Layout::new(
        &hunks(&old, &blocks, context, &HeadingRule::default()),
        &blocks,
        arrangement,
    )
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
    let hunk = Hunk {
        old: block.old,
        new: block.new,
        blocks: 0..1,
        heading: Vec::new(),
    };
    let layout = Layout::new(&[hunk], &[block], Arrangement::Unified);
    let count = layout.row_count();
    assert_eq!(count, 8_589_934_591);
    assert_eq!(
        layout.row(count - 1),
        Some(changed(0, None, Some(u32::MAX - 1))),
    );
}

/// The lines `0` to `11`, of which `4` is another one.
fn folded(context: u32, open: &[usize]) -> Vec<Row> {
    let lines = |changed: &str| {
        let line = |line: u32| match line {
            4 => format!("{changed}\n"),
            _ => format!("{line}\n"),
        };
        text(&(0..12).map(line).collect::<String>())
    };
    let (old, new) = (lines("4"), lines("four"));
    let blocks = compare(&old, &new, Whitespace::Compare);
    let hunks = hunks(&old, &blocks, u32::MAX, &HeadingRule::default());
    let open: BTreeSet<_> = open.iter().copied().collect();
    let folding = Folding {
        context,
        open: &open,
    };
    rows(&Layout::folded(
        &hunks,
        &blocks,
        Arrangement::Split,
        folding,
    ))
}

fn fold(block: usize, line: u32, lines: u32) -> Row {
    Row::Fold {
        block,
        old: Line(line),
        new: Line(line),
        lines,
    }
}

#[test]
fn lines_far_from_a_change_are_hidden() {
    let expected = [
        fold(0, 0, 3),
        unchanged(3, 3),
        changed(0, Some(4), Some(4)),
        unchanged(5, 5),
        fold(1, 6, 6),
    ];
    assert_eq!(folded(1, &[]), expected);
}

#[test]
fn a_fold_that_is_open_keeps_its_row() {
    let rows = folded(1, &[0]);
    let expected = [
        fold(0, 0, 3),
        unchanged(1, 1),
        unchanged(2, 2),
        unchanged(3, 3),
    ];
    assert_eq!(rows[..4], expected);
    assert_eq!(rows.last(), Some(&fold(1, 6, 6)));
}

#[test]
fn a_single_line_is_not_worth_a_fold() {
    let rows = folded(3, &[]);
    let expected = [
        unchanged(0, 0),
        unchanged(1, 1),
        unchanged(2, 2),
        unchanged(3, 3),
    ];
    assert_eq!(rows[..4], expected);
    assert_eq!(rows.last(), Some(&fold(1, 8, 4)));
    assert_eq!(folded(2, &[])[0], fold(0, 0, 2));
}

#[test]
fn a_block_starts_at_its_removed_lines() {
    let layout = layout(OLD, NEW, 3, Arrangement::Unified);
    assert_eq!(
        [0, 1, 2].map(|block| layout.row_of(block)),
        [Some(2), Some(7), None],
    );
}
