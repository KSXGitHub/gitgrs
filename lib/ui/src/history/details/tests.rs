use crate::{env::WindowCommand, testing::Stage};
use egui::{Event, Key, Modifiers, lerp, pos2, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::Orientation;
use pretty_assertions::assert_eq;
use std::{
    fs,
    time::{Duration, Instant},
};
use text_block_macros::text_block_fnl;

const BEFORE: &str = text_block_fnl! {
    "/// Add two numbers."
    "fn add(left: i32, right: i32) -> i32 {"
    "    left + right"
    "}"
};
const AFTER: &str = text_block_fnl! {
    "/// Add two numbers."
    "fn add(left: i32, right: i32) -> i32 {"
    "    left.saturating_add(right)"
    "}"
    ""
    r#"const NAME: &str = "漢字";"#
};

/// A commit that changes two files and says so.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("src/lib.rs", BEFORE, "Begin");
    fixture.write("src/lib.rs", AFTER);
    fixture.write("notes.txt", "first\nsecond\n");
    fixture.commit("Saturate\n\nSee https://example.com/why for the reason.\nIt is a good one.");
    fixture
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("It is a good one.");
    stage.wait_for("src/lib.rs");
    stage
}

#[test]
fn a_commit_shows_its_message_and_its_files() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("src/lib.rs");
    stage.wait_for("left.saturating_add(right)");
    stage.picture("details");
    for text in [
        "Expand all",
        "@@ -1,4 +1,6 @@",
        "notes.txt",
        "Unif",
        "left + right",
    ] {
        assert!(
            stage.shows(text),
            "{text} is missing from {:#?}",
            stage.texts(),
        );
    }
    assert!(!stage.shows("second"));
}

#[test]
fn every_file_can_be_opened_at_once() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Expand all");
    stage.wait_for("second");
    stage.wait_for("left + right");
    stage.click("Collapse all");
    assert!(!stage.shows("left + right"));
}

#[test]
fn a_diff_can_be_shown_side_by_side() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("src/lib.rs");
    stage.wait_for("left + right");
    let (old, new) = (
        stage.find("left + right"),
        stage.find("left.saturating_add(right)"),
    );
    assert!(old.top() < new.top());
    assert_eq!(old.left(), new.left());
    stage.click("Split");
    stage.wait_for("left + right");
    stage.picture("split");
    let (old, new) = (
        stage.find("left + right"),
        stage.find("left.saturating_add(right)"),
    );
    assert_eq!(old.top(), new.top());
    assert!(old.left() < new.left());
}

#[test]
fn a_click_on_an_address_in_the_message_opens_it() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let line = "See https://example.com/why for the reason.";
    let rect = stage.find(line);
    let link = WindowCommand::OpenUri("https://example.com/why".to_owned());
    for (letter, is_link) in [(1.5, false), (10.5, true), (30.5, false)] {
        stage.commands.clear();
        let along = lerp(rect.x_range(), letter / line.len() as f32);
        stage.click_at(pos2(along, rect.center().y));
        assert_eq!(stage.commands.contains(&link), is_link, "{letter}");
    }
}

