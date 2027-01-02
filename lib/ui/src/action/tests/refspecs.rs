//! Remotes whose branches have other names here than they have there.

use super::{ask_git, choose_in_sidebar, expand, in_sidebar, opened, wait_to_close, with_remote};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// A remote with the branches `topic` and `team/topic`, the second of which is called
/// `origin/topic` here.
fn with_team() -> (Fixture, Fixture) {
    let (fixture, remote) = with_remote();
    let refspec = "+refs/heads/team/*:refs/remotes/origin/*";
    fixture.git(["config", "remote.origin.fetch", refspec]);
    let pushed = ["main:refs/heads/topic", "feature:refs/heads/team/topic"];
    fixture.git([["push", "--quiet", "origin"].as_slice(), &pushed].concat());
    fixture.git(["fetch", "--quiet", "origin"]);
    (fixture, remote)
}

fn branches(remote: &Fixture) -> String {
    remote.git(["for-each-ref", "--format=%(refname:short)", "refs/heads"])
}

fn open_origin(fixture: &Fixture) -> Stage {
    let mut stage = opened(fixture);
    expand(&mut stage, "Remotes");
    stage.wait_for("origin");
    stage.double_click("origin");
    stage.wait_until("the branches", |stage| {
        stage
            .find_all("topic")
            .iter()
            .any(|place| place.left() < 250.0)
    });
    stage
}

#[test]
fn the_branch_that_is_deleted_is_the_one_that_the_refspec_names() {
    let (fixture, remote) = with_team();
    let mut stage = open_origin(&fixture);
    let place = in_sidebar(&stage, "topic");
    stage.secondary_click_at(place);
    stage.wait_for("Delete…");
    stage.click("Delete…");
    stage.wait_for("The branch “team/topic” will be deleted from origin");
    stage.click("Delete");
    wait_to_close(&mut stage, "Confirm remote branch deletion");
    stage.wait_for("Pushed to");
    assert_eq!(branches(&remote), "topic");
    assert_eq!(
        ask_git(&fixture, &["rev-parse", "--verify", "origin/topic"]),
        None,
    );
}

#[test]
fn a_branch_is_pushed_to_the_branch_that_it_follows() {
    let (fixture, remote) = with_team();
    fixture.git([
        "branch",
        "--quiet",
        "--set-upstream-to=origin/topic",
        "main",
    ]);
    let before = remote.git(["rev-parse", "topic"]);
    fixture.git(["switch", "--quiet", "--create", "merged", "feature"]);
    fixture.git(["branch", "--quiet", "--set-upstream-to=origin/topic"]);
    fixture.commit_file("four.txt", "four\n", "Add the fourth file");
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, "merged", "Push “merged”…");
    stage.wait_for("Push reference");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert_eq!(
        remote.git(["rev-parse", "team/topic"]),
        fixture.git(["rev-parse", "merged"]),
    );
    assert_eq!(remote.git(["rev-parse", "topic"]), before);
}

#[test]
fn the_branches_to_push_to_have_the_names_of_the_remote() {
    let (fixture, remote) = with_team();
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, "feature", "Push “feature”…");
    stage.wait_for("Push reference");
    stage.click("Choose");
    stage.wait_for("team/topic");
    stage.click("team/topic");
    stage.click("Push");
    stage.wait_for("Pushed to");
    assert_eq!(branches(&remote), "team/topic\ntopic");
    let merge = ask_git(&fixture, &["config", "branch.feature.merge"]);
    assert_eq!(merge.as_deref(), Some("refs/heads/team/topic"));
}

/// Nobody can tell which of two branches is meant.
#[test]
fn nothing_is_deleted_if_two_branches_are_fetched_to_one_name() {
    let (fixture, remote) = with_team();
    let refspec = "+refs/heads/*:refs/remotes/origin/*";
    fixture.git(["config", "--add", "remote.origin.fetch", refspec]);
    let mut stage = open_origin(&fixture);
    let place = in_sidebar(&stage, "topic");
    stage.secondary_click_at(place);
    stage.wait_for("Delete…");
    stage.click("Delete…");
    stage.wait_for("Failed to delete “origin/topic”");
    assert!(!stage.shows("Confirm remote branch deletion"));
    assert_eq!(branches(&remote), "team/topic\ntopic");
}
