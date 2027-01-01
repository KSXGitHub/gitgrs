use super::{Look, cut, margins};
use crate::testing::Stage;
use egui::{Color32, FontId, Key, Modifiers};
use gitgrs_fixture::Fixture;
use gitgrs_settings::CommitPreferences;
use pretty_assertions::assert_eq;

#[test]
fn every_byte_is_in_one_part() {
    let parts = cut(10, &[2..4, 9..10]);
    assert_eq!(
        parts,
        [(0..2, false), (2..4, true), (4..9, false), (9..10, true)],
    );
    assert_eq!(cut(0, &[]), []);
}

/// What is marked as too long.
fn marked(text: &str, preferences: &CommitPreferences) -> Vec<String> {
    let look = Look {
        font: FontId::monospace(10.0),
        ink: Color32::WHITE,
        excess: Color32::RED,
        on_excess: Color32::BLACK,
        margins: margins(preferences),
    };
    let job = look.lay_out(text, 1000.0);
    let sections = job.sections.iter();
    let marked = sections.filter(|section| section.format.background == look.excess);
    let ranges = marked.map(|section| section.byte_range.clone());
    ranges
        .map(|range| {
            text.get(range.start.0..range.end.0)
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

#[test]
fn the_preferences_say_what_is_too_long() {
    let text = format!("{}S\n\n{}B", "s".repeat(50), "b".repeat(72));
    let mut preferences = CommitPreferences::default();
    assert_eq!(marked(&text, &preferences), ["S", "B"]);
    preferences.show_markup = false;
    assert_eq!(marked(&text, &preferences), [""; 0]);
    preferences.show_markup = true;
    preferences.subject_margin.is_shown = false;
    assert_eq!(marked(&text, &preferences), ["B"]);
    preferences.body_margin.is_shown = false;
    assert_eq!(marked(&text, &preferences), [""; 0]);
}

/// There is no bold font, so that a bold text is drawn twice.
#[test]
fn the_subject_is_bold_if_the_preferences_ask_for_markup() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "1", "Begin");
    fixture.write("file", "2");
    fixture.git(["add", "file"]);
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("Staged (1)");
    stage.key(Modifiers::COMMAND, Key::Enter);
    stage.wait_for("Commit message");
    stage.write("Go on");
    assert_eq!(stage.find_all("Go on").len(), 2);
    let preferences = &stage.files.preferences;
    preferences.update(|preferences| preferences.commit.show_markup = false);
    stage.frame();
    assert_eq!(stage.find_all("Go on").len(), 1);
}
