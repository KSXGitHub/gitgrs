use super::{Cell, breaks, byte_at, cells_in, column_of, columns, end_column};
use gitgrs_settings::TabWidth;
use pretty_assertions::assert_eq;

const TAB: TabWidth = TabWidth::new(4);
/// A wide letter, a letter with an accent of its own, and a tab.
const MIXED: &str = "ab漢e\u{301}\tz";

#[test]
fn every_letter_has_its_columns() {
    let cells: Vec<_> = cells_in(MIXED, TAB, 0..100).collect();
    let expected = [
        (0, 1, 0, 1),
        (1, 2, 1, 1),
        (2, 5, 2, 2),
        (5, 8, 4, 1),
        (8, 9, 5, 3),
        (9, 10, 8, 1),
    ];
    let expected = expected.map(|(start, end, column, width)| Cell {
        start,
        end,
        column,
        width,
    });
    assert_eq!(cells, expected);
    assert_eq!(columns(MIXED, TAB), 9);
    assert_eq!(columns("plain", TAB), 5);
    assert_eq!(columns("", TAB), 0);
    assert_eq!(columns("\u{301}", TAB), 1);
}

#[test]
fn only_what_reaches_into_the_columns_is_returned() {
    let starts = |columns| {
        let cells = cells_in(MIXED, TAB, columns);
        cells.map(|cell| cell.start).collect::<Vec<_>>()
    };
    assert_eq!(starts(3..5), [2, 5]);
    assert_eq!(starts(7..8), [8]);
    assert_eq!(starts(9..20), [0; 0]);
    let long = "x".repeat(100);
    let cells: Vec<_> = cells_in(&long, TAB, 50..52).collect();
    assert_eq!(
        cells.iter().map(|cell| cell.column).collect::<Vec<_>>(),
        [50, 51],
    );
}

#[test]
fn a_place_on_screen_is_the_nearest_boundary() {
    let cases = [
        (0.4, 0),
        (0.6, 1),
        (2.9, 2),
        (3.1, 5),
        (6.0, 8),
        (7.0, 9),
        (50.0, MIXED.len()),
    ];
    for (column, byte) in cases {
        assert_eq!(byte_at(MIXED, TAB, column), byte, "{column}");
    }
}

#[test]
fn a_byte_is_in_the_column_that_its_letter_starts_in() {
    for cell in cells_in(MIXED, TAB, 0..100) {
        let column = column_of(MIXED, TAB, cell.start, 100);
        assert_eq!(column, cell.column, "{cell:?}");
    }
    assert_eq!(column_of(MIXED, TAB, MIXED.len(), 100), 9);
}

#[test]
fn a_byte_beyond_the_limit_is_at_the_limit() {
    assert_eq!(column_of(MIXED, TAB, MIXED.len(), 6), 6);
    assert_eq!(column_of("plain", TAB, 4, 4), 4);
    assert_eq!(column_of("plain", TAB, 4, 2), 2);
}

#[test]
fn a_line_that_ends_beyond_the_limit_has_no_end_column() {
    assert_eq!(end_column(MIXED, TAB, 9), Some(9));
    assert_eq!(end_column(MIXED, TAB, 8), None);
    assert_eq!(end_column("漢", TAB, 1), None);
    assert_eq!(end_column("", TAB, 0), Some(0));
    assert_eq!(end_column("a", TAB, 0), None);
}

#[test]
fn a_line_breaks_after_a_space_or_else_anywhere() {
    let rows = |text: &str, limit| {
        let breaks = breaks(text, TAB, limit);
        let starts = [0].into_iter().chain(breaks.clone());
        let ends = breaks.into_iter().chain([text.len()]);
        starts
            .zip(ends)
            .map(|(start, end)| text.get(start..end).unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(rows("one two three", 8), ["one two ", "three"]);
    assert_eq!(rows("one two three", 7), ["one two ", "three"]);
    assert_eq!(rows("abcdefgh", 3), ["abc", "def", "gh"]);
    assert_eq!(rows("漢字漢字", 3), ["漢", "字", "漢", "字"]);
    assert_eq!(rows("a bcdefgh", 4), ["a ", "bcde", "fgh"]);
    assert_eq!(rows("fits", 4), ["fits"]);
    assert_eq!(rows("any", 0), ["any"]);
}
