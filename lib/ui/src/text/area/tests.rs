use crate::testing::Stage;
use egui::{CursorIcon, Event, Key, Modifiers, MouseWheelUnit, TouchPhase, pos2, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// Show a file on its own.
fn opened(fixture: &Fixture, name: &str, text: &str) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Begin");
    stage.key(Modifiers::ALT, Key::F);
    stage.wait_for(name);
    stage.click(name);
    stage.wait_for(text);
    stage
}

fn fixture(content: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("file.txt", content, "Begin");
    fixture
}

#[test]
fn a_dragged_over_text_can_be_copied() {
    let fixture = fixture("one two\nthree four\n");
    let mut stage = opened(&fixture, "file.txt", "three four");
    let (first, second) = (stage.find("one two"), stage.find("three four"));
    let letter = first.width() / 7.0;
    let start = pos2(first.left() + 4.1 * letter, first.center().y);
    let end = pos2(second.left() + 5.1 * letter, second.center().y);
    stage.drag(start, end);
    stage.send(Event::Copy);
    assert_eq!(stage.copied.as_deref(), Some("two\nthree"));
}

#[test]
fn a_second_click_selects_a_word_and_a_third_a_line() {
    let fixture = fixture("one two\nthree four\n");
    let mut stage = opened(&fixture, "file.txt", "one two");
    let text = stage.find("one two");
    let position = pos2(text.right() - 4.0, text.center().y);
    for expected in [None, Some("two"), Some("one two")] {
        stage.click_at(position);
        stage.copied = None;
        stage.send(Event::Copy);
        assert_eq!(stage.copied.as_deref(), expected);
    }
}

#[test]
fn quick_clicks_select_as_well() {
    let fixture = fixture("one two\nthree four\n");
    let mut stage = opened(&fixture, "file.txt", "one two");
    let text = stage.find("one two");
    let position = pos2(text.right() - 4.0, text.center().y);
    for expected in [None, Some("two"), Some("one two")] {
        stage.tap_at(position);
        stage.copied = None;
        stage.send(Event::Copy);
        assert_eq!(stage.copied.as_deref(), expected);
    }
}

#[test]
fn a_long_line_can_be_scrolled_sideways() {
    let line = format!("start {} end", "-".repeat(400));
    let fixture = fixture(&line);
    let mut stage = opened(&fixture, "file.txt", "start");
    assert!(!stage.shows("end"));
    let position = stage.find("start").center();
    stage.send(Event::PointerMoved(position));
    stage.send(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(-20_000.0, 0.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    });
    stage.wait_for("end");
    assert!(!stage.shows("start"));
}

#[test]
fn the_number_of_a_line_is_no_button() {
    let fixture = fixture("one two\n");
    let mut stage = opened(&fixture, "file.txt", "one two");
    let text = stage.find("one two");
    let number = pos2(text.left() - 20.0, text.center().y);
    for (position, cursor) in [
        (number, CursorIcon::Text),
        (pos2(5.0, 5.0), CursorIcon::Default),
    ] {
        stage.send(Event::PointerMoved(position));
        stage.frame();
        assert_eq!(stage.screen.cursor, cursor);
    }
}
