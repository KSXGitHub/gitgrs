use crate::{WindowCommand, testing::Stage};
use egui::{Color32, Key, Modifiers, pos2};
use gitgrs_settings::{
    Activity, Column, DefaultSelection, Orientation, Preferences, RefOrder, TextDiffMode,
    ThemeChoice,
};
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
fn a_column_is_moved_with_the_arrows_beside_it() {
    let mut stage = shown("General");
    let click_beside = |stage: &mut Stage, column: &str, distance: f32| {
        let label = stage.find(column);
        stage.click_at(pos2(label.left() + distance, label.center().y));
    };
    let (up, down) = (258.0, 306.0);
    click_beside(&mut stage, "Committer date", up);
    click_beside(&mut stage, "Subject", down);
    assert_eq!(
        preferences(&stage).general.columns,
        [
            Column::CommitterDate,
            Column::Subject,
            Column::CommitterName
        ],
    );
    assert!(
        stage.shows("Author e-mail"),
        "the hidden ones are listed too",
    );
}

#[test]
fn the_chosen_page_is_marked() {
    let mut stage = shown("General");
    let colour = |stage: &Stage, tab: &str| {
        let label = stage.find_all(tab)[0];
        stage.colour_at(pos2(label.left() - 10.0, label.center().y))
    };
    let mut accent = Color32::TRANSPARENT;
    stage.act(|env| accent = env.theme.surface.accent);
    let accent = [accent.r(), accent.g(), accent.b()];
    for (marked, other) in [("General", "Diff"), ("Diff", "General")] {
        stage.click(marked);
        stage.wait_for_rest();
        assert_eq!(colour(&stage, marked), accent);
        assert_ne!(colour(&stage, other), accent);
    }
}

#[test]
fn a_line_ends_as_early_as_the_slider_says() {
    let mut stage = shown("History");
    let middle = stage.find("Early").center();
    for (left, patience) in [
        (stage.find("Late").left() - 12.0, 4),
        (stage.find("Early").right() + 12.0, 0),
    ] {
        stage.click_at(pos2(left, middle.y));
        let history = preferences(&stage).history.clone();
        assert_eq!(history.collapse_patience.get(), patience);
    }
}

#[test]
fn the_syntax_is_shown_in_the_chosen_scheme() {
    let mut stage = shown("Interface");
    stage.scroll(-2000.0);
    stage.wait_for("Say hello");
    let paper = |stage: &Stage| {
        let sample = stage.find("Say hello");
        stage.colour_at(pos2(sample.left() - 5.0, sample.center().y))
    };
    let before = paper(&stage);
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
    assert_ne!(paper(&stage), before);
    stage.click("Colour the syntax of files");
    assert!(!preferences(&stage).interface.highlight_syntax);
}

