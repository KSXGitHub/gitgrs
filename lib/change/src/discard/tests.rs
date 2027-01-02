use super::{delete_untracked, discard};
use crate::{
    ChangeError, Collision, LocalChange,
    testing::{copy, files, nest, new_fixture, open, paths},
};
use gitgrs_fixture::Fixture;
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, Permissions},
    os::unix::fs::{PermissionsExt, symlink},
};

fn status(fixture: &Fixture) -> String {
    fixture.git(["status", "--short", "--untracked-files=all"])
}

fn run_discard(fixture: &Fixture, names: &[&str]) -> Result<(), ChangeError> {
    discard(&open(fixture), &paths(names), &Cancel::default())
}

fn run_delete(fixture: &Fixture, names: &[&str]) -> Result<(), ChangeError> {
    delete_untracked(&open(fixture), &paths(names), &Cancel::default())
}

#[test]
fn discarding_restores_what_is_staged_and_nothing_else() {
    let fixture = new_fixture();
    for name in ["a", "b", "c"] {
        fixture.write(name, "1");
    }
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fixture.write("a", "2");
    fixture.write("b", "2");
    fixture.git(["add", "b"]);
    fixture.write("b", "3");
    fs::remove_file(fixture.join("c")).unwrap();
    run_discard(&fixture, &["a"]).unwrap();
    assert_eq!(status(&fixture), "MM b\n D c");
    run_discard(&fixture, &["b", "c"]).unwrap();
    assert_eq!(status(&fixture), "M  b");
    assert_eq!(fixture.read("b"), b"2");
}

#[test]
fn a_file_comes_back_with_its_filters_its_mode_and_its_type() {
    let fixture = new_fixture();
    fixture.write(".gitattributes", "*.txt text eol=crlf\n");
    fixture.write("a.txt", "one\ntwo\n");
    fixture.write("tool", "1");
    fs::set_permissions(fixture.join("tool"), Permissions::from_mode(0o755)).unwrap();
    symlink("tool", fixture.join("link")).unwrap();
    fixture.write("d/file", "1");
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fs::remove_file(fixture.join("a.txt")).unwrap();
    fs::set_permissions(fixture.join("tool"), Permissions::from_mode(0o644)).unwrap();
    fs::remove_file(fixture.join("link")).unwrap();
    fixture.write("link", "no link");
    fs::remove_dir_all(fixture.join("d")).unwrap();
    let names = ["a.txt", "tool", "link", "d/file"];
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    reference.git(["restore", "a.txt", "tool", "link", "d/file"]);
    run_discard(&fixture, &names).unwrap();
    assert_eq!(files(fixture.path()), files(reference.path()));
    assert_eq!(fixture.read("a.txt"), b"one\r\ntwo\r\n");
    assert_eq!(status(&fixture), "");
}

#[test]
fn an_untracked_file_in_the_way_is_kept() {
    let fixture = new_fixture();
    fixture.write("a", "1");
    fixture.write("d/file", "1");
    fixture.git(["add", "--all"]);
    fixture.commit("first");
    fs::remove_file(fixture.join("a")).unwrap();
    fixture.write("a/mine", "1");
    fs::remove_dir_all(fixture.join("d")).unwrap();
    fixture.write("d", "mine");
    let before = files(fixture.path());
    for (name, mine) in [("a", "a/mine"), ("d/file", "d")] {
        let Err(ChangeError::Collisions(collisions)) = run_discard(&fixture, &[name]) else {
            panic!("{mine} was lost");
        };
        let expected = Collision {
            path: mine.into(),
            change: LocalChange::Untracked,
        };
        assert_eq!(collisions.collisions, [expected]);
    }
    assert_eq!(files(fixture.path()), before);
}

#[test]
fn there_has_to_be_something_staged_to_return_to() {
    let fixture = new_fixture();
    fixture.write("tracked", "1");
    fixture.git(["add", "tracked"]);
    fixture.commit("first");
    fixture.write("tracked", "2");
    fixture.write("new", "1");
    fixture.write("announced", "1");
    fixture.git(["add", "--intent-to-add", "announced"]);
    for name in ["new", "announced"] {
        let outcome = run_discard(&fixture, &["tracked", name]);
        assert!(matches!(outcome, Err(ChangeError::NothingStaged(path)) if path == name.into()));
    }
    assert_eq!(fixture.read("tracked"), b"2");
    assert_eq!(fixture.read("announced"), b"1");
}

#[test]
fn a_conflict_has_no_content_to_return_to() {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.commit_file("file", "2", "second");
    fixture.git(["switch", "--quiet", "main"]);
    fixture.commit_file("file", "3", "third");
    fixture.try_git_in(fixture.path(), ["merge", "other"]);
    let outcome = run_discard(&fixture, &["file"]);
    assert!(matches!(outcome, Err(ChangeError::Unresolved(paths)) if paths == ["file".into()]));
}

