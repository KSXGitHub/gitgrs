use super::abort;
use crate::{
    ChangeError, Unfinished,
    testing::{new_fixture, open, state},
    unfinished,
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

/// `main` and `theirs` disagree on `b`, and `theirs` adds `c` too.
fn conflicting() -> Fixture {
    let fixture = new_fixture();
    fixture.write("b", "1\n");
    fixture.commit_file("a", "1\n", "first");
    fixture.git(["switch", "--quiet", "--create", "theirs"]);
    fixture.write("b", "theirs\n");
    fixture.commit_file("c", "1\n", "theirs");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("b", "ours\n", "ours");
    fixture
}

fn stop(fixture: &Fixture, arguments: &[&str]) {
    let output = fixture.try_git_in(fixture.path(), arguments);
    assert!(!output.status.success());
}

fn run(fixture: &Fixture) -> Result<Unfinished, ChangeError> {
    abort(&open(fixture), &Cancel::default())
}

#[test]
fn what_git_left_unfinished_is_taken_back() {
    for (arguments, expected) in [
        (["merge", "theirs"].as_slice(), Unfinished::Merge),
        (&["cherry-pick", "theirs"], Unfinished::CherryPick),
        (&["revert", "--no-edit", "main~1"], Unfinished::Revert),
    ] {
        let fixture = conflicting();
        fixture.commit_file("b", "ours again\n", "ours again");
        fixture.write("a", "mine\n");
        fixture.write("new", "mine\n");
        let before = state(&fixture, fixture.path());
        stop(&fixture, arguments);
        fixture.write("b", "half settled\n");
        fixture.git(["add", "b"]);
        assert_eq!(unfinished(&open(&fixture)), Some(expected));
        assert_eq!(run(&fixture).unwrap(), expected);
        assert_eq!(state(&fixture, fixture.path()), before);
        for name in [
            "MERGE_HEAD",
            "MERGE_MSG",
            "MERGE_MODE",
            "AUTO_MERGE",
            "CHERRY_PICK_HEAD",
        ] {
            assert!(!fixture.join(format!(".git/{name}")).exists(), "{name}");
        }
        assert!(matches!(run(&fixture), Err(ChangeError::NothingToAbort)));
    }
}

/// `c` came with the merge, so aborting would delete it.
#[test]
fn an_edit_of_a_merged_file_stops_the_abort() {
    let fixture = conflicting();
    stop(&fixture, &["merge", "theirs"]);
    fixture.write("c", "mine\n");
    let before = state(&fixture, fixture.path());
    let outcome = run(&fixture);
    assert!(
        matches!(outcome, Err(ChangeError::Collisions(_))),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
    assert!(fixture.join(".git/MERGE_HEAD").exists());
}

#[test]
fn a_series_and_a_rebase_are_left_to_git() {
    let fixture = conflicting();
    fixture.commit_file("z", "1\n", "last");
    stop(&fixture, &["cherry-pick", "theirs~1", "theirs", "theirs"]);
    let before = state(&fixture, fixture.path());
    let outcome = run(&fixture);
    assert!(
        matches!(
            outcome,
            Err(ChangeError::Series(_) | ChangeError::Unfinished(_))
        ),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
    fixture.git(["cherry-pick", "--abort"]);
    stop(&fixture, &["rebase", "theirs"]);
    let before = state(&fixture, fixture.path());
    let outcome = run(&fixture);
    assert!(
        matches!(outcome, Err(ChangeError::Unfinished(Unfinished::Rebase))),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_bisection_and_a_series_of_patches_are_not_for_this_program_to_end() {
    let fixture = conflicting();
    fixture.git(["bisect", "start"]);
    assert!(matches!(run(&fixture), Err(ChangeError::NothingToAbort)));
    fixture.git(["bisect", "reset"]);
    let patch = fixture.git(["format-patch", "--stdout", "-1", "theirs"]);
    fixture.write("patch", format!("{patch}\n"));
    stop(&fixture, &["am", "patch"]);
    assert!(matches!(
        run(&fixture),
        Err(ChangeError::Unfinished(Unfinished::Patches))
    ));
}

#[test]
fn a_file_of_the_operation_that_cannot_be_deleted_is_reported() {
    let fixture = conflicting();
    stop(&fixture, &["merge", "theirs"]);
    std::fs::remove_file(fixture.join(".git/MERGE_MSG")).unwrap();
    fixture.write(".git/MERGE_MSG/file", "");
    let outcome = run(&fixture);
    assert!(
        matches!(&outcome, Err(ChangeError::File { path, .. }) if path.ends_with("MERGE_MSG")),
        "{outcome:?}",
    );
}
