use super::{StashOutcome, apply_stash, drop_stash, pop_stash, save_stash};
use crate::{
    ChangeError,
    testing::{copy, new_fixture, open, revision, snapshot, state},
};
use bstr::{BString, ByteSlice};
use gitgrs_fixture::Fixture;
use gitgrs_git::{CommitId, Stash};
use gitgrs_worker::Cancel;
use pretty_assertions::assert_eq;
use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

mod like_git;

/// `a` is staged and changed again, and `b` only changed.
fn changed() -> Fixture {
    let fixture = new_fixture();
    fixture.write("b", "1\n");
    fixture.commit_file("a", "1\n", "first");
    fixture.write("a", "2\n");
    fixture.git(["add", "a"]);
    fixture.write("a", "3\n");
    fixture.write("b", "2\n");
    fixture
}

fn save(fixture: &Fixture, message: Option<&str>) -> Result<CommitId, ChangeError> {
    save_stash(&open(fixture), message, &Cancel::default())
}

fn stash(fixture: &Fixture, index: usize) -> Stash {
    Stash {
        index,
        commit: revision(fixture, &format!("stash@{{{index}}}")),
        message: String::new(),
    }
}

fn newest(fixture: &Fixture) -> Stash {
    stash(fixture, 0)
}

fn apply(fixture: &Fixture, stash: &Stash) -> Result<StashOutcome, ChangeError> {
    apply_stash(&open(fixture), stash, &Cancel::default())
}

fn pop(fixture: &Fixture, stash: &Stash) -> Result<StashOutcome, ChangeError> {
    pop_stash(&open(fixture), stash, &Cancel::default())
}

fn is_restored(outcome: Result<StashOutcome, ChangeError>, is_index_restored: bool) -> bool {
    matches!(outcome, Ok(StashOutcome::Restored { is_index_restored: restored }) if restored == is_index_restored)
}

fn list(fixture: &Fixture) -> String {
    fixture.git(["stash", "list"])
}

#[test]
fn changes_come_back_staged_as_they_were() {
    let fixture = changed();
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    fixture.write("untracked", "1\n");
    let before = state(&fixture, fixture.path());
    let commit = save(&fixture, None).unwrap();
    assert_eq!(commit, revision(&fixture, "stash"));
    assert_eq!(fixture.git(["status", "--porcelain"]), "?? untracked");
    fixture.git(["fsck", "--strict"]);
    assert!(is_restored(pop(&fixture, &newest(&fixture)), true));
    assert_eq!(state(&fixture, fixture.path()), before);
    assert_eq!(list(&fixture), "");
    assert!(!fixture.join(".git/logs/refs/stash").exists());
}

#[test]
fn git_takes_back_what_the_crate_saved() {
    let fixture = changed();
    let before = snapshot(&fixture, fixture.path());
    save(&fixture, Some("two\nlines")).unwrap();
    assert_eq!(list(&fixture), "stash@{0}: On main: two lines");
    fixture.git(["stash", "pop", "--quiet", "--index"]);
    assert_eq!(snapshot(&fixture, fixture.path()), before);
}

/// Git stashes such a file as if it had not been deleted.
#[test]
fn a_new_file_that_was_staged_and_deleted_comes_back_as_just_that() {
    let fixture = new_fixture();
    fixture.commit_file("a", "1\n", "first");
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    std::fs::remove_file(fixture.join("new")).unwrap();
    save(&fixture, None).unwrap();
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
    assert!(is_restored(pop(&fixture, &newest(&fixture)), true));
    assert_eq!(fixture.git(["status", "--porcelain"]), "AD new");
}

/// What the newest stash and its commits are called. It is dropped.
fn take_names(fixture: &Fixture) -> [String; 3] {
    let arguments = ["log", "-1", "--walk-reflogs", "--format=%gs", "stash"];
    let log = fixture.git(arguments);
    let commits = ["stash", "stash^2"];
    let [stash, index] = commits.map(|name| fixture.git(["log", "-1", "--format=%B", name]));
    fixture.git(["stash", "drop"]);
    [log, stash, index]
}

#[test]
fn the_names_are_those_of_git_whatever_the_title_looks_like() {
    let fixture = new_fixture();
    for message in ["plain\n\nbody", "title on\ntwo lines\n\nbody"] {
        fixture.commit_file("a", message, message);
        for head in [["switch", "--detach"], ["switch", "main"]] {
            fixture.git(head);
            fixture.write("a", "changed");
            save(&fixture, None).unwrap();
            let ours = take_names(&fixture);
            fixture.write("a", "changed");
            fixture.git(["stash"]);
            assert_eq!(ours, take_names(&fixture), "{message} {head:?}");
        }
    }
}