/// Laying it out in every frame would take seconds for each.
#[test]
fn a_message_in_one_long_line_does_not_hold_up_the_window() {
    let fixture = Fixture::new();
    fixture.write("message", format!("Subject\n\n{}", "word ".repeat(400_000)));
    fixture.git(["commit", "--quiet", "--allow-empty", "-F", "message"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_until("more than one line", |stage| {
        let texts = stage.texts();
        texts.iter().filter(|text| text.contains("word")).count() > 1
    });
    let start = Instant::now();
    for _ in 0..20 {
        stage.frame();
    }
    let elapsed = start.elapsed();
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

/// There is no bold font, so that a bold text is drawn twice.
#[test]
fn the_subject_is_bold_and_the_rest_is_not() {
    let fixture = gitgrs_fixture::Fixture::new();
    fixture.commit_file("file", "1", "The subject\n\nThe body");
    let mut stage = crate::testing::Stage::open(&fixture);
    stage.wait_for("The body");
    let details = |text| {
        let places = stage.find_all(text).into_iter();
        // The list of commits is at the right.
        places.filter(|place| place.right() < 950.0).count()
    };
    assert_eq!((details("The subject"), details("The body")), (2, 1));
}

#[test]
fn what_a_commit_says_stays_beside_the_list_in_a_narrow_window() {
    let fixture = fixture();
    let address = format!("{}@example.com", "somebody".repeat(6));
    fixture.git(["config", "user.email", &address]);
    fixture.commit_file("notes.txt", "third\n", "Extend the notes");
    let mut stage = Stage::open(&fixture);
    stage.screen.size = vec2(640.0, 400.0);
    stage.wait_for("notes.txt");
    stage.frame();
    stage.picture("narrow-details");
    let list = stage.find_all("Extend the notes").into_iter();
    let list = list.map(|rect| rect.left()).fold(0.0, f32::max);
    let id = fixture.git(["rev-parse", "HEAD"]);
    for text in [address.as_str(), id.as_str()] {
        let shown = stage.find(text);
        assert!(shown.right() < list, "{text} at {shown:?} beside {list}");
        assert!(shown.width() > 20.0, "{text} at {shown:?}");
    }
    let date = stage.find("2023-");
    assert!(date.height() < 20.0, "{date:?}");
}

#[test]
fn the_path_of_a_file_can_be_read_in_a_narrow_window() {
    let fixture = Fixture::new();
    fixture.commit_file("notes.txt", "first\n", "Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("first");
    for (width, has_tabs) in [(1366.0, true), (800.0, true), (640.0, false)] {
        stage.screen.size = vec2(width, 400.0);
        stage.wait_for("notes.txt");
        assert_eq!(stage.shows("Split"), has_tabs, "{width}");
    }
}

#[test]
fn a_merge_is_compared_with_the_parent_that_is_chosen() {
    let fixture = Fixture::new();
    fixture.commit_file("base", "1\n", "Begin");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("from-side", "1\n", "On side");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("from-main", "1\n", "On main");
    fixture.git(["merge", "--quiet", "--no-ff", "-m", "Join", "side"]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("from-side");
    assert!(stage.shows("Parents") && !stage.shows("from-main"));
    let parent = |revision: &str| {
        let id = fixture.git(["rev-parse", revision]);
        id.chars().take(6).collect::<String>()
    };
    let (first, second) = (parent("HEAD^1"), parent("HEAD^2"));
    stage.click(&format!("{first}: On main"));
    stage.wait_for("from-side");
    stage.click(&format!("{second}: On side"));
    stage.wait_for("from-main");
    assert!(!stage.shows("from-side"));
    stage.key(Modifiers::NONE, Key::Escape);
    stage.click_last("On main");
    stage.wait_until("another commit", |stage| !stage.shows("Parents"));
}

#[test]
fn whoever_committed_for_another_one_is_named() {
    let fixture = Fixture::new();
    fixture.commit_file("one", "1\n", "Begin");
    fixture.write("two", "2\n");
    fixture.git(["add", "two"]);
    let author = "--author=Ada <ada@a.dev>";
    fixture.git(["commit", "--quiet", "-m", "Add two", author]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Committed by A U Thor");
    assert!(stage.shows("Ada"));
    stage.click("ada@a.dev");
    let mail = WindowCommand::OpenUri("mailto:ada@a.dev".to_owned());
    assert!(stage.commands.contains(&mail));
    stage.click("Begin");
    stage.wait_until("the other commit", |stage| !stage.shows("Ada"));
    assert!(stage.shows("A U Thor") && !stage.shows("Committed by"));
}

/// The rest of it is among the lines of the message.
#[test]
fn a_subject_without_an_end_is_cut() {
    let fixture = Fixture::new();
    fixture.commit_file("one", "1\n", "Short\n\nThe reason.");
    fixture.commit_file("one", "2\n", &format!("{}end", "word ".repeat(90)));
    let mut stage = Stage::open(&fixture);
    stage.wait_for("word …");
    stage.wait_for("end");
    stage.click("Short");
    stage.wait_for("The reason.");
    assert!(!stage.shows("Short…"));
    assert!(!stage.shows("Expand all") && !stage.shows("Collapse all"));
}

#[test]
fn the_oldest_commit_of_a_shallow_clone_adds_every_file_until_there_are_older_ones() {
    let source = Fixture::new();
    source.commit_file("old.txt", "1\n", "Begin");
    source.commit_file("new.txt", "1\n", "Go on");
    let clone = Fixture::empty_directory();
    let address = format!("file://{}", source.path().display());
    clone.git(["clone", "--quiet", "--depth=1", &address, "."]);
    let mut stage = Stage::open(&clone);
    stage.wait_until("the repository to be watched", Stage::is_watching);
    stage.wait_for("old.txt");
    assert!(stage.shows("new.txt"));
    assert!(!stage.shows("could not be read"));
    clone.git(["fetch", "--quiet", "--unshallow"]);
    stage.wait_until("the changes", |stage| !stage.shows("old.txt"));
    stage.wait_for("new.txt");
    stage.wait_for("Begin");
}

/// A merge of the branch `side`, and a newer commit, which is the one that is shown first.
fn merged() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("base", "1\n", "Begin");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("from-side", "1\n", "On side");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("from-main", "1\n", "On main");
    fixture.git(["merge", "--quiet", "--no-ff", "-m", "Join", "side"]);
    fixture.git(["branch", "--quiet", "-D", "side"]);
    fixture.commit_file("last.txt", "1\n", "The newest\n\nIts reason.");
    fixture
}

/// Lose an object, as on a damaged disk.
fn lose(fixture: &Fixture, revision: &str) {
    let id = fixture.git(["rev-parse", revision]);
    let (directory, file) = id.split_at_checked(2).expect("an identifier");
    let object = fixture.join(format!(".git/objects/{directory}/{file}"));
    fs::remove_file(object).expect("remove the object");
}

#[test]
fn a_parent_that_cannot_be_read_costs_its_subject_only() {
    let fixture = merged();
    let missing = fixture.git(["rev-parse", "HEAD~^2"]);
    let missing: String = missing.chars().take(6).collect();
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Its reason.");
    lose(&fixture, "HEAD~^2");
    stage.click("Join");
    stage.wait_for("Parents");
    stage.wait_for("from-side");
    stage.picture("lost-parent");
    assert!(stage.shows(": On main") && !stage.shows("Its reason."));
    assert!(!stage.shows("could not be read"));
    stage.click(&format!("{missing} (cannot be read)"));
    stage.wait_for("The changes of the commit could not be read");
    assert!(stage.shows("Parents") && !stage.shows("from-side"));
}

#[test]
fn nothing_is_shown_about_a_commit_that_cannot_be_read() {
    let fixture = merged();
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Its reason.");
    lose(&fixture, "HEAD~");
    stage.click("Join");
    stage.wait_for("The commit could not be read");
    assert!(!stage.shows("Its reason.") && !stage.shows("last.txt"));
    stage.click("The newest");
    stage.wait_for("Its reason.");
}

#[test]
fn the_files_of_a_merge_of_many_branches_can_be_reached() {
    let fixture = Fixture::new();
    fixture.commit_file("base", "1\n", "Begin");
    let branches: Vec<_> = (10..34).map(|number| format!("side{number}")).collect();
    for branch in &branches {
        fixture.git(["switch", "--quiet", "--create", branch, "main"]);
        fixture.commit_file(format!("from-{branch}"), "1\n", &format!("On {branch}"));
    }
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("from-main", "1\n", "On main");
    let merge = ["merge", "--quiet", "-m", "Join"].into_iter();
    fixture.git(merge.chain(branches.iter().map(String::as_str)));
    let mut stage = Stage::open(&fixture);
    for (orientation, height) in [
        (Orientation::Horizontal, 960.0),
        (Orientation::Horizontal, 400.0),
        (Orientation::Vertical, 960.0),
        (Orientation::Vertical, 500.0),
    ] {
        stage.screen.size.y = height;
        let preferences = &stage.files.preferences;
        preferences.update(move |preferences| preferences.interface.orientation = orientation);
        stage.wait_for("from-side10");
        stage.frame();
        stage.picture(&format!("many-parents-{orientation:?}-{height}"));
        assert!(stage.shows("A U Thor"), "{orientation:?} {height}");
        assert!(!stage.shows(": On side33"), "{orientation:?} {height}");
    }
    let place = stage.find("author@example.com").center();
    stage.scroll_at(place, -2000.0);
    stage.click(": On side33");
    stage.wait_until("the other files", |stage| !stage.shows("from-side33"));
    assert!(stage.shows(": On side33"));
}

/// It can still be selected, and is a link neither in the header nor in the message.
#[test]
fn an_address_that_nobody_reads_is_plain_text() {
    let hidden = "1+ada@users.noreply.github.com";
    let fixture = Fixture::new();
    fixture.write("one", "1\n");
    fixture.git(["add", "one"]);
    let author = format!("--author=Ada <{hidden}>");
    let message = "Begin\n\nCo-Authored-By: Somebody <noreply@anthropic.com>";
    fixture.git(["commit", "--quiet", "-m", message, &author]);
    let mut stage = Stage::open(&fixture);
    stage.wait_for(hidden);
    stage.wait_for("noreply@anthropic.com");
    let trailer = stage.find("noreply@anthropic.com");
    stage.click(hidden);
    for share in [0.6, 0.7, 0.8, 0.9] {
        let along = lerp(trailer.x_range(), share);
        stage.click_at(pos2(along, trailer.center().y));
    }
    let is_opened = |command: &WindowCommand| matches!(command, WindowCommand::OpenUri(_));
    assert!(!stage.commands.iter().any(is_opened));
    let place = stage.find(hidden);
    stage.double_click("1+ada");
    stage.drag(
        place.left_center() + vec2(1.0, 0.0),
        place.right_center() - vec2(1.0, 0.0),
    );
    stage.send(Event::Copy);
    assert_eq!(stage.copied.as_deref(), Some(hidden));
}
