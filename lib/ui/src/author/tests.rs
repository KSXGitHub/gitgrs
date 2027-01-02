use crate::testing::Stage;
use bstr::ByteSlice;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::fs;

const ENTER: (Modifiers, Key) = (Modifiers::NONE, Key::Enter);

fn global(stage: &Stage) -> String {
    let file = stage.user_home().join(".gitconfig");
    fs::read_to_string(file).unwrap_or_default()
}

/// Show the dialog through the menu.
fn show(stage: &mut Stage) {
    stage.key(Modifiers::NONE, Key::F10);
    stage.wait_for("Author details");
    stage.click("Author details");
    stage.wait_for("E-mail address");
}

fn opened(fixture: &Fixture) -> Stage {
    fixture.commit_file("one.txt", "", "Begin");
    let mut stage = Stage::open(fixture);
    fs::create_dir(stage.user_home()).expect("make a home directory");
    let text = "[user]\n\tname = Global\n\temail = global@example.com\n";
    fs::write(stage.user_home().join(".gitconfig"), text).expect("write the configuration");
    stage.wait_for("Begin");
    stage
}

fn replace(stage: &mut Stage, text: &str) {
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write(text);
}

#[test]
fn the_details_of_the_user_are_kept_for_every_repository() {
    let mut stage = Stage::with_home();
    stage.wait_for("Enter your name and e-mail address");
    stage.click("Enter your name and e-mail address");
    stage.wait_for("E-mail address");
    stage.write("  Nguyễn A ");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.write("a@example.com");
    stage.settled_picture("author");
    stage.key(ENTER.0, ENTER.1);
    stage.wait_until("the link to go", |stage| !stage.shows("Enter your name"));
    let expected = "[user]\n\tname = Nguyễn A\n\temail = a@example.com\n";
    assert_eq!(global(&stage), expected);
}

#[test]
fn a_repository_can_have_details_of_its_own() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    let before = global(&stage);
    show(&mut stage);
    stage.settled_picture("author-of-repository");
    assert!(stage.shows("A U Thor") && stage.shows("author@example.com"));
    replace(&mut stage, "Somebody");
    stage.key(ENTER.0, ENTER.1);
    stage.wait_until("the dialog to close", |stage| {
        !stage.shows("E-mail address")
    });
    assert_eq!(fixture.git(["config", "user.name"]), "Somebody");
    assert_eq!(fixture.git(["config", "user.email"]), "author@example.com");
    assert_eq!(global(&stage), before);
}

#[test]
fn a_repository_can_give_up_its_own_details() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    show(&mut stage);
    stage.click("Override global details");
    assert!(stage.shows("global@example.com") && stage.shows("will be deleted"));
    stage.settled_picture("author-override");
    stage.key(ENTER.0, ENTER.1);
    assert!(
        stage.shows("E-mail address"),
        "Enter does not delete anything",
    );
    stage.click("Use global details");
    stage.wait_until("the dialog to close", |stage| {
        !stage.shows("E-mail address")
    });
    assert!(!String::from_utf8_lossy(&fixture.read(".git/config")).contains("[user]"));
}

#[test]
fn a_broken_configuration_is_reported() {
    let mut stage = Stage::with_home();
    fs::write(stage.user_home().join(".gitconfig"), "[user\n").expect("write the file");
    stage.key(Modifiers::NONE, Key::F10);
    stage.wait_for("Author details");
    stage.click("Author details");
    stage.wait_for("The author details could not be read");
}

#[test]
fn a_file_that_cannot_be_written_keeps_the_dialog_open() {
    let mut stage = Stage::with_home();
    fs::write(stage.user_home().join(".gitconfig.lock"), "").expect("write the file");
    show(&mut stage);
    stage.write("A");
    stage.key(ENTER.0, ENTER.1);
    stage.wait_for("The author details could not be saved");
    stage.settled_picture("author-failed");
    assert!(stage.shows("E-mail address"));
}

#[test]
fn an_address_with_a_bracket_is_refused() {
    let mut stage = Stage::with_home();
    show(&mut stage);
    stage.write("A <a@example.com>");
    stage.wait_for("can hold < or >");
    stage.key(ENTER.0, ENTER.1);
    assert!(stage.shows("E-mail address") && global(&stage).is_empty());
}

/// Change the address of somebody whose name is not UTF-8.
fn change_address(stage: &mut Stage) {
    show(stage);
    assert!(stage.shows("Andr�"));
    stage.key(Modifiers::NONE, Key::Tab);
    replace(stage, "andre@example.com");
    stage.key(ENTER.0, ENTER.1);
    stage.wait_until("the dialog to close", |stage| {
        !stage.shows("E-mail address")
    });
}

#[test]
fn a_changed_address_leaves_the_bytes_of_the_name_alone() {
    let mut stage = Stage::with_home();
    let file = stage.user_home().join(".gitconfig");
    fs::write(&file, b"[user]\n\tname = Andr\xE9\n\temail = a\n").expect("write the file");
    change_address(&mut stage);
    let expected = b"[user]\n\tname = Andr\xE9\n\temail = andre@example.com\n";
    let found = fs::read(&file).expect("read the file");
    assert_eq!(found.as_bstr(), expected.as_bstr());
}

#[test]
fn details_of_a_repository_keep_the_bytes_that_were_not_changed() {
    let fixture = Fixture::new();
    let mut stage = opened(&fixture);
    for key in ["user.name", "user.email"] {
        fixture.git(["config", "--unset", key]);
    }
    let text = b"[user]\n\tname = Andr\xE9\n\temail = global\n";
    fs::write(stage.user_home().join(".gitconfig"), text).expect("write the configuration");
    show(&mut stage);
    stage.click("Override global details");
    stage.click("Save");
    stage.wait_until("the dialog to close", |stage| {
        !stage.shows("E-mail address")
    });
    change_address(&mut stage);
    let config = fixture.read(".git/config");
    assert!(config.contains_str(b"\tname = Andr\xE9\n"));
    assert!(config.contains_str("\temail = andre@example.com\n"));
}
