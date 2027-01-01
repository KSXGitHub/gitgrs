use super::{SUBJECT_MINIMUM, arrange};
use gitgrs_settings::Column;
use pretty_assertions::assert_eq;

const COLUMNS: [Column; 3] = [Column::Id, Column::Subject, Column::AuthorDate];

#[test]
fn the_subject_gets_what_is_left_over() {
    let placed = arrange(&COLUMNS, 1000.0);
    let expected = [
        (Column::Id, 0.0..90.0),
        (Column::Subject, 90.0..850.0),
        (Column::AuthorDate, 850.0..1000.0),
    ];
    assert_eq!(placed, expected);
}

#[test]
fn what_has_no_room_is_left_out_but_for_the_subject() {
    let placed = arrange(&COLUMNS, 400.0);
    assert_eq!(
        placed,
        [(Column::Id, 0.0..90.0), (Column::Subject, 90.0..400.0)],
    );
    let placed = arrange(&COLUMNS, 200.0);
    let end = 90.0 + SUBJECT_MINIMUM;
    assert_eq!(
        placed,
        [(Column::Id, 0.0..90.0), (Column::Subject, 90.0..end)],
    );
}

#[test]
fn without_a_subject_every_column_grows() {
    let placed = arrange(&[Column::Id], 200.0);
    assert_eq!(placed, [(Column::Id, 0.0..200.0)]);
    assert_eq!(arrange(&[], 200.0), []);
}
