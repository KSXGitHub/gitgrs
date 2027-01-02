use crate::{
    commit::tests::{conflicting, opened},
    testing::Stage,
};
use egui::{Key, Modifiers, pos2};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

/// A repository that does not depend on how whoever runs the tests signs commits.
fn empty() -> Fixture {
    let fixture = Fixture::new();
    fixture.git(["config", "commit.gpgSign", "false"]);
    fixture.git(["config", "gpg.format", "openpgp"]);
    fixture
}

/// One commit, and a staged file.
fn fixture() -> Fixture {
    let fixture = empty();
    fixture.commit_file("old", "1\n", "Add the old file");
    fixture.write("new", "one\ntwo\n");
    fixture.git(["add", "new"]);
    fixture
}

/// The dialog, as soon as it can be used.
fn dialog(fixture: &Fixture) -> Stage {
    dialog_in(opened(fixture))
}

/// The dialog in a window that is on the changes.
pub(super) fn dialog_in(mut stage: Stage) -> Stage {
    stage.click("Commit");
    stage.wait_for("Add signature");
    stage.frame();
    stage.frame();
    stage
}

fn submit(stage: &mut Stage) {
    stage.key(Modifiers::COMMAND, Key::Enter);
}

fn wait_to_close(stage: &mut Stage) {
    stage.wait_until("the dialog to close", |stage| !stage.shows("Add signature"));
}

fn log(fixture: &Fixture, format: &str) -> String {
    fixture.git(["log", "-1", &format!("--format={format}")])
}

fn count(fixture: &Fixture) -> String {
    fixture.git(["rev-list", "--count", "HEAD"])
}

#[test]
fn a_commit_is_made_from_what_is_staged() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Add the new file, and give it a subject that is too long");
    stage.wait_for("new");
    stage.picture("dialog");
    submit(&mut stage);
    wait_to_close(&mut stage);
    stage.wait_for("No staged files");
    let subject = "Add the new file, and give it a subject that is too long";
    assert_eq!(log(&fixture, "%s"), subject);
    assert_eq!(log(&fixture, "%an <%ae>"), "A U Thor <author@example.com>");
    assert_eq!(fixture.git(["show", "HEAD:new"]), "one\ntwo");
}

#[test]
fn a_message_is_kept_if_the_window_closes() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Add the new file");
    let files = stage.close();
    assert_eq!(files.messages.get().texts(), ["Add the new file\n"]);
}

#[test]
fn the_shortcut_opens_the_dialog() {
    let fixture = fixture();
    let mut stage = opened(&fixture);
    submit(&mut stage);
    stage.wait_for("Add signature");
}

#[test]
fn the_first_commit_can_be_signed_off() {
    let fixture = empty();
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    let mut stage = dialog(&fixture);
    stage.click("Amend previous commit");
    stage.click("Add signed-off-by signature");
    stage.click("Commit message");
    stage.write("Begin");
    submit(&mut stage);
    wait_to_close(&mut stage);
    let message = "Begin\n\nSigned-off-by: A U Thor <author@example.com>";
    assert_eq!(log(&fixture, "%B").trim(), message);
    assert!(stage.files.commit.get().sign_off);
}

#[test]
fn nothing_can_be_committed_without_a_message_or_a_change() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    submit(&mut stage);
    stage.frame();
    assert!(stage.shows("Add signature"));
    fixture.git(["reset", "--quiet"]);
    let mut stage = dialog(&fixture);
    stage.write("Nothing");
    stage.picture("nothing-staged");
    assert!(stage.shows("Nothing is staged. Amend the previous commit"));
    submit(&mut stage);
    stage.frame();
    assert!(stage.shows("Add signature"));
    assert_eq!(count(&fixture), "1");
}

