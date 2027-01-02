use crate::{notice::Notice, operation, testing::Stage};
use egui::{Key, Modifiers, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{fs, path::Path};

mod deletion;
mod lines;
mod links;
mod pipes;

const TEXT: &str = "one\ntwo\nthree\nfour\nfive\n";

/// `a` edited, `b` edited and staged and edited again, `c` deleted, `d` new.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    for path in ["a", "b", "c"] {
        fixture.write(path, TEXT);
    }
    fixture.commit("Add three files");
    fixture.write("a", "one\n2\nthree\nfour\nfive\nsix\n");
    fixture.write("b", "one\nstaged\nthree\nfour\nfive\n");
    fixture.git(["add", "b"]);
    fixture.write("b", "one\nstaged\nthree\nfour\n5\n");
    fs::remove_file(fixture.join("c")).expect("remove the file");
    fixture.write("d", "new\n");
    fixture
}

/// A window on what there is to commit.
pub(super) fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open_to_commit(fixture);
    stage.wait_until("the changes", |stage| {
        stage.shows("Unstaged") && !stage.shows("Loading…")
    });
    stage
}

pub(super) fn status(fixture: &Fixture) -> Vec<String> {
    let status = fixture.git(["status", "--porcelain", "--untracked-files=all"]);
    status.lines().map(ToOwned::to_owned).collect()
}

/// Draw frames until git reports a status.
pub(super) fn wait_for_status(stage: &mut Stage, fixture: &Fixture, expected: &[&str]) {
    stage.wait_until(&format!("{expected:?}"), |_| status(fixture) == expected);
}

/// Choose an item of the menu of a file.
fn choose(stage: &mut Stage, file: &str, item: &str) {
    stage.secondary_click(file);
    stage.wait_for(item);
    stage.click(item);
}

#[test]
fn the_changes_are_in_their_sections() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.wait_for("six");
    stage.picture("commit");
    for text in ["Staged (1)", "Unstaged (3)", "Untracked (1)"] {
        assert!(stage.shows(text), "{text}: {:#?}", stage.texts());
    }
    assert!(!stage.shows("Submodule"));
    stage.click("d");
    stage.wait_for("new");
    assert!(!stage.shows("six"));
    stage.screen.window.prefers_dark = Some(false);
    stage.click("Unstaged (3)");
    stage.wait_for("six");
    stage.picture("commit-light");
}

#[test]
fn a_double_click_stages_and_unstages_a_file() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.double_click("a");
    wait_for_status(&mut stage, &fixture, &["M  a", "MM b", " D c", "?? d"]);
    stage.wait_for("Staged (2)");
    stage.double_click("a");
    wait_for_status(&mut stage, &fixture, &[" M a", "MM b", " D c", "?? d"]);
}

#[test]
fn a_header_stands_for_its_files() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Unstaged (3)");
    stage.key(Modifiers::COMMAND, Key::S);
    wait_for_status(&mut stage, &fixture, &["M  a", "M  b", "D  c", "?? d"]);
    stage.wait_for("No unstaged files");
    stage.click("Staged (3)");
    stage.key(Modifiers::COMMAND, Key::U);
    wait_for_status(&mut stage, &fixture, &[" M a", " M b", " D c", "?? d"]);
}

#[test]
fn the_keyboard_selects_and_stages() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Unstaged (3)");
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::SHIFT, Key::ArrowDown);
    stage.picture("two-selected");
    stage.key(Modifiers::NONE, Key::Space);
    wait_for_status(&mut stage, &fixture, &["M  a", "M  b", " D c", "?? d"]);
    stage.wait_for("Untracked (1)");
    stage.key(Modifiers::NONE, Key::End);
    stage.key(Modifiers::NONE, Key::Enter);
    wait_for_status(&mut stage, &fixture, &["M  a", "M  b", " D c", "A  d"]);
}

#[test]
fn a_shortcut_selects_every_file_of_the_section() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("c");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.key(Modifiers::NONE, Key::Space);
    wait_for_status(&mut stage, &fixture, &["M  a", "M  b", "D  c", "?? d"]);
}

