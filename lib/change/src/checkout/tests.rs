use super::{CheckoutTarget, checkout};
use crate::{
    ChangeError, Collision, HookFailure, HookName, HookOutcome, LocalChange, Unfinished,
    testing::{branch, commit_id, copy, files, new_fixture, open, revision, state},
};
use gitgrs_fixture::Fixture;
use gitgrs_git::BranchName;
use gitgrs_worker::Cancel;
use gix::{
    ObjectId,
    objs::{
        Tree,
        tree::{Entry, EntryKind},
    },
};
use pretty_assertions::assert_eq;
use std::{
    ffi::OsStr,
    fs,
    os::unix::{ffi::OsStrExt, fs::symlink},
};

mod like_git;
mod local_changes;

fn switch(fixture: &Fixture, name: &str) -> Result<(), ChangeError> {
    let target = CheckoutTarget::Branch(branch(name));
    checkout(&open(fixture), &target, &Cancel::default()).map(drop)
}

fn collisions(outcome: Result<(), ChangeError>) -> Vec<(String, LocalChange)> {
    match outcome {
        Err(ChangeError::Collisions(collisions)) => collisions
            .collisions
            .into_iter()
            .map(|Collision { path, change }| (path.to_string(), change))
            .collect(),
        other => panic!("no collision: {other:?}"),
    }
}

/// `main` and `other` with the files that the closures write.
fn two_branches(main: impl Fn(&Fixture), other: impl Fn(&Fixture)) -> Fixture {
    let fixture = new_fixture();
    main(&fixture);
    fixture.commit("main");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.git(["rm", "--quiet", "-r", "--ignore-unmatch", "."]);
    other(&fixture);
    fixture.commit("other");
    fixture.git(["switch", "--quiet", "main"]);
    fixture
}

/// Switch to `other` here and with git in a copy, and compare.
fn assert_like_git(fixture: &Fixture) {
    let reference = Fixture::empty_directory();
    copy(fixture, &reference);
    reference.git(["switch", "--quiet", "other"]);
    switch(fixture, "other").expect("switch the branch");
    let ours = state(fixture, fixture.path());
    let theirs = state(&reference, reference.path());
    assert_eq!(without_clock(&ours), without_clock(&theirs));
}

/// The log of `HEAD` without the time of the last entry, which git takes from the
/// clock of the fixture.
fn without_clock(state: &str) -> String {
    let lines = state.lines().map(
        |line| match (line.split_once("> "), line.split_once('\t')) {
            (Some((who, _)), Some((_, message))) if message.starts_with("checkout:") => {
                format!("{who}> {message}\n")
            }
            _ => format!("{line}\n"),
        },
    );
    lines.collect()
}

#[test]
fn a_switch_does_what_git_does_to_every_kind_of_file() {
    let fixture = two_branches(
        |fixture| {
            fixture.write("kept", "same");
            fixture.write("changed", "old");
            fixture.write("deleted/deep/file", "gone");
            fixture.write("mode.sh", "#!/bin/sh\n");
            fixture.write("file-to-link", "text");
            fixture.write("file-to-directory", "text");
            fixture.write("directory-to-file/one", "1");
            fixture.write("directory-to-file/two/three", "3");
            symlink("kept", fixture.join("link")).unwrap();
        },
        |fixture| {
            fixture.write("kept", "same");
            fixture.write("changed", "new");
            fixture.write("added/deep/file", "here");
            fixture.write("mode.sh", "#!/bin/sh\n");
            fixture.git(["add", "mode.sh"]);
            fixture.git(["update-index", "--chmod=+x", "mode.sh"]);
            fixture.git(["checkout-index", "--force", "mode.sh"]);
            symlink("kept", fixture.join("file-to-link")).unwrap();
            fixture.write("file-to-directory/inside", "text");
            fixture.write("directory-to-file", "text");
            fixture.write("link", "a file now");
        },
    );
    assert_like_git(&fixture);
}