#[test]
fn amending_keeps_the_author_and_takes_the_message_up() {
    let fixture = empty();
    fixture.write("old", "1\n");
    fixture.git(["add", "old"]);
    let author = "--author=Somebody Else <else@example.com>";
    fixture.git(["commit", "--quiet", author, "-m", "Tpyo"]);
    let mut stage = dialog(&fixture);
    stage.write("Unsaved");
    stage.click("Amend previous commit");
    stage.wait_for("Tpyo");
    stage.wait_for("Somebody Else");
    stage.picture("amend");
    stage.click("Amend previous commit");
    stage.wait_for("Unsaved");
    assert!(stage.shows("A U Thor"));
    stage.click("Amend previous commit");
    stage.wait_for("Tpyo");
    stage.click("Tpyo");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("Typo");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%s %an"), "Typo Somebody Else");
    assert_eq!(count(&fixture), "1");
}

#[test]
fn amending_that_was_taken_back_adds_a_commit() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Mine");
    stage.click("Amend previous commit");
    stage.wait_for("Add the old file");
    stage.click("Amend previous commit");
    stage.wait_for("Mine");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%s"), "Mine");
    assert_eq!(count(&fixture), "2");
}

#[test]
fn a_hook_that_refuses_leaves_the_message_and_says_why() {
    let fixture = fixture();
    fixture.hook("pre-commit", "echo 'the tests fail' >&2; exit 1");
    let mut stage = dialog(&fixture);
    stage.write("Precious words");
    submit(&mut stage);
    stage.wait_for("the tests fail");
    stage.picture("hook");
    assert!(stage.shows("Precious words"));
    assert_eq!(count(&fixture), "1");
    // What is said makes the dialog higher, which moves its buttons.
    stage.frame();
    stage.click("Cancel");
    wait_to_close(&mut stage);
    stage.click("Skip commit hooks");
    stage.click("Commit");
    stage.wait_for("Add signature");
    stage.frame();
    stage.write("Without the hook");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%s"), "Without the hook");
}

#[test]
fn a_hook_proposes_the_message() {
    let fixture = fixture();
    fixture.hook("prepare-commit-msg", r#"echo 'From the hook' > "$1""#);
    let mut stage = dialog(&fixture);
    stage.wait_for("From the hook");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%s"), "From the hook");
}

#[test]
fn a_hook_after_the_commit_cannot_stop_it() {
    let fixture = fixture();
    fixture.hook("post-commit", "echo 'no network'; exit 1");
    let mut stage = dialog(&fixture);
    stage.write("Done");
    submit(&mut stage);
    wait_to_close(&mut stage);
    stage.wait_for("The commit was made, but a hook failed");
    assert_eq!(log(&fixture, "%s"), "Done");
}

/// Cancelling stops the hook rather than waiting for it.
#[test]
fn a_running_commit_can_be_cancelled() {
    let fixture = fixture();
    fixture.hook("pre-commit", "sleep 30");
    let mut stage = dialog(&fixture);
    stage.write("Precious words");
    submit(&mut stage);
    stage.wait_for("Committing…");
    stage.picture("committing");
    stage.key(Modifiers::NONE, Key::Escape);
    stage.wait_until("the end", |stage| !stage.shows("Committing…"));
    assert!(stage.shows("Precious words"));
    assert_eq!(count(&fixture), "1");
    // The message could not be edited meanwhile, but can be now.
    stage.write(" and more");
    assert!(stage.shows("Precious words and more"));
}

#[test]
fn what_goes_wrong_after_cancelling_is_said() {
    let fixture = fixture();
    // It stands for a program that signs and does not hear of the end.
    fixture.hook(
        "sign",
        r#"while [ ! -e "${0%/*}/go" ]; do sleep 0.01; done; exit 1"#,
    );
    let program = fixture.join(".git/hooks/sign").display().to_string();
    fixture.git(["config", "gpg.program", &program]);
    let mut stage = dialog(&fixture);
    stage.write("Signed");
    stage.click("Add signature");
    submit(&mut stage);
    stage.wait_for("Committing…");
    stage.key(Modifiers::NONE, Key::Escape);
    stage.frame();
    fixture.write(".git/hooks/go", "");
    stage.wait_for("The commit could not be signed");
}

#[test]
fn a_cancelled_message_is_offered_again() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("First thought");
    stage.click_at(pos2(20.0, 900.0));
    assert!(
        stage.shows("First thought"),
        "a click beside closes nothing",
    );
    stage.key(Modifiers::NONE, Key::Escape);
    wait_to_close(&mut stage);
    stage.click("Commit");
    stage.wait_for("Add signature");
    stage.frame();
    stage.write("Second thought");
    stage.key(Modifiers::ALT, Key::PageUp);
    stage.wait_for("First thought");
    stage.key(Modifiers::ALT, Key::PageDown);
    stage.wait_for("Second thought");
}

