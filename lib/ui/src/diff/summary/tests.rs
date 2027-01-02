use super::ROW_HEIGHT;
use crate::testing::Stage;
use egui::{Key, Modifiers, Rect, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// Where a file is in the dialog, which lies to the right of the sidebar. The diff behind it is
/// about another file.
fn listed(stage: &Stage, file: &str) -> Option<Rect> {
    let mut places = stage.find_all(file).into_iter();
    places.find(|place| place.left() > 316.0)
}

/// Where the row of a file is that has nothing but new lines.
fn height_of_row(stage: &Stage, file: &str, count: &str) -> f32 {
    let place = listed(stage, file).expect("it is listed");
    let height = place.center().y;
    let mut counts = stage.find_all(count).into_iter();
    let count = counts.find(|count| (count.center().y - height).abs() < 3.0);
    let start = count.expect("the count is beside it").right_center() + vec2(6.0, 0.0);
    let bar = stage.colours_between(start, place.left_center());
    // The dialog may still be fading in.
    let is_green = |[red, green, blue]: &[u8; 3]| *green > red.saturating_add(*blue);
    assert!(bar.into_iter().filter(is_green).count() > 40);
    height
}

#[test]
fn the_dialog_lists_what_will_be_committed_and_how_much_of_it_is_new() {
    let fixture = Fixture::new();
    fixture.commit_file("edited", "1\n", "Begin");
    for (file, lines) in [("four", 4), ("five", 5), ("six", 6), ("seven", 7)] {
        fixture.write(file, "line\n".repeat(lines));
    }
    fixture.git(["add", "--all"]);
    fixture.write("edited", "2\n");
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("Staged (4)");
    stage.click("edited");
    stage.wait_for("Unif");
    assert_eq!(listed(&stage, "four"), None);
    stage.click("Commit");
    stage.wait_for("Amend previous commit");
    stage.wait_for_rest();
    stage.picture("dialog-files");
    // The files are in the order of their names, and the fourth one needs the wheel.
    let rows = [("five", "5"), ("four", "4"), ("seven", "7")];
    let [first, second, third] = rows.map(|(file, count)| height_of_row(&stage, file, count));
    for distance in [second - first, third - second] {
        assert!((distance - ROW_HEIGHT).abs() < 3.0, "{distance}");
    }
    assert_eq!(listed(&stage, "six"), None);
    let list = listed(&stage, "four").expect("it is listed").center();
    stage.scroll_at(list, -200.0);
    assert!(listed(&stage, "six").is_some());
    stage.key(Modifiers::NONE, Key::Escape);
}