#[test]
fn the_name_of_a_branch_that_is_not_utf_8_is_written_as_git_writes_it() {
    for message in [None, Some("mine")] {
        let fixture = changed();
        let branch = OsStr::from_bytes(b"caf\xE9");
        let switch = ["switch", "--quiet", "--create"].map(OsStr::new);
        fixture.git(switch.into_iter().chain([branch]));
        let reference = Fixture::empty_directory();
        copy(&fixture, &reference);
        let mut arguments = vec!["stash", "push", "--quiet"];
        arguments.extend(message.map(|_| "--message=mine"));
        reference.git(arguments);
        save(&fixture, message).unwrap();
        let words = |fixture: &Fixture| {
            let log = fixture.read(".git/logs/refs/stash");
            let (_, entry) = log.rsplit_once_str("\t").unwrap();
            let show = ["show", "--no-patch", "--format=%B", "stash", "stash^2"];
            let commits = fixture.try_git_in(fixture.path(), show).stdout;
            [BString::from(entry), BString::from(commits)]
        };
        let [entry, commits] = words(&fixture);
        assert!(entry.contains_str(b"caf\xE9:") && commits.contains_str("café:"));
        assert_eq!([entry, commits], words(&reference));
    }
}

#[test]
fn there_has_to_be_something_to_save() {
    let fixture = new_fixture();
    assert!(matches!(
        save(&fixture, None),
        Err(ChangeError::NoCommitYet)
    ));
    fixture.commit_file("a", "1\n", "first");
    fixture.write("untracked", "1\n");
    assert!(matches!(
        save(&fixture, None),
        Err(ChangeError::NothingToStash)
    ));
    assert!(!fixture.join(".git/refs/stash").exists());
}

/// Somebody who has not configured a name does not lose changes for it.
#[test]
fn a_stash_needs_no_identity() {
    let fixture = changed();
    for key in ["user.name", "user.email"] {
        fixture.git(["config", key, ""]);
    }
    save(&fixture, None).unwrap();
    let person = fixture.git(["log", "-1", "--format=%an <%ae>", "stash"]);
    assert_eq!(person, "git <git@stash>");
    assert!(list(&fixture).starts_with("stash@{0}: WIP on main: "));
}

/// The list of stashes is a log, and other logs can be turned off.
#[test]
fn stashes_are_listed_even_without_logs() {
    let fixture = changed();
    fixture.git(["config", "core.logAllRefUpdates", "false"]);
    save(&fixture, Some("one")).unwrap();
    fixture.write("b", "3\n");
    save(&fixture, Some("two")).unwrap();
    assert_eq!(
        list(&fixture),
        "stash@{0}: On main: two\nstash@{1}: On main: one",
    );
}

