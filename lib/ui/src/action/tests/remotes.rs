use super::{
    ask_git, cafe, choose, choose_in_sidebar, commit_of_cafe, expand, fixture, in_sidebar,
    is_branch, opened, wait_to_close, with_origin,
};
use crate::testing::Stage;
use egui::{Event, Key, Modifiers, Pos2, vec2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, net::TcpListener};

/// A window on a repository with the remote `origin`, whose branches the sidebar shows.
fn with_branches() -> (Fixture, Fixture, Stage) {
    let (fixture, remote) = with_origin();
    let mut stage = opened(&fixture);
    expand(&mut stage, "Remotes");
    stage.wait_for("origin");
    (fixture, remote, stage)
}

/// Commit to a branch of the remote, as somebody else.
fn commit_elsewhere(remote: &Fixture, subject: &str) {
    let other = Fixture::empty_directory();
    let url = remote.path().display().to_string();
    other.git(["clone", "--quiet", &url, "."]);
    other.git(["config", "user.name", "Somebody"]);
    other.git(["config", "user.email", "somebody@example.com"]);
    // Each commit is a minute later than the one before. One that is older than its parent
    // would count as lost.
    other.git(["switch", "--quiet", "--create", "scratch"]);
    for file in ["1", "2", "3"] {
        other.commit_file(file, "1", "Pass the time");
    }
    other.git(["switch", "--quiet", "main"]);
    other.commit_file("elsewhere.txt", subject, subject);
    other.git(["tag", "release"]);
    other.git(["push", "--quiet", "origin", "main", "release"]);
}

/// Open the remote, and say where its branch is, which comes after the local one.
fn remote_feature(stage: &mut Stage) -> Pos2 {
    stage.double_click("origin");
    stage.wait_until("the branches", |stage| stage.find_all("feature").len() > 2);
    in_sidebar(stage, "feature")
}

#[test]
fn what_is_new_on_a_remote_is_fetched() {
    let (fixture, remote, mut stage) = with_branches();
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("Everything is up to date.");
    commit_elsewhere(&remote, "Work elsewhere");
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("origin/main (updated)");
    assert!(stage.shows("release (new)") && !stage.shows("more"));
    let fetched = fixture.git(["log", "-1", "--format=%s", "origin/main"]);
    assert_eq!(fetched, "Work elsewhere");
    assert_eq!(fixture.git(["tag", "--list"]), "release");
}

