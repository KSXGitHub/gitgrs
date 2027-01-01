use super::{Edit, edited};
use gitgrs_settings::Column::{self, AuthorDate, Id, Subject};
use pretty_assertions::assert_eq;

const COLUMNS: [Column; 3] = [Subject, Id, AuthorDate];

#[test]
fn columns_are_moved_one_place_at_a_time() {
    for (edit, expected) in [
        (Edit::MoveUp(Id), [Id, Subject, AuthorDate]),
        (Edit::MoveDown(Id), [Subject, AuthorDate, Id]),
        (Edit::MoveUp(Subject), COLUMNS),
        (Edit::MoveDown(AuthorDate), COLUMNS),
        (Edit::MoveUp(Column::Author), COLUMNS),
    ] {
        assert_eq!(edited(COLUMNS.to_vec(), edit), expected, "{edit:?}");
    }
}

#[test]
fn the_last_column_stays() {
    assert_eq!(
        edited(COLUMNS.to_vec(), Edit::Toggle(Id)),
        [Subject, AuthorDate],
    );
    assert_eq!(edited(vec![Subject], Edit::Toggle(Id)), [Subject, Id]);
    assert_eq!(edited(vec![Subject], Edit::Toggle(Subject)), [Subject]);
}
