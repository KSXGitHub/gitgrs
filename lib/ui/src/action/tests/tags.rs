use super::{ask_git, choose, expand, fixture, opened, wait_to_close};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// A repository with the tag `v1`, and a window that shows it in the sidebar.
fn with_tag() -> (Fixture, Stage) {
    let fixture = fixture();
    fixture.git(["tag", "v1", "HEAD~1"]);
    let mut stage = opened(&fixture);
    expand(&mut stage, "Tags");
    stage.wait_for("v1");
    (fixture, stage)
}

fn tags(fixture: &Fixture) -> String {
    fixture.git(["tag", "--list"])
}

#[test]
fn a_tag_is_deleted_once_the_user_agrees() {
    let (fixture, mut stage) = with_tag();
    for (button, left) in [("Cancel", "v1"), ("Delete", "")] {
        choose(&mut stage, "v1", "Delete…");
        stage.wait_for("The tag “v1” will be deleted here.");
        stage.click(button);
        wait_to_close(&mut stage, "Confirm tag deletion");
        stage.wait_until("the end", |_| tags(&fixture) == left);
    }
    stage.wait_until("the tag to go", |stage| stage.find_all("v1").is_empty());
}

#[test]
fn a_tag_can_be_deleted_while_no_branch_is_checked_out() {
    let (fixture, mut stage) = with_tag();
    fixture.git(["switch", "--quiet", "--detach"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_until("the branch to be left", |stage| {
        !stage.shows("HEAD -> main")
    });
    // The list of the refs is read again as well, and has a row more above the tag then.
    stage.finish_jobs();
    choose(&mut stage, "v1", "Delete…");
    stage.wait_for("The tag “v1” will be deleted here.");
}

#[test]
fn a_tag_is_renamed() {
    let (fixture, mut stage) = with_tag();
    fixture.git(["tag", "taken"]);
    stage.key(Modifiers::NONE, Key::F5);
    // It comes before the other, which moves while it has its menu otherwise.
    stage.wait_for("taken");
    choose(&mut stage, "v1", "Rename…");
    stage.wait_for("Rename “v1”");
    // It is the name that it has already.
    stage.key(Modifiers::NONE, Key::Enter);
    stage.finish_jobs();
    assert!(stage.shows("Rename “v1”"));
    assert!(!stage.shows("Failed to rename"));
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("taken");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Failed to rename");
    assert_eq!(tags(&fixture), "taken\nv1");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("v2");
    stage.key(Modifiers::NONE, Key::Enter);
    wait_to_close(&mut stage, "Rename “v1”");
    assert_eq!(tags(&fixture), "taken\nv2");
    let (new, old) = (["rev-parse", "v2"], ["rev-parse", "HEAD~1"]);
    assert_eq!(fixture.git(new), fixture.git(old));
}

#[test]
fn a_tag_whose_name_is_taken_is_not_created() {
    let (fixture, mut stage) = with_tag();
    let before = fixture.git(["rev-parse", "v1"]);
    stage.click("All commits");
    stage.wait_for("Add the third file");
    choose(&mut stage, "Add the third file", "Create tag…");
    stage.wait_for("Tag name");
    stage.write("v1");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Failed to create tag");
    assert!(stage.shows("Tag name"));
    assert_eq!(fixture.git(["rev-parse", "v1"]), before);
}

#[test]
fn a_tag_without_a_message_is_a_plain_one() {
    let (fixture, mut stage) = with_tag();
    stage.click("All commits");
    stage.wait_for("Add the third file");
    choose(&mut stage, "Add the third file", "Create tag…");
    stage.wait_for("Tag name");
    stage.write("v2");
    stage.key(Modifiers::NONE, Key::Enter);
    wait_to_close(&mut stage, "Create tag");
    assert_eq!(fixture.git(["cat-file", "-t", "v2"]), "commit");
    stage.secondary_click("v1");
    stage.wait_for("Copy name");
    assert!(!stage.shows("Show tag info"), "there is none");
    stage.click("Copy name");
    stage.frame();
    assert_eq!(stage.copied.as_deref(), Some("v1"));
}

#[test]
fn a_branch_starts_at_a_tag() {
    let (fixture, mut stage) = with_tag();
    choose(&mut stage, "v1", "Create branch…");
    stage.wait_for("Branch name");
    stage.write("fixes");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("“fixes” is checked out.");
    let start = ask_git(&fixture, &["rev-parse", "v1"]);
    assert_eq!(ask_git(&fixture, &["rev-parse", "fixes"]), start);
}
