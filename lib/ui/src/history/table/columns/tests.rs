use super::{NARROWEST, SUBJECT_MINIMUM, Widths};
use crate::{history::table::PADDING, testing::Stage};
use egui::{Pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::Column;
use pretty_assertions::assert_eq;

const COLUMNS: [Column; 3] = [Column::Id, Column::Subject, Column::AuthorDate];

#[test]
fn the_subject_gets_what_is_left_over() {
    let placed = Widths::default().arrange(&COLUMNS, 1000.0);
    let expected = [
        (Column::Id, 0.0..90.0),
        (Column::Subject, 90.0..850.0),
        (Column::AuthorDate, 850.0..1000.0),
    ];
    assert_eq!(placed, expected);
}

#[test]
fn what_has_no_room_is_left_out_but_for_the_subject() {
    let placed = Widths::default().arrange(&COLUMNS, 400.0);
    assert_eq!(
        placed,
        [(Column::Id, 0.0..90.0), (Column::Subject, 90.0..400.0)],
    );
    let placed = Widths::default().arrange(&COLUMNS, 200.0);
    assert_eq!(
        placed,
        [(Column::Id, 0.0..90.0), (Column::Subject, 90.0..200.0)],
    );
}

#[test]
fn without_a_subject_the_last_column_grows() {
    let placed = Widths::default().arrange(&[Column::Id, Column::AuthorDate], 300.0);
    assert_eq!(
        placed,
        [(Column::Id, 0.0..90.0), (Column::AuthorDate, 90.0..300.0)],
    );
    assert_eq!(Widths::default().arrange(&[], 200.0), []);
}

/// A list of one commit with the three columns.
fn listed(fixture: &Fixture) -> Stage {
    fixture.commit_file("file", "", "The only change");
    let mut stage = Stage::open(fixture);
    stage.act(|env| {
        env.files.preferences.update(|preferences| {
            preferences.general.show_column_headers = true;
            preferences.general.columns = COLUMNS.to_vec();
        });
        env.files.window.update(|window| window.details = 200.0);
    });
    stage.wait_for("The only change");
    stage.wait_for("Author date");
    stage
}

/// Where a column starts.
fn edge(stage: &Stage, title: &str) -> Pos2 {
    stage.find(title).left_center() - vec2(PADDING, 0.0)
}

#[test]
fn an_edge_changes_the_column_that_is_not_the_subject() {
    let fixture = Fixture::new();
    let mut stage = listed(&fixture);
    let (subject, date) = (edge(&stage, "Subject"), edge(&stage, "Author date"));
    stage.drag(subject, subject + vec2(30.0, 0.0));
    assert_eq!(edge(&stage, "Subject"), subject + vec2(30.0, 0.0));
    assert_eq!(edge(&stage, "Author date"), date);
    stage.drag(date, date - vec2(50.0, 0.0));
    assert_eq!(edge(&stage, "Author date"), date - vec2(50.0, 0.0));
    let start = edge(&stage, "ID");
    let subject = edge(&stage, "Subject");
    stage.drag(subject, start);
    let width = edge(&stage, "Subject").x - start.x;
    assert!((width - NARROWEST).abs() <= 1.0, "{width}");
}

#[test]
fn an_edge_leaves_every_column_its_place() {
    let fixture = Fixture::new();
    let mut stage = listed(&fixture);
    let (id, date) = (edge(&stage, "ID"), edge(&stage, "Author date"));
    stage.drag(date, id);
    let (subject, date) = (edge(&stage, "Subject"), edge(&stage, "Author date"));
    let left = date.x - subject.x;
    assert!((left - SUBJECT_MINIMUM).abs() <= 1.0, "{left}");
    stage.drag(subject, date);
    assert_eq!(edge(&stage, "Subject"), subject);
    assert_eq!(edge(&stage, "Author date"), date);
}

#[test]
fn a_name_is_above_what_its_column_holds() {
    let fixture = Fixture::new();
    let stage = listed(&fixture);
    let id: String = fixture
        .git(["rev-parse", "HEAD"])
        .chars()
        .take(10)
        .collect();
    let distance = stage.find("ID").left() - stage.find(&id).left();
    assert!(distance.abs() < 2.0, "{distance}");
}
