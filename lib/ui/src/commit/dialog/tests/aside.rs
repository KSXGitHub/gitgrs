//! What becomes of a message while the dialog is about another commit.

use super::{dialog, dialog_in, fixture, wait_to_close};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use pretty_assertions::assert_eq;

#[test]
fn what_was_written_for_the_amended_commit_comes_back_with_it() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Mine");
    let toggle = |stage: &mut Stage, text: &str| {
        stage.click("Amend previous commit");
        stage.wait_for(text);
    };
    toggle(&mut stage, "Add the old file");
    stage.click("Add the old file");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("Edited");
    stage.click("Change author");
    stage.wait_for("Author name");
    stage.click("A U Thor");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("Somebody");
    toggle(&mut stage, "Mine");
    assert!(!stage.shows("Edited") && !stage.shows("Somebody"));
    toggle(&mut stage, "Edited");
    assert!(stage.shows("Somebody") && !stage.shows("Mine"));
    toggle(&mut stage, "Mine");
    // The text was about another commit.
    fixture.git([
        "commit",
        "--quiet",
        "--amend",
        "-m",
        "Somebody else was here",
    ]);
    toggle(&mut stage, "Somebody else was here");
    assert!(!stage.shows("Edited"));
    let messages = stage.files.messages.get();
    assert_eq!(messages.texts(), ["Edited\n"]);
}

#[test]
fn what_was_set_aside_is_offered_again_if_the_user_wrote_it() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    let toggle = |stage: &mut Stage, text: &str| {
        stage.click("Amend previous commit");
        stage.wait_for(text);
    };
    stage.write("Mine");
    toggle(&mut stage, "Add the old file");
    stage.key(Modifiers::NONE, Key::Escape);
    wait_to_close(&mut stage);
    let texts = |stage: &Stage| stage.files.messages.get().texts();
    assert_eq!(texts(&stage), ["Add the old file\n", "Mine\n"]);
    stage
        .files
        .messages
        .update(|messages| *messages = Default::default());
    let mut stage = dialog_in(stage);
    stage.write("Another");
    toggle(&mut stage, "Add the old file");
    toggle(&mut stage, "Another");
    stage.key(Modifiers::NONE, Key::Escape);
    wait_to_close(&mut stage);
    // Nobody has changed the message of the last commit.
    assert_eq!(texts(&stage), ["Another\n"]);
}
