use crate::{env::WindowCommand, testing::Stage};
use egui::{Event, Key, Modifiers, Rect, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::TextDiffMode;
use pretty_assertions::assert_eq;
use std::fs;

mod look;

/// Files of 40 lines whose lines `changed` are different after the last commit. Returns the
/// id of that commit.
fn change_lines(fixture: &Fixture, names: &[&str], changed: &[usize]) -> String {
    let content = |name: &str, word: &str| {
        let word = |line: &usize| if changed.contains(line) { word } else { "line" };
        let line = |line| format!("{name} {} {line:02}\n", word(&line));
        (1..=40).map(line).collect::<String>()
    };
    let [_, last] = ["before", "after"].map(|word| {
        for name in names {
            fixture.write(name, content(name, word));
        }
        fixture.commit(word)
    });
    last
}

/// A commit that changed the line 20 of a file, and its id.
fn with_one_change() -> (Fixture, Stage, String) {
    let fixture = Fixture::new();
    let id = change_lines(&fixture, &["file"], &[20]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("file after 20");
    (fixture, stage, id)
}

/// Choose one of the options that are behind the button beside the id of the commit.
fn choose(stage: &mut Stage, id: &str, option: &str) {
    let end = stage.find(id).right_center();
    stage.click_at(end + vec2(18.0, 0.0));
    stage.wait_for(option);
    stage.click(option);
    stage.key(Modifiers::NONE, Key::Escape);
}

#[test]
fn the_rest_of_a_file_is_folded_until_it_is_asked_for() {
    let (_fixture, mut stage, id) = with_one_change();
    assert!(!stage.shows("file line 01"));
    choose(&mut stage, &id, "Show the whole file");
    stage.wait_for("… and 15 more lines");
    assert!(stage.shows("file line 01"));
    assert!(!stage.shows("file line 02"));
    stage.picture("folds");
    let first = stage.find("file line 01").left_center();
    stage.click_at(first - vec2(12.0, 0.0));
    stage.wait_for("file line 02");
    assert!(stage.shows("… and 16 more lines"));
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowUp);
    stage.wait_until("the fold to close", |stage| !stage.shows("file line 02"));
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowDown);
    stage.wait_for("file line 02");
    assert!(!stage.shows("… and 16 more lines"));
}

#[test]
fn the_menu_of_a_file_shows_and_hides_the_rest_of_it() {
    let (_fixture, mut stage, id) = with_one_change();
    choose(&mut stage, &id, "Show the whole file");
    stage.wait_for("… and 15 more lines");
    stage.secondary_click("file");
    stage.click("Unfold all");
    stage.wait_for("file line 02");
    stage.key(Modifiers::NONE, Key::Escape);
    stage.secondary_click("file");
    stage.click("Fold all");
    stage.wait_until("the folds to close", |stage| !stage.shows("file line 02"));
}

#[test]
fn every_file_is_folded_at_once() {
    let fixture = Fixture::new();
    change_lines(&fixture, &["one", "two"], &[20]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowDown);
    stage.wait_for("one after 20");
    stage.wait_for("two after 20");
    stage.key(Modifiers::COMMAND | Modifiers::SHIFT, Key::ArrowUp);
    stage.wait_for("Expand all");
    assert!(!stage.shows("one after 20") && !stage.shows("two after 20"));
}