fn with_submodule() -> Fixture {
    let fixture = new_fixture();
    fixture.commit("first");
    let inner = nest(&fixture, "sub");
    fixture.git_in(
        &inner,
        ["commit", "--quiet", "--allow-empty", "--message=one"],
    );
    fixture
}

#[test]
fn a_submodule_is_left_to_its_own_repository() {
    let fixture = with_submodule();
    let outcome = run_delete(&fixture, &["sub"]);
    assert!(matches!(outcome, Err(ChangeError::NestedRepository(path)) if path == "sub".into()));
    fixture.git(["add", "sub"]);
    let outcome = run_discard(&fixture, &["sub"]);
    assert!(matches!(outcome, Err(ChangeError::Submodule(path)) if path == "sub".into()));
    assert!(fixture.join("sub/.git/HEAD").exists());
}

#[test]
fn an_untracked_file_is_deleted_with_the_directories_it_leaves_empty() {
    let fixture = new_fixture();
    fixture.write("new/deep/file", "1");
    fixture.write("new/other", "1");
    symlink("new", fixture.join("link")).unwrap();
    run_delete(&fixture, &["new/deep/file", "link", "gone"]).unwrap();
    assert_eq!(
        files(fixture.path()),
        "new: directory\nnew/other: 644 \"1\"\n",
    );
}

#[test]
fn a_directory_is_swept_as_git_does_it() {
    let fixture = with_submodule();
    fixture.write(".gitignore", "*.o\nout/\n");
    fixture.write("new/a", "1");
    fixture.write("new/a.o", "1");
    fixture.write("new/out/x", "1");
    fixture.write("new/deep/b", "1");
    fs::create_dir(fixture.join("new/empty")).unwrap();
    symlink("../new/out", fixture.join("new/link")).unwrap();
    fs::rename(fixture.join("sub"), fixture.join("new/sub")).unwrap();
    fixture.write("all/deep/b", "1");
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    reference.git(["clean", "--quiet", "--force", "-d", "--", "new", "all"]);
    run_delete(&fixture, &["new", "all"]).unwrap();
    assert_eq!(files(fixture.path()), files(reference.path()));
    assert!(fixture.join("new/out/x").exists());
    assert!(fixture.join("new/sub/.git").exists());
    assert!(!fixture.join("all").exists());
}

#[test]
fn a_tracked_file_is_never_deleted() {
    let fixture = new_fixture();
    fixture.write("d/tracked", "1");
    fixture.git(["add", "--all"]);
    fixture.write("d/new", "1");
    for name in ["d/tracked", "d"] {
        let outcome = run_delete(&fixture, &["d/new", name]);
        assert!(matches!(outcome, Err(ChangeError::Tracked(path)) if path == name.into()));
    }
    let outcome = run_delete(&fixture, &[".git/config"]);
    assert!(matches!(outcome, Err(ChangeError::ForbiddenPath(_))));
    assert!(fixture.join("d/new").exists());
}

#[test]
fn nothing_is_deleted_through_a_symbolic_link() {
    let fixture = new_fixture();
    let outside = Fixture::empty_directory();
    outside.write("file", "1");
    symlink(outside.path(), fixture.join("link")).unwrap();
    run_delete(&fixture, &["link/file"]).unwrap();
    assert!(outside.join("file").exists());
}

/// What it holds may be nowhere else.
#[test]
fn a_repository_in_the_place_of_a_file_is_kept() {
    let fixture = new_fixture();
    fixture.commit_file("file", "1", "first");
    fs::remove_file(fixture.join("file")).unwrap();
    fixture.git(["init", "--quiet", "file"]);
    fixture.write("file/work", "2");
    let error = run_discard(&fixture, &["file"]).unwrap_err();
    assert!(matches!(error, ChangeError::Collisions(_)), "{error:?}");
    assert_eq!(fixture.read("file/work"), b"2");
    assert!(fixture.join("file/.git/HEAD").exists());
}

#[test]
fn an_announced_file_is_deleted_and_forgotten() {
    let fixture = new_fixture();
    fixture.commit_file("kept", "1", "first");
    for name in ["announced", "other"] {
        fixture.write(name, "1");
    }
    fixture.git(["add", "--intent-to-add", "announced"]);
    run_delete(&fixture, &["announced", "other"]).unwrap();
    assert_eq!(status(&fixture), "");
    assert_eq!(fixture.git(["ls-files"]), "kept");
    assert!(!fixture.join("announced").exists());
}

/// Git tracks the files in the directory, and none that has its name.
#[test]
fn a_file_in_the_place_of_a_tracked_directory_is_deleted() {
    let fixture = new_fixture();
    fixture.commit_file("d/file", "1", "first");
    fs::remove_dir_all(fixture.join("d")).unwrap();
    fixture.write("d", "mine");
    run_delete(&fixture, &["d"]).unwrap();
    assert_eq!(status(&fixture), " D d/file");
    run_discard(&fixture, &["d/file"]).unwrap();
    assert_eq!(status(&fixture), "");
    let result = run_delete(&fixture, &["d"]);
    assert!(matches!(result, Err(ChangeError::Tracked(_))), "{result:?}");
}
