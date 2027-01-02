//! What is made from the oldest commits of a shallow clone, here and with git.

use crate::{
    CommitRequest, Destination, FastForward, MergeOutcome, MergeSource, PickOutcome, Position,
    cherry_pick, commit, merge, revert,
    testing::{copy, new_fixture, open, ref_name, revision},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// Two clones with the last two commits of `main` and of `theirs`. Both branches begin at the
/// older one of those.
fn clones() -> [Fixture; 2] {
    let source = new_fixture();
    source.commit_file("a", "1", "first");
    source.commit_file("b", "1", "cut");
    source.git(["switch", "--quiet", "--create", "theirs"]);
    source.commit_file("c", "1", "theirs");
    source.git(["switch", "--quiet", "main"]);
    source.commit_file("d", "1", "ours");
    let clone = new_fixture();
    let address = format!("file://{}", source.path().display());
    clone.git(["remote", "add", "origin", &address]);
    clone.git(["fetch", "--quiet", "--depth=2", "origin"]);
    clone.git(["reset", "--quiet", "--hard", "origin/main"]);
    let reference = Fixture::empty_directory();
    copy(&clone, &reference);
    [clone, reference]
}

/// The last commit without the ids that depend on the clock, and the count of them all.
fn last(fixture: &Fixture) -> String {
    let count = fixture.git(["rev-list", "--count", "HEAD"]);
    fixture.git(["fsck", "--strict"]);
    let parents = fixture.git(["log", "-1", "--format=%P"]);
    let parents = parents.split_whitespace().count();
    let last = fixture.git(["log", "-1", "--stat", "--format=%T %s"]);
    format!("{count} {parents}\n{last}")
}

#[test]
fn the_oldest_commit_is_amended_as_by_git() {
    let [clone, reference] = clones();
    for fixture in [&clone, &reference] {
        fixture.git(["reset", "--quiet", "--hard", "HEAD~1"]);
    }
    reference.git(["commit", "--quiet", "--amend", "--message=new"]);
    let request = CommitRequest {
        message: "new".to_owned(),
        position: Position::Replacing(revision(&clone, "HEAD")),
        ..CommitRequest::default()
    };
    commit(&open(&clone), &request, &Cancel::default()).unwrap();
    assert_eq!(last(&clone), last(&reference));
}

#[test]
fn the_oldest_commit_is_picked_and_reverted_as_by_git() {
    let [clone, reference] = clones();
    for fixture in [&clone, &reference] {
        fixture.git(["rm", "--quiet", "a"]);
        fixture.git(["commit", "--quiet", "--message=without a"]);
    }
    let cut = revision(&clone, "HEAD~2");
    let (repository, cancel) = (open(&clone), Cancel::default());
    reference.git(["cherry-pick", &cut.to_string()]);
    let outcome = cherry_pick(&repository, cut, &Destination::Head, &cancel).unwrap();
    assert!(matches!(outcome, PickOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(last(&clone), last(&reference));
    reference.git(["revert", "--no-edit", &cut.to_string()]);
    let outcome = revert(&repository, cut, &Destination::Head, &cancel).unwrap();
    assert!(matches!(outcome, PickOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(last(&clone), last(&reference));
}

#[test]
fn branches_that_part_at_the_oldest_commit_are_merged_as_by_git() {
    let [clone, reference] = clones();
    reference.git(["merge", "--quiet", "--no-edit", "origin/theirs"]);
    let source = MergeSource::Ref(ref_name("refs/remotes/origin/theirs"));
    let (head, never) = (Destination::Head, FastForward::Never);
    let outcome = merge(&open(&clone), &source, &head, never, &Cancel::default()).unwrap();
    assert!(matches!(outcome, MergeOutcome::Merged(_)), "{outcome:?}");
    assert_eq!(last(&clone), last(&reference));
}
