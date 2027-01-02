use crate::testing::Stage;
use egui::{Key, Modifiers, Pos2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

mod branches;
mod commits;
mod hidden;
mod menus;
mod pushes;
mod refspecs;
mod remotes;
mod stashes;
mod tags;

/// `main` is ahead of `feature`, which changes another file.
fn fixture() -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("one.txt", "one\n", "Add the first file");
    fixture.git(["switch", "--quiet", "--create", "feature"]);
    fixture.commit_file("two.txt", "two\n", "Add the second file");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("three.txt", "three\n", "Add the third file");
    fixture
}

fn opened(fixture: &Fixture) -> Stage {
    let mut stage = Stage::open(fixture);
    stage.wait_for("Add the first file");
    stage
}

/// Choose an item of the menu of something.
fn choose(stage: &mut Stage, of: &str, item: &str) {
    stage.secondary_click(of);
    stage.wait_for(item);
    stage.click(item);
}

/// Where a row of the sidebar is. The title of the window and the list of commits can say the
/// same.
fn in_sidebar(stage: &Stage, name: &str) -> Pos2 {
    let places = stage.find_all(name).into_iter();
    let mut places = places.filter(|place| place.left() < 250.0);
    let place = places.rfind(|place| place.top() > 56.0);
    place.unwrap_or_else(|| panic!("no {name}")).center()
}

/// Choose an item of the menu of a row of the sidebar.
fn choose_in_sidebar(stage: &mut Stage, of: &str, item: &str) {
    stage.secondary_click_at(in_sidebar(stage, of));
    stage.wait_for(item);
    stage.click(item);
}

/// Show what is in a section of the sidebar.
fn expand(stage: &mut Stage, section: &str) {
    stage.double_click(section);
    stage.frame();
}

/// Whatever git says to these arguments, or nothing if it fails.
fn ask_git(fixture: &Fixture, arguments: &[&str]) -> Option<String> {
    let output = fixture.try_git_in(fixture.path(), arguments);
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    output.status.success().then_some(text)
}

/// Like [`fixture`], with a bare repository that has both branches and that `main` follows.
fn with_origin() -> (Fixture, Fixture) {
    let (fixture, remote) = with_remote();
    fixture.git(["push", "--quiet", "origin", "main", "feature"]);
    fixture.git(["branch", "--quiet", "--set-upstream-to=origin/main", "main"]);
    (fixture, remote)
}

/// The ref of a branch whose name is not UTF-8. It is shown as “caf�”.
fn cafe() -> &'static OsStr {
    OsStr::from_bytes(b"refs/heads/caf\xE9")
}

/// The commit that `cafe` is at.
fn commit_of_cafe(fixture: &Fixture) -> String {
    let arguments = [OsStr::new("rev-parse"), OsStr::new("--verify"), cafe()];
    fixture.git(arguments)
}

/// Wait until the dialog with a title is gone.
fn wait_to_close(stage: &mut Stage, title: &str) {
    stage.wait_until("the dialog to close", |stage| !stage.shows(title));
}

fn is_branch(fixture: &Fixture, name: &str) -> bool {
    fixture.git(["branch", "--list", name]).contains(name)
}

#[test]
fn a_new_branch_is_checked_out() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", "Create branch…");
    stage.wait_for("Branch name");
    stage.write("topic");
    stage.picture("create-branch");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("“topic” is checked out.");
    stage.picture("checked-out");
    assert_eq!(fixture.git(["branch", "--show-current"]), "topic");
    let start = fixture.git(["log", "-1", "--format=%s"]);
    assert_eq!(start, "Add the first file");
}

#[test]
fn a_new_branch_can_be_left_alone() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", "Create branch…");
    stage.wait_for("Branch name");
    stage.write("topic");
    stage.click("Check out the created branch");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.click("Create");
    wait_to_close(&mut stage, "Create branch");
    stage.wait_for("topic");
    assert_eq!(fixture.git(["branch", "--show-current"]), "main");
    assert!(
        !stage
            .files
            .preferences
            .get()
            .general
            .check_out_created_branch,
    );
}

#[test]
fn a_name_that_git_refuses_is_refused_while_typing() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", "Create branch…");
    stage.wait_for("Branch name");
    stage.write("no..dots");
    stage.picture("invalid-name");
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(stage.shows("Create branch"));
    assert!(!is_branch(&fixture, "no..dots"));
}

#[test]
fn a_name_that_is_taken_leaves_the_dialog_open() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the first file", "Create branch…");
    stage.wait_for("Branch name");
    stage.write("feature");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.wait_for("Failed to create branch");
    stage.picture("taken-name");
    assert!(stage.shows("Branch name"));
}

#[test]
fn a_tag_with_a_message_is_annotated() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Add the third file", "Create tag…");
    stage.wait_for("Tag name");
    assert!(stage.shows("Create tag"));
    stage.write("v1");
    stage.click("With a message the tag is an annotated one");
    stage.write("The first version");
    stage.click("Create");
    wait_to_close(&mut stage, "Create tag");
    assert_eq!(fixture.git(["cat-file", "-t", "v1"]), "tag");
    stage.wait_for("v1");
    choose(&mut stage, "v1", "Show tag info");
    stage.wait_for("Tagger");
    stage.picture("tag");
    assert!(stage.shows("The first version"));
}

