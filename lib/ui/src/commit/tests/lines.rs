use super::{opened, status};
use crate::testing::Stage;
use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, os::unix::fs::PermissionsExt};

const OLD: &str = "alpha\nbravo\ncharlie\ndelta\n";
const NEW: &str = "alpha\nBRAVO\ncharlie\ndelta\necho\n";

/// A file of which one line was replaced and another one added.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("file", OLD, "Add a file");
    fixture.write("file", NEW);
    fixture
}

fn staged(fixture: &Fixture) -> String {
    format!("{}\n", fixture.git(["show", ":file"]))
}

fn read(fixture: &Fixture) -> String {
    String::from_utf8(fixture.read("file")).expect("a text")
}

/// Wait for something that only the repository shows.
fn wait(stage: &mut Stage, what: &str, is_true: impl Fn() -> bool) {
    stage.wait_until(what, |_| is_true());
}

fn shift_click(stage: &mut Stage, position: Pos2) {
    stage.send(Event::ModifiersChanged(Modifiers::SHIFT));
    for pressed in [true, false] {
        stage.send(Event::PointerMoved(position));
        stage.send(Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::SHIFT,
        });
    }
    stage.send(Event::ModifiersChanged(Modifiers::NONE));
}

#[test]
fn a_quick_click_selects_a_line() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.tap_at(stage.find("echo").center());
    stage.click("Stage selection");
    wait(&mut stage, "the line", || {
        staged(&fixture).ends_with("echo\n")
    });
    assert_eq!(staged(&fixture), format!("{OLD}echo\n"));
}

#[test]
fn a_line_is_staged_on_its_own() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    stage.picture("line-selected");
    stage.click("Stage selection");
    wait(&mut stage, "the line", || {
        staged(&fixture).ends_with("echo\n")
    });
    assert_eq!(staged(&fixture), format!("{OLD}echo\n"));
    assert_eq!(read(&fixture), NEW);
    stage.wait_until("the rest", |stage| {
        stage.shows("Staged (1)") && stage.shows("BRAVO")
    });
}

/// Nothing may happen after the selection is taken back.
#[test]
fn a_second_click_takes_the_selection_back() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    stage.click("echo");
    stage.click("Stage selection");
    stage.frame();
    assert_eq!(staged(&fixture), OLD);
}

#[test]
fn a_drag_selects_the_changed_lines_on_its_way() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    let (from, to) = (stage.find("bravo").center(), stage.find("BRAVO").center());
    stage.drag(from, to);
    stage.click("Stage selection");
    wait(&mut stage, "the lines", || staged(&fixture) != OLD);
    assert_eq!(staged(&fixture), "alpha\nBRAVO\ncharlie\ndelta\n");
}

#[test]
fn a_click_with_shift_extends_the_selection() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("BRAVO");
    let end = stage.find("echo").center();
    shift_click(&mut stage, end);
    stage.key(Modifiers::NONE, Key::Tab);
    stage.click("Stage selection");
    wait(&mut stage, "the lines", || staged(&fixture) != OLD);
    assert_eq!(
        staged(&fixture),
        "alpha\nbravo\nBRAVO\ncharlie\ndelta\necho\n",
    );
}

#[test]
fn a_hunk_header_stands_for_its_lines() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("@@ -1,4 +1,5 @@");
    stage.picture("hunk-selected");
    stage.click("Stage selection");
    wait(&mut stage, "the hunk", || staged(&fixture) == NEW);
}

#[test]
fn lines_are_unstaged_from_the_index_alone() {
    let fixture = fixture();
    fixture.git(["add", "file"]);
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    stage.click("Unstage selection");
    wait(&mut stage, "the line", || staged(&fixture) != NEW);
    assert_eq!(staged(&fixture), "alpha\nBRAVO\ncharlie\ndelta\n");
    assert_eq!(read(&fixture), NEW);
}

#[test]
fn lines_are_discarded_after_a_question() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    stage.click("Discard selection");
    stage.wait_for("The selected lines of this file will be lost");
    assert_eq!(read(&fixture), NEW);
    stage.click("Discard");
    wait(&mut stage, "the line", || read(&fixture) != NEW);
    assert_eq!(read(&fixture), "alpha\nBRAVO\ncharlie\ndelta\n");
    assert_eq!(staged(&fixture), OLD);
}

#[test]
fn lines_are_staged_from_the_split_mode() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("Split");
    stage.wait_for("echo");
    stage.click("bravo");
    stage.picture("split-selected");
    stage.click("Stage selection");
    wait(&mut stage, "the line", || staged(&fixture) != OLD);
    assert_eq!(staged(&fixture), "alpha\ncharlie\ndelta\n");
}

#[test]
fn a_file_that_has_changed_meanwhile_is_not_touched() {
    for button in ["Stage selection", "Discard selection"] {
        let fixture = fixture();
        let mut stage = opened(&fixture);
        stage.wait_for("echo");
        stage.click("echo");
        fixture.write("file", "other\n");
        stage.click(button);
        if button == "Discard selection" {
            stage.wait_for("will be lost");
            stage.click("Discard");
        }
        stage.wait_for("The file file changed in the meantime");
        stage.wait_for("other");
        assert_eq!(read(&fixture), "other\n");
        assert_eq!(staged(&fixture), OLD);
    }
}

