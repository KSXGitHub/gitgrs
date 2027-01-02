//! What a switch does to changes that are not committed, and to untracked files.

use super::{assert_like_git, collisions, switch, two_branches};
use crate::{
    ChangeError, LocalChange,
    testing::{nest, revision, state},
};
use gitgrs_fixture::Fixture;
use pretty_assertions::assert_eq;
use std::{
    fs::{self, File},
    os::unix::fs::symlink,
    time::SystemTime,
};

#[test]
fn a_switch_keeps_local_changes_to_other_files() {
    let fixture = two_branches(
        |fixture| {
            fixture.write("changed", "old");
            fixture.write("edited", "text");
            fixture.write("staged", "text");
            fixture.write("removed", "text");
        },
        |fixture| {
            fixture.write("changed", "new");
            fixture.write("edited", "text");
            fixture.write("staged", "text");
            fixture.write("removed", "text");
        },
    );
    fixture.write("edited", "by the user");
    fixture.write("staged", "by the user");
    fixture.write("new", "by the user");
    fixture.write("untracked/file", "by the user");
    fixture.git(["add", "staged", "new"]);
    fixture.git(["rm", "--quiet", "removed"]);
    assert_like_git(&fixture);
}

#[test]
fn a_switch_names_every_local_change_that_it_would_overwrite() {
    let fixture = two_branches(
        |fixture| {
            for name in ["edited", "staged", "both", "removed", "same"] {
                fixture.write(name, "old");
            }
        },
        |fixture| {
            for name in ["edited", "staged", "both", "removed", "untracked"] {
                fixture.write(name, "new");
            }
            fixture.write("same", "old");
        },
    );
    fixture.write("edited", "by the user");
    fixture.write("staged", "by the user");
    fixture.write("both", "by the user");
    fixture.git(["add", "staged", "both"]);
    fixture.write("both", "again");
    fixture.git(["rm", "--quiet", "--cached", "removed"]);
    fixture.write("untracked", "by the user");
    let before = state(&fixture, fixture.path());

    let collisions = collisions(switch(&fixture, "other"));

    let expected = [
        ("both", LocalChange::Staged),
        ("edited", LocalChange::Unstaged),
        ("removed", LocalChange::Staged),
        ("staged", LocalChange::Staged),
        ("untracked", LocalChange::Untracked),
    ];
    assert_eq!(
        collisions,
        expected.map(|(path, change)| (path.to_owned(), change)),
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_switch_takes_what_the_user_already_staged_as_done() {
    let fixture = two_branches(
        |fixture| fixture.write("file", "old"),
        |fixture| fixture.write("file", "new"),
    );
    fixture.write("file", "new");
    fixture.git(["add", "file"]);
    assert_like_git(&fixture);
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

#[test]
fn a_switch_restores_a_file_that_the_user_deleted() {
    let fixture = two_branches(
        |fixture| fixture.write("directory/file", "old"),
        |fixture| fixture.write("directory/file", "new"),
    );
    fs::remove_dir_all(fixture.join("directory")).unwrap();
    assert_like_git(&fixture);
}

#[test]
fn a_switch_protects_a_directory_that_took_the_place_of_a_file() {
    let fixture = two_branches(
        |fixture| fixture.write("path", "old"),
        |fixture| fixture.write("path", "new"),
    );
    fs::remove_file(fixture.join("path")).unwrap();
    fixture.write("path/mine", "by the user");
    assert_eq!(
        collisions(switch(&fixture, "other")),
        [("path".to_owned(), LocalChange::Unstaged)],
    );
    assert_eq!(fixture.read("path/mine"), b"by the user");
}

/// Its content would have to go through the program of the user.
#[test]
fn a_switch_does_not_read_a_file_whose_stat_data_is_the_same() {
    let fixture = two_branches(
        |fixture| fixture.write("file", "old"),
        |fixture| fixture.write("file", "new"),
    );
    let file = File::options().write(true).open(fixture.join("file"));
    file.unwrap().set_modified(SystemTime::UNIX_EPOCH).unwrap();
    fixture.git(["update-index", "--refresh"]);
    fixture.write(".git/info/attributes", "file filter=witness\n");
    let witness = fixture.join(".git/witness");
    let program = format!("touch '{}'; cat", witness.display());
    fixture.git(["config", "filter.witness.clean", &program]);
    switch(&fixture, "other").unwrap();
    assert_eq!(fixture.read("file"), b"new");
    assert!(!witness.exists());
}

#[test]
fn a_switch_deletes_no_file_that_only_the_index_lost() {
    let fixture = two_branches(
        |fixture| fixture.write("file", "old"),
        |fixture| fixture.write("other", "new"),
    );
    fixture.git(["rm", "--quiet", "--cached", "file"]);
    fixture.write("file", "by the user");
    let before = state(&fixture, fixture.path());
    assert_eq!(
        collisions(switch(&fixture, "other")),
        [("file".to_owned(), LocalChange::Untracked)],
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_submodule_takes_over_a_directory_with_files_of_the_user() {
    let fixture = two_branches(|fixture| fixture.write("file", ""), |_| {});
    let commit = revision(&fixture, "HEAD");
    fixture.git(["switch", "--quiet", "other"]);
    let entry = format!("160000,{commit},module");
    fixture.git(["update-index", "--add", "--cacheinfo", &entry]);
    fixture.git(["commit", "--quiet", "--message", "add a submodule"]);
    fixture.git(["switch", "--quiet", "main"]);
    fixture.write("module/mine", "by the user");
    assert_like_git(&fixture);
    assert_eq!(fixture.read("module/mine"), b"by the user");
}

/// With the last ignored file, the directory of the submodule goes as well.
#[test]
fn a_file_takes_the_place_of_a_submodule_with_an_ignored_file() {
    let fixture = two_branches(
        |fixture| {
            fixture.write(".gitignore", "ignored\n");
            fs::create_dir(fixture.join("module")).unwrap();
            let entry = format!("160000,{},module", "1".repeat(40));
            fixture.git(["update-index", "--add", "--cacheinfo", &entry]);
        },
        |fixture| fixture.write("module", "file"),
    );
    fixture.write("module/ignored", "");
    assert_like_git(&fixture);
    assert_eq!(fixture.read("module"), b"file");
}

/// Names that differ in their capitals alone are those of one file only if that file goes.
#[test]
fn a_file_of_the_user_is_kept_whatever_its_capitals() {
    let fixture = two_branches(
        |fixture| {
            fixture.write("File", "same");
            fixture.write("gone", "old");
        },
        |fixture| {
            fixture.write("File", "same");
            fixture.write("file", "new");
        },
    );
    fixture.git(["config", "core.ignoreCase", "true"]);
    fixture.write("file", "by the user");
    assert_eq!(
        collisions(switch(&fixture, "other")),
        [("file".to_owned(), LocalChange::Untracked)],
    );
    assert_eq!(fixture.read("file"), b"by the user");
}

#[test]
fn a_switch_replaces_ignored_files_as_git_does() {
    let fixture = two_branches(
        |fixture| fixture.write("main", ""),
        |fixture| {
            fixture.write("build/output", "tracked");
            fixture.write("log", "tracked");
        },
    );
    fixture.write(".git/info/exclude", "build\nlog\n");
    fixture.write("build/output", "ignored");
    fixture.write("log/today", "ignored");
    assert_like_git(&fixture);
}

#[test]
fn a_switch_protects_untracked_files_below_a_path_that_becomes_a_file() {
    let fixture = two_branches(
        |fixture| fixture.write("path/tracked", ""),
        |fixture| fixture.write("path", "file"),
    );
    fixture.write("path/deep/untracked", "by the user");
    assert_eq!(
        collisions(switch(&fixture, "other")),
        [("path/deep/untracked".to_owned(), LocalChange::Untracked)],
    );
    assert_eq!(fixture.read("path/deep/untracked"), b"by the user");
}

#[test]
fn a_switch_protects_an_untracked_file_where_a_directory_is_needed() {
    let fixture = two_branches(
        |fixture| fixture.write("main", ""),
        |fixture| fixture.write("path/deep/file", "text"),
    );
    fixture.write("path", "by the user");
    assert_eq!(
        collisions(switch(&fixture, "other")),
        [("path".to_owned(), LocalChange::Untracked)],
    );
}

#[test]
fn a_switch_never_writes_or_deletes_through_a_symbolic_link() {
    let fixture = two_branches(
        |fixture| {
            fixture.write("changed/file", "old");
            fixture.write("deleted/file", "old");
        },
        |fixture| {
            fixture.write("changed/file", "new");
            fixture.write("added/file", "new");
        },
    );
    let elsewhere = Fixture::empty_directory();
    elsewhere.write("file", "old");
    for name in ["changed", "deleted", "added"] {
        fs::remove_dir_all(fixture.join(name)).ok();
        symlink(elsewhere.path(), fixture.join(name)).unwrap();
    }
    let expected = [
        ("added", LocalChange::Untracked),
        ("changed/file", LocalChange::Unstaged),
        ("deleted/file", LocalChange::Unstaged),
    ];
    assert_eq!(
        collisions(switch(&fixture, "other")),
        expected.map(|(path, change)| (path.to_owned(), change)),
    );
    assert_eq!(elsewhere.read("file"), b"old");
}

/// The directory `d` holds a file of the user that is staged, and a repository.
#[test]
fn a_switch_protects_what_git_would_need_to_delete_for_a_file() {
    let fixture = two_branches(
        |fixture| fixture.write("d/old", "old"),
        |fixture| fixture.write("d", "a file"),
    );
    fixture.write("d/staged", "by the user");
    fixture.git(["add", "d/staged"]);
    nest(&fixture, "d/inner");
    let before = state(&fixture, fixture.path());
    let expected = [
        ("d/inner".to_owned(), LocalChange::Untracked),
        ("d/staged".to_owned(), LocalChange::Staged),
    ];
    assert_eq!(collisions(switch(&fixture, "other")), expected);
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_switch_protects_a_staged_file_where_a_directory_is_needed() {
    let fixture = two_branches(
        |fixture| fixture.write("old", "old"),
        |fixture| fixture.write("d/new", "new"),
    );
    fixture.write("d", "by the user");
    fixture.git(["add", "d"]);
    let before = state(&fixture, fixture.path());
    let expected = [("d".to_owned(), LocalChange::Staged)];
    assert_eq!(collisions(switch(&fixture, "other")), expected);
    assert_eq!(state(&fixture, fixture.path()), before);
}

/// Two branches that differ in `a` and `b`, and a program of the user that runs while
/// `a` is written.
fn meddled(program: impl Fn(&Fixture) -> String) -> Fixture {
    let write = |content: &'static str| {
        move |fixture: &Fixture| {
            fixture.write("a", content);
            fixture.write("b", content);
        }
    };
    let fixture = two_branches(write("old"), write("new"));
    fixture.write(".git/info/attributes", "a filter=meddle\n");
    let program = program(&fixture);
    fixture.git(["config", "filter.meddle.smudge", &format!("{program}; cat")]);
    fixture
}

#[test]
fn a_file_that_the_user_edits_during_a_switch_is_kept() {
    let fixture = meddled(|fixture| format!("echo mine > '{}'", fixture.join("b").display()));
    let outcome = switch(&fixture, "other");
    assert!(
        matches!(&outcome, Err(ChangeError::ContentMoved(path)) if *path == "b".into()),
        "{outcome:?}",
    );
    assert_eq!(fixture.git(["branch", "--show-current"]), "main");
    assert_eq!(fixture.git(["status", "--porcelain"]), " M b");
    assert_eq!(fixture.read("b"), b"mine\n");
}

#[test]
fn the_files_come_back_if_the_index_cannot_be_written() {
    let fixture = meddled(|fixture| {
        let lock = fixture.join(".git/index.lock");
        format!("rm -f '{}'", lock.display())
    });
    let before = state(&fixture, fixture.path());
    switch(&fixture, "other").unwrap_err();
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_file_that_the_user_deletes_during_a_switch_stops_it() {
    let fixture = meddled(|fixture| format!("rm -f '{}'", fixture.join("b").display()));
    let outcome = switch(&fixture, "other");
    assert!(
        matches!(&outcome, Err(ChangeError::ContentMoved(path)) if *path == "b".into()),
        "{outcome:?}",
    );
    assert_eq!(fixture.git(["status", "--porcelain"]), " D b");
}
