//! What the window says about an operation that waits.

use crate::commit::tests::opened;
use gitgrs_change::unfinished;
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use pretty_assertions::assert_eq;

/// A conflict in `a`, which the user resolves to `content` and stages.
fn resolved(operation: &[&str], content: &str) -> Fixture {
    let fixture = Fixture::new();
    fixture.commit_file("a", "one\n", "Add a file");
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("a", "theirs\n", "Change it there");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("a", "other\n", "Change it");
    fixture.commit_file("a", "ours\n", "Change it here");
    let output = fixture.try_git_in(fixture.path(), operation);
    assert!(!output.status.success());
    fixture.write("a", content);
    fixture.git(["add", "a"]);
    fixture
}

#[test]
fn the_advice_about_an_operation_can_be_followed() {
    for (operation, content, advice) in [
        (["cherry-pick", "side"], "both\n", "Commit to finish it."),
        (["cherry-pick", "side"], "ours\n", "Nothing of it is left"),
        (["revert", "HEAD~1"], "ours\n", "Nothing of it is left"),
        (["merge", "side"], "ours\n", "Commit to finish it."),
    ] {
        let fixture = resolved(&operation, content);
        let mut stage = opened(&fixture);
        stage.wait_for("is in progress");
        assert!(stage.shows(advice), "{operation:?} {content}");
    }
}

#[test]
fn a_cherry_pick_of_which_nothing_is_left_can_be_aborted() {
    let fixture = resolved(&["cherry-pick", "side"], "ours\n");
    let mut stage = opened(&fixture);
    stage.wait_for("Nothing of it is left to commit, so abort it.");
    stage.picture("empty-cherry-pick");
    stage.click("Abort");
    stage.wait_for("Abort the cherry-pick");
    stage.click_last("Abort");
    stage.wait_until("the end of the cherry-pick", |stage| {
        !stage.shows("is in progress")
    });
    let repository = Repository::open(fixture.path()).unwrap();
    assert_eq!(unfinished(&repository), None);
}

/// Two steps of which the first one stops, as the user has resolved it with `content`.
fn in_series(operation: &str, content: &str) -> Fixture {
    let fixture = resolved(&["cherry-pick", "side"], "ours\n");
    fixture.git(["cherry-pick", "--abort"]);
    fixture.git(["switch", "--quiet", "side"]);
    fixture.commit_file("b", "1\n", "Add another file");
    if operation == "cherry-pick" {
        fixture.git(["switch", "--quiet", "main"]);
    } else {
        fixture.commit_file("a", "ours\n", "Change it once more");
    }
    let steps = match operation {
        "revert" => ["HEAD~2", "HEAD~1"],
        _ => ["side~1", "side"],
    };
    let output = fixture.try_git_in(fixture.path(), [operation, steps[0], steps[1]]);
    assert!(!output.status.success());
    fixture.write("a", content);
    fixture.git(["add", "a"]);
    fixture
}

#[test]
fn a_series_goes_on_in_git() {
    for operation in ["cherry-pick", "revert"] {
        let fixture = in_series(operation, "ours\n");
        let mut stage = opened(&fixture);
        let advice = format!("go on with the series in git: git {operation} --skip");
        stage.wait_for(&advice);
        assert!(!stage.shows("Abort"));
        stage.picture(&format!("empty-{operation}-in-series"));
        fixture.git([operation, "--skip"]);
        assert!(!fixture.join(".git/sequencer").exists());
    }
}

/// It would be refused, as git has to end the series.
#[test]
fn no_step_of_a_series_can_be_aborted() {
    let fixture = in_series("cherry-pick", "both\n");
    let mut stage = opened(&fixture);
    stage.wait_for("Commit to finish it.");
    assert!(!stage.shows("Abort"));
}