#[test]
fn an_index_that_has_changed_meanwhile_is_not_touched() {
    let fixture = fixture();
    fixture.git(["add", "file"]);
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    fixture.write("file", "other\n");
    fixture.git(["add", "file"]);
    stage.click("Unstage selection");
    stage.wait_for("The file file changed in the meantime");
    assert_eq!(staged(&fixture), "other\n");
}

#[test]
fn a_part_of_an_untracked_file_is_staged_with_its_mode() {
    let fixture = Fixture::new();
    fixture.commit_file("other", "1\n", "Add a file");
    fixture.write("file", "alpha\nbravo\n");
    let executable = fs::Permissions::from_mode(0o755);
    fs::set_permissions(fixture.join("file"), executable).expect("make it executable");
    let mut stage = opened(&fixture);
    stage.click("file");
    stage.wait_for("bravo");
    stage.click("bravo");
    stage.click("Stage selection");
    wait(&mut stage, "the line", || status(&fixture) == ["AM file"]);
    assert_eq!(staged(&fixture), "bravo\n");
    let entry = fixture.git(["ls-files", "--stage", "file"]);
    assert!(entry.starts_with("100755"), "{entry}");
}

#[test]
fn a_deletion_is_staged_and_discarded_in_parts() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "alpha\nbravo\n", "Add a file");
    fs::remove_file(fixture.join("file")).expect("remove the file");
    let mut stage = opened(&fixture);
    stage.wait_for("bravo");
    stage.click("bravo");
    stage.click("Stage selection");
    wait(&mut stage, "the line", || staged(&fixture) == "alpha\n");
    stage.wait_until("the rest", |stage| {
        stage.shows("Staged (1)") && !stage.shows("bravo")
    });
    stage.click("alpha");
    stage.click("Discard selection");
    stage.wait_for("will be lost");
    stage.click("Discard");
    wait(&mut stage, "the file", || fixture.join("file").exists());
    assert_eq!(read(&fixture), "alpha\n");
}

/// An empty file would still be there.
#[test]
fn the_last_lines_take_the_entry_along() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "alpha\n", "Add a file");
    fixture.commit_file("other", "1\n", "Add another file");
    fs::remove_file(fixture.join("file")).expect("remove the file");
    let mut stage = opened(&fixture);
    stage.wait_for("alpha");
    stage.click("alpha");
    stage.click("Stage selection");
    wait(&mut stage, "the deletion", || {
        status(&fixture) == ["D  file"]
    });
    fixture.write("new", "bravo\n");
    fixture.git(["add", "new"]);
    let mut stage = opened(&fixture);
    stage.click("new");
    stage.wait_for("bravo");
    stage.click("bravo");
    stage.click("Unstage selection");
    wait(&mut stage, "the new file", || {
        status(&fixture) == ["D  file", "?? new"]
    });
}

/// The index holds other line endings than the file.
#[test]
fn filters_apply_to_selected_lines() {
    let fixture = Fixture::new();
    fixture.write(".gitattributes", "file text eol=crlf\n");
    fixture.commit_file("file", "alpha\r\nbravo\r\n", "Add a file");
    fixture.write("file", "alpha\r\nbravo\r\ncharlie\r\ndelta\r\n");
    let mut stage = opened(&fixture);
    stage.wait_for("delta");
    stage.click("charlie");
    stage.click("Stage selection");
    wait(&mut stage, "the line", || {
        staged(&fixture) == "alpha\nbravo\ncharlie\n"
    });
    stage.wait_for("Staged (1)");
    stage.wait_until("the new diff", |stage| stage.shows("-1,3 +1,4"));
    stage.click("delta");
    stage.click("Discard selection");
    stage.wait_for("will be lost");
    stage.click("Discard");
    wait(&mut stage, "the line", || !read(&fixture).contains("delta"));
    assert_eq!(read(&fixture), "alpha\r\nbravo\r\ncharlie\r\n");
}

#[test]
fn the_lines_of_a_conflict_cannot_be_selected() {
    let fixture = super::conflicting();
    let mut stage = opened(&fixture);
    stage.wait_for("theirs");
    stage.click("theirs");
    stage.send(Event::Copy);
    stage.frame();
    assert_eq!(stage.copied, None);
}

#[test]
fn the_selected_lines_can_be_copied() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("bravo");
    stage.click("echo");
    stage.send(Event::Copy);
    stage.frame();
    assert_eq!(stage.copied.as_deref(), Some("bravo\necho\n"));
}

