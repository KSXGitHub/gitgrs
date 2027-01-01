use super::{request, run, show, stage};
use crate::{
    ChangeError, CommitRequest, Position, staged_tree,
    testing::{new_fixture, open, revision},
};
use pretty_assertions::assert_eq;

/// The message that the user has written is about the commit that they saw.
#[test]
fn a_commit_that_the_user_has_not_seen_is_neither_replaced_nor_built_upon() {
    let fixture = new_fixture();
    let unborn = Position::After(None);
    let first = fixture.commit("first");
    let seen = revision(&fixture, "HEAD");
    stage(&fixture, "a", "1");
    let other = fixture.commit("other");
    stage(&fixture, "b", "1");
    let found = Some(revision(&fixture, "HEAD"));
    for (position, seen) in [
        (Position::Replacing(seen), Some(seen)),
        (Position::After(Some(seen)), Some(seen)),
        (unborn, None),
    ] {
        let request = CommitRequest {
            position,
            ..request("mine")
        };
        let error = run(&fixture, &request).unwrap_err();
        let ChangeError::HeadMoved {
            expected,
            found: now,
        } = &error
        else {
            panic!("{error:?}");
        };
        assert_eq!((*expected, *now), (seen, found));
        let text = error.to_string();
        assert!(text.contains(&other), "{text}");
        assert!(seen.is_none() || text.contains(&first), "{text}");
        assert_eq!(fixture.git(["rev-parse", "HEAD"]), other);
    }
    let request = CommitRequest {
        position: Position::After(found),
        ..request("mine")
    };
    run(&fixture, &request).unwrap();
    assert_eq!(show(&fixture, "%P"), other);
}

#[test]
fn files_that_the_user_has_not_seen_are_not_committed() {
    let fixture = new_fixture();
    fixture.commit("first");
    stage(&fixture, "a", "1");
    let seen = staged_tree(&open(&fixture)).unwrap();
    let request = CommitRequest {
        tree: Some(seen),
        ..request("mine")
    };
    stage(&fixture, "b", "1");
    fixture.hook("pre-commit", "touch ran; echo 1 > c; git add c");
    let outcome = run(&fixture, &request);
    assert!(
        matches!(outcome, Err(ChangeError::IndexMoved)),
        "{outcome:?}",
    );
    assert!(!fixture.join("ran").exists(), "the hook comes afterwards");
    assert_eq!(show(&fixture, "%s"), "first");
    fixture.git(["rm", "--quiet", "--cached", "b"]);
    run(&fixture, &request).unwrap();
    assert_eq!(fixture.git(["ls-tree", "--name-only", "HEAD"]), "a\nc");
}

#[test]
fn the_first_commit_goes_where_there_is_none() {
    let fixture = new_fixture();
    stage(&fixture, "a", "1");
    let request = CommitRequest {
        position: Position::After(None),
        ..request("first")
    };
    run(&fixture, &request).unwrap();
    assert_eq!(show(&fixture, "%P|%s"), "|first");
}
