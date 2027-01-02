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

/// Choose a remote in the dialog for pushing, which has none yet.
fn choose_remote(stage: &mut Stage, name: &str) {
    let label = stage.find("Remote").left_bottom();
    stage.click_at(label + egui::vec2(60.0, 20.0));
    stage.wait_for(name);
    stage.click(name);
    stage.frame();
}

/// Whether the box for the upstream is ticked. Nothing is drawn in one that is not.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is on screen"
)]
fn sets_upstream(stage: &mut Stage) -> bool {
    stage.frame();
    let middle = stage.find("Set upstream").left_center() - egui::vec2(14.0, 0.0);
    let (left, top) = (middle.x as usize - 4, middle.y as usize - 4);
    let mut places = (0..64).map(|place| [left + place % 8, top + place / 8]);
    places.any(|place| stage.pixel(place) != stage.pixel([left, top]))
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
    assert_eq!(upstream_of(&fixture), [None, None], "a tag is no upstream");
}

#[test]
fn a_forced_push_needs_the_mouse_and_any_push_a_remote() {
    let (fixture, _remote) = with_remote();
    fixture.git(["remote", "add", "another", "/nowhere"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(stage.shows("Branch to push: feature"));
    stage.key(Modifiers::NONE, Key::Enter);
    stage.frame();
    assert!(stage.shows("Push reference"), "no remote is chosen");
    choose_remote(&mut stage, "origin");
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
fn a_new_branch_is_pushed_by_opening_the_dialog_and_pressing_enter() {
    let (fixture, remote) = with_remote();
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.settled_picture("push");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    let pushed = remote.git(["log", "-1", "--format=%s", "feature"]);
    assert_eq!(pushed, "Add the second file");
    assert_eq!(upstream_of(&fixture), origin_feature());
}

#[test]
fn a_branch_follows_nothing_if_the_user_does_not_want_it_to() {
    let (fixture, _remote) = with_remote();
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.click("Set upstream");
    stage.click("Push");
    stage.wait_for("Pushed to");
    assert_eq!(upstream_of(&fixture), [None, None]);
}

#[test]
fn a_branch_keeps_its_upstream_when_it_is_pushed_elsewhere() {
    let (fixture, remote) = with_origin();
    fixture.git([
        "branch",
        "--quiet",
        "--set-upstream-to=origin/feature",
        "feature",
    ]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.write("backup");
    stage.click("Push");
    stage.wait_for("Pushed to");
    assert!(ask_git(&remote, &["rev-parse", "--verify", "backup"]).is_some());
    assert_eq!(upstream_of(&fixture), origin_feature());
}

#[test]
fn a_branch_that_follows_another_one_here_goes_on_to_do_so() {
    let (fixture, remote) = with_remote();
    fixture.git(["branch", "--quiet", "--set-upstream-to=main", "feature"]);
    let before = upstream_of(&fixture);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(!sets_upstream(&mut stage));
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert!(ask_git(&remote, &["rev-parse", "--verify", "feature"]).is_some());
    assert_eq!(upstream_of(&fixture), before);
}

#[test]
fn a_branch_goes_back_to_an_upstream_that_is_gone() {
    let (fixture, remote) = with_remote();
    fixture.git(["config", "branch.feature.remote", "origin"]);
    fixture.git(["config", "branch.feature.merge", "refs/heads/shared"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(!sets_upstream(&mut stage), "it follows that already");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert!(ask_git(&remote, &["rev-parse", "--verify", "shared"]).is_some());
}

#[test]
fn a_branch_leaves_a_remote_that_is_gone() {
    let (fixture, _remote) = with_remote();
    fixture.git(["config", "branch.feature.remote", "gone"]);
    fixture.git(["config", "branch.feature.merge", "refs/heads/feature"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(sets_upstream(&mut stage));
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert_eq!(upstream_of(&fixture), origin_feature());
}

#[test]
fn a_ref_of_another_kind_is_pushed_under_its_whole_name() {
    let (fixture, remote) = with_remote();
    fixture.git(["update-ref", "refs/notes/x", "feature"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "refs/notes/x");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert!(ask_git(&remote, &["rev-parse", "--verify", "refs/notes/x"]).is_some());
}

#[test]
fn only_a_branch_with_a_remote_to_go_to_can_get_an_upstream() {
    let (fixture, _remote) = with_remote();
    fixture.git(["tag", "v1", "feature"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(sets_upstream(&mut stage));
    stage.click("Tag");
    assert!(!sets_upstream(&mut stage), "a tag is no upstream");
    stage.click("Branch");
    assert!(sets_upstream(&mut stage), "the wish is not forgotten");
    stage.click("Cancel");
    wait_to_close(&mut stage, "Push reference");
    expand(&mut stage, "Tags");
    stage.wait_for("v1");
    pushing(&mut stage, "v1");
    assert!(!sets_upstream(&mut stage), "a tag follows nothing");
}

#[test]
fn a_box_that_is_off_does_not_react_to_a_click() {
    // What the branch follows is not there, which does not free it to follow something else.
    let (fixture, _remote) = with_remote();
    fixture.git(["config", "branch.feature.remote", "origin"]);
    fixture.git(["config", "branch.feature.merge", "refs/heads/feature"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.click("Set upstream");
    let label = stage.find("Remote reference").left_bottom();
    stage.click_at(label + egui::vec2(60.0, 20.0));
    stage.write("2");
    assert!(!sets_upstream(&mut stage));
}

#[test]
fn one_of_several_remotes_is_chosen_by_the_user() {
    let (fixture, remote) = with_remote();
    fixture.git(["remote", "add", "another", "/nowhere"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(stage.shows("Choose a remote"));
    stage.settled_picture("push-remotes");
    assert!(!sets_upstream(&mut stage), "it is not known yet where");
    for name in ["origin", "another"] {
        assert!(!stage.shows(name), "{name}");
    }
    choose_remote(&mut stage, "origin");
    stage.click("Push");
    stage.wait_for("Pushed to");
    assert!(ask_git(&remote, &["rev-parse", "--verify", "feature"]).is_some());
    assert_eq!(upstream_of(&fixture), origin_feature());
}

#[test]
fn the_main_remote_is_chosen_from_the_start_among_several() {
    let (fixture, remote) = with_remote();
    fixture.git(["remote", "add", "another", "/nowhere"]);
    fixture.git(["config", "gitg.main-remote", "origin"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert!(ask_git(&remote, &["rev-parse", "--verify", "feature"]).is_some());
    assert_eq!(upstream_of(&fixture), origin_feature());
}

#[test]
fn an_upstream_goes_before_the_main_remote() {
    let (fixture, remote) = with_origin();
    fixture.git(["remote", "add", "another", "/nowhere"]);
    fixture.git(["config", "gitg.main-remote", "another"]);
    fixture.git(["config", "branch.feature.remote", "origin"]);
    fixture.git(["config", "branch.feature.merge", "refs/heads/shared"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert!(ask_git(&remote, &["rev-parse", "--verify", "shared"]).is_some());
}

#[test]
fn a_tag_goes_to_the_main_remote() {
    let (fixture, remote) = with_remote();
    fixture.git(["remote", "add", "another", "/nowhere"]);
    fixture.git(["config", "gitg.main-remote", "origin"]);
    fixture.git(["tag", "v1", "feature"]);
    let mut stage = opened(&fixture);
    expand(&mut stage, "Tags");
    stage.wait_for("v1");
    pushing(&mut stage, "v1");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Pushed to");
    assert_eq!(remote.git(["tag", "--list"]), "v1");
}

#[test]
fn a_main_remote_that_is_gone_is_not_chosen() {
    let (fixture, _remote) = with_remote();
    fixture.git(["remote", "add", "another", "/nowhere"]);
    fixture.git(["config", "gitg.main-remote", "gone"]);
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
    assert!(stage.shows("Choose a remote"));
}

#[test]
fn what_a_server_says_about_a_push_that_it_takes_can_be_read() {
    let (fixture, remote) = with_remote();
    remote.hook("post-receive", "echo 'deployed to staging'");
    let mut stage = opened(&fixture);
    pushing(&mut stage, "feature");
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
