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
