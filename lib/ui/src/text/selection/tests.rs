use super::{Place, Selection, Unit};
use crate::text::RowIndex;
use gitgrs_settings::TabWidth;
use pretty_assertions::assert_eq;

const ROWS: [&str; 3] = ["one two", "", "three_x four"];

fn at(unit: Unit, row: usize, column: f32) -> (Place, Place) {
    unit.at(ROWS[row], RowIndex(row), TabWidth::new(4), column)
}

fn text(selection: &Selection) -> String {
    selection.text(|row| Some(ROWS[row.0].into()))
}

#[test]
fn a_selection_can_go_either_way() {
    let mut selection = Selection::new(at(Unit::Letter, 0, 4.0));
    assert!(selection.is_empty());
    selection.extend(at(Unit::Letter, 2, 5.0));
    assert_eq!(text(&selection), "two\n\nthree");
    selection.extend(at(Unit::Letter, 0, 1.0));
    assert_eq!(text(&selection), "ne ");
    assert!(!selection.is_empty());
}

#[test]
fn words_and_rows_stay_whole() {
    let mut words = Selection::new(at(Unit::Word, 2, 1.5));
    assert_eq!(text(&words), "three_x");
    words.extend(at(Unit::Word, 0, 5.5));
    assert_eq!(text(&words), "two\n\nthree_x");
    words.extend(at(Unit::Word, 2, 9.0));
    assert_eq!(text(&words), "three_x four");
    let row = Selection::new(at(Unit::Row, 0, 3.0));
    assert_eq!(text(&row), "one two");
}

#[test]
fn a_row_outside_has_nothing_selected() {
    let mut selection = Selection::new(at(Unit::Letter, 0, 4.0));
    selection.extend(at(Unit::Letter, 1, 9.0));
    assert_eq!(selection.in_row(RowIndex(0), 7), Some(4..7));
    assert_eq!(selection.in_row(RowIndex(1), 0), Some(0..0));
    assert_eq!(selection.in_row(RowIndex(2), 12), None);
}

#[test]
fn a_row_without_a_line_adds_nothing() {
    let rows = [None, Some("one"), None, Some(""), None, Some("two"), None];
    let text = |first: usize, last: usize| {
        let place = |row| Place {
            row: RowIndex(row),
            byte: if row == last { 3 } else { 0 },
        };
        let selection = Selection::new((place(first), place(last)));
        selection.text(|row| rows[row.0].map(Into::into))
    };
    assert_eq!(text(0, 6), "one\n\ntwo");
    assert_eq!(text(1, 5), "one\n\ntwo");
    assert_eq!(text(4, 4), "");
}