/// Control moves the keyboard to a row without selecting it, which Enter then does.
#[test]
fn enter_selects_a_row_before_it_stages_it() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("a");
    for _ in 0..2 {
        stage.key(Modifiers::COMMAND, Key::ArrowDown);
    }
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_until("only the third diff", |stage| !stage.shows("six"));
    assert_eq!(status(&fixture), [" M a", "MM b", " D c", "?? d"]);
    stage.key(Modifiers::NONE, Key::Enter);
    wait_for_status(&mut stage, &fixture, &[" M a", "MM b", "D  c", "?? d"]);
}

/// Somebody moves the repository away, and puts it back.
#[test]
fn a_repository_that_is_gone_is_told_in_the_place_of_the_files() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let (git_dir, away) = (fixture.join(".git"), fixture.join("away"));
    fs::rename(&git_dir, &away).expect("move the repository");
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("The changes in");
    let reason = format!("There is no repository at {} any more", git_dir.display());
    assert!(stage.shows(&reason));
    assert!(!stage.shows("Loading…") && !stage.shows("Unstaged"));
    stage.picture("gone");
    fs::rename(&away, &git_dir).expect("move it back");
    stage.key(Modifiers::NONE, Key::Escape);
    stage.click("Try again");
    stage.wait_for("Unstaged (3)");
}

#[test]
fn the_menu_offers_what_makes_sense() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click("d");
    stage.wait_for("Stage changes");
    stage.picture("menu");
    assert!(stage.shows("Delete file…") && !stage.shows("Discard changes…"));
    stage.key(Modifiers::NONE, Key::Escape);
    choose(&mut stage, "a", "Copy path");
    assert_eq!(stage.copied.as_deref(), Some("a"));
    choose(&mut stage, "a", "Stage changes");
    wait_for_status(&mut stage, &fixture, &["M  a", "MM b", " D c", "?? d"]);
}

/// The index has another version than the last commit, and that is the one to go back to.
#[test]
fn discarding_goes_back_to_the_index_after_a_question() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Unstaged (3)", "Discard changes…");
    stage.wait_for("will be lost");
    stage.picture("discard");
    stage.click("Cancel");
    stage.frame();
    assert_eq!(status(&fixture), [" M a", "MM b", " D c", "?? d"]);
    stage.key(Modifiers::COMMAND, Key::D);
    stage.wait_for("will be lost");
    stage.click("Discard");
    wait_for_status(&mut stage, &fixture, &["M  b", "?? d"]);
    assert_eq!(fixture.read("a"), TEXT.as_bytes());
    assert_eq!(fixture.read("b"), b"one\nstaged\nthree\nfour\nfive\n");
}

#[test]
fn a_name_with_a_line_break_is_shown_on_one_line_and_copied_as_it_is() {
    let fixture = fixture();
    let name = "line\nbreak";
    fixture.commit_file(name, "1\n", "Add a strange name");
    fixture.write(name, "2\n");
    let mut stage = opened(&fixture);
    let shown = r"line\nbreak";
    choose(&mut stage, shown, "Copy path");
    stage.frame();
    assert_eq!(stage.copied.as_deref(), Some(name));
    choose(&mut stage, shown, "Discard changes…");
    stage.wait_for("This cannot be undone.");
    assert!(stage.texts().iter().any(|text| text.ends_with(shown)));
    stage.picture("strange-name");
    stage.click("Discard");
    // The file is away for a moment while it is replaced.
    let content = || fs::read(fixture.join(name)).unwrap_or_default();
    stage.wait_until("the file", |_| content() == b"1\n");
}

#[test]
fn deleting_an_untracked_file_needs_a_yes() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "d", "Delete file…");
    stage.wait_for("This file will be deleted");
    assert!(fixture.join("d").exists());
    stage.click("Delete");
    stage.wait_for("No untracked files");
    assert!(!fixture.join("d").exists());
}

#[test]
fn a_file_is_opened_where_it_is() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("a");
    stage.key(Modifiers::COMMAND, Key::E);
    stage.wait_until("the file", |stage| stage.opened_file().is_some());
    let file = fixture.join("a");
    assert_eq!(stage.opened_file(), Some(file.as_path()));
}

