use super::{
    ask_git, choose, choose_in_sidebar, expand, fixture, in_sidebar, is_branch, opened,
    wait_to_close, with_origin,
};
use crate::{env::WindowCommand, testing::Stage};
use egui::{Key, Modifiers};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

fn current(fixture: &Fixture) -> String {
    fixture.git(["branch", "--show-current"])
}

/// Choose what to merge into the branch that is checked out.
fn merge(stage: &mut Stage, source: &str) {
    stage.secondary_click("HEAD -> main");
    stage.wait_for("Merge into “main”");
    stage.click("Merge into “main”");
    stage.frame();
    stage.click_last(source);
}

#[test]
fn a_branch_gets_an_upstream_and_loses_it_again() {
    let (fixture, _remote) = with_origin();
    let mut stage = opened(&fixture);
    let upstream = || {
        ask_git(
            &fixture,
            &["rev-parse", "--abbrev-ref", "feature@{upstream}"],
        )
    };
    for (from, to, expected) in [
        ("None", "origin/feature", Some("origin/feature")),
        ("origin/feature", "None", None),
    ] {
        choose(&mut stage, "feature", "Set upstream branch…");
        stage.wait_for("Set upstream of “feature”");
        // There is nothing to do yet.
        stage.click_last("Set upstream");
        assert!(stage.shows("Set upstream of “feature”"));
        stage.click_last(from);
        stage.wait_for(to);
        stage.click_last(to);
        stage.click_last("Set upstream");
        wait_to_close(&mut stage, "Set upstream of “feature”");
        assert_eq!(upstream().as_deref(), expected);
        stage.finish_jobs();
    }
}

#[test]
fn the_name_of_a_branch_is_copied() {
    let mut stage = opened(&fixture());
    choose(&mut stage, "feature", "Copy name");
    stage.frame();
    assert_eq!(stage.copied.as_deref(), Some("feature"));
    let primary = WindowCommand::SetPrimarySelection("feature".to_owned());
    assert!(stage.commands.contains(&primary));
}

#[test]
fn a_branch_is_checked_out_from_its_menu_or_with_a_double_click() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Check out");
    stage.wait_for("“feature” is checked out.");
    assert_eq!(current(&fixture), "feature");
    stage.wait_for("HEAD -> feature");
    stage.double_click("main");
    stage.wait_for("“main” is checked out.");
    assert_eq!(current(&fixture), "main");
}

#[test]
fn a_hook_that_fails_after_a_checkout_is_reported() {
    let fixture = fixture();
    fixture.hook("post-checkout", "echo 'no such environment'; exit 1");
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Check out");
    stage.wait_for("no such environment");
    assert!(stage.shows("“feature” is checked out."));
    assert_eq!(current(&fixture), "feature");
}

/// A stash does not take files that git does not track, so that none is offered.
#[test]
fn a_file_that_git_does_not_track_stops_a_checkout() {
    let fixture = fixture();
    fixture.write("two.txt", "precious\n");
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Check out");
    stage.wait_for("Failed to check out");
    assert!(stage.shows("two.txt"));
    assert!(!stage.shows("Stash changes"));
    assert_eq!(current(&fixture), "main");
    assert_eq!(fixture.read("two.txt"), b"precious\n");
}

#[test]
fn the_branch_that_is_checked_out_can_be_neither_checked_out_nor_deleted() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    for item in ["Check out", "Delete…"] {
        choose_in_sidebar(&mut stage, "main", item);
        stage.finish_jobs();
        stage.finish_jobs();
        assert!(!stage.shows("Confirm branch deletion"));
        assert!(!stage.shows("is checked out."));
        stage.key(Modifiers::NONE, Key::Escape);
    }
    assert!(is_branch(&fixture, "main"));
}

#[test]
fn a_merged_branch_is_deleted_without_a_warning() {
    let fixture = fixture();
    fixture.git(["branch", "merged", "HEAD~1"]);
    let mut stage = opened(&fixture);
    choose(&mut stage, "merged", "Delete…");
    stage.wait_for("The branch “merged” will be deleted.");
    assert!(!stage.shows("not merged"));
    stage.click("Delete");
    stage.wait_until("the branch to go", |stage| !stage.shows("merged"));
    assert!(!is_branch(&fixture, "merged"));
}

#[test]
fn a_deletion_can_be_thought_over() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Delete…");
    stage.wait_for("Confirm branch deletion");
    stage.click("Cancel");
    wait_to_close(&mut stage, "Confirm branch deletion");
    stage.finish_jobs();
    assert!(is_branch(&fixture, "feature"));
}

#[test]
fn a_branch_of_another_worktree_is_not_deleted() {
    let fixture = fixture();
    fixture.git(["worktree", "add", "--quiet", "other", "feature"]);
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Delete…");
    stage.wait_for("Confirm branch deletion");
    stage.click("Delete");
    stage.wait_for("Failed to delete");
    assert!(stage.shows("is checked out in"));
    assert!(is_branch(&fixture, "feature"));
}

