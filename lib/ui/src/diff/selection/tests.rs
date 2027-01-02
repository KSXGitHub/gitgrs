use crate::{
    testing::{Stage, rgb},
    theme::Theme,
};
use egui::{Key, Modifiers, Pos2, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::fs;

const OLD: &str = "alpha\nbravo\ncharlie\n";

fn opened(fixture: &Fixture, text: &str) -> Stage {
    let mut stage = Stage::open_to_commit(fixture);
    stage.wait_for(text);
    stage
}

fn staged(fixture: &Fixture) -> String {
    format!("{}\n", fixture.git(["show", ":file"]))
}

/// Copy the lines that are selected as a patch.
fn copied_patch(stage: &mut Stage, over: &str) -> String {
    stage.secondary_click(over);
    stage.wait_for("Copy selected lines as patch");
    stage.click("Copy selected lines as patch");
    stage.wait_until("the patch", |stage| stage.copied.is_some());
    stage.copied.take().unwrap_or_default()
}

/// The button stays down while the pointer moves over other rows.
#[test]
fn a_press_on_a_hunk_header_selects_once() {
    let fixture = Fixture::new();
    fixture.commit_file("file", OLD, "Begin");
    fixture.write("file", "alpha\nBRAVO\ncharlie\ndelta\n");
    let mut stage = opened(&fixture, "delta");
    let (from, to) = (stage.find("@@").center(), stage.find("delta").center());
    stage.drag(from, to);
    stage.click("Stage selection");
    stage.wait_until("the hunk", |_| staged(&fixture) != OLD);
    assert_eq!(staged(&fixture), "alpha\nBRAVO\ncharlie\ndelta\n");
}

/// Git would convert the lines if it wrote the file.
#[test]
fn a_discarded_line_leaves_the_ends_of_the_others() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "file text eol=crlf\n");
    fixture.commit_file("file", OLD, "Begin");
    fixture.write("file", format!("{OLD}delta\n"));
    let mut stage = opened(&fixture, "delta");
    stage.click("delta");
    stage.click("Discard selection");
    stage.wait_for("will be lost");
    stage.click("Discard");
    stage.wait_until("the line to go", |_| {
        fixture.read("file").len() < OLD.len() + "delta\n".len()
    });
    assert_eq!(fixture.read("file"), OLD.as_bytes());
}

#[test]
fn a_patch_deletes_a_file_only_along_with_its_last_line() {
    let fixture = Fixture::new();
    fixture.commit_file("file", OLD, "Begin");
    fs::remove_file(fixture.join("file")).expect("remove the file");
    let mut stage = opened(&fixture, "bravo");
    stage.click("bravo");
    let patch = copied_patch(&mut stage, "bravo");
    assert!(!patch.contains("deleted file"), "{patch}");
    stage.click("alpha");
    stage.click("charlie");
    let patch = copied_patch(&mut stage, "bravo");
    assert!(patch.contains("deleted file"), "{patch}");
    fixture.write("file", "");
    stage.key(Modifiers::NONE, Key::F5);
    // The lines stay selected, because the text is the same.
    stage.wait_for_rest();
    let patch = copied_patch(&mut stage, "bravo");
    assert!(!patch.contains("deleted file"), "{patch}");
}

#[test]
fn nothing_is_copied_while_nothing_is_selected() {
    let fixture = Fixture::new();
    fixture.commit_file("file", OLD, "Begin");
    fixture.write("file", "alpha\n");
    let mut stage = opened(&fixture, "bravo");
    stage.secondary_click("bravo");
    stage.wait_for("Copy selected lines as patch");
    stage.click("Copy selected lines as patch");
    stage.wait_for_rest();
    assert_eq!(stage.copied, None);
}

#[test]
fn another_file_begins_at_its_top_and_the_same_one_stays_where_it_is() {
    let fixture = Fixture::new();
    fixture.write("one", "");
    fixture.write("two", "");
    fixture.commit("Begin");
    let lines = |name: &str| (100..400).map(|line| format!("{name} {line}\n")).collect();
    let [one, two]: [String; 2] = ["one", "two"].map(lines);
    fixture.write("one", &one);
    fixture.write("two", &two);
    let mut stage = opened(&fixture, "one");
    stage.click("one");
    stage.wait_for("one 100");
    stage.scroll(-10_000.0);
    stage.wait_for("one 399");
    fixture.write("one", format!("{one}the end\n"));
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("the end");
    assert!(stage.shows("one 399"));
    stage.click("two");
    stage.wait_for("two 1");
    assert!(stage.shows("two 100"));
}