#[test]
fn the_author_can_be_changed() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("On behalf of somebody");
    stage.click("Change author");
    stage.wait_for("Author name");
    stage.click("A U Thor");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("No <body");
    stage.picture("author");
    assert!(stage.shows("The author cannot contain"));
    submit(&mut stage);
    assert_eq!(count(&fixture), "1");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("Somebody");
    submit(&mut stage);
    wait_to_close(&mut stage);
    let people = "Somebody <author@example.com> by A U Thor";
    assert_eq!(log(&fixture, "%an <%ae> by %cn"), people);
}

#[test]
fn a_commit_needs_an_identity() {
    let fixture = fixture();
    fixture.git(["config", "user.name", ""]);
    let mut stage = opened(&fixture);
    stage.click("Commit");
    stage.wait_for("Missing author details");
    stage.picture("identity");
    assert!(!stage.shows("Add signature"));
    stage.click("Author details…");
    stage.wait_for("Override global details");
}

#[test]
fn a_signature_that_fails_stops_the_commit() {
    let fixture = fixture();
    fixture.git(["config", "gpg.program", "false"]);
    let mut stage = dialog(&fixture);
    stage.write("Signed");
    stage.click("Add signature");
    submit(&mut stage);
    stage.wait_for("The commit could not be signed");
    assert_eq!(count(&fixture), "1");
    assert!(stage.files.commit.get().sign);
}

#[test]
fn a_merge_is_finished_with_its_own_message() {
    let fixture = conflicting();
    fixture.git(["config", "commit.gpgSign", "false"]);
    let mut stage = dialog(&fixture);
    stage.wait_for("Some files still have conflicts");
    stage.key(Modifiers::NONE, Key::Escape);
    wait_to_close(&mut stage);
    // The files are those of our side, so the merge changes nothing.
    fixture.write("a", "ours\n");
    fixture.git(["add", "a"]);
    let mut stage = dialog(&fixture);
    stage.wait_for("Merge branch 'side'");
    stage.picture("merge-dialog");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%s"), "Merge branch 'side'");
    let parents = log(&fixture, "%P");
    assert_eq!(parents.split(' ').count(), 2);
}

/// The author is the one of the commit that is picked, and the message too.
#[test]
fn a_cherry_pick_is_finished_for_its_author() {
    let fixture = empty();
    fixture.commit_file("a", "one\n", "Add a file");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.write("a", "theirs\n");
    let author = "--author=Somebody Else <else@example.com>";
    fixture.git([
        "commit",
        "--quiet",
        "--all",
        author,
        "-m",
        "Change it there",
    ]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("a", "ours\n", "Change it here");
    let picked = fixture.try_git_in(fixture.path(), ["cherry-pick", "side"]);
    assert!(!picked.status.success());
    fixture.write("a", "both\n");
    fixture.git(["add", "a"]);
    let mut stage = dialog(&fixture);
    stage.wait_for("Somebody Else");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%s %an"), "Change it there Somebody Else");
}

/// Another program may commit while the message is written.
#[test]
fn a_commit_that_the_dialog_did_not_show_is_not_amended() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.click("Amend previous commit");
    stage.wait_for("Add the old file");
    let other = ["commit", "--quiet", "--message", "Made by another program"];
    fixture.git(other);
    submit(&mut stage);
    stage.wait_for("Another program changed what is checked out");
    assert_eq!(log(&fixture, "%s"), "Made by another program");
    assert_eq!(count(&fixture), "2");
    // Whoever ticks the box again sees the other commit.
    stage.frame();
    stage.click("Amend previous commit");
    stage.frame();
    stage.click("Amend previous commit");
    stage.wait_for("Made by another program");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(count(&fixture), "2");
}