#[test]
fn a_branch_keeps_its_name_if_the_new_one_is_no_good() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Rename…");
    stage.wait_for("New name");
    for (name, complaint) in [("no..dots", None), ("main", Some("Failed to rename"))] {
        stage.key(Modifiers::COMMAND, Key::A);
        stage.write(name);
        stage.key(Modifiers::NONE, Key::Enter);
        if let Some(complaint) = complaint {
            stage.wait_for(complaint);
        }
        stage.finish_jobs();
        assert!(stage.shows("New name"), "{name}");
    }
    assert!(is_branch(&fixture, "feature"));
}

#[test]
fn refs_are_kept_in_the_first_lanes() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    let (main, feature) = ("refs/heads/main", "refs/heads/feature");
    let both = format!("{feature},{main}");
    for (branch, expected) in [
        ("feature", feature),
        ("main", &both),
        ("feature", main),
        ("main", ""),
    ] {
        choose_in_sidebar(&mut stage, branch, "Mainline");
        stage.finish_writing();
        let mainline = ask_git(&fixture, &["config", "gitg.mainline"]);
        assert_eq!(mainline.unwrap_or_default(), expected);
    }
}

#[test]
fn the_default_branch_can_leave_the_first_lanes() {
    let fixture = fixture();
    fixture.git(["config", "init.defaultBranch", "main"]);
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, "main", "Mainline");
    stage.finish_writing();
    let setting = ask_git(&fixture, &["config", "gitg.mainline"]);
    assert_eq!(setting.as_deref(), Some(""));
    choose_in_sidebar(&mut stage, "main", "Mainline");
    stage.finish_writing();
    let setting = ask_git(&fixture, &["config", "gitg.mainline"]);
    assert_eq!(setting.as_deref(), Some("refs/heads/main"));
}

#[test]
fn a_branch_with_a_comma_in_its_name_enters_and_leaves_the_first_lanes() {
    let fixture = fixture();
    fixture.git(["branch", "a,b"]);
    fixture.git(["config", "gitg.mainline", "refs/heads/main"]);
    let mut stage = opened(&fixture);
    for expected in ["refs/heads/main,refs/heads/a,b", "refs/heads/main"] {
        choose_in_sidebar(&mut stage, "a,b", "Mainline");
        stage.finish_writing();
        let setting = ask_git(&fixture, &["config", "gitg.mainline"]);
        assert_eq!(setting.as_deref(), Some(expected));
    }
}

#[test]
fn a_first_lane_that_the_window_does_not_know_of_stays() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    fixture.git(["config", "gitg.mainline", "refs/heads/main"]);
    choose_in_sidebar(&mut stage, "feature", "Mainline");
    stage.wait_until("both refs", |_| {
        ask_git(&fixture, &["config", "gitg.mainline"]).as_deref()
            == Some("refs/heads/main,refs/heads/feature")
    });
}

#[test]
fn a_branch_that_has_everything_is_not_merged() {
    let fixture = fixture();
    fixture.git(["branch", "old", "HEAD~1"]);
    let before = fixture.git(["rev-parse", "HEAD"]);
    let mut stage = opened(&fixture);
    merge(&mut stage, "old");
    stage.wait_for("“main” already has all of “old”.");
    assert_eq!(fixture.git(["rev-parse", "HEAD"]), before);
}

#[test]
fn a_tag_and_a_branch_of_a_remote_are_merged() {
    for (section, source) in [("Tags", "v1"), ("origin", "origin/feature")] {
        let (fixture, _remote) = with_origin();
        fixture.git(["tag", "v1", "feature"]);
        let mut stage = opened(&fixture);
        stage.secondary_click("HEAD -> main");
        stage.wait_for("Merge into “main”");
        stage.click("Merge into “main”");
        stage.frame();
        stage.click_last(section);
        stage.frame();
        stage.click_last(source);
        stage.wait_for(&format!("“{source}” is merged into “main”."));
        assert_eq!(fixture.read("two.txt"), b"two\n");
    }
}

#[test]
fn the_upstream_is_merged() {
    let (fixture, _remote) = with_origin();
    fixture.commit_file("four.txt", "four\n", "Add the fourth file");
    fixture.git(["push", "--quiet", "origin", "main"]);
    fixture.git(["reset", "--quiet", "--hard", "HEAD~1"]);
    fixture.commit_file("five.txt", "five\n", "Add the fifth file");
    let mut stage = opened(&fixture);
    merge(&mut stage, "origin/main");
    stage.wait_for("“origin/main” is merged into “main”.");
    assert_eq!(fixture.read("four.txt"), b"four\n");
}

