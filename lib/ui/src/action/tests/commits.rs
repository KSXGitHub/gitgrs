use super::{choose, expand, fixture, opened, with_remote};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_settings::Column;
use pretty_assertions::assert_eq;

fn pick(stage: &mut Stage, subject: &str, onto: &str) {
    stage.secondary_click(subject);
    stage.wait_for("Cherry-pick onto");
    stage.click("Cherry-pick onto");
    stage.frame();
    stage.click_last(onto);
}

#[test]
fn a_commit_is_checked_out_without_a_branch() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", "Check out detached");
    stage.wait_for("is checked out, and HEAD is detached.");
    assert_eq!(fixture.git(["branch", "--show-current"]), "");
    let (head, first) = (["rev-parse", "HEAD"], ["rev-parse", "main~1"]);
    assert_eq!(fixture.git(head), fixture.git(first));
}

#[test]
fn the_id_of_a_commit_is_copied() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", "Copy SHA");
    stage.frame();
    let id = fixture.git(["rev-parse", "main~1"]);
    assert_eq!(stage.copied.as_deref(), Some(id.as_str()));
}

#[test]
fn a_change_that_is_there_already_is_not_picked() {
    let fixture = fixture();
    fixture.git(["cherry-pick", "feature"]);
    fixture.git(["commit", "--quiet", "--amend", "--message", "Same change"]);
    let before = fixture.git(["rev-parse", "feature"]);
    let mut stage = opened(&fixture);
    pick(&mut stage, "Same change", "feature");
    stage.wait_for("“feature” already has the change of");
    assert_eq!(fixture.git(["rev-parse", "feature"]), before);
}

#[test]
fn the_conflicts_of_a_pick_are_written_when_the_user_says_so() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "feature"]);
    fixture.commit_file("one.txt", "theirs\n", "Change it there");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("one.txt", "ours\n", "Change it here");
    let before = fixture.git(["rev-parse", "feature"]);
    let mut stage = opened(&fixture);
    pick(&mut stage, "Change it here", "feature");
    stage.wait_for("Cherry-pick has conflicts");
    assert!(stage.shows("one.txt"));
    assert!(stage.shows("“feature” will be checked out first."));
    assert_eq!(fixture.git(["branch", "--show-current"]), "main");
    stage.click("Check out");
    stage.wait_for("The conflicts are in the working directory.");
    assert_eq!(fixture.git(["branch", "--show-current"]), "feature");
    assert_eq!(fixture.git(["rev-parse", "feature"]), before);
    let content = fixture.read("one.txt");
    assert!(content.starts_with(b"<<<<<<<"), "{content:?}");
}

/// A merge has no change of its own that could be applied.
#[test]
fn a_merge_is_neither_picked_nor_made_a_patch() {
    let fixture = fixture();
    fixture.git(["merge", "--quiet", "--message", "Merge it", "feature"]);
    let mut stage = opened(&fixture);
    stage.secondary_click("Merge it");
    stage.wait_for("Create patch…");
    assert!(!stage.shows("Cherry-pick onto"));
    stage.click("Create patch…");
    stage.finish_jobs();
    stage.finish_jobs();
    assert_eq!(stage.opened_file(), None);
    assert!(!stage.shows("Create patch"), "the item is off");
}

#[test]
fn a_commit_is_pushed_to_a_branch_of_another_name() {
    let (fixture, remote) = with_remote();
    let id = fixture.git(["rev-parse", "main~1"]);
    let label = format!("Push “{}”…", id.get(..10).expect("it is longer"));
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", &label);
    stage.wait_for(&format!("Commit to push: {id}"));
    // There is no name that could be guessed.
    stage.click("Push");
    assert!(stage.shows("Push reference"));
    assert!(!stage.shows("is not a valid name"));
    let label = stage.find("Remote reference").left_bottom();
    stage.click_at(label + egui::vec2(60.0, 20.0));
    stage.write("backup");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert_eq!(remote.git(["rev-parse", "backup"]), id);
}

#[test]
fn a_column_is_shown_or_hidden_from_the_menu() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let columns = [Column::Subject];
    stage.files.preferences.update(move |preferences| {
        preferences.general.columns = columns.to_vec();
    });
    stage.frame();
    for (column, expected) in [
        ("Author", vec![Column::Subject, Column::Author]),
        ("Subject", vec![Column::Author]),
        // One is always left.
        ("Author", vec![Column::Author]),
    ] {
        stage.key(Modifiers::NONE, Key::Escape);
        stage.secondary_click_at(egui::pos2(1340.0, 69.0));
        stage.wait_for("Visible columns");
        stage.click("Visible columns");
        stage.frame();
        stage.click_last(column);
        stage.frame();
        let shown = stage.files.preferences.get().general.columns.clone();
        assert_eq!(shown, expected);
    }
}

#[test]
fn a_stash_among_the_commits_has_the_menu_of_a_stash() {
    let fixture = fixture();
    fixture.write("one.txt", "stashed\n");
    fixture.git(["stash", "push", "--quiet", "--message", "Half done"]);
    let mut stage = opened(&fixture);
    expand(&mut stage, "Stash");
    stage.wait_for("stash@{0}");
    stage.click("stash@{0}");
    stage.wait_for("On main: Half done");
    let row = stage.find("On main: Half done").center();
    stage.secondary_click_at(row);
    stage.wait_for("Copy SHA");
    stage.click_last("Stash");
    stage.frame();
    stage.click("Pop");
    stage.wait_for("The changes are back");
    assert_eq!(fixture.read("one.txt"), b"stashed\n");
}

/// A commit that another program makes takes the first row.
#[test]
fn an_open_menu_stays_with_its_commit() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let wanted = fixture.git(["rev-parse", "HEAD"]);
    stage.secondary_click("Add the third file");
    stage.wait_for("Create branch…");
    fixture.commit("Newer");
    stage.wait_for("Newer");
    stage.click("Create branch…");
    stage.wait_for("Create branch");
    stage.write("here");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_until("the branch", |_| super::is_branch(&fixture, "here"));
    assert_eq!(fixture.git(["rev-parse", "here"]), wanted);
}
