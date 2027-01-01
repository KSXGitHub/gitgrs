use super::{ask_git, choose_in_sidebar, expand, opened, wait_to_close, with_origin, with_remote};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// The dialog for pushing a ref.
fn pushing(stage: &mut Stage, name: &str) {
    choose_in_sidebar(stage, name, &format!("Push “{name}”…"));
    stage.wait_for("Push Reference");
}

/// `feature` has another commit here than on the remote, so that neither has both.
fn diverged() -> (Fixture, Fixture, String) {
    let (fixture, remote) = with_origin();
    fixture.git(["switch", "--quiet", "feature"]);
    fixture.git(["branch", "--quiet", "--set-upstream-to=origin/feature"]);
    fixture.git(["commit", "--quiet", "--amend", "--message", "Say it better"]);
    fixture.git(["switch", "--quiet", "main"]);
    let there = remote.git(["rev-parse", "feature"]);
    (fixture, remote, there)
}

#[test]
fn a_push_that_would_lose_commits_is_refused() {
    let (fixture, remote, there) = diverged();
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    // The branch goes where it came from, without another question.
    stage.click("Push");
    stage.wait_for("Failed to push to origin");
    assert_eq!(remote.git(["rev-parse", "feature"]), there);
}

#[test]
fn commits_are_only_lost_once_the_user_agrees() {
    let (fixture, remote, there) = diverged();
    let mut stage = opened(&fixture);
    let here = fixture.git(["rev-parse", "feature"]);
    for (button, expected) in [("Cancel", &there), ("Push force", &here)] {
        pushing(&mut stage, "feature");
        stage.click("Force");
        stage.click("Push");
        stage.wait_for("Commits that are only there will be lost.");
        assert_eq!(remote.git(["rev-parse", "feature"]), there);
        stage.click(button);
        wait_to_close(&mut stage, "Confirm forced push");
        let pushed = || remote.git(["rev-parse", "feature"]);
        stage.wait_until("the end", |_| pushed() == *expected);
        stage.finish_jobs();
    }
    stage.wait_for("Pushed to");
}

#[test]
fn a_tag_is_pushed_as_a_tag() {
    let (fixture, remote) = with_remote();
    fixture.git(["tag", "v1", "feature"]);
    let mut stage = opened(&fixture);
    expand(&mut stage, "Tags");
    stage.wait_for("v1");
    pushing(&mut stage, "v1");
    assert!(stage.shows("Tag to push: v1"));
    stage.click("Smart");
    stage.click("Push");
    stage.wait_for("Pushed to");
    assert_eq!(remote.git(["tag", "--list"]), "v1");
    assert_eq!(remote.git(["branch", "--list"]), "");
}

#[test]
fn the_target_is_spelled_in_full_if_the_user_wants_to() {
    let (fixture, remote) = with_remote();
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.click("Smart");
    stage.click("Custom");
    // A short name is none in full.
    stage.click("Push");
    assert!(stage.shows("Push Reference"));
    let fields = stage.find_all("refs/heads/feature");
    assert!(fields.is_empty());
    let label = stage.find("Remote reference").left_bottom();
    stage.click_at(label + egui::vec2(60.0, 20.0));
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("refs/reviews/1");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    let pushed = ask_git(&remote, &["rev-parse", "refs/reviews/1"]);
    assert_eq!(pushed, ask_git(&fixture, &["rev-parse", "feature"]));
    assert_eq!(remote.git(["branch", "--list"]), "");
}

#[test]
fn a_branch_of_the_remote_is_chosen_from_a_list() {
    let (fixture, remote) = with_origin();
    fixture.git(["switch", "--quiet", "--create", "next", "main"]);
    fixture.commit_file("four.txt", "four\n", "Add the fourth file");
    let mut stage = opened(&fixture);
    pushing(&mut stage, "next");
    stage.click("Smart");
    stage.click("Choose");
    stage.frame();
    stage.picture("push-choose");
    stage.click_last("main");
    stage.frame();
    stage.click("Push");
    stage.wait_for("Pushed to");
    let pushed = remote.git(["log", "-1", "--format=%s", "main"]);
    assert_eq!(pushed, "Add the fourth file");
    assert_eq!(ask_git(&remote, &["rev-parse", "--verify", "next"]), None);
}

#[test]
fn the_guess_is_remembered_and_can_be_had_again() {
    let (fixture, _remote) = with_remote();
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    let fields = |stage: &Stage| {
        stage
            .texts()
            .iter()
            .filter(|text| **text == "origin")
            .count()
    };
    assert_eq!(fields(&stage), 0);
    stage.click("Smart");
    stage.frame();
    assert_eq!(fields(&stage), 1);
    assert!(stage.files.preferences.get().general.smart_push);
    stage.write("x");
    stage.click("Restart");
    stage.frame();
    stage.click("Cancel");
    wait_to_close(&mut stage, "Push Reference");
    pushing(&mut stage, "feature");
    assert_eq!(fields(&stage), 1, "the next dialog guesses at once");
}

#[test]
fn what_a_server_says_about_a_push_that_it_takes_can_be_read() {
    let (fixture, remote) = with_remote();
    remote.hook("post-receive", "echo 'deployed to staging'");
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.click("Smart");
    stage.click("Push");
    stage.wait_for("Push Output");
    assert!(stage.shows("deployed to staging"));
    assert!(!remote.git(["branch", "--list", "feature"]).is_empty());
}