/// The files of the user stay where they are until the user has agreed.
#[test]
fn a_branch_is_checked_out_for_its_conflicts() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "feature"]);
    fixture.commit_file("three.txt", "theirs\n", "Add another third file");
    fixture.git(["switch", "--quiet", "main"]);
    let mut stage = opened(&fixture);
    stage.secondary_click("feature");
    stage.wait_for("Merge into “feature”");
    stage.click("Merge into “feature”");
    stage.frame();
    stage.click_last("main");
    stage.wait_for("Merge has conflicts");
    assert!(stage.shows("“feature” will be checked out first."));
    assert_eq!(current(&fixture), "main");
    stage.click("Check out");
    stage.wait_for("The conflicts are in the working directory.");
    assert_eq!(current(&fixture), "feature");
    let conflicts = fixture.git(["diff", "--name-only", "--diff-filter=U"]);
    assert_eq!(conflicts, "three.txt");
}

#[test]
fn a_merge_is_refused_while_another_one_is_unfinished() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "feature"]);
    fixture.commit_file("three.txt", "theirs\n", "Add another third file");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.git(["branch", "other", "feature~1"]);
    fixture.try_git_in(fixture.path(), ["merge", "feature"]);
    let before = fixture.git(["rev-parse", "HEAD"]);
    let mut stage = opened(&fixture);
    merge(&mut stage, "other");
    stage.wait_for("Failed to merge");
    assert_eq!(fixture.git(["rev-parse", "HEAD"]), before);
}

#[test]
fn a_branch_starts_where_another_one_is() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Create branch…");
    stage.wait_for("Branch name");
    stage.write("topic");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("“topic” is checked out.");
    let (topic, feature) = (["rev-parse", "topic"], ["rev-parse", "feature"]);
    assert_eq!(fixture.git(topic), fixture.git(feature));
}

#[test]
fn a_detached_head_can_get_a_branch_and_a_tag() {
    let fixture = fixture();
    fixture.git(["checkout", "--quiet", "--detach", "HEAD~1"]);
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, "HEAD", "Create tag…");
    stage.wait_for("Tag name");
    stage.write("here");
    stage.key(Modifiers::NONE, Key::Enter);
    wait_to_close(&mut stage, "Tag name");
    choose_in_sidebar(&mut stage, "HEAD", "Create branch…");
    stage.wait_for("Branch name");
    stage.write("rescued");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("“rescued” is checked out.");
    let start = fixture.git(["rev-parse", "main~1"]);
    assert_eq!(fixture.git(["rev-parse", "rescued"]), start);
    assert_eq!(fixture.git(["rev-parse", "here"]), start);
    expand(&mut stage, "Tags");
    stage.wait_for("here");
}

#[test]
fn a_renamed_branch_stays_selected() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose_in_sidebar(&mut stage, "feature", "Rename…");
    stage.wait_for("New name");
    stage.write("main");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Failed to rename");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("better");
    stage.key(Modifiers::NONE, Key::Enter);
    wait_to_close(&mut stage, "New name");
    stage.wait_for("better");
    for _ in 0..3 {
        stage.finish_jobs();
    }
    // Only the other branch has it.
    assert!(!stage.shows("Add the third file"));
    assert!(stage.shows("Add the second file"));
}

#[test]
fn a_broken_branch_says_why_and_can_be_deleted() {
    let fixture = fixture();
    let missing = "0123456789012345678901234567890123456789";
    fixture.write(".git/refs/heads/broken", format!("{missing}\n"));
    let mut stage = opened(&fixture);
    stage.double_click("broken");
    stage.wait_for("This leads to no commit");
    stage.hover("broken");
    stage.wait_until("the reason", |stage| {
        let texts = stage.texts().join(" ");
        texts.contains(&format!("commit: An object with id {missing}"))
    });
    stage.picture("broken-branch");
    stage.secondary_click("broken");
    stage.wait_for("Copy name");
    assert!(!stage.shows("Check out") && !stage.shows("Rename…"));
    stage.click("Delete…");
    stage.wait_for("leads to no commit. It will be deleted");
    stage.click("Delete");
    stage.wait_until("the branch to go", |stage| !stage.shows("broken"));
    assert!(!fixture.join(".git/refs/heads/broken").exists());
}

#[test]
fn a_branch_with_a_damaged_file_can_only_be_named() {
    let fixture = fixture();
    fixture.write(".git/refs/heads/damaged", "");
    let mut stage = opened(&fixture);
    stage.secondary_click("damaged");
    stage.wait_for("Copy name");
    stage.hover("Delete…");
    stage.wait_for("It goes away once you delete its damaged file");
    stage.click("Copy name");
    stage.wait_until("the name", |stage| stage.copied.is_some());
    assert_eq!(stage.copied.as_deref(), Some("damaged"));
}

#[test]
fn an_open_menu_stays_with_its_branch() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click_at(in_sidebar(&stage, "feature"));
    stage.wait_for("Copy name");
    fixture.git(["branch", "another"]);
    stage.wait_for("another");
    stage.click("Copy name");
    stage.wait_until("the name", |stage| {
        stage.copied.as_deref() == Some("feature")
    });
}