#[test]
fn a_copied_patch_can_be_applied() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    stage.secondary_click("echo");
    stage.wait_for("Copy selected lines as patch");
    stage.picture("lines-menu");
    stage.click("Copy selected lines as patch");
    stage.wait_until("the patch", |stage| stage.copied.is_some());
    let patch = stage.copied.clone().unwrap_or_default();
    fixture.write(".git/patch", patch);
    fixture.git(["apply", "--cached", ".git/patch"]);
    assert_eq!(staged(&fixture), format!("{OLD}echo\n"));
}

/// The text is the same, so there is no reason to lose the selection.
#[test]
fn a_reload_without_news_keeps_the_selected_lines() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    fixture.write("new", "1\n");
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("Untracked (1)");
    for _ in 0..5 {
        stage.frame();
    }
    stage.click("Stage selection");
    wait(&mut stage, "the line", || staged(&fixture) != OLD);
}

#[test]
fn a_drag_gives_back_the_lines_that_it_leaves() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    let button = |pos: Pos2, pressed: bool| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let (start, end) = (stage.find("echo").center(), stage.find("bravo").center());
    let back = pos2(start.x, start.y - 2.0);
    stage.send(Event::PointerMoved(start));
    stage.send(button(start, true));
    stage.send(Event::PointerMoved(end));
    stage.send(Event::PointerMoved(back));
    stage.send(button(back, false));
    stage.click("Stage selection");
    wait(&mut stage, "the line", || staged(&fixture) != OLD);
    assert_eq!(staged(&fixture), format!("{OLD}echo\n"));
}

fn mode(fixture: &Fixture) -> String {
    let entry = fixture.git(["ls-files", "--stage", "file"]);
    entry.split(' ').next().unwrap_or_default().to_owned()
}

fn make_executable(fixture: &Fixture) {
    let executable = fs::Permissions::from_mode(0o755);
    fs::set_permissions(fixture.join("file"), executable).expect("make it executable");
}

#[test]
fn a_program_can_still_be_run_after_one_of_its_lines_is_staged_or_not() {
    let fixture = Fixture::new();
    fixture.write("file", OLD);
    make_executable(&fixture);
    fixture.commit("Add a program");
    fixture.write("file", NEW);
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    stage.click("Stage selection");
    wait(&mut stage, "the line", || staged(&fixture) != OLD);
    assert_eq!(mode(&fixture), "100755");
    fixture.git(["add", "file"]);
    let mut stage = opened(&fixture);
    stage.wait_for("echo");
    stage.click("echo");
    stage.click("Unstage selection");
    wait(&mut stage, "the line", || staged(&fixture) != NEW);
    assert_eq!(mode(&fixture), "100755");
}

/// Git does not look at the mode then, for example on a disk that has none.
#[test]
fn a_mode_that_git_is_to_ignore_is_not_staged_with_a_line() {
    let fixture = Fixture::new();
    fixture.commit_file("other", "1\n", "Add a file");
    fixture.git(["config", "core.fileMode", "false"]);
    fixture.write("file", "alpha\nbravo\n");
    make_executable(&fixture);
    let mut stage = opened(&fixture);
    stage.click("file");
    stage.wait_for("bravo");
    stage.click("bravo");
    stage.click("Stage selection");
    wait(&mut stage, "the line", || status(&fixture) == ["AM file"]);
    assert_eq!(mode(&fixture), "100644");
}

#[test]
fn a_new_file_stays_staged_without_one_of_its_lines() {
    let fixture = Fixture::new();
    fixture.commit_file("other", "1\n", "Add a file");
    fixture.write("file", "alpha\nbravo\n");
    fixture.git(["add", "file"]);
    let mut stage = opened(&fixture);
    stage.wait_for("bravo");
    stage.click("bravo");
    stage.click("Unstage selection");
    wait(&mut stage, "the line", || status(&fixture) != ["A  file"]);
    assert_eq!(status(&fixture), ["AM file"]);
    assert_eq!(staged(&fixture), "alpha\n");
}

#[test]
fn the_deletion_of_a_file_that_is_back_is_not_staged() {
    let fixture = Fixture::new();
    fixture.commit_file("file", "alpha\n", "Add a file");
    fs::remove_file(fixture.join("file")).expect("remove the file");
    let mut stage = opened(&fixture);
    stage.wait_for("alpha");
    stage.click("alpha");
    fixture.write("file", "other\n");
    stage.click("Stage selection");
    stage.wait_for("The file file changed in the meantime");
    assert_eq!(staged(&fixture), "alpha\n");
}

/// What is left is an empty file, and not the other version.
#[test]
fn a_file_can_be_empty_between_two_lines() {
    for (is_staged, line, button) in [
        (false, "alpha", "Stage selection"),
        (true, "bravo", "Unstage selection"),
    ] {
        let fixture = Fixture::new();
        fixture.commit_file("file", "alpha\n", "Add a file");
        fixture.write("file", "bravo\n");
        if is_staged {
            fixture.git(["add", "file"]);
        }
        let before = staged(&fixture);
        let mut stage = opened(&fixture);
        stage.wait_for(line);
        stage.click(line);
        stage.click(button);
        wait(&mut stage, "the line", || staged(&fixture) != before);
        assert_eq!(staged(&fixture), "\n");
    }
}
