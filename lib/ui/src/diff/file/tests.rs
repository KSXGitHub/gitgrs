use crate::testing::{
    Stage,
    pictures::{BLUE, RED, svg},
};
use egui::{Event, Key, Modifiers, Rect, vec2};
use gitgrs_fixture::Fixture;
use gitgrs_settings::TextDiffMode;
use pretty_assertions::assert_eq;

/// Drag over the whole of a text.
fn drag_over(stage: &mut Stage, text: &str) {
    let rect = stage.find(text).expand2(vec2(1.0, 0.0));
    stage.drag(rect.left_center(), rect.right_center());
}

/// What ends up in the clipboard.
fn copied(stage: &mut Stage) -> Option<String> {
    stage.copied = None;
    stage.send(Event::Copy);
    stage.frame();
    stage.copied.clone()
}

fn pixels(stage: &Stage, rect: Rect) -> Vec<[u8; 3]> {
    stage.colours_between(rect.left_center(), rect.right_center())
}

/// A selection in one column or file takes the place of that in another.
#[test]
fn one_text_is_selected_at_a_time() {
    let fixture = Fixture::new();
    fixture.write("one", "first\nsame\n");
    fixture.write("two", "third\n");
    fixture.commit("Begin");
    fixture.write("one", "second\nsame\n");
    fixture.write("two", "fourth\n");
    fixture.commit("Change both");
    let mut stage = Stage::open(&fixture);
    stage.files.preferences.update(|preferences| {
        preferences.diff.mode = TextDiffMode::Split;
    });
    stage.wait_for("Expand all");
    stage.click("Expand all");
    stage.wait_for("second");
    stage.wait_for("fourth");
    for text in ["first", "second", "fourth", "first"] {
        drag_over(&mut stage, text);
        assert_eq!(copied(&mut stage).as_deref(), Some(text));
    }
    drag_over(&mut stage, "fourth");
    stage.click("same");
    assert_eq!(copied(&mut stage), None);
}

#[test]
fn a_diff_has_the_colours_of_its_syntax() {
    let fixture = Fixture::new();
    fixture.commit_file("main.rs", "fn one() {}\n", "Begin");
    fixture.commit_file("main.rs", "pub fn two() {}\n", "Change");
    let mut stage = Stage::open(&fixture);
    let highlight = |stage: &Stage, is_on| {
        let preferences = &stage.files.preferences;
        preferences.update(move |preferences| preferences.interface.highlight_syntax = is_on);
    };
    highlight(&stage, false);
    stage.wait_for("fn one() {}");
    stage.frame();
    let lines = ["fn one() {}", "pub fn two() {}"].map(|line| stage.find(line));
    let plain = lines.map(|line| pixels(&stage, line));
    highlight(&stage, true);
    stage.wait_until("the colours", |stage| {
        let mut lines = lines.iter().zip(&plain);
        lines.all(|(line, plain)| pixels(stage, *line) != *plain)
    });
}

/// The next file begins right under the header of a closed one.
#[test]
fn a_closed_file_takes_no_room() {
    let fixture = Fixture::new();
    fixture.write("one", "first\n".repeat(5));
    fixture.write("two", "");
    fixture.commit("Begin");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    let distance = |stage: &Stage| stage.find("two").top() - stage.find("one").top();
    let closed = distance(&stage);
    stage.click("one");
    stage.wait_for("first");
    stage.frame();
    assert!(distance(&stage) > closed + 50.0);
    stage.click("one");
    assert!(!stage.shows("first"));
    assert_eq!(distance(&stage), closed);
}

/// Its lines are not on screen.
#[test]
fn the_keyboard_passes_a_drawing_in_one_step() {
    let fixture = Fixture::new();
    fixture.write("a.svg", svg(20, 10, RED));
    fixture.write("b", "1\n2\n");
    fixture.commit("Begin");
    fixture.write(
        "a.svg",
        format!("<!-- new -->\n{}<!-- end -->\n", svg(20, 10, BLUE)),
    );
    fixture.write("b", "one\n2\n");
    fixture.commit("Change both");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.click("a.svg");
    stage.wait_for("Image");
    stage.click("Image");
    stage.wait_for("after (20 x 10)");
    stage.key(Modifiers::ALT, Key::ArrowDown);
    assert!(!stage.shows("one"));
    stage.key(Modifiers::ALT, Key::ArrowDown);
    stage.wait_for("one");
}

/// What a program made of a file cannot be staged in its place.
#[test]
fn lines_that_a_program_made_are_selected_as_text() {
    let fixture = Fixture::new();
    fixture.git(["config", "diff.upper.textconv", "tr a-z A-Z <"]);
    fixture.write(".gitattributes", "file diff=upper\n");
    fixture.commit_file("file", "old\n", "Begin");
    fixture.write("file", "new\n");
    let mut stage = Stage::open_to_commit(&fixture);
    stage.wait_for("NEW");
    drag_over(&mut stage, "NEW");
    assert_eq!(copied(&mut stage).as_deref(), Some("NEW"));
    stage.click("Stage selection");
    stage.wait_for_rest();
    assert_eq!(fixture.git(["diff", "--cached", "--name-only"]), "");
}

/// The same column of two files, and the message above them.
#[test]
fn a_selection_is_gone_once_something_else_is_selected() {
    let fixture = Fixture::new();
    fixture.write("one", "first\n");
    fixture.write("two", "third\n");
    fixture.commit("Begin\n\nmessage");
    let mut stage = Stage::open(&fixture);
    stage.wait_for("Expand all");
    stage.click("Expand all");
    stage.wait_for("first");
    stage.wait_for("third");
    let texts = ["message", "first", "third"];
    let places = texts.map(|text| stage.find(text));
    let looks = |stage: &Stage| places.map(|place| pixels(stage, place));
    let before = looks(&stage);
    for (selected, text) in texts.into_iter().enumerate() {
        drag_over(&mut stage, text);
        stage.frame();
        for (index, look) in looks(&stage).iter().enumerate() {
            let is_plain = *look == before[index];
            assert_eq!(is_plain, index != selected, "{} while {text}", texts[index]);
        }
    }
}