#[test]
fn a_stash_that_cannot_be_written_leaves_the_changes_in_place() {
    let fixture = changed();
    fixture.write(".git/refs/stash.lock", "");
    let before = state(&fixture, fixture.path());
    save(&fixture, None).unwrap_err();
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_conflict_is_written_to_the_file_and_keeps_the_stash() {
    let fixture = changed();
    save(&fixture, None).unwrap();
    fixture.commit_file("a", "9\n", "another a");
    let outcome = pop(&fixture, &newest(&fixture)).unwrap();
    let StashOutcome::Conflicts(files) = outcome else {
        panic!("{outcome:?}");
    };
    let names: Vec<_> = files.iter().map(|file| file.path.to_string()).collect();
    assert_eq!(names, ["a"]);
    assert_eq!(fixture.git(["status", "--porcelain"]), "UU a\nM  b");
    let expected = "<<<<<<< Updated upstream\n9\n=======\n3\n>>>>>>> Stashed changes\n";
    assert_eq!(String::from_utf8(fixture.read("a")).unwrap(), expected);
    assert!(!fixture.join(".git/MERGE_MSG").exists());
    assert!(!list(&fixture).is_empty());
}

/// `a` was staged then, and `b` is staged now.
#[test]
fn what_is_staged_now_stays_staged() {
    let fixture = changed();
    fixture.commit_file("c", "1\n", "changes");
    fixture.write("a", "4\n");
    fixture.git(["add", "a"]);
    save(&fixture, None).unwrap();
    fixture.write("b", "3\n");
    fixture.git(["add", "b"]);
    assert!(is_restored(apply(&fixture, &newest(&fixture)), true));
    assert_eq!(fixture.git(["status", "--porcelain"]), "M  a\nM  b");
}

/// The staged `a` of now is neither that of the commit nor the one of the stash, but
/// the file of the stash holds the same.
#[test]
fn an_index_that_cannot_be_joined_is_left_as_it_is() {
    let fixture = changed();
    fixture.write("new", "1\n");
    fixture.git(["add", "new"]);
    save(&fixture, None).unwrap();
    fixture.write("a", "3\n");
    fixture.git(["add", "a"]);
    assert!(is_restored(apply(&fixture, &newest(&fixture)), false));
    assert_eq!(fixture.git(["status", "--porcelain"]), "M  a\n M b\nA  new");
    assert_eq!(fixture.git(["show", ":a"]), "3");
}

#[test]
fn a_local_change_in_the_way_stops_a_pop() {
    let fixture = changed();
    save(&fixture, None).unwrap();
    fixture.write("b", "mine\n");
    let before = state(&fixture, fixture.path());
    assert!(matches!(
        pop(&fixture, &newest(&fixture)),
        Err(ChangeError::Collisions(_))
    ));
    assert_eq!(state(&fixture, fixture.path()), before);
    assert!(!list(&fixture).is_empty());
}

#[test]
fn untracked_files_that_git_saved_come_back() {
    let fixture = changed();
    fixture.write(".git/info/exclude", "ignored\n");
    fixture.write("dir/untracked", "1\n");
    fixture.write("ignored", "1\n");
    let before = snapshot(&fixture, fixture.path());
    fixture.git(["stash", "push", "--quiet", "--all"]);
    fixture.write("ignored", "2\n");
    let outcome = pop(&fixture, &newest(&fixture));
    assert!(
        matches!(outcome, Err(ChangeError::Collisions(_))),
        "{outcome:?}",
    );
    assert_eq!(fixture.read("ignored"), b"2\n");
    std::fs::remove_file(fixture.join("ignored")).unwrap();
    assert!(is_restored(pop(&fixture, &newest(&fixture)), true));
    assert_eq!(snapshot(&fixture, fixture.path()), before);
}

#[test]
fn untracked_files_come_back_even_if_another_file_has_a_conflict() {
    let fixture = changed();
    fixture.write("dir/untracked", "1\n");
    fixture.git(["stash", "push", "--quiet", "--include-untracked"]);
    fixture.commit_file("a", "9\n", "another a");
    let outcome = pop(&fixture, &newest(&fixture));
    assert!(
        matches!(outcome, Ok(StashOutcome::Conflicts(_))),
        "{outcome:?}",
    );
    assert_eq!(fixture.read("dir/untracked"), b"1\n");
    assert!(!list(&fixture).is_empty());
}

/// Drop each of three stashes, here and with git.
#[test]
fn a_dropped_stash_leaves_the_list_that_git_would() {
    for index in 0..3 {
        let fixture = changed();
        for message in ["one", "two", "three"] {
            fixture.write("b", message);
            save(&fixture, Some(message)).unwrap();
        }
        let dropped = stash(&fixture, index);
        let log = || {
            (
                fixture.read(".git/logs/refs/stash"),
                revision(&fixture, "stash"),
            )
        };
        let (bytes, tip) = log();
        fixture.git(["stash", "drop", "--quiet", &format!("stash@{{{index}}}")]);
        let expected = log();
        fixture.write(".git/logs/refs/stash", &bytes);
        fixture.write(".git/refs/stash", format!("{tip}\n"));
        drop_stash(&open(&fixture), &dropped).unwrap();
        assert_eq!(log(), expected, "{index}");
    }
}

#[test]
fn a_stash_that_is_no_longer_where_the_user_saw_it_is_left_alone() {
    let fixture = changed();
    save(&fixture, Some("one")).unwrap();
    let one = newest(&fixture);
    fixture.write("b", "3\n");
    save(&fixture, Some("two")).unwrap();
    let before = (list(&fixture), state(&fixture, fixture.path()));
    let repository = open(&fixture);
    let missing = Stash {
        index: 2,
        ..one.clone()
    };
    for stash in [one, missing] {
        let index = stash.index;
        let dropped = drop_stash(&repository, &stash);
        assert!(matches!(dropped, Err(ChangeError::NoSuchStash(number)) if number == index));
        let popped = pop(&fixture, &stash);
        assert!(matches!(popped, Err(ChangeError::NoSuchStash(number)) if number == index));
    }
    assert_eq!((list(&fixture), state(&fixture, fixture.path())), before);
}

/// Returning to the commit replaces the file, although the index does not know it.
#[test]
fn a_file_that_only_the_index_lost_is_saved_too() {
    let fixture = new_fixture();
    fixture.commit_file("a", "1\n", "first");
    fixture.git(["rm", "--quiet", "--cached", "a"]);
    fixture.write("a", "2\n");
    let before = snapshot(&fixture, fixture.path());
    save(&fixture, None).unwrap();
    assert_eq!(fixture.read("a"), b"1\n");
    assert!(is_restored(pop(&fixture, &newest(&fixture)), true));
    assert_eq!(snapshot(&fixture, fixture.path()), before);
}

/// What a stash holds of `a` and `b`, and what it leaves of them, here or with git.
fn divided(fixture: &Fixture) -> [String; 4] {
    let stashed = ["stash:a", "stash:b"].map(|name| fixture.git(["show", name]));
    let [a, b] = stashed;
    let left = ["a", "b"].map(|name| String::from_utf8(fixture.read(name)).unwrap());
    let [left_a, left_b] = left;
    [a, b, left_a, left_b]
}

#[test]
fn an_edit_that_the_user_hides_from_git_stays_where_it_is() {
    let fixture = changed();
    fixture.git(["restore", "--staged", "a"]);
    fixture.git(["update-index", "--skip-worktree", "a"]);
    let reference = Fixture::empty_directory();
    copy(&fixture, &reference);
    save(&fixture, None).unwrap();
    reference.git(["stash"]);
    assert_eq!(divided(&fixture), ["1", "2", "3\n", "1\n"]);
    assert_eq!(divided(&fixture), divided(&reference));
    let outcome = save(&fixture, None);
    assert!(
        matches!(outcome, Err(ChangeError::NothingToStash)),
        "{outcome:?}",
    );
}

/// Git takes the mark of `a` off once the file is there, and leaves that of `c`.
#[test]
fn an_edit_that_a_sparse_checkout_would_hide_is_saved() {
    let fixture = new_fixture();
    for name in ["a", "b", "c"] {
        fixture.write(name, "1\n");
    }
    fixture.commit("first");
    fixture.git(["sparse-checkout", "set", "--no-cone", "/b"]);
    fixture.write("a", "2\n");
    save(&fixture, None).unwrap();
    assert_eq!(
        fixture.git(["diff", "--name-status", "stash^", "stash"]),
        "M\ta",
    );
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

/// The program of the user runs while `a` goes back to what the commit holds.
#[test]
fn a_stash_is_in_the_list_before_a_file_is_replaced() {
    let fixture = changed();
    fixture.write(".git/info/attributes", "a filter=witness\n");
    let seen = fixture.join(".git/seen");
    let program = format!("git rev-parse stash > '{}'; cat", seen.display());
    fixture.git(["config", "filter.witness.smudge", &program]);
    let saved = save(&fixture, None).unwrap();
    assert_eq!(fixture.read(".git/seen"), format!("{saved}\n").as_bytes());
}

#[test]
fn a_stash_that_could_not_be_finished_leaves_the_list_as_it_was() {
    let fixture = changed();
    save(&fixture, Some("earlier")).unwrap();
    fixture.write("a", "changed again\n");
    fixture.write("b", "changed again\n");
    fixture.write(".git/info/attributes", "a filter=meddle\n");
    let program = format!("echo mine > '{}'; cat", fixture.join("b").display());
    fixture.git(["config", "filter.meddle.smudge", &program]);
    let log = ".git/logs/refs/stash";
    let before = (list(&fixture), fixture.read(log));
    save(&fixture, Some("later")).unwrap_err();
    assert_eq!((list(&fixture), fixture.read(log)), before);
    assert_eq!(fixture.read("a"), b"changed again\n");
}

#[test]
fn a_file_that_the_user_edits_while_a_stash_is_saved_is_kept() {
    let fixture = changed();
    fixture.write(".git/info/attributes", "a filter=meddle\n");
    let program = format!("echo mine > '{}'; cat", fixture.join("b").display());
    fixture.git(["config", "filter.meddle.smudge", &program]);
    let outcome = save(&fixture, None);
    assert!(
        matches!(&outcome, Err(ChangeError::ContentMoved(path)) if *path == "b".into()),
        "{outcome:?}",
    );
    assert_eq!(fixture.git(["status", "--porcelain"]), "MM a\n M b");
    assert_eq!(fixture.read("a"), b"3\n");
    assert_eq!(fixture.read("b"), b"mine\n");
    assert_eq!(list(&fixture), "");
}

#[test]
fn a_damaged_list_is_left_alone() {
    let fixture = changed();
    save(&fixture, None).unwrap();
    let newest = newest(&fixture);
    let log = ".git/logs/refs/stash";
    fixture.write(log, [&fixture.read(log)[..], b"damage\n"].concat());
    let before = (fixture.read(log), fixture.git(["rev-parse", "stash"]));
    let outcome = drop_stash(&open(&fixture), &newest);
    assert!(
        matches!(outcome, Err(ChangeError::File { .. })),
        "{outcome:?}",
    );
    assert_eq!(
        (fixture.read(log), fixture.git(["rev-parse", "stash"])),
        before,
    );
}
