use super::{choose, expand, fixture, opened, wait_to_close};
use crate::testing::Stage;
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// A repository with one stash, and a window that shows it in the sidebar.
fn with_stash(prepare: impl FnOnce(&Fixture)) -> (Fixture, Stage) {
    let fixture = fixture();
    fixture.write("one.txt", "stashed\n");
    fixture.git(["add", "one.txt"]);
    fixture.git(["stash", "push", "--quiet", "--message", "Half done"]);
    prepare(&fixture);
    let mut stage = opened(&fixture);
    expand(&mut stage, "Stash");
    stage.wait_for("stash@{0}");
    (fixture, stage)
}

fn stashes(fixture: &Fixture) -> usize {
    fixture.git(["stash", "list"]).lines().count()
}

#[test]
fn a_stash_is_dropped_once_the_user_agrees() {
    let (fixture, mut stage) = with_stash(|_| {});
    for (button, left) in [("Cancel", 1), ("Drop", 0)] {
        choose(&mut stage, "stash@{0}", "Drop…");
        stage.wait_for("Confirm stash deletion");
        assert!(stage.shows("Half done"));
        stage.click(button);
        wait_to_close(&mut stage, "Confirm stash deletion");
        stage.wait_until("the end", |_| stashes(&fixture) == left);
    }
    assert_eq!(fixture.read("one.txt"), b"one\n");
}

#[test]
fn a_stash_that_conflicts_is_kept() {
    let (fixture, mut stage) = with_stash(|fixture| {
        fixture.commit_file("one.txt", "committed\n", "Change the first file");
    });
    choose(&mut stage, "stash@{0}", "Pop");
    stage.wait_for("Some files have conflicts now, so the stash is still there.");
    assert_eq!(stashes(&fixture), 1);
    let conflicts = fixture.git(["diff", "--name-only", "--diff-filter=U"]);
    assert_eq!(conflicts, "one.txt");
}

#[test]
fn a_stash_that_was_staged_is_staged_again() {
    let (fixture, mut stage) = with_stash(|_| {});
    choose(&mut stage, "stash@{0}", "Pop");
    stage.wait_for("The changes are back.");
    assert_eq!(stashes(&fixture), 0);
    assert_eq!(fixture.git(["diff", "--cached", "--name-only"]), "one.txt");
}

#[test]
fn another_program_can_take_a_stash_away() {
    let (fixture, mut stage) = with_stash(|_| {});
    choose(&mut stage, "stash@{0}", "Drop…");
    stage.wait_for("Confirm stash deletion");
    fixture.git(["stash", "drop", "--quiet"]);
    stage.click("Drop");
    stage.wait_for("Failed to drop stash");
}

/// The list shifts when another program stashes something.
#[test]
fn an_open_menu_stays_with_its_stash() {
    let (fixture, mut stage) = with_stash(|_| {});
    stage.secondary_click("stash@{0}");
    stage.wait_for("Pop");
    fixture.write("one.txt", "newer\n");
    fixture.git(["stash", "push", "--quiet", "--message", "Newer"]);
    stage.wait_for("stash@{1}");
    stage.click("Pop");
    stage.wait_until("the end", |_| stashes(&fixture) == 1);
    assert_eq!(
        fixture.git(["stash", "list", "--format=%s"]),
        "On main: Newer",
    );
}

#[test]
fn a_menu_closes_when_its_stash_is_gone() {
    let (fixture, mut stage) = with_stash(|fixture| {
        fixture.write("one.txt", "newer\n");
        fixture.git(["stash", "push", "--quiet", "--message", "Newer"]);
    });
    stage.secondary_click("stash@{0}");
    stage.wait_for("Pop");
    fixture.git(["stash", "drop", "--quiet"]);
    stage.wait_until("the menu to close", |stage| !stage.shows("Pop"));
    assert!(stage.shows("stash@{0}"));
}
