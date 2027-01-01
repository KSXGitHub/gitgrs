use super::{
    ask_git, cafe, choose_in_sidebar, commit_of_cafe, expand, opened, wait_to_close, with_origin,
    with_remote,
};
use crate::testing::Stage;
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, fs};

/// The dialog for pushing a ref.
fn pushing(stage: &mut Stage, name: &str) {
    choose_in_sidebar(stage, name, &format!("Push “{name}”…"));
    stage.wait_for("Push reference");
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
    for (button, expected) in [("Cancel", &there), ("Force push", &here)] {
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
fn a_branch_is_pushed_under_a_name_that_is_not_utf_8() {
    let (fixture, remote) = with_remote();
    fixture.git([OsStr::new("update-ref"), cafe(), OsStr::new("feature")]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "caf�");
    stage.click("Smart");
    stage.click("Push");
    stage.wait_for("Pushed to");
    assert_eq!(commit_of_cafe(&remote), commit_of_cafe(&fixture));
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
    assert!(stage.shows("Push reference"));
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
fn a_tag_is_chosen_from_a_list_as_well() {
    let (fixture, remote) = with_remote();
    fixture.git(["tag", "v1", "feature"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.click("Tag");
    stage.click("Choose");
    stage.frame();
    stage.click_last("v1");
    stage.frame();
    stage.click("Push");
    stage.wait_for("Pushed to");
    assert_eq!(remote.git(["tag", "--list"]), "v1");
}

#[test]
fn a_forced_push_needs_the_mouse_and_any_push_a_remote() {
    let (fixture, _remote) = with_remote();
    fixture.git(["remote", "add", "another", "/nowhere"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(stage.shows("Branch to push: feature"));
    stage.write("feature");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.frame();
    assert!(stage.shows("Push reference"), "no remote is chosen");
    stage.click("Smart");
    stage.click("Force");
    let label = stage.find("Remote reference").left_bottom();
    stage.click_at(label + egui::vec2(60.0, 20.0));
    stage.key(Modifiers::NONE, Key::Enter);
    stage.frame();
    assert!(stage.shows("Push reference"), "Enter loses no commits");
}

#[test]
fn the_only_remote_is_chosen_from_the_start() {
    let (fixture, remote) = with_remote();
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(stage.shows("origin"));
    stage.write("elsewhere");
    stage.click("Push");
    wait_to_close(&mut stage, "Push reference");
    stage.wait_until("the branch", |_| {
        ask_git(&remote, &["rev-parse", "--verify", "elsewhere"]).is_some()
    });
}

#[test]
fn the_guess_is_remembered_and_can_be_had_again() {
    let (fixture, _remote) = with_remote();
    fixture.git(["remote", "add", "another", "/nowhere"]);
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
    wait_to_close(&mut stage, "Push reference");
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
    stage.wait_for("Push output");
    assert!(stage.shows("deployed to staging"));
    assert!(!remote.git(["branch", "--list", "feature"]).is_empty());
}

/// Like [`with_remote`], with a second repository that gets every push as well.
fn with_two_remotes() -> (Fixture, [Fixture; 2]) {
    let (fixture, first) = with_remote();
    let second = Fixture::empty_directory();
    second.git(["init", "--quiet", "--bare", "--initial-branch=main"]);
    for remote in [&first, &second] {
        let url = remote.path().display().to_string();
        fixture.git(["config", "--add", "remote.origin.pushurl", &url]);
    }
    (fixture, [first, second])
}

fn push_and_follow(stage: &mut Stage) {
    pushing(stage, "feature");
    stage.click("Smart");
    stage.click("Set upstream");
    stage.click("Push");
}

/// The upstream of `feature` as the configuration has it, whether the remote-tracking branch is
/// there or not.
fn upstream_of(fixture: &Fixture) -> [Option<String>; 2] {
    ["branch.feature.remote", "branch.feature.merge"].map(|key| ask_git(fixture, &["config", key]))
}

fn origin_feature() -> [Option<String>; 2] {
    ["origin", "refs/heads/feature"].map(|value| Some(value.to_owned()))
}

#[test]
fn a_push_that_is_cancelled_tells_which_repositories_have_the_branch() {
    let (fixture, [first, second]) = with_two_remotes();
    let marker = fixture.join(".git/at-the-second");
    let script = format!(
        r#"test "$2" != "{}" || {{ touch "{}"; exec sleep 60; }}"#,
        second.path().display(),
        marker.display(),
    );
    fixture.hook("pre-push", &script);
    let mut stage = opened(&fixture);
    push_and_follow(&mut stage);
    stage.wait_until("the second repository", |_| marker.exists());
    stage.click("Cancel");
    stage.wait_for("Failed to push to origin");
    stage.picture("push-cancelled");
    assert!(stage.shows(&format!("{}: pushed", first.path().display())));
    assert!(stage.shows(&format!("{}: cancelled", second.path().display())));
    assert!(!first.git(["branch", "--list", "feature"]).is_empty());
    assert_eq!(upstream_of(&fixture), origin_feature());
}

/// Make a push to some of two repositories fail, with git and with gitgrs, and compare the
/// upstream that the branch has then.
fn compare_upstream_after_failure(make_fail: impl Fn([&Fixture; 2])) -> [Option<String>; 2] {
    let [ours, theirs] = [with_two_remotes(), with_two_remotes()];
    for (_, remotes) in [&ours, &theirs] {
        make_fail(remotes.each_ref());
    }
    let push = ["push", "--quiet", "--set-upstream", "origin", "feature"];
    assert_eq!(ask_git(&theirs.0, &push), None, "the push fails");
    let mut stage = opened(&ours.0);
    push_and_follow(&mut stage);
    stage.wait_for("Failed to push to origin");
    let ours = upstream_of(&ours.0);
    assert_eq!(ours, upstream_of(&theirs.0));
    ours
}

fn refuse_pushes(remote: &Fixture) {
    remote.hook("pre-receive", "exit 1");
}

#[test]
fn a_branch_that_one_of_two_repositories_takes_follows_the_remote() {
    let missing = |remote: &Fixture| {
        fs::remove_file(remote.join("HEAD")).expect("every repository has this file");
    };
    for upstream in [
        compare_upstream_after_failure(|[_, second]| missing(second)),
        compare_upstream_after_failure(|[first, _]| refuse_pushes(first)),
    ] {
        assert_eq!(upstream, origin_feature());
    }
}

#[test]
fn a_branch_that_no_repository_takes_follows_nothing() {
    let upstream = compare_upstream_after_failure(|remotes| {
        remotes.into_iter().for_each(refuse_pushes);
    });
    assert_eq!(upstream, [None, None]);
}

#[test]
fn an_upstream_that_cannot_be_set_is_told_along_with_a_failed_push() {
    let (fixture, [first, second]) = with_two_remotes();
    refuse_pushes(&second);
    let mut stage = opened(&fixture);
    fixture.write(".git/config.lock", "");
    push_and_follow(&mut stage);
    stage.wait_for("Failed to push to origin");
    stage.picture("push-without-upstream");
    assert!(stage.shows(&format!("{}: pushed", first.path().display())));
    assert!(stage.shows(&format!("{}: the server refused", second.path().display())));
    assert!(stage.shows("The branch is pushed, but its upstream could not be set: "));
}