#[test]
fn a_fetch_from_a_silent_server_can_be_cancelled() {
    let (fixture, _remote, mut stage) = with_branches();
    let server = TcpListener::bind("127.0.0.1:0").expect("listen");
    let address = server.local_addr().expect("have an address");
    let url = format!("http://{address}/project.git");
    fixture.git(["config", "remote.origin.url", &url]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.finish_jobs();
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("Fetching from origin");
    stage.click("Cancel");
    stage.wait_until("the end", |stage| !stage.shows("Fetching from origin"));
    assert!(!stage.shows("Failed to fetch"));
}

#[test]
fn the_menu_of_a_remote_branch_is_about_its_remote() {
    let (_fixture, _remote, mut stage) = with_branches();
    let place = remote_feature(&mut stage);
    stage.secondary_click_at(place);
    stage.wait_for("Fetch from origin");
    assert!(!stage.shows("Visible columns"), "those are for the list");
}

#[test]
fn many_new_branches_are_counted_rather_than_named() {
    let (_fixture, remote, mut stage) = with_branches();
    for number in 10..24 {
        remote.git(["branch", &format!("new-{number}"), "main"]);
    }
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("origin/new-21 (new)");
    assert!(stage.shows("and 2 more") && !stage.shows("new-22 (new)"));
}

#[test]
fn tags_are_left_out_while_shift_is_down() {
    let (fixture, remote, mut stage) = with_branches();
    commit_elsewhere(&remote, "Work elsewhere");
    stage.secondary_click("origin");
    stage.wait_for("Fetch from origin");
    stage.send(Event::ModifiersChanged(Modifiers::SHIFT));
    stage.wait_for("Fetch from origin (without tags)");
    stage.click("Fetch from origin (without tags)");
    stage.wait_for("origin/main (updated)");
    assert_eq!(fixture.git(["tag", "--list"]), "");
}

#[test]
fn every_remote_is_fetched_at_once() {
    let (fixture, remote, mut stage) = with_branches();
    let url = remote.path().display().to_string();
    fixture.git(["remote", "add", "mirror", &url]);
    commit_elsewhere(&remote, "Work elsewhere");
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("mirror");
    choose(&mut stage, "Remotes", "Fetch all remotes");
    for name in ["origin/main", "mirror/main"] {
        let fetched = || ask_git(&fixture, &["log", "-1", "--format=%s", name]);
        stage.wait_until(name, |_| fetched().as_deref() == Some("Work elsewhere"));
    }
}

#[test]
fn a_remote_that_is_gone_cannot_be_fetched() {
    let (fixture, _remote, mut stage) = with_branches();
    fixture.git(["remote", "set-url", "origin", "/nowhere/at/all"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.finish_jobs();
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("Failed to fetch from origin");
}

#[test]
fn a_remote_is_renamed_and_moved() {
    let (fixture, _remote, mut stage) = with_branches();
    choose(&mut stage, "origin", "Edit remote…");
    stage.wait_for("Edit “origin”");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("upstream");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("https://example.com/repo.git");
    stage.click("Save");
    wait_to_close(&mut stage, "Edit “origin”");
    assert_eq!(fixture.git(["remote"]), "upstream");
    let url = fixture.git(["remote", "get-url", "upstream"]);
    assert_eq!(url, "https://example.com/repo.git");
    let upstream = fixture.git(["rev-parse", "--abbrev-ref", "main@{upstream}"]);
    assert_eq!(upstream, "upstream/main");
    stage.wait_for("upstream");
}

#[test]
fn a_remote_needs_a_url_and_a_name_that_is_free() {
    let (fixture, _remote, mut stage) = with_branches();
    fixture.git(["remote", "add", "taken", "/nowhere"]);
    choose(&mut stage, "origin", "Edit remote…");
    stage.wait_for("Edit “origin”");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("taken");
    stage.click("Save");
    stage.wait_for("Failed to edit remote");
    assert_eq!(fixture.git(["remote"]), "origin\ntaken");
    stage.click("Cancel");
    wait_to_close(&mut stage, "Edit “origin”");
    choose(&mut stage, "Remotes", "Add a new remote…");
    stage.wait_for("Create remote");
    stage.write("taken");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.finish_jobs();
    assert!(!stage.shows("Failed"), "nothing happens without a URL");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.write("/elsewhere");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Failed to add remote");
    assert_eq!(fixture.git(["remote", "get-url", "taken"]), "/nowhere");
}

#[test]
fn a_remote_is_removed_once_the_user_agrees() {
    let (fixture, remote, mut stage) = with_branches();
    for (button, left) in [("Cancel", "origin"), ("Remove", "")] {
        choose(&mut stage, "origin", "Remove remote…");
        stage.wait_for("Confirm remote deletion");
        stage.click(button);
        wait_to_close(&mut stage, "Confirm remote deletion");
        stage.wait_until("the end", |_| fixture.git(["remote"]) == left);
    }
    assert_eq!(fixture.git(["for-each-ref", "refs/remotes"]), "");
    assert!(!remote.git(["branch", "--list", "main"]).is_empty());
}

#[test]
fn the_menu_of_a_remote_says_what_the_main_one_is_for() {
    let (_fixture, _remote, mut stage) = with_branches();
    stage.secondary_click("origin");
    stage.wait_for("Main remote");
    stage.hover("Main remote");
    stage.wait_for("Picked for a push, unless the branch has an upstream");
    stage.settled_picture("main-remote");
}

#[test]
fn a_remote_becomes_the_main_one_and_ceases_to_be() {
    let (fixture, _remote, mut stage) = with_branches();
    fixture.git(["remote", "add", "mirror", "/nowhere"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("mirror");
    // No name is special, so that the user can choose `origin` as well.
    for (remote, expected) in [("mirror", "mirror"), ("mirror", ""), ("origin", "origin")] {
        choose(&mut stage, remote, "Main remote");
        stage.finish_writing();
        let main = ask_git(&fixture, &["config", "gitg.main-remote"]);
        assert_eq!(main.unwrap_or_default(), expected);
    }
}

#[test]
fn a_branch_of_a_remote_is_checked_out_with_a_local_one() {
    for tracks in [true, false] {
        let (fixture, _remote, mut stage) = with_branches();
        fixture.git(["branch", "--quiet", "-D", "feature"]);
        fixture.git(["update-ref", "refs/remotes/origin/topic", "origin/feature"]);
        stage.key(Modifiers::NONE, Key::F5);
        stage.wait_until("the branch", |stage| stage.shows("origin/topic"));
        stage.double_click("origin");
        stage.wait_for("topic");
        if tracks {
            choose_in_sidebar(&mut stage, "topic", "Check out…");
        } else {
            stage.double_click("topic");
        }
        stage.wait_for("Check out remote branch");
        stage.picture("checkout-remote");
        if !tracks {
            stage.click("Track remote branch");
        }
        stage.click_last("Check out");
        stage.wait_for("“topic” is checked out.");
        let topic = fixture.git(["rev-parse", "topic"]);
        assert_eq!(topic, fixture.git(["rev-parse", "origin/topic"]));
        let upstream = ask_git(&fixture, &["rev-parse", "--abbrev-ref", "topic@{upstream}"]);
        assert_eq!(upstream.as_deref(), tracks.then_some("origin/topic"));
    }
}

#[test]
fn the_local_name_follows_the_chosen_branch_until_it_is_changed() {
    let (fixture, _remote, mut stage) = with_branches();
    for name in ["one", "two", "three"] {
        let name = format!("refs/remotes/origin/{name}");
        fixture.git(["update-ref", &name, "feature"]);
    }
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("origin/one");
    let place = remote_feature(&mut stage);
    stage.secondary_click_at(place);
    stage.wait_for("Check out…");
    stage.click("Check out…");
    stage.wait_for("Check out remote branch");
    let field = |stage: &Stage| stage.find("Local branch name").left_bottom() + vec2(20.0, 22.0);
    let is_named = |stage: &Stage, name: &str| {
        let mut places = stage.find_all(name).into_iter();
        places.any(|place| (place.center().y - field(stage).y).abs() < 10.0)
    };
    let choose = |stage: &mut Stage, from: &str, to: &str| {
        stage.click_last(from);
        stage.wait_for(to);
        stage.click_last(to);
        stage.frame();
    };
    choose(&mut stage, "origin/feature", "origin/one");
    assert!(is_named(&stage, "one"));
    stage.click_at(field(&stage));
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("mine");
    choose(&mut stage, "origin/one", "origin/two");
    assert!(is_named(&stage, "mine"));
}

#[test]
fn a_branch_keeps_a_name_that_is_not_utf_8_when_it_is_checked_out() {
    let (fixture, remote, mut stage) = with_branches();
    let update = [OsStr::new("update-ref"), cafe(), OsStr::new("feature")];
    remote.git(update);
    fixture.git(["fetch", "--quiet", "origin"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_for("origin/caf�");
    stage.double_click("origin");
    stage.wait_for("caf�");
    choose_in_sidebar(&mut stage, "caf�", "Check out…");
    stage.wait_for("Check out remote branch");
    stage.click_last("Check out");
    stage.wait_for("“caf�” is checked out.");
    assert_eq!(commit_of_cafe(&fixture), commit_of_cafe(&remote));
}

#[test]
fn a_local_branch_is_not_overwritten_by_that_of_a_remote() {
    let (fixture, _remote, mut stage) = with_branches();
    let before = fixture.git(["rev-parse", "feature"]);
    let place = remote_feature(&mut stage);
    stage.secondary_click_at(place);
    stage.wait_for("Check out…");
    stage.click("Check out…");
    stage.wait_for("Check out remote branch");
    stage.click_last("Check out");
    stage.wait_for("Failed to create branch");
    assert_eq!(fixture.git(["rev-parse", "feature"]), before);
    assert_eq!(fixture.git(["branch", "--show-current"]), "main");
}

#[test]
fn a_branch_of_a_remote_is_deleted_there_once_the_user_agrees() {
    let (fixture, remote, mut stage) = with_branches();
    let place = remote_feature(&mut stage);
    for (button, left) in [("Cancel", true), ("Delete", false)] {
        stage.secondary_click_at(place);
        stage.wait_for("Delete…");
        stage.click("Delete…");
        stage.wait_for("The branch “feature” will be deleted from origin");
        stage.click(button);
        wait_to_close(&mut stage, "Confirm remote branch deletion");
        let is_there = || ask_git(&remote, &["rev-parse", "--verify", "feature"]).is_some();
        stage.wait_until("the end", |_| is_there() == left);
    }
    stage.wait_for("Pushed to");
    assert_eq!(
        ask_git(&fixture, &["rev-parse", "--verify", "origin/feature"]),
        None,
    );
    assert!(ask_git(&fixture, &["rev-parse", "--verify", "feature"]).is_some());
}

#[test]
fn nothing_is_pushed_from_a_repository_without_remotes() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click("feature");
    stage.wait_for("Push “feature”…");
    assert!(!stage.shows("Fetch from"));
    stage.click("Push “feature”…");
    stage.frame();
    assert!(
        !stage.shows("Push reference"),
        "there is nowhere to push to",
    );
}

/// It waits to be read, and so many branches that were fetched do not take its place.
#[test]
fn a_fetch_that_left_a_branch_out_stays_until_it_is_closed() {
    let (fixture, remote, mut stage) = with_branches();
    fixture.git(["pack-refs", "--all"]);
    for number in 10..30 {
        remote.git(["branch", &format!("a{number}"), "main"]);
    }
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("origin/a10 (new)");
    stage.wait_until("the end", |stage| !stage.shows("Fetching from origin"));
    remote.git(["branch", "--quiet", "-D", "feature"]);
    remote.git(["branch", "feature/one", "main"]);
    for number in 30..50 {
        remote.git(["branch", &format!("a{number}"), "main"]);
    }
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("origin/feature/one (not created");
    assert!(stage.shows("and 9 more"));
    let time = |stage: &Stage| stage.context.input(|input| input.time);
    let until = time(&stage) + 10.0;
    stage.wait_until("some seconds", |stage| time(stage) > until);
    assert!(stage.shows("origin/feature/one (not created"));
    stage.key(Modifiers::NONE, Key::Escape);
    assert!(!stage.shows("origin/feature/one (not created"));
}

#[test]
fn a_fetch_says_why_it_leaves_a_branch_alone() {
    let (fixture, remote, mut stage) = with_branches();
    fixture.git(["pack-refs", "--all"]);
    remote.git(["branch", "--quiet", "-D", "feature"]);
    remote.git(["branch", "feature/one", "main"]);
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("origin/feature/one (not created, because refs/remotes/origin/feature exists)");
    let refspec = "refs/heads/main:refs/heads/main";
    fixture.git(["config", "remote.origin.fetch", refspec]);
    commit_elsewhere(&remote, "Work elsewhere");
    stage.key(Modifiers::NONE, Key::F5);
    stage.finish_jobs();
    choose(&mut stage, "origin", "Fetch from origin");
    stage.wait_for("main (not updated, because it is checked out)");
}

/// The name and the URL change together or not at all, and the dialog can be used again.
#[test]
fn a_remote_that_cannot_be_moved_is_not_renamed_either() {
    let (fixture, _remote, mut stage) = with_branches();
    let second = ["config", "--add", "remote.origin.url", "/second"];
    fixture.git(second);
    let config = fixture.read(".git/config");
    choose(&mut stage, "origin", "Edit remote…");
    stage.wait_for("Edit “origin”");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("upstream");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("/new");
    for _ in 0..2 {
        stage.click("Save");
        stage.wait_for("The remote origin has several URLs");
        stage.finish_jobs();
        assert_eq!(fixture.read(".git/config"), config);
    }
}

/// Another program fetched the branch, or its remote is gone.
#[test]
fn a_branch_that_no_remote_fetches_can_be_checked_out() {
    let (fixture, _remote, mut stage) = with_branches();
    fixture.git(["update-ref", "refs/remotes/svn/trunk", "feature"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_until("the branch", |stage| stage.find_all("svn/trunk").len() > 1);
    choose_in_sidebar(&mut stage, "svn/trunk", "Check out…");
    stage.wait_for("Check out remote branch");
    stage.click_last("Check out");
    stage.wait_for("“svn/trunk” is checked out.");
    let arguments = ["rev-parse", "--abbrev-ref", "svn/trunk@{upstream}"];
    assert_eq!(ask_git(&fixture, &arguments), None);
}

#[test]
fn a_branch_that_no_remote_fetches_is_deleted_here_alone() {
    let (fixture, remote, mut stage) = with_branches();
    fixture.git(["update-ref", "refs/remotes/svn/trunk", "feature"]);
    remote.git(["branch", "trunk", "feature"]);
    stage.key(Modifiers::NONE, Key::F5);
    stage.wait_until("the branch", |stage| stage.find_all("svn/trunk").len() > 1);
    choose_in_sidebar(&mut stage, "svn/trunk", "Delete…");
    stage.wait_for("nothing changes on a server.");
    stage.click("Delete");
    stage.wait_until("the end", |stage| !stage.shows("svn/trunk"));
    assert_eq!(fixture.git(["for-each-ref", "refs/remotes/svn"]), "");
    assert!(is_branch(&remote, "trunk"));
}
