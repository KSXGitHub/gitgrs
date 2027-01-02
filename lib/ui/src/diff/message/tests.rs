use crate::testing::Stage;
use egui::{Event, Key, Modifiers, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::Orientation;
use pretty_assertions::assert_eq;
use std::time::{Duration, Instant};

const FOLDED: &str = "Show all 45 lines of the message";
const WHOLE: &str = "Show less of the message";

/// A commit with a message of some numbered lines.
fn commit(fixture: &Fixture, subject: &str, lines: usize) -> String {
    let lines: Vec<_> = (1..=lines)
        .map(|line| format!("{subject} {line:02}"))
        .collect();
    let message = format!("{subject}\n\n{}", lines.join("\n"));
    fixture.commit_file(format!("{subject}.txt"), "1\n", &message)
}

/// Open a repository whose last commits have messages of 45, 8 and 45 lines.
fn opened() -> (Fixture, Stage) {
    let fixture = Fixture::new();
    commit(&fixture, "first", 45);
    commit(&fixture, "short", 8);
    commit(&fixture, "last", 45);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("last.txt");
    (fixture, stage)
}

fn is_whole(stage: &Stage) -> bool {
    stage.files.preferences.get().diff.show_whole_message
}

/// Turn the wheel over the message and the files.
fn scroll(stage: &mut Stage, points: f32) {
    stage.scroll_at(pos2(500.0, 500.0), points);
}

#[test]
fn a_long_message_leaves_the_files_in_sight() {
    let (_fixture, mut stage) = opened();
    stage.settled_picture("message-folded");
    assert!(stage.shows(FOLDED) && stage.shows("last 05"));
    assert!(!stage.shows("last 06"));
    let place = stage.find(FOLDED);
    stage.click(FOLDED);
    stage.wait_for("last 38");
    stage.settled_picture("message-whole");
    assert!(is_whole(&stage) && !stage.shows("last.txt"));
    assert_eq!(stage.find(WHOLE).left_top(), place.left_top());
}

#[test]
fn a_short_message_is_whole_and_has_no_header() {
    let (_fixture, mut stage) = opened();
    for is_whole in [false, true] {
        let preferences = &stage.files.preferences;
        preferences.update(move |preferences| preferences.diff.show_whole_message = is_whole);
        stage.click_last("short");
        stage.wait_for("short.txt");
        assert!(stage.shows("short 08"));
        assert!(!stage.shows("Show all") && !stage.shows(WHOLE));
        stage.click_last("last");
        stage.wait_for("last 05");
    }
}

/// The header stays at the top while the lines under it are scrolled.
#[test]
fn a_message_is_folded_from_any_of_its_lines() {
    let (_fixture, mut stage) = opened();
    stage.click(FOLDED);
    stage.wait_for("last 38");
    let place = stage.find(WHOLE);
    scroll(&mut stage, -400.0);
    assert!(stage.shows("last 45") && !stage.shows("last 03"));
    assert_eq!(stage.find(WHOLE), place);
    stage.click(WHOLE);
    stage.wait_for(FOLDED);
    assert_eq!(stage.find(FOLDED).left_top(), place.left_top());
    assert!(stage.shows("last 01") && stage.shows("last.txt"));
}

#[test]
fn the_choice_is_for_every_commit() {
    let (_fixture, mut stage) = opened();
    stage.click_last("last");
    stage.click(FOLDED);
    stage.wait_for("last 38");
    scroll(&mut stage, -400.0);
    for _ in 0..2 {
        stage.key(Modifiers::NONE, Key::ArrowDown);
    }
    stage.wait_for("first 38");
    assert!(stage.shows("first 01") && stage.shows(WHOLE));
    stage.click(WHOLE);
    stage.wait_for("first.txt");
    for _ in 0..2 {
        stage.key(Modifiers::NONE, Key::ArrowUp);
    }
    stage.wait_for("last.txt");
    assert!(stage.shows(FOLDED));
}

#[test]
fn the_file_at_the_top_stays_there_when_the_message_changes_its_height() {
    let fixture = Fixture::new();
    for number in 10..70 {
        fixture.write(format!("file-{number}"), "1\n");
    }
    commit(&fixture, "last", 45);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    scroll(&mut stage, -900.0);
    let shown = |stage: &Stage| {
        let names = (10..70).map(|number| format!("file-{number}"));
        names.filter(|name| stage.shows(name)).nth(1)
    };
    let before = shown(&stage).expect("there are files");
    for is_whole in [true, false] {
        let preferences = &stage.files.preferences;
        preferences.update(move |preferences| preferences.diff.show_whole_message = is_whole);
        stage.frame();
        stage.frame();
        assert!(stage.shows(&before), "{before}, {is_whole}");
        assert!(!stage.shows("last 05"));
    }
}

#[test]
fn the_keyboard_folds_a_message() {
    let (_fixture, mut stage) = opened();
    stage.key(Modifiers::ALT, Key::ArrowRight);
    stage.key(Modifiers::NONE, Key::Tab);
    for (key, is_folded) in [(Key::Space, true), (Key::Enter, false)] {
        stage.picture("message-focus");
        stage.key(Modifiers::NONE, key);
        stage.frame();
        assert_eq!(is_whole(&stage), is_folded);
    }
}

#[test]
fn a_match_below_the_fold_is_announced_and_shown() {
    let fixture = Fixture::new();
    let lines = |word: &str| {
        let line = |line| {
            if line == 32 {
                word.to_owned()
            } else {
                format!("line {line:02}")
            }
        };
        (1..=60).map(line).collect::<Vec<_>>().join("\n")
    };
    fixture.commit_file("one", "1\n", &format!("Begin\n\n{}", lines("Xin Chào")));
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Show all 60 lines of the message");
    stage.key(Modifiers::COMMAND, Key::F);
    stage.write("line 03");
    stage.finish_jobs();
    stage.frame();
    assert!(stage.shows("Show all 60 lines of the message"));
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("chao");
    let title = "Show all 60 lines of the message (match on line 32)";
    stage.wait_for(title);
    stage.settled_picture("message-match");
    stage.click(title);
    stage.wait_for("Xin Chào");
    assert!(stage.shows("line 29") && !stage.shows("line 20"));
}

#[test]
fn only_what_is_in_sight_is_selected() {
    let (_fixture, mut stage) = opened();
    let (first, file) = (stage.find("last 04"), stage.find("last.txt"));
    stage.drag(first.left_center() + vec2(1.0, 0.0), file.center());
    stage.send(Event::Copy);
    assert_eq!(stage.copied.take().as_deref(), Some("last 04\nlast 05"));
    stage.click(FOLDED);
    stage.wait_for("last 30");
    stage.drag(
        stage.find("last 02").left_center() + vec2(1.0, 0.0),
        stage.find("last 30").right_center() - vec2(1.0, 0.0),
    );
    stage.click(WHOLE);
    stage.wait_for(FOLDED);
    stage.send(Event::Copy);
    let copied = stage.copied.take().expect("something is copied");
    assert_eq!(copied.lines().count(), 29);
}

/// The lines are those on the screen, so that one line of the message can be too long.
#[test]
fn a_message_in_one_huge_line_is_folded() {
    let fixture = Fixture::new();
    fixture.write(
        "message",
        format!("Subject\n\n{}", "word ".repeat(2_000_000)),
    );
    fixture.git(["commit", "--quiet", "--allow-empty", "-F", "message"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Show all");
    let texts = stage.texts().into_iter();
    assert_eq!(texts.filter(|text| text.starts_with("word")).count(), 5);
    let start = Instant::now();
    for _ in 0..20 {
        stage.frame();
    }
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn a_low_or_narrow_pane_can_be_scrolled_to_the_files() {
    let (_fixture, mut stage) = opened();
    for (orientation, size) in [
        (Orientation::Vertical, vec2(1366.0, 500.0)),
        (Orientation::Horizontal, vec2(640.0, 400.0)),
    ] {
        stage.screen.size = size;
        let preferences = &stage.files.preferences;
        preferences.update(move |preferences| preferences.interface.orientation = orientation);
        stage.wait_for("Show all");
        stage.frame();
        let place = stage.find("Show all").left_center() + vec2(5.0, 10.0);
        stage.picture(&format!("message-{orientation:?}"));
        stage.scroll_at(place, -300.0);
        assert!(stage.shows("last.txt"), "{orientation:?}");
        stage.scroll_at(place, 300.0);
    }
}

#[test]
fn a_folded_message_does_not_end_with_blank_lines() {
    let fixture = Fixture::new();
    let message = format!("Subject\n\none\ntwo\nthree\nfour\n\n{}", "more\n".repeat(9));
    fixture.commit_file("file.txt", "1\n", &message);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("file.txt");
    let (three, four) = (stage.find("three"), stage.find("four"));
    let gap = stage.find("file.txt").top() - four.bottom();
    assert!(gap < 2.0 * (four.top() - three.top()), "{gap}");
    assert!(!stage.shows("more"));
}