#[test]
fn a_switch_converts_line_endings_encodings_and_filtered_files() {
    let fixture = new_fixture();
    fixture.git(["config", "filter.shout.smudge", "tr a-z A-Z"]);
    fixture.git(["config", "filter.shout.clean", "tr A-Z a-z"]);
    fixture.write("main", "");
    fixture.commit("main");
    fixture.git(["switch", "--quiet", "--create", "other"]);
    fixture.write(
        ".gitattributes",
        "*.crlf eol=crlf\n*.utf16 working-tree-encoding=UTF-16LE-BOM\n*.loud filter=shout\n",
    );
    fixture.write("text.crlf", "one\r\ntwo\r\n");
    fixture.write("text.utf16", b"\xff\xfeh\0i\0");
    fixture.write("text.loud", "HELLO");
    symlink("nowhere", fixture.join("link.loud")).unwrap();
    fixture.commit("other");
    fixture.git(["switch", "--quiet", "main"]);

    assert_like_git(&fixture);

    assert_eq!(fixture.read("text.crlf"), b"one\r\ntwo\r\n");
    assert_eq!(fixture.read("text.utf16"), b"\xff\xfeh\0i\0");
    assert_eq!(fixture.read("text.loud"), b"HELLO");
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

/// A program that compares the stat data has nothing left to read.
#[test]
fn a_switch_records_the_stat_data_of_what_it_wrote() {
    let fixture = two_branches(
        |fixture| fixture.write("file", "old"),
        |fixture| fixture.write("file", "new"),
    );
    switch(&fixture, "other").expect("switch the branch");
    assert_eq!(fixture.git(["diff-files"]), "");
}

#[test]
fn a_commit_is_checked_out_without_a_branch() {
    let fixture = new_fixture();
    let first = fixture.commit_file("file", "1", "first");
    let second = fixture.commit_file("file", "2", "second");
    let target = CheckoutTarget::Commit(commit_id(&first));
    checkout(&open(&fixture), &target, &Cancel::default()).expect("check out the commit");

    assert_eq!(fixture.read("file"), b"1");
    assert!(
        !fixture
            .try_git_in(fixture.path(), ["symbolic-ref", "HEAD"])
            .status
            .success(),
    );
    assert_eq!(fixture.git(["rev-parse", "HEAD"]), first);
    assert_eq!(
        fixture.git(["reflog", "--format=%H %gs", "-1"]),
        format!("{first} checkout: moving from main to {first}"),
    );

    switch(&fixture, "main").expect("switch the branch");
    assert_eq!(
        fixture.git(["reflog", "--format=%H %gs", "-1"]),
        format!("{second} checkout: moving from {first} to main"),
    );
    assert_eq!(fixture.git(["symbolic-ref", "HEAD"]), "refs/heads/main");
}

#[test]
fn a_switch_leaves_an_unborn_branch() {
    let fixture = new_fixture();
    fixture.commit_file("file", "text", "first");
    fixture.git(["branch", "other"]);
    fixture.git(["switch", "--quiet", "--orphan", "unborn"]);
    assert_like_git(&fixture);
}

#[test]
fn the_files_of_a_clone_without_a_checkout_are_created() {
    let fixture = new_fixture();
    fixture.write("directory/file", "text");
    fixture.write("other-file", "text");
    fixture.commit("first");
    let clone = Fixture::empty_directory();
    clone.git([
        "clone",
        "--quiet",
        "--no-checkout",
        fixture.path().to_str().unwrap(),
        ".",
    ]);
    switch(&clone, "main").expect("check out the branch");
    assert_eq!(clone.git(["status", "--porcelain"]), "");
    assert_eq!(files(clone.path()), files(fixture.path()));
}

#[test]
fn a_cancelled_switch_changes_nothing() {
    let fixture = two_branches(
        |fixture| fixture.write("file", "old"),
        |fixture| fixture.write("file", "new"),
    );
    let before = state(&fixture, fixture.path());
    let cancel = Cancel::default();
    cancel.cancel();
    let target = CheckoutTarget::Branch(branch("other"));
    let outcome = checkout(&open(&fixture), &target, &cancel);
    assert!(
        matches!(outcome, Err(ChangeError::Cancelled)),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

/// The filter fails for a file that comes after the others, so the switch has
/// already changed every kind of file when it stops.
#[test]
fn a_switch_that_fails_half_way_is_taken_back() {
    let fixture = two_branches(
        |fixture| {
            fixture.write("changed", "old");
            fixture.write("deleted/file", "old");
            fixture.write("turned", "a file");
            symlink("changed", fixture.join("link")).unwrap();
            fixture.write("kept", "old");
        },
        |fixture| {
            fixture.write("changed", "new");
            fixture.write("added/file", "new");
            fixture.write("turned/into", "a directory");
            fixture.write("link", "a file");
            fixture.write("kept", "old");
            fixture.write("zz.broken", "new");
        },
    );
    fixture.write(".git/info/attributes", "*.broken filter=broken\n");
    fixture.git(["config", "filter.broken.smudge", "false"]);
    fixture.git(["config", "filter.broken.required", "true"]);
    fixture.write("kept", "by the user");
    let before = state(&fixture, fixture.path());

    let outcome = switch(&fixture, "other");

    assert!(
        matches!(&outcome, Err(ChangeError::File { path, .. }) if path.ends_with("zz.broken")),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_locked_index_is_reported_with_the_path_of_the_lock() {
    let fixture = two_branches(|_| {}, |_| {});
    fixture.write(".git/index.lock", "");
    let outcome = switch(&fixture, "other");
    assert!(
        matches!(&outcome, Err(ChangeError::IndexLocked(path)) if *path == fixture.join(".git/index.lock")),
        "{outcome:?}",
    );
}

/// Two branches that changed the same file.
fn conflicting_branches() -> Fixture {
    let fixture = two_branches(
        |fixture| fixture.write("file", "base"),
        |fixture| fixture.write("file", "other"),
    );
    fixture.commit_file("file", "main", "change the file here too");
    fixture
}

#[test]
fn a_switch_waits_for_an_unfinished_merge() {
    let fixture = conflicting_branches();
    fixture.try_git_in(fixture.path(), ["merge", "other"]);
    fixture.write("file", "resolved");
    fixture.git(["add", "file"]);
    let outcome = switch(&fixture, "other");
    assert!(
        matches!(outcome, Err(ChangeError::Unfinished(Unfinished::Merge))),
        "{outcome:?}",
    );
}

#[test]
fn a_switch_refuses_to_lose_conflicts() {
    let fixture = conflicting_branches();
    fixture.try_git_in(fixture.path(), ["merge", "--squash", "other"]);
    let outcome = switch(&fixture, "other");
    assert!(
        matches!(&outcome, Err(ChangeError::Unresolved(paths)) if *paths == ["file".into()]),
        "{outcome:?}",
    );
}

#[test]
fn a_branch_is_checked_out_in_one_worktree_only() {
    let fixture = two_branches(|_| {}, |_| {});
    let linked = Fixture::empty_directory();
    let path = linked.join("linked");
    fixture.git([
        "worktree",
        "add",
        "--quiet",
        path.to_str().unwrap(),
        "other",
    ]);
    let outcome = switch(&fixture, "other");
    assert!(
        matches!(&outcome, Err(ChangeError::BranchInUse { work_dir, .. }) if *work_dir == path),
        "{outcome:?}",
    );
}

#[test]
fn a_branch_that_does_not_exist_is_reported() {
    let fixture = new_fixture();
    fixture.commit("first");
    let outcome = switch(&fixture, "missing");
    assert!(
        matches!(&outcome, Err(ChangeError::NoSuchBranch(name)) if *name == branch("missing")),
        "{outcome:?}",
    );
}

/// Git itself refuses to make such a tree, but one can be downloaded.
#[test]
fn a_tree_cannot_write_into_the_git_directory() {
    let fixture = new_fixture();
    fixture.commit_file("file", "", "first");
    let local = open(&fixture).local();
    let tree = |name: &str, kind: EntryKind, id: ObjectId| {
        let entry = Entry {
            mode: kind.into(),
            filename: name.into(),
            oid: id,
        };
        let tree = Tree {
            entries: vec![entry],
        };
        local.write_object(&tree).unwrap().detach()
    };
    let blob = local.write_blob("exit 1").unwrap().detach();
    let hook = tree("post-checkout", EntryKind::BlobExecutable, blob);
    let root = tree(
        ".git",
        EntryKind::Tree,
        tree("hooks", EntryKind::Tree, hook),
    );
    let commit = fixture.git(["commit-tree", "-m", "harmful", &root.to_string()]);

    let target = CheckoutTarget::Commit(commit_id(&commit));
    let outcome = checkout(&open(&fixture), &target, &Cancel::default());

    assert!(
        matches!(outcome, Err(ChangeError::ForbiddenPath(_))),
        "{outcome:?}",
    );
    assert!(!fixture.join(".git/hooks/post-checkout").exists());
}

#[test]
fn submodules_get_a_directory_and_keep_their_files() {
    let fixture = two_branches(|fixture| fixture.write("file", ""), |_| {});
    let commit = revision(&fixture, "HEAD");
    fixture.git(["switch", "--quiet", "other"]);
    let entry = format!("160000,{commit},module");
    fixture.git(["update-index", "--add", "--cacheinfo", &entry]);
    fixture.git(["commit", "--quiet", "--message", "add a submodule"]);
    fixture.git(["switch", "--quiet", "main"]);
    assert_like_git(&fixture);
    assert!(fixture.join("module").is_dir());

    fixture.write("module/file", "by the user");
    switch(&fixture, "main").expect("switch back");
    assert_eq!(fixture.read("module/file"), b"by the user");
}

#[test]
fn a_sparse_checkout_stays_sparse() {
    let fixture = two_branches(
        |fixture| {
            fixture.write("in/file", "old");
            fixture.write("out/file", "old");
        },
        |fixture| {
            fixture.write("in/file", "new");
            fixture.write("in/added", "new");
            fixture.write("out/file", "new");
            fixture.write("out/added", "new");
        },
    );
    fixture.git(["sparse-checkout", "set", "--cone", "in"]);
    assert_like_git(&fixture);
    assert!(!fixture.join("out").exists());
    assert_eq!(fixture.git(["status", "--porcelain"]), "");
}

#[test]
fn the_hook_learns_which_commits_a_switch_went_between() {
    let fixture = new_fixture();
    let first = fixture.commit("first");
    fixture.git(["checkout", "--quiet", "-b", "other"]);
    let second = fixture.commit("second");
    fixture.git(["checkout", "--quiet", "main"]);
    fixture.hook(
        "post-checkout",
        r#"echo "$@"; git branch --show-current; exit 1"#,
    );
    let target = CheckoutTarget::Branch(branch("other"));
    let outcome = checkout(&open(&fixture), &target, &Cancel::default()).unwrap();
    let expected = HookFailure {
        hook: HookName::PostCheckout,
        output: format!("{first} {second} 1\nother\n"),
    };
    assert_eq!(outcome, HookOutcome::Failed(expected));
}

#[test]
fn a_hook_that_cannot_run_does_not_undo_the_switch() {
    let fixture = two_branches(|_| {}, |_| {});
    fixture.hook("post-checkout", "");
    fs::write(fixture.join(".git/hooks/post-checkout"), "#!/nonexistent\n").unwrap();
    let target = CheckoutTarget::Branch(branch("other"));
    let outcome = checkout(&open(&fixture), &target, &Cancel::default()).unwrap();
    assert!(matches!(outcome, HookOutcome::Failed(_)));
    assert_eq!(fixture.git(["branch", "--show-current"]), "other");
}

#[test]
fn an_index_that_names_directories_is_refused() {
    let fixture = two_branches(
        |fixture| fixture.write("out/file", "old"),
        |fixture| fixture.write("out/file", "new"),
    );
    fixture.git(["sparse-checkout", "set", "--cone", "--sparse-index", "in"]);
    let before = state(&fixture, fixture.path());
    let outcome = switch(&fixture, "other");
    assert!(
        matches!(outcome, Err(ChangeError::SparseIndex)),
        "{outcome:?}",
    );
    assert_eq!(state(&fixture, fixture.path()), before);
}

#[test]
fn a_branch_whose_name_is_not_utf_8_is_checked_out_under_it() {
    let fixture = new_fixture();
    fixture.commit("first");
    fixture.git([OsStr::new("branch"), OsStr::from_bytes(b"caf\xE9")]);
    let name = BranchName::new(&b"caf\xE9"[..]).expect("a valid name");
    let target = CheckoutTarget::Branch(name);
    checkout(&open(&fixture), &target, &Cancel::default()).expect("check it out");
    let head = b"ref: refs/heads/caf\xE9\n";
    assert_eq!(fixture.read(".git/HEAD"), head);

    // Git finds the last branch in the log.
    switch(&fixture, "main").expect("switch the branch");
    fixture.git(["checkout", "--quiet", "-"]);
    assert_eq!(fixture.read(".git/HEAD"), head);
}
