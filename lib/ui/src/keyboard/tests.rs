use crate::{testing::Stage, theme::Theme};
use egui::{Key, Modifiers, pos2};
use gitgrs_fixture::Fixture;

fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Begin");
    fixture.commit_file("one.txt", "two\n", "Go on");
    fixture.write("one.txt", "three\n");
    fixture.write("two.txt", "one\n");
    fixture
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Begin");
    stage.frame();
    stage
}

/// Whether there is a frame around the commits, whose left edge is where the details end.
fn has_frame(stage: &Stage) -> bool {
    let [red, green, blue, _] = Theme::dark().ink.link.to_array();
    (900..1000).any(|left| stage.pixel([left, 700]) == [blue, green, red, 255])
}

#[test]
fn an_arrow_moves_in_the_commits_before_anything_has_the_focus() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    let first = fixture.git(["rev-parse", "HEAD~1"]);
    stage.wait_for(&first);
}

#[test]
fn an_arrow_moves_in_the_changed_files_before_anything_has_the_focus() {
    let fixture = fixture();
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("three");
    stage.key(Modifiers::NONE, Key::End);
    stage.key(Modifiers::NONE, Key::ArrowUp);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.wait_until("the other file", |stage| !stage.shows("three"));
}

#[test]
fn a_frame_shows_where_the_keys_go_but_not_where_the_pointer_was() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    assert!(!has_frame(&stage));
    stage.key(Modifiers::NONE, Key::ArrowDown);
    assert!(has_frame(&stage));
    stage.click_at(pos2(1200.0, 93.0));
    assert!(!has_frame(&stage));
    stage.key(Modifiers::NONE, Key::ArrowUp);
    assert!(has_frame(&stage));
}
