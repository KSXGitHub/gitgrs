use super::{Limits, Measures, Part};
use crate::text::{RowIndex, TextRows};
use gitgrs_settings::TabWidth;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::borrow::Cow;

/// Rows with something beside them.
struct Pairs(&'static [(&'static str, &'static str)]);

impl TextRows for Pairs {
    fn count(&self) -> usize {
        self.0.len()
    }

    fn text(&self, row: RowIndex) -> Cow<'_, str> {
        self.0[row.0].0.into()
    }

    fn neighbour(&self, row: RowIndex) -> Option<Cow<'_, str>> {
        Some(self.0[row.0].1.into())
    }
}

const ROWS: Pairs = Pairs(&[("one two", ""), ("x", "three four five"), ("", "")]);

fn measure(columns: Option<usize>) -> Measures {
    let tab = TabWidth::new(4);
    Measures::new(&ROWS, Limits { tab, columns }, &Cancel::default())
}

/// The row and the text of each line.
fn lines(measures: &Measures) -> Vec<(usize, Option<&'static str>)> {
    let parts = (0..measures.line_count(&ROWS)).filter_map(|line| measures.part(line));
    let text = |part: Part| (part.row.0, part.of(ROWS.0[part.row.0].0));
    parts.map(text).collect()
}

#[test]
fn a_row_goes_on_in_the_next_line_and_leaves_room_for_its_neighbour() {
    let measures = measure(Some(5));
    assert_eq!(
        lines(&measures),
        [
            (0, Some("one ")),
            (0, Some("two")),
            (1, Some("x")),
            (1, None),
            (1, None),
            (2, Some("")),
        ],
    );
    assert_eq!(
        [0, 1, 2].map(|row| measures.start_of(RowIndex(row))),
        [0, 2, 5],
    );
    assert_eq!(measures.part(6), None);
}

#[test]
fn the_ends_of_a_row_are_known() {
    let measures = measure(Some(5));
    let ends = |line| {
        let part = measures.part(line).unwrap();
        (part.is_first(), part.is_last())
    };
    let expected = [(true, false), (false, true), (true, true), (false, false)];
    assert_eq!([0, 1, 2, 3].map(ends), expected);
}

#[test]
fn a_row_that_is_not_broken_up_is_one_line() {
    let measures = measure(None);
    let expected = [(0, Some("one two")), (1, Some("x")), (2, Some(""))];
    assert_eq!(lines(&measures), expected);
    assert_eq!((measures.widest, measures.start_of(RowIndex(2))), (7, 2));
}
