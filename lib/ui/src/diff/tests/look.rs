//! What a diff looks like, and what its options and the keys do to it.

use super::{change_lines, choose, with_one_change};
use crate::{
    testing::{Stage, rgb},
    theme::Theme,
};
use egui::{Color32, CursorIcon, Event, Key, Modifiers, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::TextDiffMode;
use pretty_assertions::assert_eq;

#[test]
fn a_file_without_folds_offers_none() {
    let (_fixture, mut stage, id) = with_one_change();
    stage.secondary_click("file");
    assert!(stage.shows("Copy file path") && !stage.shows("Unfold all"));
    stage.key(Modifiers::NONE, Key::Escape);
    choose(&mut stage, &id, "Show the whole file");
    stage.wait_for("… and 15 more lines");
    stage.click("file");
    stage.secondary_click("file");
    assert!(stage.shows("Copy file path") && !stage.shows("Unfold all"));
}

#[test]
fn the_number_of_lines_around_a_change_is_chosen() {
    let (_fixture, mut stage, id) = with_one_change();
    assert!(!stage.shows("file line 11"));
    let end = stage.find(&id).right_center();
    stage.click_at(end + vec2(18.0, 0.0));
    stage.wait_for("Lines around a change");
    let label = stage.find("Lines around a change");
    let numbers = stage.find_all("3").into_iter();
    let mut number = numbers.filter(|number| (number.center().y - label.center().y).abs() < 8.0);
    let number = number.next_back().expect("the number is in the row");
    stage.click_at(number.center());
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("9");
    stage.key(Modifiers::NONE, Key::Enter);
    let preferences = stage.files.preferences.get();
    assert_eq!(preferences.diff.text.context_lines.get(), 9);
    stage.wait_for("file line 11");
    // The header of the lines names the one before them.
    assert!(stage.find_all("file line 10").is_empty());
}

#[test]
fn the_changes_to_commit_have_options_of_their_own() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "old\n", "Begin");
    fixture.write("file", "new\n");
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("new");
    let button = stage.find("Stash").right_center() + vec2(30.0, 0.0);
    stage.click_at(button);
    stage.wait_for("Two columns");
    stage.click("Two columns");
    let preferences = stage.files.preferences.get();
    assert_eq!(preferences.staging.mode, TextDiffMode::Split);
    assert_eq!(preferences.diff.mode, TextDiffMode::Unified);
}

/// Whether the mark of the keyboard is at the left edge of a line.
fn is_marked(stage: &Stage, line: &str) -> bool {
    let edge = stage.find("one").left() - 114.0;
    let place = pos2(edge + 1.0, stage.find(line).center().y);
    let link = rgb(Theme::dark().ink.link);
    // The mark is narrow, and hides neither the numbers nor the text.
    assert_ne!(stage.colour_at(place + vec2(8.0, 0.0)), link);
    stage.colour_at(place) == link
}

#[test]
fn the_change_that_the_keyboard_is_at_is_marked() {
    let fixture = Fixture::new();
    change_lines(&fixture, &["one"], &[3, 15]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("one after 15");
    assert!(!is_marked(&stage, "one after 03"));
    stage.key(Modifiers::ALT, Key::ArrowDown);
    assert!(is_marked(&stage, "one after 03"));
    assert!(!is_marked(&stage, "one after 15"));
    stage.key(Modifiers::ALT, Key::ArrowDown);
    assert!(is_marked(&stage, "one after 15"));
}

#[test]
fn a_changed_line_ending_is_told() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "one\r\ntwo\n", "Begin");
    fixture.commit_file("file", "one\r\ntwo\r\n", "Change");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("two");
    let remarks = stage.find_all("CRLF");
    assert_eq!(remarks.len(), 1, "{:?}", stage.texts());
}

/// The lines themselves look the same.
#[test]
fn a_difference_that_cannot_be_seen_is_told() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "one two\nend\n", "Begin");
    fixture.commit_file("file", "one\u{a0}two\nend \n", "Change");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("end");
    let count = |remark| stage.find_all(remark).len();
    assert_eq!(count("no-break space"), 1, "{:?}", stage.texts());
    // One in the old version of the first line, and one in the new version of the second.
    let spaces = stage.texts().into_iter().filter(|text| *text == "space");
    assert_eq!(spaces.count(), 2, "{:?}", stage.texts());
}

