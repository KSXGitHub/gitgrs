use crate::testing::Stage;
use egui::{Key, Modifiers, vec2};
use gitgrs_fixture::Fixture;

#[test]
fn the_buttons_and_the_keys_choose_what_is_shown_of_a_commit() {
    let fixture = Fixture::new();
    fixture.commit_file("kept.txt", "1\n", "Begin");
    fixture.commit_file("changed.txt", "2\n", "Go on");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("changed.txt");
    // Only the tree has the file that the commit did not change.
    assert!(!stage.shows("kept.txt"));
    stage.key(Modifiers::ALT, Key::F);
    stage.wait_for("kept.txt");
    stage.key(Modifiers::ALT, Key::D);
    stage.wait_until("the changes", |stage| !stage.shows("kept.txt"));
    let middle = vec2(125.0, stage.screen.size.y - 25.0).to_pos2();
    stage.click_at(middle + vec2(20.0, 0.0));
    stage.wait_for("kept.txt");
    stage.click_at(middle - vec2(20.0, 0.0));
    stage.wait_until("the changes", |stage| !stage.shows("kept.txt"));
}
