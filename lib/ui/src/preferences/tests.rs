use crate::{WindowCommand, testing::Stage};
use egui::{Key, Modifiers, pos2};
use gitgrs_settings::{Activity, Column, DefaultSelection, Preferences, TextDiffMode, ThemeChoice};
use pretty_assertions::assert_eq;
use std::sync::Arc;

fn shown(tab: &str) -> Stage {
    let mut stage = Stage::with_home();
    stage.key(Modifiers::COMMAND, Key::Comma);
    stage.wait_for("Preferences");
    stage.click(tab);
    stage
}

fn preferences(stage: &Stage) -> Arc<Preferences> {
    stage.files.preferences.get()
}

#[test]
fn a_change_takes_effect_at_once_and_is_kept() {
    let mut stage = shown("Interface");
    stage.click("Light");
    stage.frame();
    stage.settled_picture("preferences-light");
    assert_eq!(preferences(&stage).interface.theme, ThemeChoice::Light);
    stage.click("Dark");
    stage.click("Commit");
    stage.wait_until("the file", |stage| stage.files.is_saved());
    let interface = &preferences(&stage).interface;
    assert_eq!(interface.theme, ThemeChoice::Dark);
}

#[test]
fn columns_are_hidden_and_moved() {
    let mut stage = shown("General");
    stage.settled_picture("preferences-general");
    stage.click("Committer name");
    assert_eq!(
        preferences(&stage).general.columns,
        [Column::Subject, Column::CommitterDate],
    );
    stage.click("Show the names of the columns");
    assert!(preferences(&stage).general.show_column_headers);
}

#[test]
fn the_syntax_is_shown_in_the_chosen_scheme() {
    let mut stage = shown("Interface");
    stage.scroll(-2000.0);
    stage.wait_for("Say hello");
    stage.click("OneHalfDark");
    stage.wait_for("Catppuccin Frappe");
    stage.settled_picture("schemes");
    stage.click("Catppuccin Frappe");
    assert_eq!(
        preferences(&stage).interface.dark_scheme,
        "Catppuccin Frappe",
    );
    stage.wait_for("Say hello");
    stage.settled_picture("preferences-interface");
    stage.click("Colour the syntax of files");
    assert!(!preferences(&stage).interface.highlight_syntax);
}

#[test]
fn every_page_changes_its_preferences() {
    let mut stage = shown("History");
    stage.settled_picture("preferences-history");
    stage.click("All branches");
    stage.click("Order them by topology rather than by date");
    stage.click("Diff");
    stage.settled_picture("preferences-diff");
    stage.click("Side by side");
    stage.click("Mark what changed within a line");
    let preferences = preferences(&stage);
    assert_eq!(
        preferences.history.default_selection,
        DefaultSelection::AllBranches,
    );
    assert!(preferences.history.topological_order);
    assert_eq!(preferences.diff.mode, TextDiffMode::Split);
    assert!(preferences.diff.mark_within_lines);
    assert_eq!(preferences.interface.start_with, Activity::History);
}

#[test]
fn a_number_is_typed_and_kept_within_its_bounds() {
    let mut stage = shown("Commit");
    let label = stage.find("messages at most");
    stage.click_at(pos2(label.left() - 25.0, label.center().y));
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("400");
    stage.key(Modifiers::NONE, Key::Enter);
    assert_eq!(preferences(&stage).commit.message_count.get(), 100);
}

#[test]
fn a_date_format_is_tried_before_it_is_kept() {
    let mut stage = shown("Commit");
    let before = preferences(&stage).commit.date_format.clone();
    stage.click("Another format");
    stage.settled_picture("preferences-commit");
    stage.click("%Y-%m-%dT%R%z");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("%");
    stage.wait_for("This is no format for a date");
    stage.settled_picture("bad-date-format");
    assert_eq!(preferences(&stage).commit.date_format, before);
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("year %Y");
    stage.wait_for("It is now year 2");
    assert_eq!(preferences(&stage).commit.date_format, "year %Y");
}

#[test]
fn the_font_is_chosen_from_the_installed_ones() {
    let mut stage = shown("Interface");
    assert!(stage.commands.contains(&WindowCommand::ListTextFonts));
    stage.scroll(-250.0);
    stage.click("Use another font than the desktop does for text of a fixed width");
    let families = ["Hack", "Some Mono"].map(str::to_owned).to_vec();
    stage.app.offer_text_fonts(&stage.context, families);
    stage.wait_for("Choose a font");
    stage.click("Choose a font");
    stage.wait_for("Some Mono");
    stage.settled_picture("font-list");
    stage.click("Some Mono");
    let chosen = preferences(&stage).interface.monospace_font.clone();
    assert_eq!(chosen.as_deref(), Some("Some Mono"));
    let problem = Some("It is broken.".to_owned());
    stage.app.judge_text_font(&stage.context, problem);
    stage.wait_for("It is broken.");
    stage.settled_picture("font-problem");
    stage.app.judge_text_font(&stage.context, None);
    stage.frame();
    assert!(!stage.shows("It is broken."));
}

#[test]
fn the_markup_of_a_message_can_be_turned_off() {
    let mut stage = shown("Commit");
    stage.settled_picture("preferences-commit");
    stage.click("Show markup");
    assert!(!preferences(&stage).commit.show_markup);
}

#[test]
fn a_dictionary_is_chosen_among_those_that_are_there() {
    let mut stage = Stage::with_home();
    for name in ["en_US", "vi_VN"] {
        stage.add_dictionary(name, "1\na\n");
    }
    stage.key(Modifiers::COMMAND, Key::Comma);
    stage.wait_for("Preferences");
    stage.click("Commit");
    stage.wait_for("The language of the desktop");
    stage.click("The language of the desktop");
    stage.wait_for("vi_VN");
    stage.click("vi_VN");
    let chosen = preferences(&stage).commit.spelling_language.clone();
    assert_eq!(chosen.as_deref(), Some("vi_VN"));
    stage.frame();
    stage.settled_picture("preferences-spelling");
    stage.click("Check the spelling");
    assert!(!preferences(&stage).commit.check_spelling);
}

#[test]
fn a_system_without_a_dictionary_is_told_where_one_belongs() {
    let mut stage = shown("Commit");
    stage.wait_for("No dictionary is installed");
    stage.settled_picture("preferences-no-dictionary");
    let directory = stage.home.join("dictionaries");
    assert!(stage.shows(&directory.display().to_string()));
}