#[test]
fn the_file_at_the_top_stays_there_when_all_are_opened_and_closed() {
    let fixture = Fixture::new();
    let names: Vec<_> = (10..90).map(|number| format!("file-{number}")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    change_lines(&fixture, &names, &[20]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.scroll(-900.0);
    let first = |stage: &Stage| {
        let shown = names.iter().filter(|name| stage.shows(name));
        shown
            .min_by(|first, second| {
                let top = stage.find(first).top();
                top.total_cmp(&stage.find(second).top())
            })
            .map(|name| (*name).to_owned())
    };
    let before = first(&stage).expect("there is one");
    assert_ne!(before, "file-10");
    for button in ["Expand all", "Collapse all"] {
        stage.click(button);
        stage.finish_jobs();
        stage.frame();
        assert_eq!(first(&stage).as_ref(), Some(&before), "{button}");
    }
}

/// On many keyboards the plus is on the key of the equals sign, and needs Shift.
#[test]
fn the_keys_for_the_zoom_leave_the_files_alone() {
    let fixture = Fixture::new();
    change_lines(&fixture, &["one", "two"], &[20]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    for (modifiers, key, zoom) in [
        (Modifiers::COMMAND | Modifiers::SHIFT, Key::Plus, 1.1),
        (Modifiers::COMMAND | Modifiers::SHIFT, Key::Equals, 1.2),
        (Modifiers::COMMAND, Key::Minus, 1.1),
        (Modifiers::COMMAND, Key::Num0, 1.0),
    ] {
        stage.key(modifiers, key);
        stage.frame();
        assert_eq!(stage.context.zoom_factor(), zoom);
        assert!(!stage.shows("one after 20"));
    }
}

#[test]
fn an_option_is_kept_in_the_preferences() {
    let (_fixture, mut stage, id) = with_one_change();
    choose(&mut stage, &id, "Two columns");
    stage.wait_until("both sides", |stage| {
        let middle = stage.find("file before 20").center().x;
        middle + 100.0 < stage.find("file after 20").center().x
    });
    choose(&mut stage, &id, "Wrap long lines");
    let preferences = stage.files.preferences.get();
    assert!(preferences.diff.text.wrap);
    assert!(!preferences.diff.show_whole_file);
}

/// The old line takes more rows than the new one.
#[test]
fn a_column_is_copied_without_the_room_beside_the_lines_of_the_other() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "one\ngone\ngone too\n\ntwo\n", "before");
    fixture.commit_file("file", "one\n\ntwo\n", "after");
    let mut stage = Stage::open(&fixture);
    stage.files.preferences.update(|preferences| {
        preferences.diff.mode = TextDiffMode::Split;
    });
    stage.wait_until("both sides", |stage| stage.find_all("two").len() == 2);
    let right = |stage: &Stage, text: &str| {
        let mut found = stage.find_all(text);
        found.sort_by(|one, other| one.left().total_cmp(&other.left()));
        *found.last().expect("the text is there")
    };
    let (first, last) = (right(&stage, "one"), right(&stage, "two"));
    stage.drag(first.left_center(), last.right_center() + vec2(9.0, 0.0));
    stage.send(Event::Copy);
    assert_eq!(stage.copied.as_deref(), Some("one\n\ntwo"));
}

#[test]
fn two_columns_stay_side_by_side_when_a_line_is_wrapped() {
    let fixture = Fixture::new();
    fixture.commit_file(
        "file",
        format!("first {}\nend\n", "old ".repeat(100)),
        "Begin",
    );
    fixture.commit_file("file", "first new\nend\n", "Change");
    let mut stage = Stage::open(&fixture);
    stage.files.preferences.update(|preferences| {
        preferences.diff.mode = TextDiffMode::Split;
        preferences.diff.text.wrap = true;
    });
    stage.wait_until("several lines of old words", |stage| {
        let texts = stage.texts();
        texts.iter().filter(|text| text.contains("old old")).count() > 2
    });
    stage.picture("wrapped");
    let first = stage.find("first new");
    let tops: Vec<_> = stage.find_all("end").iter().map(Rect::top).collect();
    assert_eq!(tops.len(), 2);
    assert_eq!(tops.first(), tops.last());
    let fourth = first.top() + 3.0 * first.height();
    assert!(tops.iter().all(|top| *top > fourth));
}

#[test]
fn the_keyboard_goes_from_change_to_change() {
    let fixture = Fixture::new();
    change_lines(&fixture, &["one", "two"], &[5, 30]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.key(Modifiers::ALT, Key::ArrowDown);
    stage.wait_for("one after 05");
    assert!(!stage.shows("two after 05"));
    for _ in 0..2 {
        stage.key(Modifiers::ALT, Key::ArrowDown);
    }
    stage.wait_for("two after 05");
    stage.picture("steps");
}

/// The files are longer than the screen, so that one end of a file hides the other.
#[test]
fn the_keyboard_goes_back_and_to_the_ends_of_a_file() {
    let fixture = Fixture::new();
    let changed: Vec<_> = (1..=40).step_by(2).collect();
    change_lines(&fixture, &["one", "two"], &changed);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    let (first, last) = ("one after 01", "one after 39");
    let ends = Modifiers::COMMAND | Modifiers::ALT;
    stage.key(ends, Key::ArrowDown);
    stage.wait_for(last);
    assert!(!stage.shows(first));
    stage.key(ends, Key::ArrowUp);
    stage.wait_for(first);
    assert!(!stage.shows(last));
    stage.key(ends, Key::ArrowDown);
    for _ in 0..2 {
        stage.key(Modifiers::ALT, Key::ArrowDown);
    }
    stage.wait_for("two after 03");
    for _ in 0..2 {
        stage.key(Modifiers::ALT, Key::ArrowUp);
    }
    stage.wait_for(last);
    assert!(!stage.shows(first));
    for _ in 1..changed.len() {
        stage.key(Modifiers::ALT, Key::ArrowUp);
    }
    stage.wait_for(first);
}

#[test]
fn a_step_waits_for_the_one_before_it() {
    let fixture = Fixture::new();
    change_lines(&fixture, &["one", "two"], &[5, 30]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    let jobs = stage.hold_jobs();
    for _ in 0..3 {
        stage.key(Modifiers::ALT, Key::ArrowDown);
    }
    stage.wait_for("Loading");
    drop(jobs);
    stage.wait_for("two after 05");
}

#[test]
fn a_file_that_is_closed_while_it_is_read_is_not_gone_to() {
    let fixture = Fixture::new();
    change_lines(&fixture, &["one", "two"], &[5]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    let jobs = stage.hold_jobs();
    stage.key(Modifiers::ALT, Key::ArrowDown);
    stage.wait_for("Loading");
    stage.click("one");
    stage.key(Modifiers::ALT, Key::ArrowDown);
    drop(jobs);
    stage.wait_for("one after 05");
}

#[test]
fn a_file_is_found_in_the_working_directory() {
    let fixture = Fixture::new();
    fixture.commit_file("directory/name", "text\n", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("directory/name");
    let path = fixture.path().join("directory/name");
    stage.secondary_click("directory/name");
    stage.click("Copy file path");
    stage.wait_until("the path to be copied", |stage| stage.copied.is_some());
    assert_eq!(stage.copied.as_deref(), path.to_str());
    for (label, command) in [
        ("Open file", WindowCommand::OpenFile(path.clone())),
        ("Open containing folder", WindowCommand::ShowFile(path)),
    ] {
        stage.secondary_click("directory/name");
        stage.click(label);
        stage.wait_until(label, |stage| stage.commands.contains(&command));
    }
}

#[test]
fn a_bare_repository_has_no_file_to_open() {
    let fixture = Fixture::new();
    fixture.commit_file("directory/name", "text\n", "Begin");
    fixture.git(["config", "core.bare", "true"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("directory/name");
    stage.secondary_click("directory/name");
    assert!(stage.shows("Open this version"));
    assert!(!stage.shows("Open file") && !stage.shows("Open containing folder"));
    stage.click("Copy file path");
    stage.wait_until("the path to be copied", |stage| stage.copied.is_some());
    assert_eq!(stage.copied.as_deref(), Some("directory/name"));
}

#[test]
fn a_new_mode_is_told_beside_the_lines_that_changed() {
    let fixture = Fixture::new();
    fixture.commit_file("script", "run\n", "Begin");
    fixture.write("script", "walk\n");
    fixture.git(["add", "script"]);
    fixture.git(["update-index", "--chmod=+x", "script"]);
    fixture.git(["commit", "--quiet", "--message", "Change"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("walk");
    assert!(stage.shows("script (100644 → 100755)"));
}

/// Its content is missing, as in a clone that was made without it.
#[test]
fn a_file_that_cannot_be_read_says_why_and_the_next_one_is_shown() {
    let fixture = Fixture::new();
    change_lines(&fixture, &["one", "two"], &[20]);
    let id = fixture.git(["rev-parse", "HEAD:one"]);
    let (directory, name) = id.trim().split_at_checked(2).expect("an id");
    let object = format!(".git/objects/{directory}/{name}");
    fs::remove_file(fixture.join(&object)).expect("remove the content");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.key(Modifiers::ALT, Key::ArrowDown);
    stage.wait_until("the reason", |stage| {
        stage.texts().iter().any(|text| text.contains(id.trim()))
    });
    assert!(!stage.shows("two after 20"));
    stage.key(Modifiers::ALT, Key::ArrowDown);
    stage.wait_for("two after 20");
}

#[test]
fn a_file_with_very_many_changes_is_shown_when_asked_for() {
    let fixture = Fixture::new();
    fixture.commit("Begin");
    let lines: String = (1..=10_001)
        .map(|line| format!("line {line:05}\n"))
        .collect();
    fixture.write("large", lines);
    fixture.write("binary", "\0");
    fixture.write("small", "short\n");
    fixture.commit("Add some files");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("large");
    stage.click("binary");
    stage.wait_for("Binary file");
    assert!(!stage.shows("Show the changes"));
    stage.click("large");
    stage.wait_for("10001 lines differ.");
    stage.click("small");
    stage.wait_for("short");
    stage.picture("held-back");
    assert!(!stage.shows("line 00001"));
    stage.click("Show the changes");
    stage.wait_for("line 00001");
    assert!(!stage.shows("Show the changes"));
}

/// Files in the same directory differ at the end of their paths.
#[test]
fn a_long_path_is_cut_in_its_middle() {
    let fixture = Fixture::new();
    let long = "directory-with-a-name/".repeat(8);
    let content = "one\ntwo\nthree\nfour\n";
    fixture.commit_file(format!("{long}old.txt"), content, "Begin");
    fixture.git(["mv", &format!("{long}old.txt"), &format!("{long}new.txt")]);
    fixture.git(["commit", "--quiet", "--message=Move a file"]);
    fixture.commit_file(format!("{long}last.txt"), "", "Add a file");
    let mut stage = Stage::open(&fixture);
    let named = |stage: &Stage, ends: &[&str]| {
        let texts = stage.texts();
        let found = texts
            .iter()
            .find(|text| ends.iter().all(|end| text.contains(end)));
        found.map(|text| (*text).to_owned())
    };
    stage.wait_until("the end of the path", |stage| {
        named(stage, &["directory", "…", "/last.txt"]).is_some()
    });
    stage.click("Move a file");
    stage.wait_until("the ends of both paths", |stage| {
        named(stage, &["/new.txt <- directory", "/old.txt"]).is_some()
    });
    stage.picture("long-paths");
}
