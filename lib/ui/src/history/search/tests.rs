use crate::{
    history::tests::{brightest, fixture, opened},
    theme::Theme,
};
use egui::{Key, Modifiers, vec2};
use pretty_assertions::assert_eq;

#[test]
fn a_search_goes_from_match_to_match() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND, Key::F);
    stage.write("first");
    stage.wait_for("1 of 2");
    stage.picture("search");
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("2 of 2"));
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("1 of 2"));
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("1 of 2"));
}

#[test]
fn a_search_starts_with_what_is_typed() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.write(" ");
    assert!(!stage.shows("Filter…"));
    stage.write("s");
    stage.write("ide");
    stage.wait_for("1 of 1");
    assert!(stage.shows("side"));
}

#[test]
fn nothing_is_searched_behind_a_dialog() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND, Key::Questionmark);
    stage.wait_for("Keyboard shortcuts");
    stage.write("s");
    stage.key(Modifiers::COMMAND, Key::F);
    stage.key(Modifiers::NONE, Key::Escape);
    stage.wait_until("the dialog to close", |stage| {
        !stage.shows("Keyboard shortcuts")
    });
    assert!(!stage.shows("Filter…"));
}

#[test]
fn the_buttons_of_the_search_bar_go_from_match_to_match() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.write("first");
    stage.wait_for("1 of 2");
    let filter = stage.find("Filter…").left_center();
    stage.click_at(filter - vec2(26.0, 0.0));
    assert!(stage.shows("2 of 2"));
    stage.click_at(filter - vec2(56.0, 0.0));
    assert!(stage.shows("1 of 2"));
}

#[test]
fn the_buttons_between_matches_are_pale_without_a_match() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let ink = Theme::dark().ink.text.r();
    for (letters, summary, can_step) in [("first", "1 of 2", true), ("zzz", "No commit", false)] {
        stage.write(letters);
        stage.wait_for(summary);
        let filter = stage.find("Filter…").left_center();
        for distance in [26.0, 56.0] {
            let button = filter - vec2(distance, 0.0);
            let shade = brightest(&stage, button);
            assert_eq!(shade > ink / 2, can_step, "{letters}: {shade}");
        }
    }
}