#[test]
fn a_file_that_is_gone_is_not_opened() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("a");
    fs::remove_file(fixture.join("a")).expect("remove the file");
    stage.key(Modifiers::COMMAND, Key::E);
    stage.wait_for("Failed to open");
    assert_eq!(stage.opened_file(), None::<&Path>);
}

#[test]
fn the_filter_narrows_what_a_header_stands_for() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.key(Modifiers::COMMAND, Key::F);
    stage.write("a");
    stage.wait_for("Unstaged (1)");
    stage.picture("filter");
    assert!(stage.shows("No file matches the filter"));
    stage.wait_until("only the first diff", |stage| !stage.shows("@@ -2,4"));
    stage.click("Unstaged (1)");
    stage.key(Modifiers::COMMAND, Key::S);
    wait_for_status(&mut stage, &fixture, &["M  a", "MM b", " D c", "?? d"]);
}

#[test]
fn a_failure_is_reported_and_changes_nothing() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    fixture.write(".git/index.lock", "");
    stage.double_click("a");
    stage.wait_for("Failed to stage");
    stage.picture("failure");
    fs::remove_file(fixture.join(".git/index.lock")).expect("remove the lock");
    assert_eq!(status(&fixture), [" M a", "MM b", " D c", "?? d"]);
}

#[test]
fn a_failure_is_forgotten_once_the_same_works() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let lock = fixture.join(".git/index.lock");
    fixture.write(".git/index.lock", "");
    stage.double_click("a");
    stage.wait_for("Failed to stage");
    fs::remove_file(lock).expect("remove the lock");
    // Something else does not settle it.
    choose(&mut stage, "d", "Delete file…");
    stage.wait_for("This file will be deleted.");
    stage.click("Delete");
    stage.wait_until("the file to go", |_| !fixture.join("d").exists());
    stage.finish_writing();
    assert!(stage.shows("Failed to stage"));
    stage.double_click("a");
    stage.wait_until("the message to go", |stage| !stage.shows("Failed to stage"));
}

#[test]
fn a_change_from_outside_shows_when_the_window_has_the_focus_again() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("a");
    stage.wait_for("six");
    stage.screen.window.is_focused = false;
    stage.frame();
    fixture.write("a", "one\n2\nthree\nfour\nfive\nseven\n");
    fixture.write("e", "new\n");
    stage.screen.window.is_focused = true;
    stage.wait_for("Untracked (2)");
    stage.wait_for("seven");
    assert!(!stage.shows("six"));
}

#[test]
fn a_stash_takes_the_changes_away() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("Stash");
    wait_for_status(&mut stage, &fixture, &["?? d"]);
    stage.wait_for("No unstaged files");
    assert!(fixture.git(["stash", "list"]).contains("WIP on main"));
}

#[test]
fn a_clean_repository_says_so() {
    let fixture = Fixture::new();
    fixture.commit_file("a", "1", "Add a file");
    let mut stage = opened(&fixture);
    stage.wait_for("Nothing has changed");
    stage.picture("clean");
    for text in ["No staged files", "No unstaged files", "No untracked files"] {
        assert!(stage.shows(text), "{text}");
    }
    for (button, reason) in [
        ("Stash", "No file that git tracks has changed"),
        ("Unstage selection", "Select lines of the changes first"),
    ] {
        stage.hover(button);
        stage.wait_for(reason);
    }
}

/// `main` and `side` disagree on `a`.
pub(super) fn conflicting() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("a", "one\n", "Add a file");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("a", "theirs\n", "Change it there");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("a", "ours\n", "Change it here");
    let merge = ["merge", "--quiet", "side"];
    let output = fixture.try_git_in(fixture.path(), merge);
    assert!(!output.status.success());
    fixture
}

#[test]
fn a_conflict_is_no_change_that_a_patch_can_have() {
    let fixture = conflicting();
    let mut stage = opened(&fixture);
    stage.wait_for("theirs");
    choose(&mut stage, "a", "Create patch…");
    for _ in 0..5 {
        stage.frame();
    }
    assert!(!stage.shows("File name"));
}