#[test]
fn a_branch_is_merged_into_another() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click("HEAD -> main");
    stage.wait_for("Merge into “main”");
    stage.click("Merge into “main”");
    stage.frame();
    stage.picture("merge-menu");
    stage.click_last("feature");
    stage.wait_for("“feature” is merged into “main”.");
    let parents = fixture.git(["log", "-1", "--format=%P"]);
    assert_eq!(parents.split(' ').count(), 2);
    assert_eq!(fixture.read("two.txt"), b"two\n");
}

#[test]
fn conflicts_are_written_when_the_user_says_so() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "feature"]);
    fixture.commit_file("one.txt", "theirs\n", "Change it there");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("one.txt", "ours\n", "Change it here");
    let mut stage = opened(&fixture);
    stage.secondary_click("HEAD -> main");
    stage.wait_for("Merge into “main”");
    stage.click("Merge into “main”");
    stage.frame();
    stage.click_last("feature");
    stage.wait_for("Merge has conflicts");
    stage.picture("conflicts");
    assert!(stage.shows("one.txt"));
    assert_eq!(fixture.read("one.txt"), b"ours\n");
    stage.click("Check out");
    stage.wait_for("The conflicts are in the working directory.");
    let content = fixture.read("one.txt");
    assert!(content.starts_with(b"<<<<<<<"), "{content:?}");
}

#[test]
fn a_merge_that_a_hook_refuses_waits_for_a_commit_or_the_way_back() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "feature"]);
    fixture.commit_file("new.txt", "theirs\n", "Add it there");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.hook("commit-msg", "echo No ticket; exit 1");
    let mut stage = opened(&fixture);
    stage.secondary_click("HEAD -> main");
    stage.wait_for("Merge into “main”");
    stage.click("Merge into “main”");
    stage.frame();
    stage.click_last("feature");
    stage.wait_for("Failed to merge");
    stage.picture("refused-merge");
    assert!(stage.shows("No ticket"));
    assert!(stage.shows("Everything is staged, and the merge in progress has to be committed"));
    assert_eq!(
        fixture.git(["status", "--porcelain", "new.txt"]),
        "A  new.txt",
    );
    assert!(fixture.join(".git/MERGE_HEAD").exists());
}

#[test]
fn many_conflicts_are_counted_rather_than_named() {
    for (count, rest) in [(8, None), (10, Some("and 2 more"))] {
        let fixture = fixture();
        let change = |text: &str| {
            for number in 0..count {
                fixture.write(format!("file-{number}"), text);
            }
            fixture.commit(text);
        };
        fixture.git(["switch", "--quiet", "feature"]);
        change("theirs");
        fixture.git(["switch", "--quiet", "main"]);
        change("ours");
        let mut stage = opened(&fixture);
        stage.secondary_click("HEAD -> main");
        stage.wait_for("Merge into “main”");
        stage.click("Merge into “main”");
        stage.frame();
        stage.click_last("feature");
        stage.wait_for("Merge has conflicts");
        assert_eq!(stage.shows(rest.unwrap_or("more")), rest.is_some());
    }
}

#[test]
fn local_changes_in_the_way_can_be_stashed() {
    let fixture = fixture();
    fixture.git(["switch", "--quiet", "feature"]);
    fixture.commit_file("one.txt", "theirs\n", "Change it there");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.write("one.txt", "unsaved\n");
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Check out");
    stage.wait_for("Local changes are in the way");
    stage.picture("stash-question");
    stage.click("Stash changes");
    stage.wait_for("Your changes are in the newest stash.");
    assert_eq!(fixture.git(["branch", "--show-current"]), "feature");
    assert_eq!(fixture.read("one.txt"), b"theirs\n");
    assert_eq!(fixture.git(["stash", "show", "--name-only"]), "one.txt");
}

#[test]
fn staged_changes_in_the_way_of_a_conflict_can_be_stashed() {
    let fixture = fixture();
    fixture.commit_file("two.txt", "ours\n", "Add another second file");
    fixture.write("three.txt", "staged\n");
    fixture.git(["add", "three.txt"]);
    let mut stage = opened(&fixture);
    stage.secondary_click("HEAD -> main");
    stage.wait_for("Merge into “main”");
    stage.click("Merge into “main”");
    stage.frame();
    stage.click_last("feature");
    stage.wait_for("Merge has conflicts");
    stage.click("Check out");
    stage.wait_for("Local changes are in the way");
    stage.frame();
    stage.click("Stash changes");
    stage.wait_for("Your changes are in the newest stash.");
    assert_eq!(
        fixture.git(["diff", "--name-only", "--diff-filter=U"]),
        "two.txt",
    );
    assert_eq!(fixture.git(["stash", "show", "--name-only"]), "three.txt");
}

