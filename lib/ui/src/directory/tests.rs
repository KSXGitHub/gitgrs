use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::fs;

/// A dialog for a directory, in a home directory with something in it.
fn choosing() -> Stage {
    let mut stage = Stage::with_home();
    for name in ["Music", "music-old", "src/one", "src/two", ".hidden"] {
        let path = stage.user_home().join(name);
        fs::create_dir_all(path).expect("make a directory");
    }
    let git = Fixture::empty_directory();
    git.git_in(&stage.user_home(), ["init", "--quiet", "src/one"]);
    fs::write(stage.user_home().join("file"), "").expect("write a file");
    stage.key(Modifiers::COMMAND, Key::O);
    stage.wait_for("Music");
    stage
}

fn field(stage: &Stage) -> String {
    let home = stage.user_home().display().to_string();
    let texts = stage.texts();
    let field = texts.iter().find(|text| text.starts_with(&home));
    field.expect("a path").replace(&home, "~")
}

#[test]
fn directories_are_walked_with_the_pointer() {
    let mut stage = choosing();
    assert!(!stage.shows(".hidden") && !stage.shows("file"));
    stage.click("Show hidden directories");
    assert!(stage.shows(".hidden"));
    stage.click("src");
    assert_eq!(field(&stage), "~/src");
    stage.double_click("src");
    stage.wait_for("two");
    assert_eq!(field(&stage), "~/src/");
    assert!(stage.shows("repository"));
    stage.click("one");
    stage.settled_picture("directory");
    stage.click("Home");
    stage.wait_for("Music");
    assert_eq!(field(&stage), "~/");
}

#[test]
fn a_typed_path_is_completed() {
    let mut stage = choosing();
    stage.write("mu");
    assert!(stage.shows("Music") && stage.shows("music-old") && !stage.shows("src"));
    stage.write("s");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("~/sr");
    stage.wait_until("the list", |stage| stage.shows("src"));
    stage.key(Modifiers::NONE, Key::Tab);
    stage.wait_for("two");
    assert_eq!(field(&stage), "~/src/");
    stage.key(Modifiers::NONE, Key::ArrowDown);
    stage.key(Modifiers::NONE, Key::ArrowDown);
    assert_eq!(field(&stage), "~/src/two");
    stage.key(Modifiers::NONE, Key::ArrowUp);
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("All commits");
}

/// The fields of two dialogs have the same id, and egui remembers a cursor by that.
#[test]
fn the_cursor_starts_at_the_end_whatever_was_written_before() {
    let mut stage = choosing();
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("~/");
    stage.key(Modifiers::NONE, Key::Escape);
    stage.key(Modifiers::COMMAND, Key::O);
    stage.wait_for("Music");
    stage.write("Mus");
    assert_eq!(field(&stage), "~/Mus");
    let undo = (Modifiers::COMMAND, Key::Z);
    stage.key(undo.0, undo.1);
    stage.key(undo.0, undo.1);
    assert!(field(&stage).starts_with("~/"), "the other path is gone");
}

#[test]
fn an_empty_directory_says_so() {
    let mut stage = Stage::with_home();
    stage.key(Modifiers::COMMAND, Key::O);
    stage.wait_for("There is no directory in here");
    fs::create_dir(stage.user_home().join(".hidden")).expect("make a directory");
    stage.key(Modifiers::NONE, Key::Escape);
    stage.key(Modifiers::COMMAND, Key::O);
    stage.wait_for("There is no directory in here, unless it is hidden");
}

#[test]
fn a_directory_that_is_not_there_cannot_be_opened() {
    let mut stage = choosing();
    stage.write("nowhere");
    stage.wait_for("There is no such directory.");
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("Open repository"));
    stage.write("/else/");
    stage.wait_until("the answer", |stage| !stage.shows("Reading…"));
    assert!(stage.shows("There is no such directory."));
    assert!(!stage.shows("os error"), "one sentence is enough");
    stage.settled_picture("no-directory");
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("Open repository"));
}

#[test]
fn an_empty_list_says_why() {
    let mut stage = choosing();
    stage.write("nowhere");
    stage.wait_for("No directory has such a name, unless it is hidden");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("~/file/");
    stage.wait_until("the reason", |stage| {
        let texts = stage.texts();
        texts.iter().any(|text| text.starts_with("Not a directory"))
    });
}