#[test]
fn a_file_that_one_side_of_a_merge_deleted_says_which() {
    let fixture = Fixture::new();
    fixture.commit_file("a", "one\n", "Add a file");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.git(["rm", "--quiet", "a"]);
    fixture.commit("Delete it");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("a", "other\n", "Change it");
    for (here, there, said) in [
        ("main", "side", "The other side has deleted this file"),
        ("side", "main", "a (deleted on this side)"),
    ] {
        fixture.git(["switch", "--quiet", here]);
        let merge = ["merge", "--quiet", there];
        assert!(!fixture.try_git_in(fixture.path(), merge).status.success());
        opened(&fixture).wait_for(said);
        fixture.git(["merge", "--abort"]);
    }
}

#[test]
fn a_merge_can_be_aborted() {
    let fixture = conflicting();
    let mut stage = opened(&fixture);
    stage.wait_for("A merge is in progress. Resolve the conflicts");
    stage.wait_for("theirs");
    stage.picture("merge");
    stage.click("Abort");
    stage.wait_for("Abort the merge");
    stage.click_last("Abort");
    wait_for_status(&mut stage, &fixture, &[]);
    stage.wait_until("the end of the merge", |stage| {
        !stage.shows("A merge is in progress")
    });
    assert_eq!(fixture.read("a"), b"ours\n");
}

#[test]
fn a_repository_inside_is_listed_and_cannot_be_deleted() {
    let fixture = Fixture::new();
    fixture.commit_file("a", "1", "Add a file");
    fixture.git(["init", "--quiet", "inner"]);
    fixture.write("inner/file", "1");
    let mut stage = opened(&fixture);
    stage.wait_for("inner");
    choose(&mut stage, "inner", "Delete file…");
    stage.frame();
    assert!(!stage.shows("This file will be deleted"));
    assert!(fixture.join("inner/file").exists());
    stage.key(Modifiers::NONE, Key::Escape);
    let inner = fixture.join("inner");
    fixture.git_in(&inner, ["add", "file"]);
    let identity = ["-c", "user.name=a", "-c", "user.email=a@b"];
    let commit = ["commit", "--quiet", "-m", "first"];
    fixture.git_in(&inner, identity.into_iter().chain(commit));
    stage.click("inner");
    stage.key(Modifiers::COMMAND, Key::S);
    wait_for_status(&mut stage, &fixture, &["A  inner"]);
}

/// The file was chosen, and the rest was not.
#[test]
fn nothing_is_staged_instead_of_a_file_that_is_gone() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.click("a");
    stage.wait_for("six");
    fixture.git(["checkout", "--quiet", "--", "a"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("Unstaged (2)");
    let before = status(&fixture);
    stage.picture("gone");
    stage.key(Modifiers::COMMAND, Key::S);
    // Whatever that started is over before this is.
    stage.click("c");
    stage.frame();
    stage.key(Modifiers::COMMAND, Key::S);
    stage.wait_for("Staged (2)");
    let after = ["MM b", "D  c", "?? d"];
    assert_eq!(before, ["MM b", " D c", "?? d"]);
    assert_eq!(status(&fixture), after);
}

#[test]
fn the_buttons_have_room_in_a_small_window() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.screen.size = vec2(800.0, 600.0);
    stage.click("a");
    stage.wait_for("Skip hooks");
    stage.frame();
    stage.picture("small-commit");
    let labels = ["Skip hooks", "Stash", "Discard", "Stage", "Commit"];
    let places: Vec<_> = labels.map(|label| stage.find(label)).into();
    let pairs = places.iter().zip(places.iter().skip(1));
    for (left, right) in pairs {
        assert!(left.right() + 8.0 < right.left(), "{places:?}");
    }
}

/// What was done is told at the bottom too.
#[test]
fn a_message_covers_no_button() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.act(|env| {
        operation::start("Something", env, |_, _| {
            Err(Notice::error("It went wrong", &"for\na\nlong\nreason"))
        });
    });
    stage.wait_for("It went wrong");
    stage.picture("message-above");
    let bottom = stage.find("reason").bottom();
    assert!(bottom + 12.0 < stage.find("Stash").top() - 8.0);
}
