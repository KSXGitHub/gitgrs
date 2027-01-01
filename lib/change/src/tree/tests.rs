use super::write_tree;
use crate::{
    ChangeError,
    index::snapshot,
    testing::{new_fixture, open},
};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;

fn write(fixture: &Fixture) -> Result<String, ChangeError> {
    let local = open(fixture).local();
    let index = snapshot(&local)?;
    write_tree(&local, &index).map(|tree| tree.to_string())
}

#[test]
fn the_tree_is_the_one_that_git_writes() {
    let fixture = new_fixture();
    for path in ["a/b/c", "a/b.c", "a.b", "a0", "a-b/c", "a/b/d/e", "z"] {
        fixture.write(path, path);
    }
    fixture.git(["add", "--all"]);
    fixture.git(["update-index", "--chmod=+x", "a.b"]);
    let link = format!("120000,{},a/link", fixture.git(["hash-object", "-w", "z"]));
    let submodule = "160000,1111111111111111111111111111111111111111,a/sub";
    for entry in [&link, submodule] {
        fixture.git(["update-index", "--add", "--cacheinfo", entry]);
    }
    let written = write(&fixture).unwrap();
    assert_eq!(fixture.git(["fsck", "--strict", "--no-dangling"]), "");
    assert_eq!(written, fixture.git(["write-tree"]));
}

#[test]
fn an_empty_index_is_the_empty_tree() {
    let fixture = new_fixture();
    assert_eq!(write(&fixture).unwrap(), fixture.git(["write-tree"]));
    fixture.git(["cat-file", "-e", "4b825dc642cb6eb9a060e54bf8d69288fbee4904"]);
}

#[test]
fn a_file_that_is_only_announced_is_left_out() {
    let fixture = new_fixture();
    fixture.write("announced/file", "1");
    fixture.write("added", "1");
    fixture.git(["add", "added"]);
    let expected = fixture.git(["write-tree"]);
    fixture.git(["add", "--intent-to-add", "announced/file"]);
    assert_eq!(write(&fixture).unwrap(), expected);
}

#[test]
fn a_conflict_has_no_tree() {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.commit_file("file", "2", "second");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("file", "3", "third");
    fixture.try_git_in(fixture.path(), ["merge", "other"]);
    let Err(ChangeError::Unresolved(paths)) = write(&fixture) else {
        panic!("a conflict was written");
    };
    assert_eq!(paths, ["file".into()]);
}
