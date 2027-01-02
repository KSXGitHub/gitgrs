use super::Basis;
use gitgrs_fixture::Fixture;
use gitgrs_git::Repository;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;

fn listed(fixture: &Fixture) -> Vec<(bool, bool, String)> {
    let repository = Repository::open(fixture.path()).expect("open the repository");
    let basis = Basis::read(&repository, &Cancel::default()).expect("read the basis");
    let entry = |change: &std::sync::Arc<gitgrs_git::FileChange>| {
        let path = change.path().expect("it has a path").to_string();
        (change.old.is_some(), change.new.is_some(), path)
    };
    basis.staged.iter().map(entry).collect()
}

fn entry(had: bool, has: bool, path: &str) -> (bool, bool, String) {
    (had, has, path.to_owned())
}

#[test]
fn a_renamed_file_is_listed_under_both_names() {
    let fixture = Fixture::new();
    fixture.commit_file("old", "1\n2\n3\n", "Add a file");
    fixture.git(["mv", "old", "new"]);
    let expected = [entry(true, false, "old"), entry(false, true, "new")];
    assert_eq!(listed(&fixture), expected);
}

#[test]
fn a_copied_file_is_listed_as_a_new_one() {
    let fixture = Fixture::new();
    fixture.git(["config", "diff.renames", "copies"]);
    fixture.commit_file("old", "1\n2\n3\n", "Add a file");
    fixture.write("new", "1\n2\n3\n");
    fixture.write("old", "1\n2\n3\n4\n");
    fixture.git(["add", "--all"]);
    let expected = [entry(false, true, "new"), entry(true, true, "old")];
    assert_eq!(listed(&fixture), expected);
}

#[test]
fn everything_is_new_before_the_first_commit() {
    let fixture = Fixture::new();
    fixture.write("directory/file", "1\n");
    fixture.git(["add", "--all"]);
    assert_eq!(listed(&fixture), [entry(false, true, "directory/file")]);
}

/// There is no commit to amend, or it is not the one that the user means.
#[test]
fn only_a_finished_commit_can_be_amended() {
    let can_amend = |fixture: &Fixture| {
        let repository = Repository::open(fixture.path()).expect("open the repository");
        let basis = Basis::read(&repository, &Cancel::default()).expect("read the basis");
        basis.can_amend()
    };
    let fixture = Fixture::new();
    assert!(!can_amend(&fixture));
    fixture.commit_file("file", "1\n", "Begin");
    assert!(can_amend(&fixture));
    fixture.git(["switch", "--quiet", "--create", "side"]);
    fixture.commit_file("file", "2\n", "Change the side");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("file", "3\n", "Change the file");
    for (start, abort) in [
        (["merge", "side"], ["merge", "--abort"]),
        (["cherry-pick", "side"], ["cherry-pick", "--abort"]),
    ] {
        fixture.try_git_in(fixture.path(), start);
        assert!(!can_amend(&fixture), "{start:?}");
        fixture.git(abort);
        assert!(can_amend(&fixture), "{abort:?}");
    }
}

/// What the dialog says if `operation` is resolved to no change, with more than one step or not.
#[test]
fn an_operation_of_which_nothing_is_left_can_be_ended() {
    for operation in ["cherry-pick", "revert"] {
        for (steps, advice) in [
            (&["HEAD~1"][..], format!("abort the {operation}.")),
            (&["HEAD~1", "HEAD"], format!("run git {operation} --skip.")),
        ] {
            let fixture = Fixture::new();
            fixture.commit_file("file", "1\n", "Begin");
            fixture.commit_file("file", "2\n", "Change it");
            fixture.commit_file("file", "3\n", "Change it again");
            let output = fixture.try_git_in(fixture.path(), [&[operation], steps].concat());
            assert!(!output.status.success());
            fixture.write("file", "3\n");
            fixture.git(["add", "file"]);
            let repository = Repository::open(fixture.path()).expect("open the repository");
            let basis = Basis::read(&repository, &Cancel::default()).expect("read the basis");
            let obstacle = basis.obstacle(false).expect("nothing to commit");
            assert!(obstacle.ends_with(&advice), "{obstacle}");
            assert_eq!(basis.obstacle(true), None);
        }
    }
}