/// How many pixels of a colour are above the first and the second word of a line.
fn count_above(stage: &Stage, line: &str, colour: Color32) -> [usize; 2] {
    let above = stage.find(line).translate(vec2(0.0, -8.0));
    let ends = [above.left_center(), above.center(), above.right_center()];
    [[ends[0], ends[1]], [ends[1], ends[2]]].map(|[from, to]| {
        let colours = stage.colours_between(from, to).into_iter();
        colours.filter(|found| *found == rgb(colour)).count()
    })
}

#[test]
fn the_part_of_a_line_that_changed_is_marked() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "same old\n", "Begin");
    fixture.commit_file("file", "same new\n", "Change");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("same new");
    let colours = Theme::dark().diff;
    let parts = [
        ("same old", colours.removed_part),
        ("same new", colours.added_part),
    ];
    for (line, colour) in parts {
        assert_eq!(count_above(&stage, line, colour), [0, 0]);
    }
    stage.files.preferences.update(|preferences| {
        preferences.diff.mark_within_lines = true;
    });
    stage.frame();
    stage.frame();
    for (line, colour) in parts {
        let [first, second] = count_above(&stage, line, colour);
        assert!(first < 5 && second > 15, "{line}: {first} {second}");
    }
}

#[test]
fn only_a_fold_has_a_button() {
    let (_fixture, mut stage, id) = with_one_change();
    choose(&mut stage, &id, "Show the whole file");
    stage.wait_for("… and 15 more lines");
    for (line, cursor) in [
        ("file line 01", CursorIcon::PointingHand),
        ("file after 20", CursorIcon::Text),
    ] {
        let place = stage.find(line).left_center() - vec2(12.0, 0.0);
        stage.send(Event::PointerMoved(place));
        stage.frame();
        assert_eq!(stage.screen.cursor, cursor, "{line}");
    }
}

/// The keys lead out of the changes where there is none before.
#[test]
fn the_keyboard_goes_from_the_first_change_to_the_commits() {
    let (_fixture, mut stage, _) = with_one_change();
    stage.key(Modifiers::ALT, Key::ArrowLeft);
    stage.key(Modifiers::ALT, Key::ArrowDown);
    stage.key(Modifiers::ALT, Key::ArrowUp);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.wait_for("file before 20");
    stage.wait_until("the first commit", |stage| !stage.shows("file after 20"));
}

/// What is around it is in sight as well.
#[test]
fn a_change_from_beyond_the_screen_comes_a_third_from_the_top() {
    let fixture = Fixture::new();
    let changed: Vec<_> = (1..=40).step_by(2).collect();
    change_lines(&fixture, &["one", "two"], &changed);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.click("Expand all");
    stage.wait_for("one after 01");
    stage.key(Modifiers::COMMAND | Modifiers::ALT, Key::ArrowDown);
    stage.wait_for("one after 39");
    let height = stage.find("one after 39").center().y;
    assert!((350.0..600.0).contains(&height), "{height}");
}

/// Its header stays at the top while its lines are on screen.
#[test]
fn a_long_file_that_is_closed_halfway_stays_in_sight() {
    let fixture = Fixture::new();
    for name in ["one", "three", "two"] {
        fixture.write(name, format!("{name} line\n").repeat(200));
    }
    fixture.commit("Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.click("Expand all");
    stage.wait_for("one line");
    stage.scroll(-1500.0);
    let header = stage.find("one");
    stage.click("one");
    stage.wait_for("three line");
    assert!(!stage.shows("one line"));
    assert_eq!(stage.find("one"), header);
}

#[test]
fn the_button_for_many_lines_is_beside_what_is_said_about_them() {
    let fixture = Fixture::new();
    fixture.commit_file("large", "line\n".repeat(10_001), "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("10001 lines differ.");
    let (reason, button) = (
        stage.find("10001 lines differ."),
        stage.find("Show the changes"),
    );
    // The frame of the button is wider than what is written on it.
    assert!(reason.right() + 15.0 < button.left(), "{reason} {button}");
}