#[test]
fn deleting_an_unmerged_branch_warns_and_waits_for_the_mouse() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Delete…");
    stage.wait_for("commits that are not merged");
    stage.picture("delete-branch");
    stage.key(Modifiers::NONE, Key::Enter);
    assert!(is_branch(&fixture, "feature"));
    stage.click("Delete");
    stage.wait_until("the branch to go", |stage| !stage.shows("feature"));
    assert!(!is_branch(&fixture, "feature"));
}

#[test]
fn a_branch_is_renamed() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Rename…");
    stage.wait_for("New name");
    // It takes the place of the name that was there.
    assert!(stage.find_all("Rename").len() == 1, "the button");
    stage.write("better");
    stage.key(Modifiers::NONE, Key::Enter);
    wait_to_close(&mut stage, "New name");
    stage.wait_for("better");
    assert!(is_branch(&fixture, "better"));
    assert!(!is_branch(&fixture, "feature"));
}

#[test]
fn a_remote_is_added_and_fetched() {
    let fixture = fixture();
    let other = Fixture::new();
    other.commit_file("far.txt", "far\n", "Work elsewhere");
    let url = other.path().display().to_string();
    let mut stage = opened(&fixture);
    choose(&mut stage, "Remotes", "Add a new remote…");
    stage.wait_for("Remote URL");
    stage.write("other");
    stage.key(Modifiers::NONE, Key::Tab);
    stage.write(&url);
    stage.picture("add-remote");
    stage.click("Add");
    stage.wait_for("other/main (new)");
    stage.picture("fetched");
    assert_eq!(fixture.git(["remote", "get-url", "other"]), url);
    let fetched = fixture.git(["log", "-1", "--format=%s", "other/main"]);
    assert_eq!(fetched, "Work elsewhere");
}

/// A fixture with the bare remote `origin`, which has no branch yet.
fn with_remote() -> (Fixture, Fixture) {
    let fixture = fixture();
    let remote = Fixture::empty_directory();
    remote.git(["init", "--quiet", "--bare", "--initial-branch=main"]);
    let url = remote.path().display().to_string();
    fixture.git(["remote", "add", "origin", &url]);
    (fixture, remote)
}

#[test]
fn a_hook_can_stop_a_push() {
    let (fixture, remote) = with_remote();
    // It gets the refs on its input.
    fixture.hook(
        "pre-push",
        "grep refs/heads/feature && echo 'not on a Friday'; exit 1",
    );
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Push “feature”…");
    stage.wait_for("Push reference");
    stage.click("Push");
    stage.wait_for("not on a Friday");
    stage.picture("push-refused");
    assert_eq!(remote.git(["branch", "--list"]), "");
}

#[test]
fn what_a_server_says_about_a_refused_push_can_be_read() {
    let (fixture, remote) = with_remote();
    remote.hook("pre-receive", "echo 'not on a Friday'; exit 1");
    let mut stage = opened(&fixture);
    choose(&mut stage, "feature", "Push “feature”…");
    stage.wait_for("Push reference");
    stage.click("Push");
    stage.wait_for("Failed to push to origin");
    stage.picture("push-refused-by-the-server");
    assert!(stage.shows("pre-receive hook declined"));
    assert!(stage.shows("not on a Friday"));
}

#[test]
fn a_commit_is_picked_onto_a_branch_that_is_not_checked_out() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click("Add the third file");
    stage.wait_for("Cherry-pick onto");
    stage.click("Cherry-pick onto");
    stage.frame();
    stage.click_last("feature");
    stage.wait_for("is picked onto “feature”.");
    let picked = fixture.git(["log", "-1", "--format=%s", "feature"]);
    assert_eq!(picked, "Add the third file");
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

#[test]
fn a_stash_is_popped() {
    let fixture = fixture();
    fixture.write("one.txt", "stashed\n");
    fixture.git(["stash", "--quiet"]);
    let mut stage = opened(&fixture);
    stage.double_click("Stash");
    stage.wait_for("stash@{0}");
    choose(&mut stage, "stash@{0}", "Pop");
    stage.wait_for("The changes are back.");
    assert_eq!(fixture.read("one.txt"), b"stashed\n");
    assert_eq!(fixture.git(["stash", "list"]), "");
}

#[test]
fn an_item_that_cannot_be_chosen_says_why() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    stage.secondary_click_at(in_sidebar(&stage, "main"));
    for (item, reason) in [
        ("Check out", "This branch is checked out already"),
        ("Delete…", "Check out another one first"),
        (
            "Push “main”…",
            "Right-click “Remotes” in the sidebar to add one",
        ),
    ] {
        stage.wait_for(item);
        stage.hover(item);
        stage.wait_for(reason);
    }
    stage.settled_picture("no-remote");
}

#[test]
fn a_commit_cannot_be_pushed_without_a_remote_either() {
    let fixture = fixture();
    let id = fixture.git(["rev-parse", "main~1"]);
    let mut stage = opened(&fixture);
    stage.secondary_click("Add the first file");
    let item = format!("Push “{}”…", id.get(..10).expect("it is longer"));
    stage.wait_for(&item);
    stage.hover(&item);
    stage.wait_for("Right-click “Remotes” in the sidebar to add one");
    stage.click(&item);
    assert!(!stage.shows("Push reference"));
}