#[test]
fn a_commit_is_only_added_to_the_one_that_was_there() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Mine");
    let other = [
        "commit",
        "--quiet",
        "--allow-empty",
        "--only",
        "-m",
        "Theirs",
    ];
    fixture.git(other);
    submit(&mut stage);
    stage.wait_for("Another program changed what is checked out");
    assert!(stage.shows("Mine"));
    assert_eq!(log(&fixture, "%s"), "Theirs");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%s"), "Mine");
    assert_eq!(count(&fixture), "3");
}

/// The list in the dialog lies to the right of the sidebar.
fn lists(stage: &Stage, file: &str) -> bool {
    let mut places = stage.find_all(file).into_iter();
    places.any(|place| place.left() > 316.0)
}

#[test]
fn a_file_that_the_dialog_did_not_list_is_not_committed() {
    for amends in [false, true] {
        let fixture = fixture();
        let mut stage = dialog(&fixture);
        if amends {
            stage.click("Amend previous commit");
            stage.wait_for("Add the old file");
        } else {
            stage.write("Mine");
        }
        fixture.write("late", "1\n");
        fixture.git(["add", "late"]);
        let before = fixture.git(["rev-parse", "HEAD"]);
        submit(&mut stage);
        stage.wait_for("Another program changed what is staged");
        stage.wait_until("the new list", |stage| lists(stage, "late"));
        stage.picture("staged-meanwhile");
        assert_eq!(fixture.git(["rev-parse", "HEAD"]), before);
        submit(&mut stage);
        wait_to_close(&mut stage);
        let files = fixture.git(["ls-tree", "--name-only", "HEAD"]);
        assert_eq!(files, "late\nnew\nold");
    }
}

#[test]
fn amending_lists_what_is_staged_by_then() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    fixture.write("late", "1\n");
    fixture.git(["add", "late"]);
    assert!(!lists(&stage, "late"));
    stage.click("Amend previous commit");
    stage.wait_for("Add the old file");
    stage.wait_until("the new list", |stage| lists(stage, "late"));
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(count(&fixture), "1");
}

/// A hook may stage files, as one that formats them does.
#[test]
fn what_a_hook_stages_is_committed() {
    let fixture = fixture();
    fixture.hook("pre-commit", "echo 1 > hooked; git add hooked");
    let mut stage = dialog(&fixture);
    stage.write("Mine");
    submit(&mut stage);
    wait_to_close(&mut stage);
    let files = fixture.git(["ls-tree", "--name-only", "HEAD"]);
    assert_eq!(files, "hooked\nnew\nold");
}

#[test]
fn a_new_line_is_indented_like_the_one_before_it() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Subject");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.key(Modifiers::NONE, Key::Enter);
    stage.write("  one");
    stage.key(Modifiers::NONE, Key::Enter);
    stage.write("two");
    submit(&mut stage);
    wait_to_close(&mut stage);
    assert_eq!(log(&fixture, "%B"), "Subject\n\n  one\n  two");
}

#[test]
fn what_was_written_for_the_amended_commit_comes_back_with_it() {
    let fixture = fixture();
    let mut stage = dialog(&fixture);
    stage.write("Mine");
    let toggle = |stage: &mut Stage, text: &str| {
        stage.click("Amend previous commit");
        stage.wait_for(text);
    };
    toggle(&mut stage, "Add the old file");
    stage.click("Add the old file");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("Edited");
    stage.click("Change author");
    stage.wait_for("Author name");
    stage.click("A U Thor");
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("Somebody");
    toggle(&mut stage, "Mine");
    assert!(!stage.shows("Edited") && !stage.shows("Somebody"));
    toggle(&mut stage, "Edited");
    assert!(stage.shows("Somebody") && !stage.shows("Mine"));
    toggle(&mut stage, "Mine");
    // The text was about another commit.
    fixture.git([
        "commit",
        "--quiet",
        "--amend",
        "-m",
        "Somebody else was here",
    ]);
    toggle(&mut stage, "Somebody else was here");
    assert!(!stage.shows("Edited"));
    let messages = stage.files.messages.get();
    assert_eq!(messages.texts(), ["Edited\n"]);
}