#[test]
fn the_window_system_is_chosen_for_the_next_start() {
    let mut stage = shown("Interface");
    stage.scroll(-2000.0);
    stage.wait_for("This takes effect when gitgrs is restarted.");
    let choice = "Use Wayland rather than X11 where the desktop offers both";
    for is_preferred in [true, false] {
        stage.click(choice);
        assert_eq!(preferences(&stage).general.prefer_wayland, is_preferred);
    }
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

type Flag = fn(&Preferences) -> bool;

const GENERAL: &[(&str, Flag)] = &[
    ("Check out a branch after creating it", |all| {
        all.general.check_out_created_branch
    }),
    ("Show the names of the columns", |all| {
        all.general.show_column_headers
    }),
];
const INTERFACE: &[(&str, Flag)] = &[
    (
        "Fetch the pictures of authors from Gravatar, GitHub, GitLab and Codeberg",
        |all| all.interface.use_gravatar,
    ),
    ("Notice what other programs do to the repository", |all| {
        all.interface.watch_repository
    }),
];
const HISTORY: &[(&str, Flag)] = &[
    (
        "Show the upstream of a selected branch along with it",
        |all| all.history.show_upstream,
    ),
    ("Group branches by prefix, such as “fix/”", |all| {
        all.history.group_branches
    }),
    ("Hide refs that are neither a branch nor a tag", |all| {
        all.history.hide_unknown_refs
    }),
    ("Keep the current branch in the first lane", |all| {
        all.history.mainline_head
    }),
    ("End the line to a parent that is far away", |all| {
        all.history.collapse_lanes
    }),
];
const COMMIT: &[(&str, Flag)] = &[
    ("Mark what is too long for the subject", |all| {
        all.commit.subject_margin.is_shown
    }),
    ("Mark what is too long for the other lines", |all| {
        all.commit.body_margin.is_shown
    }),
];
const DIFF: &[(&str, Flag)] = &[
    ("Ignore changes of white space", |all| {
        all.diff.ignore_whitespace
    }),
    ("Show the whole file", |all| all.diff.show_whole_file),
    ("Wrap long lines", |all| all.diff.text.wrap),
];

/// Each box changes what it names, and a second click takes that back.
#[test]
fn every_box_is_for_one_preference() {
    let mut stage = shown("General");
    let before = preferences(&stage);
    for (tab, boxes) in [
        ("General", GENERAL),
        ("Interface", INTERFACE),
        ("History", HISTORY),
        ("Commit", COMMIT),
        ("Diff", DIFF),
    ] {
        stage.click(tab);
        for (label, flag) in boxes {
            stage.click(label);
            assert_ne!(flag(&preferences(&stage)), flag(&before), "{label}");
            stage.click(label);
            assert_eq!(preferences(&stage), before, "{label}");
        }
    }
}

#[test]
fn every_choice_is_kept() {
    let mut stage = shown("Interface");
    stage.click("Under the list of commits");
    stage.click_last("Commit");
    stage.click("History");
    stage.click("By name");
    stage.click("Diff");
    stage.click_last("Side by side");
    stage.click_last("Wrap long lines");
    let preferences = preferences(&stage);
    let interface = &preferences.interface;
    assert_eq!(interface.orientation, Orientation::Vertical);
    assert_eq!(interface.start_with, Activity::Commit);
    assert_eq!(preferences.history.ref_order, RefOrder::Name);
    assert_eq!(preferences.diff.mode, TextDiffMode::Unified);
    assert_eq!(preferences.staging.mode, TextDiffMode::Split);
    assert!(!preferences.diff.text.wrap && preferences.staging.text.wrap);
}

/// Write a number into the field left of a label.
fn write_before(stage: &mut Stage, label: &str, number: &str) {
    let label = stage.find(label);
    stage.click_at(pos2(label.left() - 25.0, label.center().y));
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write(number);
    stage.key(Modifiers::NONE, Key::Enter);
}

#[test]
fn every_number_is_kept() {
    let mut stage = shown("Interface");
    write_before(&mut stage, "Size in points", "14");
    stage.click("Commit");
    write_before(&mut stage, "days at most", "9");
    stage.click("Diff");
    write_before(&mut stage, "unchanged lines around a change", "7");
    write_before(&mut stage, "columns for a tab", "3");
    let preferences = preferences(&stage);
    assert_eq!(preferences.interface.monospace_size.get(), 14);
    assert_eq!(preferences.commit.message_days.get(), 9);
    let text = preferences.diff.text;
    assert_eq!((text.context_lines.get(), text.tab_width.get()), (7, 3));
}

#[test]
fn each_theme_has_a_scheme_of_its_own() {
    let mut stage = shown("Interface");
    let before = preferences(&stage).interface.clone();
    stage.click(&before.light_scheme);
    stage.wait_for("InspiredGitHub");
    assert!(!stage.shows("Dracula"), "it is dark");
    stage.click("InspiredGitHub");
    let after = preferences(&stage).interface.clone();
    assert_eq!(after.light_scheme, "InspiredGitHub");
    assert_eq!(after.dark_scheme, before.dark_scheme);
}

#[test]
fn a_system_without_a_fitting_font_says_so() {
    let mut stage = shown("Interface");
    stage.click("Use another font than the desktop does for text of a fixed width");
    stage.app.offer_text_fonts(&stage.context, Vec::new());
    stage.wait_for("No font is installed");
    stage.click("Use another font than the desktop does for text of a fixed width");
    assert_eq!(preferences(&stage).interface.monospace_font, None);
}

#[test]
fn a_predefined_date_format_takes_the_place_of_another() {
    let mut stage = shown("Commit");
    stage.click("Another format");
    let pattern = preferences(&stage).commit.date_format.clone();
    stage.click(&pattern);
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write(" %n");
    stage.wait_for("nothing would be shown");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("year %Y");
    stage.click("One of these formats");
    assert_eq!(preferences(&stage).commit.date_format, pattern);
}

#[test]
fn a_date_format_is_chosen_by_what_it_looks_like() {
    let mut stage = shown("Commit");
    // The examples show the time of the test.
    let click_date = |stage: &mut Stage, length: usize| {
        let texts = stage.texts().into_iter();
        let is_date = |text: &&str| text.len() == length && text.starts_with("20");
        let date = texts.filter(is_date).map(str::to_owned).next();
        stage.click(&date.expect("a date"));
    };
    click_date(&mut stage, "2026-03-04T05:06+0700".len());
    stage.settled_picture("date-formats");
    click_date(&mut stage, "2026-03-04".len());
    assert_eq!(preferences(&stage).commit.date_format, "%Y-%m-%d");
}
