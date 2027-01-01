use super::{SMALLEST, fitting};
use crate::{
    commit::{dialog::tests::dialog_in, tests::opened},
    testing::Stage,
};
use egui::{Rect, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

#[test]
fn the_dialog_stays_within_the_window() {
    let window = vec2(1000.0, 700.0);
    for (wanted, expected) in [
        (vec2(900.0, 500.0), vec2(900.0, 500.0)),
        (vec2(5000.0, 5000.0), vec2(920.0, 570.0)),
        (vec2(0.0, 0.0), SMALLEST),
    ] {
        assert_eq!(fitting(wanted, window), expected);
    }
    assert_eq!(fitting(vec2(900.0, 600.0), vec2(300.0, 200.0)), SMALLEST);
}

/// Where the button is that is in the corner of the dialog.
fn corner(stage: &Stage) -> Rect {
    *stage
        .find_all("Commit")
        .last()
        .expect("the button is there")
}

#[test]
fn the_dialog_is_as_large_as_it_was_left() {
    let fixture = Fixture::new();
    fixture.commit_file("old", "1\n", "Add a file");
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    let mut stage = dialog_in(opened(&fixture));
    stage.picture("commit-dialog");
    let before = corner(&stage);
    let state = *stage.files.commit.get();
    let size = (state.width, state.height);
    assert_eq!(size, (900.0, 600.0));
    // The grip is in the margin, beyond the button.
    let grip = before.center() + vec2(45.0, 24.0);
    stage.drag(grip, grip + vec2(50.0, 40.0));
    stage.frame();
    stage.frame();
    stage.picture("commit-dialog-larger");
    let state = *stage.files.commit.get();
    let size = (state.width, state.height);
    assert_eq!(size, (1000.0, 680.0));
    let moved = corner(&stage).center() - before.center();
    assert_eq!(moved.round(), vec2(50.0, 40.0));
}

#[test]
fn the_dialog_is_in_its_place_as_soon_as_it_is_seen() {
    let fixture = Fixture::new();
    fixture.commit_file("old", "1\n", "Add a file");
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    let mut stage = opened(&fixture);
    stage.click("Commit");
    stage.wait_for("Add signature");
    let first = corner(&stage);
    for _ in 0..3 {
        stage.frame();
    }
    assert_eq!(corner(&stage), first);
}