/// A window on a file with a replaced line and an added one.
fn with_changed_lines() -> (Fixture, Stage) {
    let fixture = Fixture::new();
    fixture.commit_file("file", OLD, "Begin");
    fixture.write("file", "alpha\nBRAVO\ncharlie\ndelta");
    let stage = opened(&fixture, "delta");
    (fixture, stage)
}

#[test]
fn a_line_has_the_colour_of_what_happened_to_it() {
    let (_fixture, mut stage) = with_changed_lines();
    let Theme { surface, diff, .. } = Theme::dark();
    let fills = |stage: &Stage| {
        ["alpha", "bravo", "BRAVO", "charlie", "delta"].map(|line| {
            let end = stage.find(line).right_center();
            stage.colour_at(end + vec2(200.0, 0.0))
        })
    };
    let (kept, removed, added) = (surface.pane, diff.removed, diff.added);
    let expected = [kept, removed, added, kept, added].map(rgb);
    assert_eq!(fills(&stage), expected);
    stage.click("delta");
    let expected = [kept, removed, added, kept, surface.accent].map(rgb);
    assert_eq!(fills(&stage), expected);
    assert!(stage.shows("no newline at the end"));
}

/// The numbers and the sign in front of a line, and where each of them is.
fn gutter(stage: &Stage, line: &str) -> Vec<(&'static str, f32)> {
    let line = stage.find(line);
    let texts = ["1", "2", "3", "4", "+", "-"].into_iter();
    let found = texts.flat_map(|text| {
        let places = stage.find_all(text).into_iter();
        places.map(move |place| (text, place.center()))
    });
    let is_in_front =
        |place: Pos2| place.x < line.left() && (place.y - line.center().y).abs() < 8.0;
    let found = found.filter(|(_, place)| is_in_front(*place));
    let mut found: Vec<_> = found.map(|(text, place)| (text, place.x)).collect();
    found.sort_by(|(_, one), (_, other)| one.total_cmp(other));
    found
}

#[test]
fn a_line_has_its_number_in_each_version() {
    let (_fixture, stage) = with_changed_lines();
    let [alpha, removed, added, last] =
        ["alpha", "bravo", "BRAVO", "delta"].map(|line| gutter(&stage, line));
    let texts = |gutter: &[(&'static str, f32)]| {
        let texts = gutter.iter().map(|(text, _)| *text);
        texts.collect::<Vec<_>>()
    };
    assert_eq!(texts(&alpha), ["1", "1"]);
    assert_eq!(texts(&removed), ["2", "-"]);
    assert_eq!(texts(&added), ["2", "+"]);
    assert_eq!(texts(&last), ["4", "+"]);
    for (one, other) in [
        (removed[0], alpha[0]),
        (added[0], alpha[1]),
        (last[0], alpha[1]),
        (removed[1], added[1]),
    ] {
        assert!((one.1 - other.1).abs() < 2.0, "{one:?} {other:?}");
    }
}

/// The numbers of both versions are beside each other, however long they are.
#[test]
fn long_line_numbers_have_room() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "line\n".repeat(12_000), "Begin");
    fixture.write("file", format!("{}last\n", "line\n".repeat(12_000)));
    let stage = opened(&fixture, "last");
    let [old, new] = stage.find_all("12000")[..] else {
        panic!("the line before the last has two numbers");
    };
    assert!(old.right() + 4.0 < new.left(), "{old} {new}");
    assert!(new.right() + 4.0 < stage.find_all("line")[0].left());
}

/// The clipboard would change its bytes, and git would refuse it.
#[test]
fn a_patch_that_is_not_utf8_is_not_copied() {
    let fixture = Fixture::new();
    fixture.commit_file("file", b"caf\xe9\n", "Begin");
    fixture.write("file", b"th\xe9\n");
    let mut stage = opened(&fixture, "thé");
    stage.click("thé");
    stage.secondary_click("thé");
    stage.wait_for("Copy selected lines as patch");
    stage.click("Copy selected lines as patch");
    stage.wait_for("The patch was not copied");
    assert_eq!(stage.copied, None);
}

/// What is shown is not what is stored.
#[test]
fn a_line_that_is_not_utf8_is_staged_as_it_is() {
    let fixture = Fixture::new();
    fixture.commit_file("file", b"caf\xe9\n", "Begin");
    fixture.write("file", b"caf\xe9\nth\xe9\n");
    let mut stage = opened(&fixture, "thé");
    stage.click("thé");
    stage.click("Stage selection");
    let status = ["status", "--porcelain"];
    stage.wait_until("the line", |_| fixture.git(status) == "M  file");
}
